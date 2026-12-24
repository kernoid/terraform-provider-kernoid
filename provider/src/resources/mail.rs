// SPDX-License-Identifier: MIT
//! Shared mailboxes, and the scripts that sort mail.

use kernoid_tofu::{Attribute, Change, Context, Error, Import, Object, Plan, Resource, Result, Schema, State};
use serde_json::{Value as Json, json};

use super::{entry::Entry, group::made, removal};
use crate::{
    client::{Answer, Api, Client, member, tenant},
    common::{self, changes, fill, id, id_of, import, is_address, is_name, plan_tenant},
};

pub struct SharedMailbox;

const MAILBOX: &[&str] = &["address", "display_name", "active"];

impl Resource for SharedMailbox {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "A mailbox nobody logs in to, such as that of `info@`: who may read it and send from it says \
             `kernoid_mail_share`.\n\nDestroying one deactivates it, and its address stays taken; to take it up again, \
             import it. With `delete_on_destroy` it is deleted for good.",
        )
        .attribute(common::tenant())
        .attribute(
            Attribute::string("address")
                .required()
                .replaces()
                .check(is_address)
                .describe("Its address, on a verified domain of the tenant."),
        )
        .attribute(Attribute::string("display_name").required().check(is_name).describe("The name it writes with."))
        .attribute(Attribute::bool("active").default(true).describe("Whether it can be used."))
        .attribute(removal::attribute("the mailbox", "all its mail"))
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
        let new = common::body(&change.planned, &["address", "display_name"]);
        let words = [("name has", "display_name"), ("", "address")];
        let mailbox = api.post(&["shared-mailboxes"], &new).await.map_err(|failure| failure.among(&words))?;
        let id = Api::id(&mailbox)?;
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
        let Some(mailbox) = api.get(&["accounts", &id]).await? else { return Ok(None) };
        if mailbox["shared"] != true {
            return Err(Error::new("Not a shared mailbox", format!("The account {id} is something else.")));
        }
        state.attributes.set("tenant", api.tenant);
        fill(&mut state.attributes, &mailbox, MAILBOX);
        removal::fill(&mut state.attributes);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let id: String = change.planned.get("id")?;
        let changes = changes(change.prior.as_ref(), &change.planned, &["display_name", "active"]);
        let words = [("name", "display_name"), ("", "active")];
        api.patch(&["accounts", &id], changes).await.map_err(|failure| failure.among(&words))?;
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        let kept = ", its mail and its address.";
        removal::account(cx, &api, &state.attributes, "shared mailbox", "address", kept).await
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, &["id"])
    }
}

pub struct SieveScript;

impl Entry for SieveScript {
    const WHAT: &'static str = "A script with this name";
    const KEYS: &'static [&'static str] = &["account", "name"];
    const IDENTITY: &'static [&'static str] = &["tenant", "account", "name"];
    const NAMES: &'static [&'static str] = &["content", "active"];
    const WORDS: &'static [(&'static str, &'static str)] =
        &[("script name", "name"), ("account", "account"), ("", "content")];

    fn schema(&self) -> Schema {
        Schema::new(
            "A Sieve script (RFC 5228) that sorts the mail that comes in for an account, most of all for a shared \
             mailbox. An account has one that is active; activating one here switches off any other. People change \
             theirs themselves, too.",
        )
        .attribute(id_of("account", "The id of the account.").required().replaces())
        .attribute(common::name("What it is called.").required().replaces())
        .attribute(
            Attribute::string("content").required().describe("The script. kernoid checks it before it takes it."),
        )
        .attribute(Attribute::bool("active").default(true).describe("Whether it is the one that runs."))
    }

    async fn read(&self, api: &Api<'_>, attributes: &Object) -> Result<Option<Json>> {
        let name: String = attributes.get("name")?;
        let path = ["accounts", &attributes.get::<String>("account")?, "mail", "sieve"];
        Ok(api.find(&path, |script| script["name"] == name.as_str()).await?)
    }

    async fn write(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        let (account, name): (String, String) = (attributes.get("account")?, attributes.get("name")?);
        let active: bool = attributes.get("active")?;
        let script = json!({ "content": attributes.get::<String>("content")?, "activate": active });
        if let Err(failure) = api.put(&["accounts", &account, "mail", "sieve", &name], Some(&script)).await {
            return Ok(Err(failure));
        }
        // Saving one that runs leaves it running.
        if !active && self.read(api, attributes).await?.is_some_and(|script| script["active"] == true) {
            let none = json!({ "name": null });
            return Ok(api.put(&["accounts", &account, "mail", "sieve-active"], Some(&none)).await.map(drop));
        }
        Ok(Ok(()))
    }

    async fn remove(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        let (account, name): (String, String) = (attributes.get("account")?, attributes.get("name")?);
        Ok(api.delete(&["accounts", &account, "mail", "sieve", &name], &[]).await)
    }
}
