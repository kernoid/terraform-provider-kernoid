// SPDX-License-Identifier: MIT
//! Accounts of people.

use std::collections::BTreeSet;

use kernoid_tofu::{
    Attribute, Change, Context, Diagnostic, Error, Import, Maybe, Object, Path, Plan, Resource, Result, Schema, State,
    Type, Value,
};
use serde_json::json;

use super::removal;
use crate::{
    client::{Answer, Api, Client, Failure, member, tenant},
    common::{
        self, Secret, body, changes, differs, each, fill, id, import, is_address, is_name, is_set, plan_tenant, strings,
    },
};

pub struct Account;

const PASSWORD: Secret<'_> = Secret { name: "password", version: "password_version" };
/// What a refusal is about; the more special words come first.
const WORDS: &[(&str, &str)] = &[
    ("password", "password"),
    ("username", "username"),
    ("contact", "email"),
    ("name has", "display_name"),
    ("domain", "address"),
    ("in use elsewhere", "address"),
];

impl Resource for Account {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "The account of a person: with an `address` on a verified domain of the tenant, or without one and an `email` \
             or a `username` instead.\n\nDestroying one deactivates it: nobody can log in to it, its address stays taken, \
             its content stays. To take such an account up again, import it. With `delete_on_destroy` it is deleted for \
             good.",
        )
        .attribute(common::tenant())
        .attribute(Attribute::string("address").check(is_address).describe(
            "The address, which is the login name too. When it changes, the former one becomes an alias – unless \
             `aliases` says otherwise.",
        ))
        .attribute(Attribute::string("display_name").required().check(is_name).describe("The person's name."))
        .attribute(Attribute::bool("active").default(true).describe("Whether one can log in to it."))
        .attribute(
            Attribute::new("aliases", Type::set(Type::String))
                .check(each(is_address))
                .describe("Its further addresses, all of them. Without this they are not managed here."),
        )
        .attribute(
            Attribute::new("services", Type::set(Type::String))
                .check(each(|service| match service {
                    Value::String(name) if matches!(name.as_str(), "mail" | "calendars" | "files") => Ok(()),
                    _ => Err("must be mail, calendars or files".into()),
                }))
                .describe(
                    "The services it has, all of them: `mail`, `calendars`, `files`. Without this the tenant's rules \
                     decide (`kernoid_service_policy`). As long as the rule for `calendars` is `with_mail`, kernoid's \
                     default, they come and go with `mail`, and it does not matter whether they are named beside it. Where \
                     the configuration sets that rule, let the account depend on it (`depends_on`).",
                ),
        )
        .attribute(
            Attribute::string("username")
                .check(|value| match value {
                    Value::String(name)
                        if (3..=64).contains(&name.chars().count())
                            && name.to_lowercase() == *name
                            && name.chars().all(|c| c.is_alphanumeric() || matches!(c, '.' | '-' | '_')) =>
                    {
                        Ok(())
                    }
                    _ => Err("must have 3 to 64 lowercase letters, digits, dots, dashes and underscores".into()),
                })
                .describe(
                    "A name to log in with, if the tenant allows it (`kernoid_login_policy`). Without this it is not \
                     managed here.",
                ),
        )
        .attribute(Attribute::string("email").check(is_address).describe(
            "A contact address on any domain. Without this it is not managed here. When the person confirms it \
             themselves, that is no change.",
        ))
        .attribute(Attribute::bool("email_verified").default(false).describe(
            "Vouches that `email` is the person's. Otherwise they confirm it themselves; until then it logs in nobody.",
        ))
        .attribute(
            Attribute::string("password")
                .write_only()
                .sensitive()
                .describe("The password, best from an ephemeral resource. Without one the person needs another way in."),
        )
        .attribute(common::version_of("password"))
        .attribute(removal::attribute("the account", "its mail, its files and whatever else it kept"))
        .attribute(id())
        .attribute(Attribute::string("login").computed().describe(
            "The name it is shown with: the address, else the username, else the contact address.",
        ))
    }

    fn identity(&self) -> &'static [&'static str] {
        &["tenant", "id"]
    }

    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        PASSWORD.validate(config, found);
        if !["address", "email", "username"].iter().any(|name| is_set(config, name)) {
            let detail = "An account has an address of the tenant, or else an email address or a username.";
            found.push(Diagnostic::error("No login name", detail).at(Path::attribute("address")));
        }
        if config.value("address").is_null() && !config.value("aliases").is_null() {
            let detail = "Aliases go with an address of the tenant.";
            found.push(Diagnostic::error("Aliases without an address", detail).at(Path::attribute("aliases")));
        }
        if let (Ok(Maybe::Known(address)), Ok(Maybe::Known(aliases))) =
            (config.get::<Maybe<String>>("address"), config.get::<Maybe<Vec<Value>>>("aliases"))
            && aliases.contains(&address.into())
        {
            let detail = "The address itself is not one of its aliases.";
            found.push(Diagnostic::error("Not an alias", detail).at(Path::attribute("aliases")));
        }
        if config.get::<Option<bool>>("email_verified").ok().flatten() == Some(true) && !is_set(config, "email") {
            let detail = "There is no email address to vouch for.";
            found.push(Diagnostic::error("No email address", detail).at(Path::attribute("email_verified")));
        }
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await?;
        let Some(prior) = &plan.prior else { return Ok(()) };
        // An account gets no first address and does not lose its last.
        if prior.value("address").is_null() != plan.planned.value("address").is_null() {
            plan.replaces.push(Path::attribute("address"));
        }
        // What it is shown with changes with these alone.
        if !["address", "username", "email"].iter().any(|name| differs(Some(prior), &plan.planned, name)) {
            plan.planned.set("login", prior.value("login").clone());
        }
        Ok(())
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let planned = &change.planned;
        let native = !planned.value("address").is_null();
        let made = if native {
            let mut account = body(planned, &["address", "display_name"]);
            account["password"] = json!(change.config.get::<Option<String>>("password")?);
            api.post(&["accounts"], &account).await
        } else {
            api.post(&["external-accounts"], &body(planned, &["display_name", "email", "username"])).await
        };
        let made = made.map_err(|failure| {
            let taken = failure.is_conflict();
            let mut error = failure.among(WORDS);
            if taken && let Some(diagnostic) = error.diagnostics.first_mut() {
                diagnostic.detail += " If it is an account that was only deactivated, import it.";
                let name = ["address", "username", "email"].into_iter().find(|name| !planned.value(name).is_null());
                diagnostic.path = name.map(Path::attribute);
            }
            error
        })?;
        let id = Api::id(&made)?;
        let done = finish(&api, &id, &change, native).await;
        let mut state = change.into_state();
        state.attributes.set("tenant", api.tenant.clone()).set("id", id.as_str());
        fill(&mut state.attributes, &json!({ "login": made["address"] }), &["login"]);
        match done {
            Ok(()) => Ok(state),
            Err(mut error) => {
                if let Some(diagnostic) = error.diagnostics.first_mut() {
                    diagnostic.detail += " The account was made. Replacing it would deactivate it, and its address stays \
                                          taken: run `tofu untaint` for it once the reason is gone.";
                }
                Err(error.with_state(state))
            }
        }
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let id: String = state.attributes.get("id")?;
        let attributes = &mut state.attributes;
        let imported = attributes.value("display_name").is_null();
        let Some(account) = api.get(&["accounts", &id]).await? else { return Ok(None) };
        if ["service", "shared", "drive"].iter().any(|kind| account[*kind] == true) {
            let detail = format!("The account {id} is a service account, a shared mailbox or a drive, not a person's.");
            return Err(Error::new("Not the account of a person", detail));
        }
        attributes.set("tenant", api.tenant.clone()).set("login", common::value(&account["address"]));
        fill(attributes, &account, &["display_name", "active"]);
        attributes
            .set("address", if account["native"] == true { common::value(&account["address"]) } else { Value::Null });
        removal::fill(attributes);
        if imported || !attributes.value("username").is_null() {
            let there = api.get(&["accounts", &id, "username"]).await?.unwrap_or_default();
            fill(attributes, &there, &["username"]);
        }
        // Who confirmed the address themselves is not vouched for here; and a vouch that is gone is a change.
        let mut vouched = attributes.get::<Option<bool>>("email_verified")?.unwrap_or(false);
        if imported || !attributes.value("email").is_null() {
            let there = api.get(&["accounts", &id, "contact"]).await?.unwrap_or_default();
            fill(attributes, &there, &["email"]);
            vouched = vouched && there["verified"] == true;
        }
        attributes.set("email_verified", vouched);
        // What the configuration does not set is not managed; an import cannot know yet, and takes what there is.
        if imported || !attributes.value("aliases").is_null() {
            let aliases = aliases(&api, &id).await?;
            if !imported || !aliases.is_empty() {
                attributes.set("aliases", Vec::from_iter(aliases));
            }
        }
        if imported || !attributes.value("services").is_null() {
            let mut there = services(&api, &id).await?;
            // Calendars that come with mail are there without being asked for.
            let named = strings(attributes, "services")?.iter().any(|service| service == CALENDARS);
            if !named && there.contains(MAIL) && with_mail(&api).await? {
                there.remove(CALENDARS);
            }
            attributes.set("services", Vec::from_iter(there));
        }
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let id: String = change.planned.get("id")?;
        let (prior, planned) = (change.prior.as_ref(), &change.planned);
        let at = |failure: Failure| failure.among(WORDS);
        // An account is active while it is changed: reactivated first, deactivated last.
        let active = changes(prior, planned, &["active"]);
        let (first, last) = if planned.get("active")? { (active, json!({})) } else { (json!({}), active) };
        api.patch(&["accounts", &id], first).await.map_err(|failure| failure.at("active"))?;
        if differs(prior, planned, "address") {
            let address: String = planned.get("address")?;
            let path = ["accounts", id.as_str(), "aliases", address.as_str()];
            api.put(&path, None).await.map_err(|failure| failure.at("address"))?;
            api.patch(&["accounts", &id], member("primary_address", address)).await.map_err(|f| f.at("address"))?;
        }
        api.patch(&["accounts", &id], changes(prior, planned, &["display_name"])).await.map_err(at)?;
        if let Some(Some(password)) = PASSWORD.changed(prior, planned, &change.config)? {
            api.patch(&["accounts", &id], member("password", password)).await.map_err(at)?;
        }
        if differs(prior, planned, "username") {
            let username = body(planned, &["username"]);
            api.put(&["accounts", &id, "username"], Some(&username)).await.map_err(|f| f.at("username"))?;
        }
        if differs(prior, planned, "email") || differs(prior, planned, "email_verified") {
            contact(&api, &id, planned).await?;
        }
        memberships(&api, &id, planned).await?;
        api.patch(&["accounts", &id], last).await.map_err(|failure| failure.at("active"))?;
        let now = api.get(&["accounts", &id]).await?.unwrap_or_default();
        let mut state = change.into_state();
        state.attributes.set("login", common::value(&now["address"]));
        Ok(state)
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        let kept = ", its content and its address. Nobody can log in to it.";
        removal::account(cx, &api, &state.attributes, "account", "login", kept).await
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, &["id"])
    }
}

/// What a new account gets after it was made.
async fn finish(api: &Api<'_>, id: &str, change: &Change, native: bool) -> Result<()> {
    let planned = &change.planned;
    if native && !planned.value("username").is_null() {
        let username = body(planned, &["username"]);
        api.put(&["accounts", id, "username"], Some(&username)).await.map_err(|failure| failure.at("username"))?;
    }
    if !planned.value("email").is_null() && (native || planned.get::<bool>("email_verified")?) {
        contact(api, id, planned).await?;
    }
    if !native && let Some(password) = change.config.get::<Option<String>>("password")? {
        let password = member("password", password);
        api.patch(&["accounts", id], password).await.map_err(|failure| failure.at("password"))?;
    }
    memberships(api, id, planned).await?;
    if !planned.get::<bool>("active")? {
        api.patch(&["accounts", id], member("active", false)).await.map_err(|failure| failure.at("active"))?;
    }
    Ok(())
}

async fn contact(api: &Api<'_>, id: &str, planned: &Object) -> Result<()> {
    let contact =
        json!({ "email": common::json(planned.value("email")), "verified": planned.get::<bool>("email_verified")? });
    api.put(&["accounts", id, "contact"], Some(&contact)).await.map_err(|failure| failure.at("email"))?;
    Ok(())
}

/// The addresses and the services as planned, if they are managed.
async fn memberships(api: &Api<'_>, id: &str, planned: &Object) -> Result<()> {
    if !planned.value("aliases").is_null() {
        let wanted = BTreeSet::from_iter(strings(planned, "aliases")?);
        let there = aliases(api, id).await?;
        let at = |failure: Failure| failure.at("aliases");
        for alias in wanted.difference(&there) {
            api.put(&["accounts", id, "aliases", alias], None).await.map_err(at)?;
        }
        for alias in there.difference(&wanted) {
            api.delete(&["accounts", id, "aliases", alias], &[]).await.map_err(at)?;
        }
    }
    if !planned.value("services").is_null() {
        let mut wanted = BTreeSet::from_iter(strings(planned, "services")?);
        if wanted.contains(MAIL) && with_mail(api).await? {
            wanted.insert(CALENDARS.into());
        }
        let at = |failure: Failure| failure.at("services");
        // Mail can take the calendars with it: what is there is looked at again before anything is given.
        for service in services(api, id).await?.difference(&wanted) {
            api.delete(&["accounts", id, "services", service], &[]).await.map_err(at)?;
        }
        let there = services(api, id).await?;
        // And it brings them.
        for service in [MAIL, CALENDARS, "files"].into_iter().filter(|name| wanted.contains(*name)) {
            if !there.contains(service) {
                api.put(&["accounts", id, "services", service], None).await.map_err(at)?;
            }
        }
    }
    Ok(())
}

const MAIL: &str = "mail";
const CALENDARS: &str = "calendars";

/// Whether the calendars of the tenant's accounts come and go with their mail.
async fn with_mail(api: &Api<'_>) -> Answer<bool> {
    let rule = api.find(&["tenant", "service-policies"], |rule| rule["service"] == CALENDARS).await?;
    Ok(rule.is_some_and(|rule| rule["assign"] == "with_mail"))
}

async fn aliases(api: &Api<'_>, id: &str) -> Answer<BTreeSet<String>> {
    let aliases = api.all(&["accounts", id, "addresses"], |address| address["primary"] == false).await?;
    Ok(aliases.iter().filter_map(|alias| alias["address"].as_str()).map(str::to_owned).collect())
}

/// The services an account has; what is only requested it does not have.
async fn services(api: &Api<'_>, id: &str) -> Answer<BTreeSet<String>> {
    let services = api.all(&["accounts", id, "services"], |service| service["state"] == "on").await?;
    Ok(services.iter().filter_map(|service| service["service"].as_str()).map(str::to_owned).collect())
}
