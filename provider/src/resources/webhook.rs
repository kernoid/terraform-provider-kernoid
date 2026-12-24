// SPDX-License-Identifier: MIT
//! Webhooks: services that hear of administration events.

use kernoid_tofu::{
    Attribute, Change, Context, Diagnostic, Import, Object, Plan, Resource, Result, Schema, State, Type, Value,
};
use serde_json::json;

use crate::{
    client::{Api, Client, instance, tenant},
    common::{self, Secret, body, changes, fill, id, import, import_of_instance, name, plan_tenant, whole},
};

/// A webhook of a tenant, or of the instance.
pub struct Webhook {
    pub of_instance: bool,
}

const SECRET: Secret<'_> = Secret { name: "secret", version: "secret_version" };
const WEBHOOK: &[&str] = &["name", "url", "events"];
const OVERLAP: u32 = 24;
const WORDS: &[(&str, &str)] =
    &[("secret", "secret"), ("event", "events"), ("address", "url"), ("url", "url"), ("name", "name")];

impl Webhook {
    async fn api<'a>(&self, cx: &'a Context<Client>, attributes: &Object) -> Result<Api<'a>> {
        if self.of_instance { instance(cx) } else { tenant(cx, attributes).await }
    }

    fn scope(&self) -> &'static str {
        if self.of_instance { "instance" } else { "tenant" }
    }
}

impl Resource for Webhook {
    type Client = Client;

    fn schema(&self) -> Schema {
        let secret = "Each message is signed with `secret` (Standard Webhooks). The secret is chosen here, best as an \
                      ephemeral value or a variable, so that the service and kernoid get the same; it is not in the \
                      state. When it changes, the former one signs beside it for `secret_overlap_hours`.\n\nWhether \
                      messages arrive is not configuration: a webhook kernoid has given up on since its service did not \
                      answer is no change here. The web app shows it, and switches it on again.";
        if self.of_instance {
            return self.attributes(Schema::new(format!(
                "A service that hears of administration events of the whole instance, with all its tenants. {secret} The \
                 login needs `instance.manage`."
            )));
        }
        let description = format!(
            "A service that hears of administration events of a tenant. {secret} The login needs `webhooks.manage`."
        );
        self.attributes(Schema::new(description)).attribute(common::tenant())
    }

    fn identity(&self) -> &'static [&'static str] {
        if self.of_instance { &["id"] } else { &["tenant", "id"] }
    }

    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        SECRET.validate(config, found);
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        if self.of_instance { Ok(()) } else { plan_tenant(cx, plan).await }
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = self.api(cx, &change.planned).await?;
        let mut new = body(&change.planned, WEBHOOK);
        new["scope"] = self.scope().into();
        new["on"] = common::json(change.planned.value("active"));
        new["secret"] = json!(change.config.get::<Option<String>>("secret")?);
        let made = api.post(&["webhooks"], &new).await.map_err(|failure| failure.among(WORDS))?;
        let id = Api::id(&made)?;
        let mut state = change.into_state();
        if !self.of_instance {
            state.attributes.set("tenant", api.tenant);
        }
        state.attributes.set("id", id);
        Ok(state)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = self.api(cx, &state.attributes).await?;
        let id: String = state.attributes.get("id")?;
        let Some(webhook) = api.get(&["webhooks", &id]).await? else { return Ok(None) };
        if webhook["scope"] != self.scope() {
            return Ok(None);
        }
        if !self.of_instance {
            state.attributes.set("tenant", api.tenant);
        }
        let attributes = &mut state.attributes;
        fill(attributes, &webhook, WEBHOOK);
        attributes.set("active", webhook["state"] != "off");
        common::default_if_null(attributes, &[("secret_overlap_hours", OVERLAP.into())]);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = self.api(cx, &change.planned).await?;
        let id: String = change.planned.get("id")?;
        let (prior, planned) = (change.prior.as_ref(), &change.planned);
        let mut rest = changes(prior, planned, WEBHOOK);
        if common::differs(prior, planned, "active") {
            rest["on"] = common::json(planned.value("active"));
        }
        if rest.as_object().is_some_and(|rest| !rest.is_empty()) {
            api.patch(&["webhooks", &id], rest).await.map_err(|failure| failure.among(WORDS))?;
        }
        if let Some(Some(secret)) = SECRET.changed(prior, planned, &change.config)? {
            let hours = common::json(planned.value("secret_overlap_hours"));
            let new = json!({ "secret": secret, "overlap_hours": hours });
            api.post(&["webhooks", &id, "secret"], &new).await.map_err(|failure| failure.at("secret"))?;
        }
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = self.api(cx, &state.attributes).await?;
        Ok(api.delete(&["webhooks", &state.attributes.get::<String>("id")?], &[]).await?)
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        if self.of_instance { import_of_instance(of, &["id"]) } else { import(of, &["id"]) }
    }
}

impl Webhook {
    fn attributes(&self, schema: Schema) -> Schema {
        schema
            .attribute(name("What it is called.").required())
            .attribute(Attribute::string("url").required().describe("Where the messages go: an `https` address."))
            .attribute(Attribute::new("events", Type::set(Type::String)).required().describe(
                "The types of events it hears of, such as `account.added`; `GET /v1/webhook-event-types` lists them.",
            ))
            .attribute(Attribute::bool("active").default(true).describe("Whether messages are sent."))
            .attribute(
                Attribute::string("secret")
                    .required()
                    .write_only()
                    .sensitive()
                    .check(|value| match value {
                        Value::String(secret) if is_secret(secret) => Ok(()),
                        _ => Err("must be whsec_ and the Base64 of 32 to 64 random bytes".into()),
                    })
                    .describe(
                        "What the messages are signed with: `whsec_` and the Base64 of 32 to 64 random bytes, such as \
                         from `echo \"whsec_$(openssl rand -base64 32)\"`.",
                    ),
            )
            .attribute(common::version_of("secret"))
            .attribute(
                Attribute::number("secret_overlap_hours")
                    .default(OVERLAP)
                    .check(whole(0, 720))
                    .describe("How many hours the former secret goes on signing beside a new one."),
            )
            .attribute(id())
    }
}

fn is_secret(text: &str) -> bool {
    let bytes = text.strip_prefix("whsec_").and_then(|text| kernoid_codec::base64::STANDARD.decode(text).ok());
    bytes.is_some_and(|bytes| (32..=64).contains(&bytes.len()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_a_secret() {
        let secret = |bytes: usize| format!("whsec_{}", kernoid_codec::base64::STANDARD.encode(vec![7; bytes]));
        assert!(is_secret(&secret(32)) && is_secret(&secret(64)));
        assert!(!is_secret(&secret(31)) && !is_secret(&secret(65)) && !is_secret("whsec_!") && !is_secret("x"));
    }
}
