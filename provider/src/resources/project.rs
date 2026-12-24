// SPDX-License-Identifier: MIT
//! Projects: their roles, who has them, and the tenants they are granted to.

use kernoid_tofu::{
    Attribute, Change, Context, Error, Import, Object, Plan, Resource, Result, Schema, State, Type, Value,
};
use serde_json::Value as Json;

use super::group::{PRINCIPAL, exists, keys, made};
use crate::{
    client::{Answer, Api, Client, tenant},
    common::{self, body, changes, fill, id, id_of, import, is_name, name, plan_tenant, principal, principal_kind},
};

pub struct Project;

const PROJECT: &[&str] = &["name", "role_assertion", "role_check"];

impl Resource for Project {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "A project of a tenant: applications that belong together, and the roles they know. Destroying it removes its \
             applications too.",
        )
        .attribute(common::tenant())
        .attribute(name("What it is called.").required())
        .attribute(
            Attribute::bool("role_assertion")
                .default(false)
                .describe("Whether tokens for its applications say which of its roles a person has."),
        )
        .attribute(
            Attribute::bool("role_check")
                .default(false)
                .describe("Whether only people with one of its roles can log in to its applications."),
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
        let project = api.post(&["projects"], &body(&change.planned, &["name"])).await.map_err(|f| f.at("name"))?;
        let id = Api::id(&project)?;
        let settings = body(&change.planned, &["role_assertion", "role_check"]);
        let mut state = made(change, api.clone())?;
        state.attributes.set("id", id.as_str());
        match api.patch(&["projects", &id], settings).await {
            Ok(()) => Ok(state),
            Err(failure) => Err(Error::from(failure).with_state(state)),
        }
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let Some(project) = api.get(&["projects", &state.attributes.get::<String>("id")?]).await? else {
            return Ok(None);
        };
        state.attributes.set("tenant", api.tenant);
        fill(&mut state.attributes, &project, PROJECT);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let id: String = change.planned.get("id")?;
        let changes = changes(change.prior.as_ref(), &change.planned, PROJECT);
        api.patch(&["projects", &id], changes).await.map_err(|failure| failure.at("name"))?;
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        Ok(api.delete(&["projects", &state.attributes.get::<String>("id")?], &[]).await?)
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, &["id"])
    }
}

fn project() -> Attribute {
    id_of("project", "The id of the project.").required().replaces()
}

pub struct ProjectRole;

const ROLE: &[&str] = &["project", "key"];

async fn role(api: &Api<'_>, project: &str, key: &str) -> Answer<Option<Json>> {
    let view = api.get(&["projects", project]).await?.unwrap_or_default();
    Ok(view["roles"].as_array().and_then(|roles| roles.iter().find(|role| role["key"] == key)).cloned())
}

impl Resource for ProjectRole {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new("A role of a project: what its applications tell people apart by.")
            .attribute(common::tenant())
            .attribute(project())
            .attribute(
                Attribute::string("key")
                    .required()
                    .replaces()
                    .check(|value| match value {
                        Value::String(key) if !key.is_empty() && !key.contains(['/', ' ']) => Ok(()),
                        _ => Err("must be a name without spaces and slashes".into()),
                    })
                    .describe("Its name in tokens."),
            )
            .attribute(Attribute::string("display_name").required().check(is_name).describe("Its name for people."))
            .attribute(Attribute::string("group").describe("A heading under which roles are listed together."))
    }

    fn identity(&self) -> &'static [&'static str] {
        &["tenant", "project", "key"]
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let [project, key] = keys(&change.planned, ROLE)?;
        if role(&api, &project, &key).await?.is_some() {
            return Err(exists(&format!("The role \"{key}\" of the project"), "key", &format!("{project}/{key}")));
        }
        define(&api, &change.planned).await?;
        made(change, api)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let [project, key] = keys(&state.attributes, ROLE)?;
        let Some(role) = role(&api, &project, &key).await? else { return Ok(None) };
        state.attributes.set("tenant", api.tenant);
        fill(&mut state.attributes, &role, &["display_name", "group"]);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        define(&tenant(cx, &change.planned).await?, &change.planned).await?;
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        let [project, key] = keys(&state.attributes, ROLE)?;
        Ok(api.delete(&["projects", &project, "roles", &key], &[]).await?)
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, ROLE)
    }
}

async fn define(api: &Api<'_>, planned: &Object) -> Result<()> {
    let [project, key] = keys(planned, ROLE)?;
    let role = body(planned, &["display_name", "group"]);
    let done = api.put(&["projects", &project, "roles", &key], Some(&role)).await;
    done.map_err(|failure| failure.among(&[("project", "project"), ("key", "key"), ("", "display_name")]))?;
    Ok(())
}

pub struct Authorization;

const AUTHORIZATION: &[&str] = &["project", "role", "principal_kind", "principal"];

impl Resource for Authorization {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "A role of a project for an account or a group. The project is the tenant's own, or one granted to it with \
             this role (`kernoid_project_grant`).",
        )
        .attribute(common::tenant())
        .attribute(project())
        .attribute(Attribute::string("role").required().replaces().describe("The key of the role."))
        .attribute(principal_kind())
        .attribute(principal())
    }

    fn identity(&self) -> &'static [&'static str] {
        &["tenant", "project", "role", "principal_kind", "principal"]
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let [project, role, kind, principal] = keys(&change.planned, AUTHORIZATION)?;
        let done = api.put(&["projects", &project, "authorizations", &role, &kind, &principal], None).await;
        done.map_err(|failure| failure.among(PRINCIPAL))?;
        made(change, api)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let [project, role, kind, principal] = keys(&state.attributes, AUTHORIZATION)?;
        let wanted = |authorization: &Json| {
            authorization["role"] == role.as_str()
                && authorization["principal_kind"] == kind.as_str()
                && authorization["principal_id"] == principal.as_str()
        };
        let found = api.find(&["projects", &project, "authorizations"], wanted).await?;
        state.attributes.set("tenant", api.tenant);
        Ok(found.map(|_| state))
    }

    /// Everything replaces it.
    async fn update(&self, _cx: &Context<Client>, change: Change) -> Result<State> {
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        let [project, role, kind, principal] = keys(&state.attributes, AUTHORIZATION)?;
        Ok(api.delete(&["projects", &project, "authorizations", &role, &kind, &principal], &[]).await?)
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, AUTHORIZATION)
    }
}

pub struct Grant;

const GRANT: &[&str] = &["project", "granted_tenant"];

async fn grant(api: &Api<'_>, project: &str, to: &str) -> Answer<Option<Json>> {
    api.find(&["projects", project, "grants"], |grant| grant["tenant"] == to).await
}

impl Resource for Grant {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "Lets another tenant of the instance give roles of a project to its own accounts and groups, so that they can \
             use the project's applications.",
        )
        .attribute(common::tenant())
        .attribute(project())
        .attribute(id_of("granted_tenant", "The id of the other tenant.").required().replaces())
        .attribute(
            Attribute::new("roles", Type::set(Type::String))
                .required()
                .describe("The keys of the roles it may give. A role taken away here is taken from everyone there."),
        )
    }

    fn identity(&self) -> &'static [&'static str] {
        &["tenant", "project", "granted_tenant"]
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let [project, to] = keys(&change.planned, GRANT)?;
        if grant(&api, &project, &to).await?.is_some() {
            return Err(exists("The grant to this tenant", "granted_tenant", &format!("{project}/{to}")));
        }
        set_grant(&api, &change.planned).await?;
        made(change, api)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let [project, to] = keys(&state.attributes, GRANT)?;
        let Some(grant) = grant(&api, &project, &to).await? else { return Ok(None) };
        state.attributes.set("tenant", api.tenant);
        fill(&mut state.attributes, &grant, &["roles"]);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        set_grant(&tenant(cx, &change.planned).await?, &change.planned).await?;
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        let [project, to] = keys(&state.attributes, GRANT)?;
        Ok(api.delete(&["projects", &project, "grants", &to], &[]).await?)
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, GRANT)
    }
}

async fn set_grant(api: &Api<'_>, planned: &Object) -> Result<()> {
    let [project, to] = keys(planned, GRANT)?;
    let done = api.put(&["projects", &project, "grants", &to], Some(&body(planned, &["roles"]))).await;
    done.map_err(|failure| failure.among(&[("role", "roles"), ("project", "project"), ("", "granted_tenant")]))?;
    Ok(())
}
