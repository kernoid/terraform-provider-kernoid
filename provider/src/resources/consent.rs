// SPDX-License-Identifier: MIT
//! Texts people consent to.

use kernoid_tofu::{Attribute, Change, Context, Import, Plan, Resource, Result, Schema, State, Type, Value};
use serde_json::Value as Json;

use super::group::{exists, made};
use crate::{
    client::{Answer, Api, Client, tenant},
    common::{self, body, differs, fill, import, plan_tenant},
};

pub struct Text;

impl Resource for Text {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "A text the people of a tenant consent to. A version never changes: another text or another list of what it \
             covers is published as the next version, and people are asked again.\n\nkernoid removes no text, since it \
             shows what somebody agreed to. Destroying one only forgets it here. The login needs `privacy.manage`.",
        )
        .attribute(common::tenant())
        .attribute(
            Attribute::string("name")
                .required()
                .replaces()
                .check(|value| match value {
                    Value::String(name) if !name.is_empty() && !name.contains(['/', ' ']) => Ok(()),
                    _ => Err("must be a name without spaces and slashes".into()),
                })
                .describe("Its name for programs, such as `newsletter`."),
        )
        .attribute(
            Attribute::new("texts", Type::map(Type::String))
                .required()
                .describe("The text in each language: `{ en = \"…\", de = \"…\" }`."),
        )
        .attribute(
            Attribute::new("covers", Type::set(Type::String))
                .default(Vec::<String>::new())
                .describe("The kinds of data and the purposes it covers."),
        )
        .attribute(Attribute::number("version").computed().describe("The version that is the newest."))
    }

    fn identity(&self) -> &'static [&'static str] {
        &["tenant", "name"]
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await?;
        if let Some(prior) = &plan.prior
            && !["texts", "covers"].iter().any(|name| differs(Some(prior), &plan.planned, name))
        {
            plan.planned.set("version", prior.value("version").clone());
        }
        Ok(())
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let name: String = change.planned.get("name")?;
        if newest(&api, &name).await?.is_some() {
            return Err(exists("A text with this name", "name", &name));
        }
        publish(&api, change).await
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let Some(text) = newest(&api, &state.attributes.get::<String>("name")?).await? else { return Ok(None) };
        state.attributes.set("tenant", api.tenant);
        fill(&mut state.attributes, &text, &["texts", "covers", "version"]);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        publish(&tenant(cx, &change.planned).await?, change).await
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let name: String = state.attributes.get("name")?;
        cx.warn(
            "The consent text stays",
            format!("kernoid keeps every version of the text \"{name}\": they show what somebody agreed to."),
        );
        Ok(())
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, &["name"])
    }
}

async fn publish(api: &Api<'_>, change: Change) -> Result<State> {
    let mut text = body(&change.planned, &["texts", "covers"]);
    text["id"] = common::json(change.planned.value("name"));
    let words = [("id", "name"), ("covers", "covers"), ("", "texts")];
    let text = api.post(&["privacy", "consent-texts"], &text).await.map_err(|failure| failure.among(&words))?;
    let mut state = made(change, api.clone())?;
    fill(&mut state.attributes, &text, &["version"]);
    Ok(state)
}

async fn newest(api: &Api<'_>, name: &str) -> Answer<Option<Json>> {
    let versions = api.all(&["privacy", "consent-texts"], |text| text["id"] == name).await?;
    Ok(versions.into_iter().max_by_key(|text| text["version"].as_u64()))
}
