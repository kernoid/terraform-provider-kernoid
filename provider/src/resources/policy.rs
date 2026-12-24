// SPDX-License-Identifier: MIT
//! The rules of a tenant. Each exists as long as the tenant does: creating one sets it, destroying it sets kernoid's
//! defaults again.

use kernoid_tofu::{
    Attribute, Change, Context, Diagnostic, Import, Object, Path, Plan, Resource, Result, Schema, State, Type,
};
use serde_json::{Value as Json, json};

use crate::{
    client::{Answer, Api, Client, member, tenant},
    common::{self, body, each, fill, import, is_domain, plan_tenant},
};

/// What the rules differ in.
pub trait Rule: Send + Sync + 'static {
    /// Its schema, but for the tenant.
    fn schema(&self) -> Schema;
    /// The attributes that say which of several rules it is.
    const KEYS: &'static [&'static str] = &[];
    const IDENTITY: &'static [&'static str];
    const NAMES: &'static [&'static str];
    /// Words of a refusal and the attributes they are about.
    const WORDS: &'static [(&'static str, &'static str)];
    /// What goes with what.
    fn validate(&self, _config: &Object, _found: &mut Vec<Diagnostic>) {}
    fn defaults(&self, key: &[String]) -> Json;
    fn read(&self, api: &Api<'_>, key: &[String]) -> impl Future<Output = Answer<Option<Json>>> + Send;
    fn write(&self, api: &Api<'_>, key: &[String], rule: &Json) -> impl Future<Output = Answer<()>> + Send;
    /// What the server has, in the words of the state where they mean the same.
    fn fill(&self, attributes: &mut Object, rule: &Json) {
        fill(attributes, rule, Self::NAMES);
    }
}

/// A rule as a resource.
pub struct Policy<R>(pub R);

impl<R: Rule> Policy<R> {
    fn key(attributes: &Object) -> Result<Vec<String>> {
        R::KEYS.iter().map(|key| Ok(attributes.get::<String>(key)?)).collect()
    }

    async fn write(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let rule = body(&change.planned, R::NAMES);
        self.0.write(&api, &Self::key(&change.planned)?, &rule).await.map_err(|failure| failure.among(R::WORDS))?;
        let mut state = change.into_state();
        state.attributes.set("tenant", api.tenant);
        Ok(state)
    }
}

impl<R: Rule> Resource for Policy<R> {
    type Client = Client;

    fn schema(&self) -> Schema {
        self.0.schema().attribute(common::tenant())
    }

    fn identity(&self) -> &'static [&'static str] {
        R::IDENTITY
    }

    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        self.0.validate(config, found);
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        self.write(cx, change).await
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let Some(rule) = self.0.read(&api, &Self::key(&state.attributes)?).await? else { return Ok(None) };
        state.attributes.set("tenant", api.tenant);
        self.0.fill(&mut state.attributes, &rule);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        self.write(cx, change).await
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        let key = Self::key(&state.attributes)?;
        Ok(self.0.write(&api, &key, &self.0.defaults(&key)).await.or_else(|failure| failure.unless_gone())?)
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, R::KEYS)
    }
}

pub struct Login;

pub fn login() -> Policy<Login> {
    Policy(Login)
}

impl Rule for Login {
    const IDENTITY: &'static [&'static str] = &["tenant"];
    const NAMES: &'static [&'static str] = &["usernames", "email_login", "password_reset"];
    const WORDS: &'static [(&'static str, &'static str)] = &[];

    fn schema(&self) -> Schema {
        Schema::new(
            "What the accounts of a tenant log in with. There is one for a tenant; destroying it sets kernoid's defaults.",
        )
        .attribute(Attribute::bool("usernames").default(false).describe("Accounts may have usernames to log in with."))
        .attribute(
            Attribute::bool("email_login").default(true).describe("A verified contact address logs in as well."),
        )
        .attribute(
            Attribute::bool("password_reset")
                .default(false)
                .describe("Who forgot the password may have a link sent to the contact address."),
        )
    }

    fn defaults(&self, _key: &[String]) -> Json {
        json!({ "usernames": false, "email_login": true, "password_reset": false })
    }

    async fn read(&self, api: &Api<'_>, _key: &[String]) -> Answer<Option<Json>> {
        api.get(&["tenant", "login-policy"]).await
    }

    async fn write(&self, api: &Api<'_>, _key: &[String], rule: &Json) -> Answer<()> {
        api.put(&["tenant", "login-policy"], Some(rule)).await.map(drop)
    }
}

pub struct Mfa;

pub fn mfa() -> Policy<Mfa> {
    Policy(Mfa)
}

impl Rule for Mfa {
    const IDENTITY: &'static [&'static str] = &["tenant"];
    const NAMES: &'static [&'static str] = &["mfa_required", "mfa_grace_days"];
    const WORDS: &'static [(&'static str, &'static str)] = &[("grace", "mfa_grace_days")];

    fn schema(&self) -> Schema {
        Schema::new(
            "Whether the accounts of a tenant need a second factor. There is one for a tenant; destroying it sets \
             kernoid's defaults.",
        )
        .attribute(Attribute::bool("mfa_required").required().describe("Whether a login needs a second factor."))
        .attribute(
            Attribute::number("mfa_grace_days")
                .default(0)
                .describe("How many days an account may log in without one before it is needed, at most 365."),
        )
    }

    fn defaults(&self, _key: &[String]) -> Json {
        json!({ "mfa_required": false, "mfa_grace_days": 0 })
    }

    async fn read(&self, api: &Api<'_>, _key: &[String]) -> Answer<Option<Json>> {
        api.get(&["tenant"]).await
    }

    async fn write(&self, api: &Api<'_>, _key: &[String], rule: &Json) -> Answer<()> {
        api.patch(&["tenant"], rule.clone()).await
    }
}

pub struct Registration;

pub fn registration() -> Policy<Registration> {
    Policy(Registration)
}

impl Rule for Registration {
    const IDENTITY: &'static [&'static str] = &["tenant"];
    const NAMES: &'static [&'static str] = &["allowed", "domains"];
    const WORDS: &'static [(&'static str, &'static str)] = &[("", "domains")];

    fn schema(&self) -> Schema {
        Schema::new(
            "Whether people may register with a tenant themselves. There is one for a tenant; destroying it forbids it, \
             kernoid's default.",
        )
        .attribute(Attribute::bool("allowed").required().describe("Whether they may."))
        .attribute(
            Attribute::new("domains", Type::set(Type::String))
                .default(Vec::<String>::new())
                .check(each(is_domain))
                .describe("Verified domains of the tenant on which they may choose an address."),
        )
    }

    fn defaults(&self, _key: &[String]) -> Json {
        json!({ "allowed": false, "domains": [] })
    }

    async fn read(&self, api: &Api<'_>, _key: &[String]) -> Answer<Option<Json>> {
        api.get(&["tenant", "registration"]).await
    }

    async fn write(&self, api: &Api<'_>, _key: &[String], rule: &Json) -> Answer<()> {
        api.put(&["tenant", "registration"], Some(rule)).await.map(drop)
    }
}

pub struct Services;

pub fn services() -> Policy<Services> {
    Policy(Services)
}

impl Rule for Services {
    const KEYS: &'static [&'static str] = &["service"];
    const IDENTITY: &'static [&'static str] = &["tenant", "service"];
    const NAMES: &'static [&'static str] = &["assign", "approval"];
    const WORDS: &'static [(&'static str, &'static str)] = &[("", "service")];

    fn schema(&self) -> Schema {
        Schema::new(
            "Which new accounts of a tenant get a service. There is one for a tenant and a service; destroying it sets \
             kernoid's defaults: mail for accounts with an address of the tenant, calendars with mail, files for none.\n\n\
             A rule for `calendars` other than `with_mail` makes them a service apart: from then on an account gets and \
             loses `mail` without them.",
        )
        .attribute(
            Attribute::string("service")
                .required()
                .replaces()
                .one_of(&["mail", "calendars", "files"])
                .describe("`mail`, `calendars` or `files`."),
        )
        .attribute(Attribute::string("assign").required().one_of(&["none", "native", "all", "with_mail"]).describe(
            "Who gets it when the account is made: `none`, `native` – accounts with an address of the tenant –, or `all`. \
             Only for `calendars`: `with_mail`, which gives them to whoever has mail, now and later.",
        ))
        .attribute(
            Attribute::bool("approval")
                .default(false)
                .describe("New accounts get it only as requested, until an administrator grants it."),
        )
    }

    fn defaults(&self, key: &[String]) -> Json {
        let assign = match key[0].as_str() {
            "mail" => "native",
            "calendars" => "with_mail",
            _ => "none",
        };
        json!({ "assign": assign, "approval": false })
    }

    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        if config.get::<Option<String>>("assign").ok().flatten().as_deref() != Some("with_mail") {
            return;
        }
        if config.get::<Option<String>>("service").ok().flatten().is_some_and(|service| service != "calendars") {
            let detail = "Only calendars go with mail.";
            found.push(Diagnostic::error("Not for this service", detail).at(Path::attribute("assign")));
        }
        if config.get::<Option<bool>>("approval").ok().flatten() == Some(true) {
            let detail = "What goes with mail needs no approval of its own.";
            found.push(Diagnostic::error("No approval with mail", detail).at(Path::attribute("approval")));
        }
    }

    async fn read(&self, api: &Api<'_>, key: &[String]) -> Answer<Option<Json>> {
        api.find(&["tenant", "service-policies"], |policy| policy["service"] == key[0].as_str()).await
    }

    async fn write(&self, api: &Api<'_>, key: &[String], rule: &Json) -> Answer<()> {
        api.put(&["tenant", "service-policies", &key[0]], Some(rule)).await.map(drop)
    }
}

pub struct TenantService;

pub fn tenant_service() -> Policy<TenantService> {
    Policy(TenantService)
}

impl Rule for TenantService {
    const KEYS: &'static [&'static str] = &["service"];
    const IDENTITY: &'static [&'static str] = &["tenant", "service"];
    const NAMES: &'static [&'static str] = &["enabled"];
    const WORDS: &'static [(&'static str, &'static str)] = &[("", "service")];

    fn schema(&self) -> Schema {
        Schema::new(
            "Whether a tenant has one of the services the installation runs. What its accounts keep there stays while it \
             is off. The login needs `instance.manage`. Destroying it switches the service on, kernoid's default.",
        )
        .attribute(
            Attribute::string("service")
                .required()
                .replaces()
                .one_of(&["mail", "calendars", "files", "relay"])
                .describe("`mail`, `calendars`, `files` or `relay`."),
        )
        .attribute(Attribute::bool("enabled").required().describe("Whether the tenant has it."))
    }

    fn defaults(&self, _key: &[String]) -> Json {
        member("enabled", true)
    }

    async fn read(&self, api: &Api<'_>, key: &[String]) -> Answer<Option<Json>> {
        api.find(&["tenant", "services"], |service| service["name"] == key[0].as_str()).await
    }

    async fn write(&self, api: &Api<'_>, key: &[String], rule: &Json) -> Answer<()> {
        api.put(&["tenant", "services", &key[0]], Some(rule)).await.map(drop)
    }
}
