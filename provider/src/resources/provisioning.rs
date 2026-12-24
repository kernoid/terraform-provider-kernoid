// SPDX-License-Identifier: MIT
//! Tokens of directories that provision accounts and groups (SCIM 2.0).

use kernoid_tofu::{Attribute, Change, Context, Error, Import, Plan, Resource, Result, Schema, State};
use serde_json::Value as Json;

use super::{
    group::made,
    sealed::{self, Key},
};
use crate::{
    client::{Answer, Api, Client, Failure, tenant},
    common::{self, body, fill, id, name, plan_tenant},
};

pub struct ScimToken;

impl Resource for ScimToken {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "A token for a directory that provisions the accounts and groups of a tenant with SCIM 2.0 at `endpoint`. \
             kernoid makes it up; the provider encrypts it to `public_key` and forgets it, so that the state has nothing \
             one could use. Whoever has the private key gets it with\n\n```sh\ntofu output -raw token | openssl base64 \
             -d -A | openssl pkeyutl -decrypt -inkey private.pem -pkeyopt rsa_padding_mode:oaep -pkeyopt \
             rsa_oaep_md:sha256 -pkeyopt rsa_mgf1_md:sha256\n```\n\nTo change one without a gap, use \
             `create_before_destroy` and change `rotation`. It cannot be imported, since nobody knows the token any \
             more. The login needs `provisioning.manage`, `directory.read`, `accounts.manage` and `groups.manage`.",
        )
        .attribute(common::tenant())
        .attribute(name("What it is called, such as the name of the directory.").required().replaces())
        .attribute(sealed::public_key())
        .attribute(Attribute::string("rotation").replaces().describe("Any text; when it changes there is a new token."))
        .attribute(id())
        .attribute(
            Attribute::string("endpoint").computed().keeps().describe("The address to give the directory beside it."),
        )
        .attribute(
            Attribute::string("encrypted_token")
                .computed()
                .keeps()
                .describe("The token, encrypted with RSA-OAEP (SHA-256) and written as Base64."),
        )
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let key = Key::of(&change.planned)?;
        let token = mint(&api, &body(&change.planned, &["name"])).await.map_err(|failure| failure.at("name"))?;
        let id = Api::id(&token)?;
        let encrypted = match key.seal(token["token"].as_str().unwrap_or_default()) {
            Ok(encrypted) => encrypted,
            Err(error) => {
                api.delete(&["scim-tokens", &id], &[]).await?;
                return Err(error);
            }
        };
        let mut state = made(change, api)?;
        state.attributes.set("id", id).set("encrypted_token", encrypted);
        fill(&mut state.attributes, &token, &["endpoint"]);
        Ok(state)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let id: String = state.attributes.get("id")?;
        let there = api.find(&["scim-tokens"], |token| token["id"] == id.as_str()).await?;
        state.attributes.set("tenant", api.tenant);
        Ok(there.map(|_| state))
    }

    /// Everything replaces it.
    async fn update(&self, _cx: &Context<Client>, change: Change) -> Result<State> {
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        Ok(api.delete(&["scim-tokens", &state.attributes.get::<String>("id")?], &[]).await?)
    }

    async fn import(&self, _cx: &Context<Client>, _of: Import) -> Result<State> {
        Err(Error::new("Not to be imported", "Nobody knows the token any more. Make a new one."))
    }
}

/// Has kernoid make a token; its answer has it as `token`.
async fn mint(api: &Api<'_>, new: &Json) -> Answer<Json> {
    for _ in 0..3 {
        let made = api.post(&["scim-tokens"], new).await?;
        if made["token"].is_string() {
            return Ok(made);
        }
        // The first answer was lost, and a repeated one does not have the token: nobody knows it.
        api.delete(&["scim-tokens", &Api::id(&made)?], &[]).await?;
    }
    Err(Failure::new(500, "The server did not say the token it made."))
}
