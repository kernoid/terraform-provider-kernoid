// SPDX-License-Identifier: MIT
//! The OpenTofu provider for kernoid: sets up an instance over its administration API.

mod client;
mod common;
mod data;
mod resources;

use std::process::ExitCode;

use kernoid_http::Url;
use kernoid_tofu::{Attribute, Context, Diagnostic, Error, Object, Path, Plugin, Provider, Result, Schema, run};

use client::{Client, Login};
use resources::*;

struct Kernoid;

impl Provider for Kernoid {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "Sets up an instance of [kernoid](https://kernoid.dev): tenants, domains, accounts, applications and their \
             rules.",
        )
        .attribute(
            Attribute::string("url")
                .describe("The address of the instance, such as `https://example.org`. Else from `KERNOID_URL`."),
        )
        .attribute(
            Attribute::string("client_id")
                .describe("The client id of the service account to log in with. Else from `KERNOID_CLIENT_ID`."),
        )
        .attribute(Attribute::string("client_secret").sensitive().describe(
            "Its secret. Better from `KERNOID_CLIENT_SECRET`, a variable or an ephemeral resource than written here.",
        ))
        .attribute(Attribute::string("token").sensitive().describe(
            "Instead of a service account: a token of the administration API that something else has got. It is not \
             renewed, and lasts a quarter of an hour. Else from `KERNOID_TOKEN`.",
        ))
        .attribute(common::id_of(
            "tenant",
            "The tenant of everything that names none itself. Else from `KERNOID_TENANT`, else the tenant of the login.",
        ))
    }

    async fn configure(&self, _cx: &Context<()>, config: Object) -> Result<Client> {
        client(&config, |name| std::env::var(name).ok())
    }
}

fn client(config: &Object, variable: impl Fn(&str) -> Option<String>) -> Result<Client> {
    let written = |name: &str| Ok::<_, Error>(config.get::<Option<String>>(name)?.filter(|value| !value.is_empty()));
    let variable = |name: &str| variable(name).filter(|value| !value.is_empty());
    let missing = |name: &str, or: &str| {
        let detail = format!("Set \"{name}\" in the provider's configuration, or {or} in the environment.");
        Error::from(Diagnostic::error("Missing setting", detail).at(Path::attribute(name)))
    };
    let invalid = |detail: &str| Error::from(Diagnostic::error("Invalid address", detail).at(Path::attribute("url")));
    let url = written("url")?.or_else(|| variable("KERNOID_URL")).ok_or_else(|| missing("url", "KERNOID_URL"))?;
    let url = Url::parse(&url).ok().filter(is_safe).ok_or_else(|| {
        invalid("The address starts with https:// – http:// only for localhost – and has no user, password or query.")
    })?;
    // What is written goes before the environment, whichever login it is.
    let (id, secret, token) = (written("client_id")?, written("client_secret")?, written("token")?);
    let login = match (id, secret, token) {
        (None, None, Some(token)) => Login::Token(token),
        (_, _, Some(_)) => {
            let detail = "Set \"token\", or \"client_id\" and \"client_secret\" – not both.";
            return Err(Diagnostic::error("Two logins", detail).at(Path::attribute("token")).into());
        }
        (None, None, None) if variable("KERNOID_CLIENT_ID").is_none() && variable("KERNOID_TOKEN").is_some() => {
            Login::Token(variable("KERNOID_TOKEN").unwrap_or_default())
        }
        (id, secret, None) => Login::Service {
            id: id
                .or_else(|| variable("KERNOID_CLIENT_ID"))
                .ok_or_else(|| missing("client_id", "KERNOID_CLIENT_ID"))?,
            secret: secret
                .or_else(|| variable("KERNOID_CLIENT_SECRET"))
                .ok_or_else(|| missing("client_secret", "KERNOID_CLIENT_SECRET"))?,
        },
    };
    let tenant = written("tenant")?.or_else(|| variable("KERNOID_TENANT"));
    Client::new(url, login, tenant).map_err(|error| invalid(&error.to_string()))
}

/// The login goes to this address: encrypted, or not off this computer.
fn is_safe(url: &Url) -> bool {
    let plain =
        url.username().is_empty() && url.password().is_none() && url.query().is_none() && url.fragment().is_none();
    let Some(host) = url.host_str().filter(|_| plain) else { return false };
    let local = host == "localhost" || host.ends_with(".localhost") || host == "127.0.0.1" || host == "[::1]";
    url.scheme() == "https" || url.scheme() == "http" && local
}

fn plugin() -> Plugin<Kernoid> {
    Plugin::new(Kernoid)
        .resource("kernoid_instance", instance::Instance)
        .resource("kernoid_instance_domain", entry::Keyed(instance_role::Domain))
        .resource("kernoid_instance_role", entry::Keyed(instance_role::Role))
        .resource("kernoid_instance_role_assignment", entry::Keyed(instance_role::RoleAssignment))
        .resource("kernoid_instance_webhook", webhook::Webhook { of_instance: true })
        .resource("kernoid_tenant", tenant::Tenant)
        .resource("kernoid_domain", tenant::Domain)
        .resource("kernoid_domain_verification", tenant::Verification)
        .resource("kernoid_login_policy", policy::login())
        .resource("kernoid_mfa_policy", policy::mfa())
        .resource("kernoid_registration_policy", policy::registration())
        .resource("kernoid_service_policy", policy::services())
        .resource("kernoid_tenant_service", policy::tenant_service())
        .resource("kernoid_tenant_module", policy::Policy(settings::Module))
        .resource("kernoid_language", policy::Policy(settings::Language))
        .resource("kernoid_quota", policy::Policy(settings::Quota))
        .resource("kernoid_encryption_policy", policy::Policy(settings::Encryption))
        .resource("kernoid_notification_default", entry::Keyed(notice::Default))
        .resource("kernoid_limit", entry::Keyed(limit::Limit))
        .resource("kernoid_retention_rule", entry::Keyed(limit::Retention))
        .resource("kernoid_privacy_periods", policy::Policy(settings::Periods))
        .resource("kernoid_own_requests_policy", policy::Policy(settings::OwnRequests))
        .resource("kernoid_hold", limit::Hold)
        .resource("kernoid_consent_text", consent::Text)
        .resource("kernoid_account", account::Account)
        .resource("kernoid_account_quota", policy::Policy(settings::AccountQuota))
        .resource("kernoid_shared_mailbox", mail::SharedMailbox)
        .resource("kernoid_mail_share", entry::Keyed(access::MailShare))
        .resource("kernoid_sieve_script", entry::Keyed(mail::SieveScript))
        .resource("kernoid_collection_share", entry::Keyed(access::CollectionShare))
        .resource("kernoid_group", group::Group)
        .resource("kernoid_group_membership", group::Membership)
        .resource("kernoid_role", group::Role)
        .resource("kernoid_role_assignment", group::RoleAssignment)
        .resource("kernoid_project", project::Project)
        .resource("kernoid_project_role", project::ProjectRole)
        .resource("kernoid_project_authorization", project::Authorization)
        .resource("kernoid_project_grant", project::Grant)
        .resource("kernoid_application", application::Application)
        .resource("kernoid_identity_provider", identity_provider::IdentityProvider)
        .resource("kernoid_scim_token", provisioning::ScimToken)
        .resource("kernoid_webhook", webhook::Webhook { of_instance: false })
        .resource("kernoid_credential_trust", credential::Listed(credential::Trust))
        .resource("kernoid_credential_purpose", credential::Listed(credential::Purpose))
        .resource("kernoid_credential_type", credential::Listed(credential::CredentialType))
        .resource("kernoid_credential_issuer", policy::Policy(settings::CredentialIssuer))
        .resource("kernoid_service_account", service_account::ServiceAccount)
        .resource("kernoid_service_account_secret", service_account::Secret)
        .resource("kernoid_drive", drive::Drive)
        .resource("kernoid_drive_folder", drive::Folder)
        .resource("kernoid_drive_share", drive::Share)
        .data_source("kernoid_instance", data::Instance)
        .data_source("kernoid_instance_role", data::INSTANCE_ROLE)
        .data_source("kernoid_credential_trust", data::CREDENTIAL_TRUST)
        .data_source("kernoid_tenant", data::TENANT)
        .data_source("kernoid_domain", data::DOMAIN)
        .data_source("kernoid_mail_dns", data::MailDns)
        .data_source("kernoid_account", data::ACCOUNT)
        .data_source("kernoid_collection", data::Collection)
        .data_source("kernoid_group", data::GROUP)
        .data_source("kernoid_role", data::ROLE)
        .data_source("kernoid_project", data::PROJECT)
        .data_source("kernoid_application", data::APPLICATION)
        .data_source("kernoid_identity_provider", data::IDENTITY_PROVIDER)
        .data_source("kernoid_service_account", data::SERVICE_ACCOUNT)
        .data_source("kernoid_drive", data::DRIVE)
        .ephemeral("kernoid_service_account_secret", service_account::RunSecret)
}

#[tokio::main]
async fn main() -> ExitCode {
    run(plugin(), "registry.opentofu.org/kernoid/kernoid").await
}

#[cfg(test)]
mod tests;
