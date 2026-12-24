// SPDX-License-Identifier: MIT
//! Applications people log in to with OpenID Connect.

use kernoid_tofu::{
    Attribute, Change, Context, Diagnostic, Import, Maybe, Object, Path, Plan, Resource, Result, Schema, State, Type,
    Value,
};
use serde_json::json;

use crate::{
    client::{Api, Client, tenant},
    common::{self, Secret, body, changes, differs, fill, id, id_of, import, is_set, name, plan_tenant},
};

pub struct Application;

const SECRET: Secret<'_> = Secret { name: "client_secret", version: "client_secret_version" };
const DIRECT: &[&str] = &["name", "project", "redirect_uris", "post_logout_redirect_uris", "active", "mfa_required"];
/// They are changed together: what is left out goes back to its default.
const OPTIONS: &[&str] =
    &["access_token_format", "offline_access", "consent_required", "backchannel_logout_uri", "frontchannel_logout_uri"];
/// Values the server quotes when it refuses them.
const QUOTED: &[&str] =
    &["redirect_uris", "post_logout_redirect_uris", "frontchannel_logout_uri", "backchannel_logout_uri"];
const WORDS: &[(&str, &str)] =
    &[("redirect", "redirect_uris"), ("secret", "client_secret"), ("project", "project"), ("name has", "name")];

impl Resource for Application {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "An application of a project that people log in to with kernoid (OpenID Connect). Its `id` is the client id.\n\n\
             A confidential application – one with a server of its own – gets its secret from the configuration, best \
             from an ephemeral resource such as `random_password`, which can put the same value where the application \
             reads it. The provider never sees it again, and it is in no plan or state.",
        )
        .attribute(common::tenant())
        .attribute(id_of("project", "The id of the project it belongs to.").required())
        .attribute(name("What it is called; people see it when they log in.").required())
        .attribute(Attribute::string("kind").required().replaces().one_of(&["confidential", "public"]).describe(
            "`confidential`: it runs on a server and can keep a secret. `public`: it runs in a browser or on a device, and \
             uses PKCE alone.",
        ))
        .attribute(
            Attribute::new("redirect_uris", Type::set(Type::String))
                .default(Vec::<String>::new())
                .describe("Where people may be sent back to after the login. A public application needs one."),
        )
        .attribute(
            Attribute::new("post_logout_redirect_uris", Type::set(Type::String))
                .default(Vec::<String>::new())
                .describe("Where they may be sent back to after a logout."),
        )
        .attribute(Attribute::bool("active").default(true).describe("Whether one can log in to it."))
        .attribute(
            Attribute::bool("mfa_required").default(false).describe("Whether a login to it needs a second factor."),
        )
        .attribute(
            Attribute::string("access_token_format").default("opaque").one_of(&["opaque", "jwt"]).describe(
                "`opaque`: whoever gets an access token asks kernoid about it. `jwt`: they check it themselves (RFC 9068).",
            ),
        )
        .attribute(
            Attribute::bool("offline_access")
                .default(false)
                .describe("Whether it may ask for refresh tokens that outlive the session."),
        )
        .attribute(
            Attribute::bool("consent_required")
                .default(false)
                .describe("Whether people are asked to agree before their first login."),
        )
        .attribute(
            Attribute::string("backchannel_logout_uri")
                .describe("Gets a logout token when a session ends (Back-Channel Logout 1.0). Public, HTTPS."),
        )
        .attribute(
            Attribute::string("frontchannel_logout_uri")
                .describe("Loaded in a frame when a person logs out (Front-Channel Logout 1.0). HTTPS."),
        )
        .attribute(
            Attribute::string("client_secret")
                .write_only()
                .sensitive()
                .check(|value| match value {
                    Value::String(secret)
                        if (32..=256).contains(&secret.len()) && secret.bytes().all(|b| b.is_ascii_graphic()) =>
                    {
                        Ok(())
                    }
                    _ => Err("must have 32 to 256 visible ASCII characters".into()),
                })
                .describe("The secret of a confidential application: 32 to 256 random visible ASCII characters."),
        )
        .attribute(common::version_of("client_secret"))
        .attribute(id())
    }

    fn identity(&self) -> &'static [&'static str] {
        &["tenant", "id"]
    }

    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        SECRET.validate(config, found);
        if config.get::<Option<String>>("kind").ok().flatten().as_deref() != Some("public") {
            return;
        }
        if !config.value("client_secret").is_null() {
            let detail = "A public application has no secret: everyone who has the application could read it.";
            found.push(Diagnostic::error("A secret nobody keeps", detail).at(Path::attribute("client_secret")));
        }
        let uris = config.get::<Maybe<Vec<Value>>>("redirect_uris");
        if matches!(uris, Ok(Maybe::Null)) || matches!(uris, Ok(Maybe::Known(uris)) if uris.is_empty()) {
            let detail = "A public application needs at least one address to send people back to.";
            found.push(Diagnostic::error("Missing address", detail).at(Path::attribute("redirect_uris")));
        }
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await?;
        let confidential = plan.planned.get::<Option<String>>("kind")?.as_deref() == Some("confidential");
        let new = plan.prior.as_ref().is_none_or(|prior| prior.value("kind") != plan.planned.value("kind"));
        if confidential && new && !is_set(&plan.config, "client_secret") {
            let detail = "kernoid would make one up and say it once, and it would have to be in the state for anyone to \
                          know it. Set \"client_secret\", for example from an ephemeral \"random_password\".";
            return Err(Diagnostic::error("Missing secret", detail).at(Path::attribute("client_secret")).into());
        }
        Ok(())
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let planned = &change.planned;
        let mut new = body(planned, &["project", "name", "kind", "redirect_uris", "post_logout_redirect_uris"]);
        new["secret"] = json!(change.config.get::<Option<String>>("client_secret")?);
        let made = api.post(&["applications"], &new).await.map_err(|failure| failure.about(planned, QUOTED, WORDS))?;
        let id = Api::id(&made)?;
        let mut rest = body(planned, &["active", "mfa_required"]);
        rest["options"] = body(planned, OPTIONS);
        let done = api.patch(&["applications", &id], rest).await;
        let done = done.map_err(|failure| failure.about(planned, QUOTED, WORDS));
        let mut state = change.into_state();
        state.attributes.set("tenant", api.tenant.clone()).set("id", id);
        match done {
            Ok(()) => Ok(state),
            Err(error) => Err(error.with_state(state)),
        }
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let id: String = state.attributes.get("id")?;
        let Some(application) = api.get(&["applications", &id]).await? else { return Ok(None) };
        state.attributes.set("tenant", api.tenant);
        fill(&mut state.attributes, &application, DIRECT);
        fill(&mut state.attributes, &application, &["kind"]);
        fill(&mut state.attributes, &application["options"], OPTIONS);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let id: String = change.planned.get("id")?;
        let (prior, planned) = (change.prior.as_ref(), &change.planned);
        // First, so that a refused secret changes nothing else.
        if let Some(secret) = SECRET.changed(prior, planned, &change.config)? {
            let Some(secret) = secret else {
                let detail = "A confidential application always has a secret. Set the new one, or leave the version.";
                return Err(Diagnostic::error("Missing secret", detail).at(Path::attribute("client_secret")).into());
            };
            let done = api.post(&["applications", &id, "secret"], &json!({ "secret": secret })).await;
            done.map_err(|failure| failure.at("client_secret"))?;
        }
        let mut body = changes(prior, planned, DIRECT);
        if OPTIONS.iter().any(|option| differs(prior, planned, option)) {
            body["options"] = common::body(planned, OPTIONS);
        }
        api.patch(&["applications", &id], body).await.map_err(|failure| failure.about(planned, QUOTED, WORDS))?;
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        Ok(api.delete(&["applications", &state.attributes.get::<String>("id")?], &[]).await?)
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, &["id"])
    }
}
