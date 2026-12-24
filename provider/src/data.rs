// SPDX-License-Identifier: MIT
//! Data sources: looking up what is there, by its id or by what it is called.

use kernoid_tofu::{Attribute, Context, DataSource, Diagnostic, Nesting, Object, Path, Result, Schema, Type};
use serde_json::Value as Json;

use crate::{
    client::{Client, instance, tenant},
    common::{self, id_of},
};

/// One attribute that is read: its name in the API too, its type, what it is.
type Field = (&'static str, fn() -> Type, &'static str);

fn text() -> Type {
    Type::String
}
fn flag() -> Type {
    Type::Bool
}
fn number() -> Type {
    Type::Number
}
fn texts() -> Type {
    Type::set(Type::String)
}

/// An object to look up.
pub struct Lookup {
    description: &'static str,
    /// What it is, in an error.
    what: &'static str,
    path: &'static [&'static str],
    /// Whether it is told in the list alone.
    listed: bool,
    /// Whether it is the instance's and belongs to no tenant.
    of_instance: bool,
    /// The attribute that names it in its address, if there is one.
    key: Option<&'static str>,
    /// Another attribute it can be found by.
    by: Option<&'static str>,
    fields: &'static [Field],
}

const NAME: Field = ("name", text, "What it is called.");
const ACTIVE: Field = ("active", flag, "Whether it can be used.");
const ID: Option<&str> = Some("id");

pub const TENANT: Lookup = Lookup {
    description: "A tenant of the instance, by its id or its name. The login needs `instance.read`.",
    what: "tenant",
    path: &["instance", "tenants"],
    listed: false,
    of_instance: true,
    key: ID,
    by: Some("name"),
    fields: &[NAME, ACTIVE],
};

pub const INSTANCE_ROLE: Lookup = Lookup {
    description: "A role of the instance, one of kernoid's own too. The login needs `instance.read`.",
    what: "instance role",
    path: &["instance", "roles"],
    listed: false,
    of_instance: true,
    key: Some("name"),
    by: None,
    fields: &[
        ("builtin", flag, "Whether it is one of kernoid's own."),
        ("permissions", texts, "What it allows."),
        ("tenant_permissions", texts, "What it allows in every tenant."),
    ],
};

pub const CREDENTIAL_TRUST: Lookup = Lookup {
    description: "Which credentials of others the instance takes, by the id or the name of the configuration: for a \
                  `kernoid_credential_purpose` of a tenant whose administrator does not manage the instance.",
    what: "trust configuration",
    path: &["credentials", "trust"],
    listed: true,
    of_instance: true,
    key: ID,
    by: Some("name"),
    fields: &[NAME, ("format", text, "The format of the credentials."), ("credential_type", text, "Their type.")],
};

pub const DOMAIN: Lookup = Lookup {
    description: "A domain of a tenant.",
    what: "domain",
    path: &["tenant", "domains"],
    listed: false,
    of_instance: false,
    key: Some("domain"),
    by: None,
    fields: &[("verified", flag, "Whether kernoid has verified it.")],
};

pub const ACCOUNT: Lookup = Lookup {
    description: "An account of a tenant, by its id or by its `address`: the login name it is shown with.",
    what: "account",
    path: &["accounts"],
    listed: false,
    of_instance: false,
    key: ID,
    by: Some("address"),
    fields: &[
        ("address", text, "Its address, else its username, else its contact address."),
        ("display_name", text, "The person's name."),
        ("active", flag, "Whether one can log in to it."),
        ("native", flag, "Whether it has an address of the tenant."),
        ("service", flag, "Whether it is a service account."),
        ("shared", flag, "Whether it is a shared mailbox."),
        ("drive", flag, "Whether it is a drive."),
    ],
};

pub const GROUP: Lookup = Lookup {
    description: "A group of a tenant, by its id or its name.",
    what: "group",
    path: &["groups"],
    listed: false,
    of_instance: false,
    key: ID,
    by: Some("name"),
    fields: &[
        NAME,
        ("addresses", texts, "Its addresses."),
        ("members", texts, "The ids of its members."),
        ("members_send_as", flag, "Whether its members may send mail from its addresses."),
    ],
};

pub const ROLE: Lookup = Lookup {
    description: "A role of a tenant, one of kernoid's own too.",
    what: "role",
    path: &["roles"],
    listed: false,
    of_instance: false,
    key: Some("name"),
    by: None,
    fields: &[("builtin", flag, "Whether it is one of kernoid's own."), ("permissions", texts, "What it allows.")],
};

pub const PROJECT: Lookup = Lookup {
    description: "A project of a tenant, by its id or its name.",
    what: "project",
    path: &["projects"],
    listed: false,
    of_instance: false,
    key: ID,
    by: Some("name"),
    fields: &[
        NAME,
        ("role_assertion", flag, "Whether tokens say which of its roles a person has."),
        ("role_check", flag, "Whether only people with one of its roles can log in."),
    ],
};

pub const APPLICATION: Lookup = Lookup {
    description: "An application of a tenant, by its id – the client id – or its name.",
    what: "application",
    path: &["applications"],
    listed: false,
    of_instance: false,
    key: ID,
    by: Some("name"),
    fields: &[
        NAME,
        ("project", text, "The id of its project."),
        ("kind", text, "`confidential` or `public`."),
        ("redirect_uris", texts, "Where people may be sent back to after the login."),
        ("post_logout_redirect_uris", texts, "Where they may be sent back to after a logout."),
        ACTIVE,
        ("mfa_required", flag, "Whether a login to it needs a second factor."),
    ],
};

pub const IDENTITY_PROVIDER: Lookup = Lookup {
    description: "An identity provider of a tenant, by its id or its name.",
    what: "identity provider",
    path: &["identity-providers"],
    listed: false,
    of_instance: false,
    key: ID,
    by: Some("name"),
    fields: &[
        NAME,
        ("issuer", text, "The issuer's address, or the entity id of SAML."),
        ("domains", texts, "Whoever enters an address on one of these is sent to it."),
        ACTIVE,
        ("instance_wide", flag, "Whether all tenants of the instance use it."),
        ("redirect_uri", text, "What to register at the provider."),
    ],
};

pub const SERVICE_ACCOUNT: Lookup = Lookup {
    description: "A service account of a tenant, by its id or its name.",
    what: "service account",
    path: &["service-accounts"],
    listed: false,
    of_instance: false,
    key: ID,
    by: Some("name"),
    fields: &[NAME, ("active", flag, "Whether it can log in.")],
};

pub const DRIVE: Lookup = Lookup {
    description: "A drive of a tenant, by its id or its name.",
    what: "drive",
    path: &["drives"],
    listed: false,
    of_instance: false,
    key: ID,
    by: Some("name"),
    fields: &[NAME, ACTIVE, ("quota", number, "How many bytes it may hold; null for any.")],
};

impl DataSource for Lookup {
    type Client = Client;

    fn schema(&self) -> Schema {
        let mut schema = Schema::new(self.description);
        if !self.of_instance {
            let tenant =
                id_of("tenant", "The id of the tenant. Without it: the provider's `tenant`, else the login's.");
            schema = schema.attribute(tenant.optional_computed());
        }
        if let Some(key) = self.key {
            let attribute =
                if key == "id" { id_of(key, "Its id.") } else { Attribute::string(key).describe("Its name.") };
            schema =
                schema.attribute(if self.by.is_some() { attribute.optional_computed() } else { attribute.required() });
        }
        for (name, ty, description) in self.fields {
            let attribute = Attribute::new(*name, ty()).describe(*description);
            let found_by = self.by == Some(*name);
            schema = schema.attribute(if found_by { attribute.optional_computed() } else { attribute.computed() });
        }
        schema
    }

    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        let (Some(key), Some(by)) = (self.key, self.by) else { return };
        let set = |name: &str| !config.value(name).is_null();
        if set(key) == set(by) {
            let detail = format!("Set \"{key}\" or \"{by}\", one of them.");
            found.push(Diagnostic::error("What to look up", detail).at(Path::attribute(key)));
        }
    }

    async fn read(&self, cx: &Context<Client>, mut config: Object) -> Result<Object> {
        let api = if self.of_instance { instance(cx)? } else { tenant(cx, &config).await? };
        let missing = |by: &str, value: &str| {
            let detail = format!("There is no {} with the {by} \"{value}\".", self.what);
            Diagnostic::error("Not found", detail).at(Path::attribute(by))
        };
        let key = self.key.map(|key| Ok::<_, Diagnostic>((key, config.get::<Option<String>>(key)?))).transpose()?;
        let object: Json = if let Some((key, Some(value))) = key {
            let found = if self.listed {
                api.find(self.path, |object| object[key] == value.as_str()).await
            } else {
                api.get(&[self.path, &[&value]].concat()).await
            };
            found.map_err(|failure| failure.at(key))?.ok_or_else(|| missing(key, &value))?
        } else {
            let by = self.by.unwrap_or("id");
            let value: String = config.get(by)?;
            let mut found = api.all(self.path, |object| object[by] == value.as_str()).await?;
            if found.len() > 1 {
                let detail = format!("There are {} with the {by} \"{value}\". Look it up by its id.", found.len());
                return Err(Diagnostic::error("Not the only one", detail).at(Path::attribute(by)).into());
            }
            found.pop().ok_or_else(|| missing(by, &value))?
        };
        if !self.of_instance {
            config.set("tenant", api.tenant);
        }
        if self.key == ID {
            config.set("id", common::value(&object["id"]));
        }
        for (name, ..) in self.fields {
            config.set(*name, common::value(&object[*name]));
        }
        Ok(config)
    }
}

/// A calendar, a list of tasks or an address book of an account, whose id a share needs.
pub struct Collection;

impl DataSource for Collection {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "A calendar, a list of tasks or an address book of an account, for a `kernoid_collection_share`: the one \
             called `name`, or without it the one new entries go into. The login needs `accounts.manage`.",
        )
        .attribute(
            id_of("tenant", "The id of the tenant. Without it: the provider's `tenant`, else the login's.")
                .optional_computed(),
        )
        .attribute(id_of("account", "The id of the account it belongs to.").required())
        .attribute(
            Attribute::string("kind")
                .required()
                .one_of(&["calendar", "tasks", "addressbook"])
                .describe("`calendar`, `tasks` or `addressbook`."),
        )
        .attribute(Attribute::string("name").optional_computed().describe("What it is called."))
        .attribute(id_of("id", "Its id.").computed())
    }

    async fn read(&self, cx: &Context<Client>, mut config: Object) -> Result<Object> {
        let api = tenant(cx, &config).await?;
        let (account, kind): (String, String) = (config.get("account")?, config.get("kind")?);
        let name: Option<String> = config.get("name")?;
        let is_one = |there: &Json| {
            // Tasks are in calendars that take them.
            let takes = |component: &str| {
                there["components"].as_array().is_some_and(|all| all.iter().any(|it| it == component))
            };
            let fits = match kind.as_str() {
                "addressbook" => there["kind"] == "addressbook",
                "tasks" => there["kind"] == "calendar" && takes("VTODO"),
                _ => there["kind"] == "calendar" && takes("VEVENT"),
            };
            let default = if kind == "tasks" { "is_default_tasks" } else { "is_default" };
            fits && there["owner"] == account.as_str()
                && name.as_ref().map_or(there[default] == true, |name| there["name"] == name.as_str())
        };
        let mut found = api.all(&["accounts", &account, "collections"], is_one).await.map_err(|f| f.at("account"))?;
        let at = if name.is_some() { "name" } else { "kind" };
        if found.len() > 1 {
            let detail = format!("There are {} of them with this name.", found.len());
            return Err(Diagnostic::error("Not the only one", detail).at(Path::attribute(at)).into());
        }
        let Some(collection) = found.pop() else {
            return Err(Diagnostic::error("Not found", "The account has none like this.")
                .at(Path::attribute(at))
                .into());
        };
        config.set("tenant", api.tenant);
        common::fill(&mut config, &collection, &["id", "name"]);
        Ok(config)
    }
}

/// The DNS records mail needs.
pub struct MailDns;

impl DataSource for MailDns {
    type Client = Client;

    fn schema(&self) -> Schema {
        let record = |name: &str, description: &str| Attribute::string(name).computed().describe(description);
        Schema::new(
            "The DNS records that make a verified domain one of mail: MX, SPF, DKIM and DMARC. A provider for the DNS can \
             publish them from here. That kernoid has looked for them already does not matter.",
        )
        .attribute(
            id_of("tenant", "The id of the tenant. Without it: the provider's `tenant`, else the login's.")
                .optional_computed(),
        )
        .attribute(Attribute::string("domain").required().describe("The name of the domain."))
        .attribute(
            Attribute::nested(
                "records",
                Nesting::List,
                vec![
                    record("purpose", "What it is for, such as `mx`, `spf`, `dkim` or `dmarc`."),
                    record("name", "Its name."),
                    record("type", "Its type: `MX` or `TXT`."),
                    record("value", "What it has to say."),
                ],
            )
            .computed()
            .describe("The records, one for each."),
        )
    }

    async fn read(&self, cx: &Context<Client>, mut config: Object) -> Result<Object> {
        let api = tenant(cx, &config).await?;
        let domain: String = config.get("domain")?;
        let there = api.find(&["tenant", "mail-dns"], |there| there["domain"] == domain.as_str()).await?;
        let Some(there) = there else {
            let detail = format!("The tenant has no verified domain \"{domain}\".");
            return Err(Diagnostic::error("Not found", detail).at(Path::attribute("domain")).into());
        };
        let records: Json = there["records"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|record| {
                serde_json::json!({
                    "purpose": record["kind"], "name": record["name"], "type": record["record_type"],
                    "value": record["expected"],
                })
            })
            .collect();
        config.set("tenant", api.tenant).set("records", common::value(&records));
        Ok(config)
    }
}

/// The instance.
pub struct Instance;

impl DataSource for Instance {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new("The instance the provider works on. The login needs `instance.read`.")
            .attribute(Attribute::string("id").computed().describe("Its id."))
            .attribute(Attribute::string("name").computed().describe("What it is called."))
            .attribute(Attribute::string("primary_domain").computed().describe("Its main host."))
            .attribute(Attribute::new("domains", texts()).computed().describe("All hosts it answers to."))
            .attribute(Attribute::string("issuer").computed().describe("Its issuer in OpenID Connect."))
            .attribute(
                Attribute::string("login_ui_url").computed().describe("The login page of one's own, if there is one."),
            )
            .attribute(Attribute::string("passkey_rp_id").computed().describe("The domain its passkeys belong to."))
            .attribute(
                Attribute::string("own_tenant").computed().describe("The id of the tenant the login belongs to."),
            )
    }

    async fn read(&self, cx: &Context<Client>, mut config: Object) -> Result<Object> {
        let api = instance(cx)?;
        let details = api.get(&["instance", "details"]).await?.unwrap_or_default();
        common::fill(
            &mut config,
            &details,
            &["id", "name", "primary_domain", "domains", "login_ui_url", "passkey_rp_id"],
        );
        config.set("issuer", cx.client()?.issuer().await?).set("own_tenant", api.own_tenant().await?);
        Ok(config)
    }
}
