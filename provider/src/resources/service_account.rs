// SPDX-License-Identifier: MIT
//! Service accounts – logins of programs – and their secrets.
//!
//! kernoid makes the secret up and says it once. In the state it is only encrypted to a key of whoever uses it; and for
//! what this very run needs there is one that lasts no longer.

use std::time::SystemTime;

use kernoid_codec::time::Time;
use kernoid_tofu::{
    Attribute, Change, Context, Ephemeral, Import, Object, Opened, Plan, Private, Resource, Result, Schema, State,
    Value,
};
use serde_json::{Value as Json, json};

use super::{
    group::made,
    removal,
    sealed::{self, Key},
};
use crate::{
    client::{Answer, Api, Client, Failure, member, tenant},
    common::{self, body, differs, fill, id, id_of, import, is_time, name, plan_tenant},
};

pub struct ServiceAccount;

impl Resource for ServiceAccount {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "The account of a program. It gets its rights like any account: with `kernoid_role_assignment`, \
             `kernoid_group_membership` or `kernoid_project_authorization`. It logs in with a \
             `kernoid_service_account_secret`.\n\nDestroying one deactivates it: its secrets no longer log in. With \
             `delete_on_destroy` it is deleted for good.",
        )
        .attribute(common::tenant())
        .attribute(name("What it is called.").required())
        .attribute(Attribute::bool("active").default(true).describe("Whether it can log in."))
        .attribute(removal::attribute("the service account", "whatever it kept"))
        .attribute(id())
    }

    fn identity(&self) -> &'static [&'static str] {
        &["tenant", "id"]
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let account = api.post(&["service-accounts"], &body(&change.planned, &["name"])).await;
        let id = Api::id(&account.map_err(|failure| failure.at("name"))?)?;
        let active: bool = change.planned.get("active")?;
        let mut state = made(change, api.clone())?;
        state.attributes.set("id", id.as_str());
        if !active && let Err(failure) = api.patch(&["accounts", &id], member("active", false)).await {
            return Err(failure.at("active").with_state(state));
        }
        Ok(state)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let id: String = state.attributes.get("id")?;
        let Some(account) = api.get(&["service-accounts", &id]).await? else { return Ok(None) };
        state.attributes.set("tenant", api.tenant);
        fill(&mut state.attributes, &account, &["name", "active"]);
        removal::fill(&mut state.attributes);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let id: String = change.planned.get("id")?;
        let mut body = json!({});
        for (attribute, member) in [("name", "display_name"), ("active", "active")] {
            if differs(change.prior.as_ref(), &change.planned, attribute) {
                body[member] = common::json(change.planned.value(attribute));
            }
        }
        api.patch(&["accounts", &id], body).await.map_err(|f| f.among(&[("name", "name"), ("", "active")]))?;
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        let kept = ". Its secrets no longer log in.";
        removal::account(cx, &api, &state.attributes, "service account", "name", kept).await
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, &["id"])
    }
}

fn service_account() -> Attribute {
    id_of("service_account", "The id of the service account.").required()
}

/// Has kernoid make a secret; its answer has it as `secret`.
async fn mint(api: &Api<'_>, account: &str, expires_at: Option<&str>) -> Answer<Json> {
    for _ in 0..3 {
        let made = api.post(&["service-accounts", account, "secrets"], &json!({ "expires_at": expires_at })).await?;
        if made["secret"].is_string() {
            return Ok(made);
        }
        // The first answer was lost, and a repeated one does not have the secret: nobody knows it.
        api.delete(&["service-accounts", account, "secrets", &Api::id(&made)?], &[]).await?;
    }
    Err(Failure::new(500, "The server did not say the secret it made."))
}

const MINT: &[(&str, &str)] = &[("expire", "expires_at"), ("expiry", "expires_at"), ("", "service_account")];

/// A secret that stays, encrypted to whoever uses it.
pub struct Secret;

impl Resource for Secret {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "A secret a service account logs in with. kernoid makes it up; the provider encrypts it to `public_key` and \
             forgets it, so that the state has nothing one could log in with. Whoever has the private key gets it \
             with\n\n```sh\ntofu output -raw secret | openssl base64 -d -A | openssl pkeyutl -decrypt -inkey private.pem \
             -pkeyopt rsa_padding_mode:oaep -pkeyopt rsa_oaep_md:sha256 -pkeyopt rsa_mgf1_md:sha256\n```\n\nAn account \
             has at most five. To change one without a gap, use `create_before_destroy` and change `rotation`. It cannot \
             be imported, since nobody knows the secret any more.",
        )
        .attribute(common::tenant())
        .attribute(service_account().replaces())
        .attribute(sealed::public_key())
        .attribute(Attribute::string("expires_at").replaces().check(is_time).describe(
            "When it stops to log in, such as `2027-01-31T00:00:00Z`. Needed, and at most 366 days away, for an account \
             with a role of the instance. An expired secret is planned anew.",
        ))
        .attribute(Attribute::string("rotation").replaces().describe("Any text; when it changes there is a new secret."))
        .attribute(id())
        .attribute(Attribute::string("client_id").computed().keeps().describe("The client id to log in with."))
        .attribute(
            Attribute::string("encrypted_secret")
                .computed()
                .keeps()
                .describe("The secret, encrypted with RSA-OAEP (SHA-256) and written as Base64."),
        )
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let account: String = change.planned.get("service_account")?;
        let key = Key::of(&change.planned)?;
        let expires_at: Option<String> = change.planned.get("expires_at")?;
        let secret = mint(&api, &account, expires_at.as_deref()).await.map_err(|failure| failure.among(MINT))?;
        let id = Api::id(&secret)?;
        let encrypted = match key.seal(secret["secret"].as_str().unwrap_or_default()) {
            Ok(encrypted) => encrypted,
            Err(error) => {
                api.delete(&["service-accounts", &account, "secrets", &id], &[]).await?;
                return Err(error);
            }
        };
        let mut state = made(change, api)?;
        state.attributes.set("id", id).set("encrypted_secret", encrypted);
        fill(&mut state.attributes, &secret, &["client_id"]);
        Ok(state)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let (account, id): (String, String) = (state.attributes.get("service_account")?, state.attributes.get("id")?);
        let secret = api.find(&["service-accounts", &account, "secrets"], |secret| secret["id"] == id.as_str()).await?;
        let expired = |secret: &Json| {
            let until = secret["expires_at"].as_str().and_then(Time::parse_rfc3339);
            until.is_some_and(|until| until.unix() <= Time::now().unix())
        };
        if secret.is_none_or(|secret| expired(&secret)) {
            return Ok(None);
        }
        state.attributes.set("tenant", api.tenant);
        Ok(Some(state))
    }

    /// Everything replaces it.
    async fn update(&self, _cx: &Context<Client>, change: Change) -> Result<State> {
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        let (account, id): (String, String) = (state.attributes.get("service_account")?, state.attributes.get("id")?);
        Ok(api.delete(&["service-accounts", &account, "secrets", &id], &[]).await?)
    }
}

/// A secret for one run.
pub struct RunSecret;

const LIFE: u32 = 3600;

impl Ephemeral for RunSecret {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "A secret of a service account for this run alone: kernoid makes it when the run begins, and it is removed at \
             the end. For what is set up in the same run and logs in to kernoid – another provider, a script. It is in no \
             plan and no state. A secret that has to stay is the resource of the same name.\n\nA service account makes \
             no secrets for itself, so this is not for the one the provider logs in as.",
        )
        .attribute(id_of("tenant", "The tenant of the service account. Without it: the provider's, else the login's."))
        .attribute(service_account())
        .attribute(
            Attribute::number("lifetime")
                .check(|value| match value {
                    Value::Number(number) if number.as_i128().is_some_and(|n| (60..=86_400).contains(&n)) => Ok(()),
                    _ => Err("must be a whole number from 60 to 86400".into()),
                })
                .describe(
                    "After how many seconds the secret ends by itself, should the run break off before it is removed. By \
                     default 3600, an hour.",
                ),
        )
        .attribute(Attribute::string("client_id").computed().describe("The client id to log in with."))
        .attribute(Attribute::string("client_secret").computed().sensitive().describe("The secret."))
        .attribute(Attribute::string("expires_at").computed().describe("When it ends by itself."))
    }

    async fn open(&self, cx: &Context<Client>, mut config: Object) -> Result<Opened> {
        let api = tenant(cx, &config).await?;
        let account: String = config.get("service_account")?;
        let life = config.get::<Option<u32>>("lifetime")?.unwrap_or(LIFE);
        let until = Time::now().plus_micros(u64::from(life) * 1_000_000).to_string();
        let secret = mint(&api, &account, Some(&until)).await.map_err(|failure| failure.at("service_account"))?;
        let id = Api::id(&secret)?;
        config.set("client_secret", common::value(&secret["secret"]));
        fill(&mut config, &secret, &["client_id", "expires_at"]);
        let private = [("tenant", api.tenant), ("account", Some(account)), ("id", Some(id))];
        let private = Private(private.into_iter().map(|(name, value)| (name.to_owned(), json!(value))).collect());
        Ok(Opened { result: config, private, renew_at: None::<SystemTime> })
    }

    async fn close(&self, cx: &Context<Client>, private: Private) -> Result<()> {
        let kept = |name: &str| private.0.get(name).and_then(Json::as_str).unwrap_or_default().to_owned();
        let api = tenant(cx, &Object::new().with("tenant", kept("tenant"))).await?;
        Ok(api.delete(&["service-accounts", &kept("account"), "secrets", &kept("id")], &[]).await?)
    }
}
