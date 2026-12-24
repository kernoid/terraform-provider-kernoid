// SPDX-License-Identifier: MIT
//! Groups, who is in them, and the roles of the tenant with who has them.

use std::collections::BTreeSet;

use kernoid_tofu::{
    Attribute, Change, Context, Diagnostic, Error, Import, Object, Path, Plan, Resource, Result, Schema, State, Type,
    Value,
};
use serde_json::Value as Json;

use crate::{
    client::{Api, Client, Failure, instance, tenant},
    common::{
        self, body, changes, each, fill, id, id_of, import, is_address, name, plan_tenant, principal, principal_kind,
        strings,
    },
};

pub struct Group;

const GROUP: &[&str] = &["name", "members_send_as"];

impl Resource for Group {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "A group of accounts. Roles and shares can be given to it; an address makes it a mailing list. Its members \
             are `kernoid_group_membership`. A group that has roles is not removed: destroy those first, which happens \
             by itself when they refer to the group.",
        )
        .attribute(common::tenant())
        .attribute(name("What it is called.").required())
        .attribute(
            Attribute::bool("members_send_as")
                .default(false)
                .describe("Whether its members may send mail from the addresses of the group."),
        )
        .attribute(
            Attribute::new("addresses", Type::set(Type::String))
                .default(Vec::<String>::new())
                .check(each(is_address))
                .describe("Its addresses, on verified domains of the tenant. Mail to them goes to all members."),
        )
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
        let made = api.post(&["groups"], &body(&change.planned, &["name"])).await.map_err(|f| f.at("name"))?;
        let id = Api::id(&made)?;
        let done = finish(&api, &id, &change.planned).await;
        let mut state = change.into_state();
        state.attributes.set("tenant", api.tenant.clone()).set("id", id);
        done.map(|()| state.clone()).map_err(|error| error.with_state(state))
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let id: String = state.attributes.get("id")?;
        let Some(group) = api.get(&["groups", &id]).await? else { return Ok(None) };
        state.attributes.set("tenant", api.tenant);
        fill(&mut state.attributes, &group, &["name", "members_send_as", "addresses"]);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let id: String = change.planned.get("id")?;
        let changes = changes(change.prior.as_ref(), &change.planned, GROUP);
        api.patch(&["groups", &id], changes).await.map_err(|failure| failure.at("name"))?;
        addresses(&api, &id, &change.planned).await?;
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        let done = api.delete(&["groups", &state.attributes.get::<String>("id")?], &[]).await;
        let Err(failure) = done else { return Ok(()) };
        stays(cx, &api, failure, "the group").await
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, &["id"])
    }
}

async fn finish(api: &Api<'_>, id: &str, planned: &Object) -> Result<()> {
    if planned.get::<bool>("members_send_as")? {
        api.patch(&["groups", id], body(planned, &["members_send_as"])).await.map_err(|f| f.at("members_send_as"))?;
    }
    addresses(api, id, planned).await
}

async fn addresses(api: &Api<'_>, id: &str, planned: &Object) -> Result<()> {
    let group = api.get(&["groups", id]).await?.unwrap_or_default();
    let there: BTreeSet<String> = texts(&group["addresses"]).collect();
    let wanted = BTreeSet::from_iter(strings(planned, "addresses")?);
    let at = |failure: Failure| failure.at("addresses");
    for address in wanted.difference(&there) {
        api.put(&["groups", id, "addresses", address], None).await.map_err(at)?;
    }
    for address in there.difference(&wanted) {
        api.delete(&["groups", id, "addresses", address], &[]).await.map_err(at)?;
    }
    Ok(())
}

/// The strings of a JSON array.
pub fn texts(array: &Json) -> impl Iterator<Item = String> + '_ {
    array.as_array().into_iter().flatten().filter_map(Json::as_str).map(str::to_owned)
}

pub struct Membership;

const MEMBERSHIP: &[&str] = &["group", "account"];

impl Resource for Membership {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new("An account in a group. Members added elsewhere are left alone.")
            .attribute(common::tenant())
            .attribute(id_of("group", "The id of the group.").required().replaces())
            .attribute(
                id_of("account", "The id of the account; a service account can be a member too.").required().replaces(),
            )
    }

    fn identity(&self) -> &'static [&'static str] {
        &["tenant", "group", "account"]
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let [group, account] = keys(&change.planned, MEMBERSHIP)?;
        let done = api.put(&["groups", &group, "members", &account], None).await;
        done.map_err(|failure| failure.among(&[("group", "group"), ("", "account")]))?;
        made(change, api)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let [group, account] = keys(&state.attributes, MEMBERSHIP)?;
        let view = api.get(&["groups", &group]).await?.unwrap_or_default();
        state.attributes.set("tenant", api.tenant);
        Ok(texts(&view["members"]).any(|member| member == account).then_some(state))
    }

    /// Everything replaces it.
    async fn update(&self, _cx: &Context<Client>, change: Change) -> Result<State> {
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        let [group, account] = keys(&state.attributes, MEMBERSHIP)?;
        let done = api.delete(&["groups", &group, "members", &account], &[]).await;
        let Err(failure) = done else { return Ok(()) };
        stays(cx, &api, failure, "the membership").await
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, MEMBERSHIP)
    }
}

/// The keys of an object that is named by several.
pub fn keys<const N: usize>(attributes: &Object, names: &[&str]) -> Result<[String; N]> {
    let keys = names.iter().map(|name| Ok(attributes.get::<String>(name)?)).collect::<Result<Vec<_>>>()?;
    Ok(keys.try_into().expect("as many names as keys"))
}

/// What to do about a refusal to remove something: kernoid lets no tenant be without an administrator. Of a tenant that
/// is deactivated it can stay behind; else that is for whoever plans to decide, since the administrator stays one.
pub async fn stays(cx: &Context<Client>, api: &Api<'_>, failure: Failure, what: &str) -> Result<()> {
    let of_admin = failure.detail.contains("tenant_admin");
    if !of_admin && !failure.detail.contains("holds roles") {
        return Ok(failure.unless_gone()?);
    }
    let id = api.tenant.as_deref().unwrap_or_default();
    // A login that may not look at tenants does not deactivate them either.
    let tenant = instance(cx)?.get(&["instance", "tenants", id]).await.ok().flatten().unwrap_or_default();
    if tenant["active"] == false {
        let detail = format!("kernoid keeps {what} with the deactivated tenant: {}.", failure.detail);
        cx.warn(format!("{}{} stays", what[..1].to_uppercase(), &what[1..]), detail);
        return Ok(());
    }
    if !of_admin {
        return Err(failure.into());
    }
    let advice = "To replace an administrator, make the new one first (create_before_destroy). To destroy the whole \
                  tenant, deactivate it first: apply it with active = false.";
    Err(Error::new("The tenant's last administrator", format!("kernoid refused it: {}. {advice}", failure.detail)))
}

/// The state of an object of which only the tenant could be unknown.
pub fn made(change: Change, api: Api<'_>) -> Result<State> {
    let mut state = change.into_state();
    state.attributes.set("tenant", api.tenant);
    Ok(state)
}

/// An object with a key the configuration chooses is there already: overwriting it could take it from someone else.
pub fn exists(what: &str, key: &str, id: &str) -> Error {
    let detail = format!("{what} is there already. Import it, with the id \"{id}\", or choose another {key}.");
    Diagnostic::error("It exists already", detail).at(Path::attribute(key)).into()
}

pub struct Role;

impl Resource for Role {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "A role of a tenant: a name for permissions, given to accounts and groups with `kernoid_role_assignment`. \
             kernoid's own roles, such as `tenant_admin`, are there without a resource.",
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
                .describe("Its name."),
        )
        .attribute(
            Attribute::new("permissions", Type::set(Type::String))
                .required()
                .describe("What it allows, such as `accounts.manage`; the login must have each of them itself."),
        )
    }

    fn identity(&self) -> &'static [&'static str] {
        &["tenant", "name"]
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let name: String = change.planned.get("name")?;
        if api.get(&["roles", &name]).await?.is_some() {
            return Err(exists(&format!("The role \"{name}\""), "name", &name));
        }
        define(&api, &name, &change.planned).await?;
        made(change, api)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let Some(role) = api.get(&["roles", &state.attributes.get::<String>("name")?]).await? else { return Ok(None) };
        if role["builtin"] == true {
            return Err(Error::new("A role of kernoid's own", "It is there in every tenant and cannot be managed."));
        }
        state.attributes.set("tenant", api.tenant);
        fill(&mut state.attributes, &role, &["permissions"]);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        define(&api, &change.planned.get::<String>("name")?, &change.planned).await?;
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        Ok(api.delete(&["roles", &state.attributes.get::<String>("name")?], &[]).await?)
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, &["name"])
    }
}

async fn define(api: &Api<'_>, name: &str, planned: &Object) -> Result<()> {
    let done = api.put(&["roles", name], Some(&body(planned, &["permissions"]))).await;
    done.map_err(|failure| failure.among(&[("permission", "permissions"), ("", "name")]))?;
    Ok(())
}

pub struct RoleAssignment;

const ASSIGNMENT: &[&str] = &["role", "principal_kind", "principal"];
/// A refusal about who gets something, or what.
pub const PRINCIPAL: &[(&str, &str)] = &[("role", "role"), ("project", "project"), ("", "principal")];

impl Resource for RoleAssignment {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "A role of a tenant for an account or a group.\n\nkernoid leaves no tenant without a `tenant_admin`. To \
             replace the last one, use `create_before_destroy`; to destroy the whole tenant, deactivate it first \
             (`active = false` of `kernoid_tenant`) – its last administrator then stays with it.",
        )
        .attribute(common::tenant())
        .attribute(
            Attribute::string("role")
                .required()
                .replaces()
                .describe("The name of the role: of a `kernoid_role`, or one of kernoid's own such as `tenant_admin`."),
        )
        .attribute(principal_kind())
        .attribute(principal())
    }

    fn identity(&self) -> &'static [&'static str] {
        &["tenant", "role", "principal_kind", "principal"]
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let [role, kind, principal] = keys(&change.planned, ASSIGNMENT)?;
        api.put(&["roles", &role, &kind, &principal], None).await.map_err(|failure| failure.among(PRINCIPAL))?;
        made(change, api)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let [role, kind, principal] = keys(&state.attributes, ASSIGNMENT)?;
        let wanted = |assignment: &Json| {
            assignment["role"] == role.as_str()
                && assignment["principal_kind"] == kind.as_str()
                && assignment["principal_id"] == principal.as_str()
        };
        let found = api.find(&["role-assignments"], wanted).await?;
        state.attributes.set("tenant", api.tenant);
        Ok(found.map(|_| state))
    }

    /// Everything replaces it.
    async fn update(&self, _cx: &Context<Client>, change: Change) -> Result<State> {
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        let [role, kind, principal] = keys(&state.attributes, ASSIGNMENT)?;
        let done = api.delete(&["roles", &role, &kind, &principal], &[]).await;
        let Err(failure) = done else { return Ok(()) };
        stays(cx, &api, failure, "the role assignment").await
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, ASSIGNMENT)
    }
}
