// SPDX-License-Identifier: MIT
//! Limits of a tenant, how long it keeps what, and what it must not lose.

use kernoid_codec::time::Time;
use kernoid_tofu::{
    Attribute, Change, Context, Diagnostic, Import, Object, Path, Plan, Resource, Result, Schema, State, Value,
};
use serde_json::{Value as Json, json};

use super::{
    entry::Entry,
    group::{keys, made},
};
use crate::{
    client::{Answer, Api, Client, tenant},
    common::{self, body, fill, id, id_of, import, is_id, is_set, is_time, plan_tenant, whole},
};

pub struct Limit;

const LIMIT: &[&str] = &["meter", "scope"];

impl Entry for Limit {
    const WHAT: &'static str = "The limit";
    const KEYS: &'static [&'static str] = LIMIT;
    const IDENTITY: &'static [&'static str] = &["tenant", "meter", "scope"];
    const NAMES: &'static [&'static str] = &["most"];
    const WORDS: &'static [(&'static str, &'static str)] =
        &[("meter", "meter"), ("scope", "scope"), ("account", "scope"), ("", "most")];

    fn schema(&self) -> Schema {
        Schema::new(
            "How much the accounts of a tenant may send. Destroying a limit lets the next wider one hold again: that of \
             the tenant's accounts, else the installation's.\n\nThe login needs `policies.manage`, and `tenants.manage` \
             for more than the next wider limit allows.",
        )
        .attribute(
            Attribute::string("meter")
                .required()
                .replaces()
                .one_of(&["mail.sent", "mail.recipients_refused"])
                .describe(
                    "`mail.sent`: recipients of a day. `mail.recipients_refused`: recipients refused for good in an \
                     hour, after which the account cannot send for a while.",
                ),
        )
        .attribute(
            Attribute::string("scope")
                .required()
                .replaces()
                .check(|value| match value {
                    Value::String(scope) if scope == "tenant" || scope == "accounts" || is_id(scope) => Ok(()),
                    _ => Err("must be tenant, accounts or the id of an account".into()),
                })
                .describe(
                    "Whose: `tenant` – all of it together –, `accounts` – each account that has none of its own –, or \
                     the id of one account. `mail.recipients_refused` has none for `tenant`.",
                ),
        )
        .attribute(
            Attribute::number("most").check(whole(1, i64::MAX)).describe("At most this many. Without it: no limit."),
        )
    }

    async fn read(&self, api: &Api<'_>, attributes: &Object) -> Result<Option<Json>> {
        let [meter, scope] = keys(attributes, LIMIT)?;
        // What nobody has set is told too: the wider limit that holds then.
        Ok(api.get(&["limits", &meter, &scope]).await?.filter(|limit| limit["set_by"] != "default"))
    }

    async fn write(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        let [meter, scope] = keys(attributes, LIMIT)?;
        let limit =
            if attributes.value("most").is_null() { json!({ "unlimited": true }) } else { body(attributes, &["most"]) };
        Ok(api.put(&["limits", &meter, &scope], Some(&limit)).await.map(drop))
    }

    async fn remove(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        let [meter, scope] = keys(attributes, LIMIT)?;
        Ok(api.delete(&["limits", &meter, &scope], &[]).await)
    }
}

pub struct Retention;

const DAYS: &[&str] = &["minimum_days", "maximum_days"];

impl Entry for Retention {
    const WHAT: &'static str = "A rule for this kind";
    const KEYS: &'static [&'static str] = &["kind"];
    const IDENTITY: &'static [&'static str] = &["tenant", "kind"];
    const NAMES: &'static [&'static str] = DAYS;
    const WORDS: &'static [(&'static str, &'static str)] =
        &[("minimum", "minimum_days"), ("maximum", "maximum_days"), ("", "kind")];

    fn schema(&self) -> Schema {
        let days = |name: &str, what: &str| Attribute::number(name).check(whole(1, 3650)).describe(what);
        Schema::new(
            "How long a tenant keeps a kind of data. kernoid itself applies rules for what is in the trash and in the \
             junk; rules for other kinds are for programs, which read and apply them. Destroying a rule keeps the data \
             until someone deletes it. The login needs `privacy.manage`.",
        )
        .attribute(Attribute::string("kind").required().replaces().describe(
            "`mail.trash`, `mail.junk` or `files.trash` – these have a maximum alone –, or a kind of a program.",
        ))
        .attribute(days("minimum_days", "How many days it is kept at least, 1 to 3650."))
        .attribute(days("maximum_days", "After how many days it is removed, 1 to 3650."))
    }

    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        if !DAYS.iter().any(|name| is_set(config, name)) {
            let detail = "A rule has a minimum, a maximum or both. Without a rule everything is kept.";
            found.push(Diagnostic::error("A rule that says nothing", detail).at(Path::attribute("maximum_days")));
        }
    }

    async fn read(&self, api: &Api<'_>, attributes: &Object) -> Result<Option<Json>> {
        Ok(api.get(&["privacy", "retention", &attributes.get::<String>("kind")?]).await?)
    }

    async fn write(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        let path = ["privacy", "retention", &attributes.get::<String>("kind")?];
        Ok(api.put(&path, Some(&body(attributes, DAYS))).await.map(drop))
    }

    async fn remove(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        Ok(api.delete(&["privacy", "retention", &attributes.get::<String>("kind")?], &[]).await)
    }
}

pub struct Hold;

const HOLD: &[&str] = &["account", "kind", "reason"];

impl Resource for Hold {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "Keeps what is there from being erased – all of an account, or a kind of data in the whole tenant –, \
             whatever a rule of retention or a request says. An account or a tenant with a hold is not deleted. \
             Destroying the hold lifts it, and erasures that waited for it go on. The login needs `privacy.manage`.",
        )
        .attribute(common::tenant())
        .attribute(id_of("account", "The id of the account whose data is held.").replaces())
        .attribute(Attribute::string("kind").replaces().describe("Or the kind of data that is held, such as `mail`."))
        .attribute(
            Attribute::string("reason").required().replaces().check(common::is_name).describe("Why. It is recorded."),
        )
        .attribute(
            Attribute::string("end")
                .replaces()
                .check(is_time)
                .describe("When it ends by itself, such as `2027-01-31T00:00:00Z`. Without it, when it is destroyed."),
        )
        .attribute(id())
    }

    fn identity(&self) -> &'static [&'static str] {
        &["tenant", "id"]
    }

    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        if is_set(config, "account") == is_set(config, "kind") {
            let detail = "Set \"account\" or \"kind\", one of them.";
            found.push(Diagnostic::error("What to hold", detail).at(Path::attribute("account")));
        }
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let hold = body(&change.planned, &["account", "kind", "reason", "end"]);
        let words = [("reason", "reason"), ("account", "account"), ("kind", "kind"), ("", "end")];
        let hold = api.post(&["privacy", "holds"], &hold).await.map_err(|failure| failure.among(&words))?;
        let id = Api::id(&hold)?;
        let mut state = made(change, api)?;
        state.attributes.set("id", id);
        Ok(state)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let id: String = state.attributes.get("id")?;
        let Some(hold) = api.get(&["privacy", "holds", &id]).await? else {
            // One that has ended by itself is no longer told; it is what was configured, not something to make anew.
            let end = state.attributes.get::<Option<String>>("end")?;
            let ended =
                end.and_then(|end| Time::parse_rfc3339(&end)).is_some_and(|end| end.unix() <= Time::now().unix());
            return Ok(ended.then_some(state));
        };
        state.attributes.set("tenant", api.tenant);
        fill(&mut state.attributes, &hold, HOLD);
        common::fill_time(&mut state.attributes, "end", &hold["end"]);
        Ok(Some(state))
    }

    /// Everything replaces it.
    async fn update(&self, _cx: &Context<Client>, change: Change) -> Result<State> {
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        Ok(api.delete(&["privacy", "holds", &state.attributes.get::<String>("id")?], &[]).await?)
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, &["id"])
    }
}
