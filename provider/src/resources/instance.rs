// SPDX-License-Identifier: MIT
use kernoid_tofu::{Attribute, Change, Context, Error, Import, Resource, Result, Schema, State, Type};

use crate::{
    client::{Client, instance, member},
    common::{self, fill, import},
};

/// The instance itself: it is there before anything is managed.
pub struct Instance;

const LOGIN_UI: &str = "login_ui_url";
const REGISTRATION: &str = "registration_tenant";

impl Resource for Instance {
    type Client = Client;

    fn schema(&self) -> Schema {
        let hosts = "is changed with `kernoid` on the server: the login of this provider depends on it.";
        Schema::new(
            "The instance the provider works on. `kernoid bootstrap` made it, so it is imported, never created, and \
             destroying the resource only forgets it. The login needs `instance.manage`.",
        )
        .attribute(common::name("What it is called.").required())
        .attribute(
            Attribute::string(LOGIN_UI)
                .describe("The address of a login page of one's own. Without it the built-in one is used."),
        )
        .attribute(common::id_of(REGISTRATION, "The tenant people join who register without naming one."))
        .attribute(
            Attribute::string("primary_domain").computed().keeps().describe(format!("Its main host; it {hosts}")),
        )
        .attribute(
            Attribute::new("domains", Type::set(Type::String)).computed().keeps().describe("All hosts it answers to."),
        )
        .attribute(Attribute::string("passkey_rp_id").computed().keeps().describe("The domain its passkeys belong to."))
        .attribute(common::id())
    }

    fn identity(&self) -> &'static [&'static str] {
        &["id"]
    }

    async fn create(&self, cx: &Context<Client>, _change: Change) -> Result<State> {
        let details = instance(cx)?.get(&["instance", "details"]).await?.unwrap_or_default();
        let id = details["id"].as_str().unwrap_or("<id>").to_owned();
        let detail = format!("The instance is there already. Import it, for example with the id \"{id}\".");
        Err(Error::new("An instance is imported, not created", detail))
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = instance(cx)?;
        let Some(details) = api.get(&["instance", "details"]).await? else { return Ok(None) };
        if common::value(&details["id"]) != *state.attributes.value("id") {
            return Ok(None);
        }
        let registration = api.get(&["instance", "registration-tenant"]).await?.unwrap_or_default();
        state.attributes.set(REGISTRATION, common::value(&registration["tenant"]));
        fill(&mut state.attributes, &details, &["name", LOGIN_UI, "primary_domain", "domains", "passkey_rp_id"]);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = instance(cx)?;
        let (prior, planned) = (change.prior.as_ref(), &change.planned);
        api.patch(&["instance"], common::changes(prior, planned, &["name"])).await.map_err(|f| f.at("name"))?;
        for (attribute, path, name) in [(LOGIN_UI, "login-ui", "url"), (REGISTRATION, "registration-tenant", "tenant")]
        {
            if common::differs(prior, planned, attribute) {
                let body = member(name, common::json(planned.value(attribute)));
                api.put(&["instance", path], Some(&body)).await.map_err(|failure| failure.at(attribute))?;
            }
        }
        let details = api.get(&["instance", "details"]).await?.unwrap_or_default();
        let mut state = change.into_state();
        fill(&mut state.attributes, &details, &["primary_domain", "domains", "passkey_rp_id"]);
        Ok(state)
    }

    async fn delete(&self, _cx: &Context<Client>, _state: State) -> Result<()> {
        Ok(())
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, &["id"])
    }
}
