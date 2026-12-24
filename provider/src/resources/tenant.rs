// SPDX-License-Identifier: MIT
//! Tenants and their domains.

use std::time::Duration;

use kernoid_tofu::{
    Attribute, Change, Context, Diagnostic, Error, Import, Maybe, Object, Path, Plan, Resource, Result, Schema, State,
};
use serde_json::{Value as Json, json};
use tokio::time::Instant;

use super::removal;
use crate::{
    client::{Api, Client, instance, member, tenant},
    common::{self, changes, default_if_null, fill, id, import, is_domain, name, plan_tenant},
};

pub struct Tenant;

const TENANT: &[&str] = &["name", "active"];
const CONTENT: &str = "delete_content";

impl Resource for Tenant {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "A tenant: an organization with its own accounts, domains and rules. The login needs `tenants.manage`, which \
             the instance role `instance_admin` has.\n\nDestroying one deactivates it: nobody of it can log in, and what \
             it has stays. With `delete_on_destroy` it is deleted for good. If the configuration made its last \
             administrator, apply `active = false` before: kernoid takes the last `tenant_admin` of an active tenant \
             from nobody.",
        )
        .attribute(name("What it is called.").required())
        .attribute(Attribute::bool("active").default(true).describe("Whether its people can log in."))
        .attribute(removal::attribute("the tenant", "all it has"))
        .attribute(Attribute::bool(CONTENT).default(false).describe(
            "Whether `delete_on_destroy` also deletes a tenant that still has active accounts, drives or projects, with \
             all their mail and files. Otherwise kernoid refuses that. Accounts that are deactivated go with the tenant \
             in any case. It takes effect once it has been applied.",
        ))
        .attribute(id())
    }

    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        let on = |name: &str| config.get::<Maybe<bool>>(name).unwrap_or(Maybe::Null);
        if matches!(on(CONTENT), Maybe::Known(true)) && matches!(on(removal::NAME), Maybe::Null | Maybe::Known(false)) {
            let detail = "Without \"delete_on_destroy\" the tenant is only deactivated, and nothing of it is deleted.";
            found.push(Diagnostic::error("Not deleted anyway", detail).at(Path::attribute(CONTENT)));
        }
    }

    fn identity(&self) -> &'static [&'static str] {
        &["id"]
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = instance(cx)?;
        let body = common::body(&change.planned, &["name"]);
        let made = api.post(&["instance", "tenants"], &body).await.map_err(|failure| failure.at("name"))?;
        let id = Api::id(&made)?;
        let active: bool = change.planned.get("active")?;
        let mut state = change.into_state();
        state.attributes.set("id", id.as_str());
        if !active && let Err(failure) = api.patch(&["instance", "tenants", &id], member("active", false)).await {
            return Err(failure.at("active").with_state(state));
        }
        Ok(state)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let id: String = state.attributes.get("id")?;
        let Some(tenant) = instance(cx)?.get(&["instance", "tenants", &id]).await? else { return Ok(None) };
        fill(&mut state.attributes, &tenant, TENANT);
        removal::fill(&mut state.attributes);
        default_if_null(&mut state.attributes, &[(CONTENT, false.into())]);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let id: String = change.planned.get("id")?;
        let body = changes(change.prior.as_ref(), &change.planned, TENANT);
        let done = instance(cx)?.patch(&["instance", "tenants", &id], body).await;
        done.map_err(|failure| failure.among(&[("name", "name"), ("deactivate", "active")]))?;
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let id: String = state.attributes.get("id")?;
        let api = instance(cx)?;
        let deactivated = api.patch(&["instance", "tenants", &id], member("active", false)).await;
        if let Err(failure) = deactivated {
            return Ok(failure.unless_gone()?);
        }
        let name: String = state.attributes.get::<Option<_>>("name")?.unwrap_or_default();
        if removal::wanted(&state.attributes)? {
            let content = state.attributes.get::<Option<bool>>(CONTENT)?.unwrap_or(false);
            let query: &[(&str, &str)] = if content { &[("with_content", "true")] } else { &[] };
            api.delete(&["instance", "tenants", &id], query).await.map_err(|mut failure| {
                let detail = failure.detail.trim_end_matches('.').to_owned();
                let or = "; to delete what it has too, set \"delete_content\" and apply that first";
                let or = if failure.status == Some(400) && !content { or } else { "" };
                failure.detail =
                    format!("{detail}. The tenant \"{name}\" ({id}) is deactivated already, and not deleted{or}");
                failure
            })?;
            return Ok(());
        }
        cx.warn(
            "The tenant is deactivated, not deleted",
            format!("kernoid keeps the tenant \"{name}\" ({id}) and what belongs to it. Nobody of it can log in."),
        );
        Ok(())
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        without_tenant(import(of, &["id"])?)
    }
}

/// An import of something that is the instance's: there is no tenant before the slash.
fn without_tenant(state: State) -> Result<State> {
    if state.attributes.value("tenant").is_null() {
        return Ok(state);
    }
    Err(Error::new("Not an id to import", "The id is the tenant's alone."))
}

fn domain() -> Attribute {
    Attribute::string("domain").required().replaces().describe("Its name, such as `example.org`.").check(is_domain)
}

/// What the server says of a domain.
fn fill_domain(attributes: &mut Object, view: &Json) {
    fill(attributes, view, &["verified"]);
    for (attribute, member) in [("record_name", "name"), ("record_type", "kind"), ("record_value", "value")] {
        attributes.set(attribute, common::value(&view["record"][member]));
    }
}

/// Why a domain could not be claimed or let go.
const DOMAIN: &[(&str, &str)] = &[("tenant", "tenant"), ("", "domain")];

pub struct Domain;

impl Resource for Domain {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "A domain of a tenant. Addresses can be made on it once it is verified: put the TXT record of `record_name`, \
             `record_type` and `record_value` into its DNS, then `kernoid_domain_verification` waits until kernoid has \
             seen it.\n\nkernoid does not let go of a domain with addresses of accounts: when only deactivated ones are \
             left, destroying the domain leaves it with the tenant and says so. Deleting them for good \
             (`delete_on_destroy`) frees it. While an active account or a group has an address on it, destroying it \
             fails.",
        )
        .attribute(common::tenant())
        .attribute(domain())
        .attribute(Attribute::bool("verified").computed().describe(
            "Whether it was verified when it was last read; after the first apply that is still `false`. What needs a \
             verified domain refers to `kernoid_domain_verification`.",
        ))
        .attribute(Attribute::string("record_name").computed().keeps().describe("The name of the DNS record to make."))
        .attribute(Attribute::string("record_type").computed().keeps().describe("The type of the record: `TXT`."))
        .attribute(Attribute::string("record_value").computed().keeps().describe("What the record says."))
    }

    fn identity(&self) -> &'static [&'static str] {
        &["tenant", "domain"]
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let body = common::body(&change.planned, &["domain"]);
        let made = api.post(&["tenant", "domains"], &body).await.map_err(|failure| failure.among(DOMAIN))?;
        let mut state = change.into_state();
        state.attributes.set("tenant", api.tenant.clone());
        fill_domain(&mut state.attributes, &made);
        Ok(state)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let domain: String = state.attributes.get("domain")?;
        let Some(view) = api.get(&["tenant", "domains", &domain]).await? else { return Ok(None) };
        state.attributes.set("tenant", api.tenant);
        fill_domain(&mut state.attributes, &view);
        Ok(Some(state))
    }

    /// Everything the configuration sets replaces it.
    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let state = change.into_state();
        self.read(cx, state).await?.ok_or_else(|| Error::new("Not found", "The domain is not the tenant's any more."))
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let domain: String = state.attributes.get("domain")?;
        let api = tenant(cx, &state.attributes).await?;
        let Err(failure) = api.delete(&["tenant", "domains", &domain], &[]).await else { return Ok(()) };
        if !failure.detail.ends_with("are still in use") || in_use(&api, &domain).await? {
            return Err(failure.into());
        }
        cx.warn(
            "The domain stays with the tenant",
            format!(
                "Accounts that are deactivated have addresses on {domain}. kernoid keeps such accounts, and the domain \
                 with them: no other tenant of the instance can have it."
            ),
        );
        Ok(())
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, &["domain"])
    }
}

/// Whether a group or an account that is active has an address on a domain.
async fn in_use(api: &Api<'_>, domain: &str) -> Result<bool> {
    let on =
        |address: &Json| address.as_str().and_then(|address| address.rsplit_once('@')).is_some_and(|it| it.1 == domain);
    let of_group = |group: &Json| group["addresses"].as_array().is_some_and(|addresses| addresses.iter().any(on));
    if api.find(&["groups"], of_group).await?.is_some() {
        return Ok(true);
    }
    for account in api.all(&["accounts"], |account| account["active"] == true).await? {
        let path = ["accounts", &Api::id(&account)?, "addresses"];
        if api.find(&path, |address| on(&address["address"])).await?.is_some() {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The wait for a domain's DNS record.
pub struct Verification;

const TIMEOUT: u32 = 600;
/// The pause between two looks at the DNS.
const LOOK: Duration = Duration::from_secs(10);

impl Resource for Verification {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "Has kernoid verify a domain and waits until it has: the DNS record of `kernoid_domain` may take a while to \
             be seen. Accounts and groups with addresses on the domain refer to its `domain`, so that they are made \
             after it.\n\nDestroying it does nothing – a domain stays verified until it is removed.",
        )
        .attribute(common::tenant())
        .attribute(domain())
        .attribute(Attribute::bool("trust").default(false).describe(
            "Takes the domain as verified without asking the DNS – for names that are not public. The login needs \
             `instance.manage`.",
        ))
        .attribute(
            Attribute::number("timeout")
                .default(TIMEOUT)
                .describe("How many seconds to wait for the DNS record.")
                .check(|value| match value {
                    kernoid_tofu::Value::Number(number) if number.as_i128().is_some_and(|n| (0..=86_400).contains(&n)) => {
                        Ok(())
                    }
                    _ => Err("must be a whole number from 0 to 86400".into()),
                }),
        )
    }

    fn identity(&self) -> &'static [&'static str] {
        &["tenant", "domain"]
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let domain: String = change.planned.get("domain")?;
        let body = json!({ "trust": change.planned.get::<bool>("trust")? });
        let timeout = Duration::from_secs(change.planned.get::<u32>("timeout")?.into());
        let end = Instant::now() + timeout;
        loop {
            let failure = match api.post(&["tenant", "domains", &domain, "verify"], &body).await {
                Ok(_) => break,
                Err(failure) if failure.detail.starts_with("verification failed") => failure,
                Err(failure) => return Err(failure.among(DOMAIN)),
            };
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() || !api.wait(LOOK.min(left)).await {
                let detail = format!("Not within {} seconds: {}.", timeout.as_secs(), failure.detail);
                let diagnostic = kernoid_tofu::Diagnostic::error("The domain is not verified", detail);
                return Err(diagnostic.at(Path::attribute("domain")).into());
            }
        }
        let mut state = change.into_state();
        state.attributes.set("tenant", api.tenant);
        Ok(state)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let domain: String = state.attributes.get("domain")?;
        let view = api.get(&["tenant", "domains", &domain]).await?;
        if view.is_none_or(|view| view["verified"] != true) {
            return Ok(None);
        }
        state.attributes.set("tenant", api.tenant);
        default_if_null(&mut state.attributes, &[("trust", false.into()), ("timeout", TIMEOUT.into())]);
        Ok(Some(state))
    }

    /// How it is verified matters only once.
    async fn update(&self, _cx: &Context<Client>, change: Change) -> Result<State> {
        Ok(change.into_state())
    }

    async fn delete(&self, _cx: &Context<Client>, _state: State) -> Result<()> {
        Ok(())
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, &["domain"])
    }
}
