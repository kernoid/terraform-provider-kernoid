// SPDX-License-Identifier: MIT
//! Drives – file stores that belong to the tenant – and who may use them.

use kernoid_tofu::{
    Attribute, Change, Context, Diagnostic, Import, Maybe, Object, Path, Plan, Resource, Result, Schema, State, Value,
};
use serde_json::{Value as Json, json};

use super::group::{exists, keys, made};
use crate::{
    client::{Answer, Api, Client, tenant},
    common::{
        self, body, changes, default_if_null, fill, id, id_of, import, name, plan_tenant, principal, principal_kind,
    },
};

pub struct Drive;

const DRIVE: &[&str] = &["name", "active", "quota"];

impl Resource for Drive {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "A drive: files that belong to the tenant and not to a person. Who may use it says `kernoid_drive_share`.",
        )
        .attribute(common::tenant())
        .attribute(name("What it is called.").required())
        .attribute(Attribute::bool("active").default(true).describe("Whether it can be used."))
        .attribute(
            Attribute::number("quota")
                .check(|value| match value {
                    Value::Number(number) if number.as_i128().is_some_and(|n| (0..=i64::MAX.into()).contains(&n)) => Ok(()),
                    _ => Err("must be a whole number, not negative".into()),
                })
                .describe("How many bytes it may hold. Without it, any."),
        )
        .attribute(Attribute::bool("delete_content").default(false).describe(
            "Whether destroying the drive deletes the files in it. Otherwise only an empty drive is destroyed. It takes \
             effect once it has been applied.",
        ))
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
        let drive = api.post(&["drives"], &body(&change.planned, &["name"])).await.map_err(|f| f.at("name"))?;
        let id = Api::id(&drive)?;
        let mut rest = json!({});
        if !change.planned.value("quota").is_null() {
            rest = body(&change.planned, &["quota"]);
        }
        if !change.planned.get::<bool>("active")? {
            rest["active"] = false.into();
        }
        let mut state = made(change, api.clone())?;
        state.attributes.set("id", id.as_str());
        match api.patch(&["drives", &id], rest).await {
            Ok(()) => Ok(state),
            Err(failure) => Err(failure.at("quota").with_state(state)),
        }
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let Some(drive) = api.get(&["drives", &state.attributes.get::<String>("id")?]).await? else { return Ok(None) };
        state.attributes.set("tenant", api.tenant);
        fill(&mut state.attributes, &drive, DRIVE);
        default_if_null(&mut state.attributes, &[("delete_content", false.into())]);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let id: String = change.planned.get("id")?;
        let changes = changes(change.prior.as_ref(), &change.planned, DRIVE);
        api.patch(&["drives", &id], changes)
            .await
            .map_err(|failure| failure.among(&[("quota", "quota"), ("", "name")]))?;
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        let content = state.attributes.get::<Option<bool>>("delete_content")?.unwrap_or(false);
        let query: &[(&str, &str)] = if content { &[("with_content", "true")] } else { &[] };
        let done = api.delete(&["drives", &state.attributes.get::<String>("id")?], query).await;
        Ok(done.map_err(|mut failure| {
            if failure.status == Some(400) && !content {
                failure.detail += " – or set \"delete_content\" and apply that first";
            }
            failure
        })?)
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, &["id"])
    }
}

pub struct Share;

const SHARE: &[&str] = &["drive", "principal_kind", "principal"];
/// Read, add, rename, delete, write, share.
const RIGHTS: &str = "randws";

async fn share(api: &Api<'_>, attributes: &Object) -> Result<Option<Json>> {
    let [drive, kind, principal] = keys(attributes, SHARE)?;
    let node = common::json(attributes.value("node"));
    let wanted = |share: &Json| {
        share["grantee_kind"] == kind.as_str() && share["grantee_id"] == principal.as_str() && share["node"] == node
    };
    Ok(api.find(&["accounts", &drive, "files", "access"], wanted).await?)
}

impl Resource for Share {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new("What an account or a group may do in a drive, or in one of its folders.")
            .attribute(common::tenant())
            .attribute(id_of("drive", "The id of the drive.").required().replaces())
            .attribute(principal_kind())
            .attribute(principal())
            .attribute(
                id_of("node", "The id of a folder of the drive. Without it the whole drive is shared.").replaces(),
            )
            .attribute(
                Attribute::string("rights")
                    .required()
                    .check(|value| match value {
                        Value::String(rights)
                            if !rights.is_empty()
                                && *rights
                                    == RIGHTS.chars().filter(|right| rights.contains(*right)).collect::<String>() =>
                        {
                            Ok(())
                        }
                        _ => Err("must have letters of randws, each once and in this order".into()),
                    })
                    .describe(
                        "Letters of `randws`, in this order: **r**ead, **a**dd, re**n**ame and move, **d**elete, \
                         **w**rite content, **s**hare further.",
                    ),
            )
    }

    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        if let Ok(Maybe::Known(rights)) = config.get::<Maybe<String>>("rights")
            && !rights.contains('r')
        {
            let detail = "Without \"r\" nobody sees what the other rights are for.";
            found.push(Diagnostic::warning("Rights without reading", detail).at(Path::attribute("rights")));
        }
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        if share(&api, &change.planned).await?.is_some() {
            let [drive, kind, principal] = keys(&change.planned, SHARE)?;
            return Err(exists("The share with them", "principal", &format!("{drive}/{kind}/{principal}")));
        }
        set_share(&api, &change.planned).await?;
        made(change, api)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let Some(share) = share(&api, &state.attributes).await? else { return Ok(None) };
        state.attributes.set("tenant", api.tenant);
        fill(&mut state.attributes, &share, &["rights"]);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        set_share(&tenant(cx, &change.planned).await?, &change.planned).await?;
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let api = tenant(cx, &state.attributes).await?;
        let [drive, kind, principal] = keys(&state.attributes, SHARE)?;
        let node: Option<String> = state.attributes.get("node")?;
        let mut query = vec![("grantee_kind", kind.as_str()), ("grantee_id", principal.as_str())];
        query.extend(node.as_deref().map(|node| ("node", node)));
        Ok(api.delete(&["accounts", &drive, "files", "access"], &query).await?)
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        // A folder's share has its id behind a `#`, since the tenant before the others may be left out.
        let Import::Id(id) = of else { return import(of, SHARE) };
        let (id, node) = id.split_once('#').map_or((id.as_str(), None), |(id, node)| (id, Some(node.to_owned())));
        let mut state = import(Import::Id(id.to_owned()), SHARE)?;
        state.attributes.set("node", node);
        Ok(state)
    }
}

async fn set_share(api: &Api<'_>, planned: &Object) -> Result<()> {
    let [drive, kind, principal] = keys(planned, SHARE)?;
    let node = common::json(planned.value("node"));
    let rights: String = planned.get("rights")?;
    let share = json!({ "grantee_kind": kind, "grantee_id": principal, "node": node, "rights": rights });
    let done: Answer<_> = api.put(&["accounts", &drive, "files", "access"], Some(&share)).await;
    let words = [("right", "rights"), ("director", "node"), ("folder", "node"), ("node", "node"), ("", "principal")];
    done.map_err(|failure| failure.among(&words))?;
    Ok(())
}

/// A folder of a drive that is there to be shared.
pub struct Folder;

const FOLDER: &[&str] = &["drive", "id"];

impl Resource for Folder {
    type Client = Client;

    fn schema(&self) -> Schema {
        Schema::new(
            "A folder of a drive, made to be shared: its `id` is the `node` of a `kernoid_drive_share`.\n\nFrom then on \
             it belongs to those who use the drive. When they rename or move it, that is no change here; when they \
             delete it, it is made anew. Destroying the resource leaves the folder and what is in it where it is.",
        )
        .attribute(common::tenant())
        .attribute(id_of("drive", "The id of the drive.").required().replaces())
        .attribute(name("What it is called when it is made.").required().replaces())
        .attribute(id_of("parent", "The id of the folder it is made in. Without it: at the top.").replaces())
        .attribute(id())
    }

    fn identity(&self) -> &'static [&'static str] {
        &["tenant", "drive", "id"]
    }

    async fn plan(&self, cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
        plan_tenant(cx, plan).await
    }

    async fn create(&self, cx: &Context<Client>, change: Change) -> Result<State> {
        let api = tenant(cx, &change.planned).await?;
        let drive: String = change.planned.get("drive")?;
        let words = [("parent", "parent"), ("drive", "drive"), ("", "name")];
        let new = body(&change.planned, &["name", "parent"]);
        let folder = api.post(&["drives", &drive, "directories"], &new).await;
        let id = Api::id(&folder.map_err(|failure| failure.among(&words))?)?;
        let mut state = made(change, api)?;
        state.attributes.set("id", id);
        Ok(state)
    }

    async fn read(&self, cx: &Context<Client>, mut state: State) -> Result<Option<State>> {
        let api = tenant(cx, &state.attributes).await?;
        let [drive, id] = keys(&state.attributes, FOLDER)?;
        let Some(folder) = api.get(&["drives", &drive, "directories", &id]).await? else { return Ok(None) };
        state.attributes.set("tenant", api.tenant);
        // Its name and its place are those it was made with, unless it is imported.
        if state.attributes.value("name").is_null() {
            fill(&mut state.attributes, &folder, &["name", "parent"]);
        }
        Ok(Some(state))
    }

    /// Everything replaces it.
    async fn update(&self, _cx: &Context<Client>, change: Change) -> Result<State> {
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Client>, state: State) -> Result<()> {
        let folder: String = state.attributes.get::<Option<_>>("name")?.unwrap_or_default();
        cx.warn(
            "The folder stays",
            format!(
                "The folder \"{folder}\" stays in its drive with what is in it. Whoever may delete there can remove it."
            ),
        );
        Ok(())
    }

    async fn import(&self, _cx: &Context<Client>, of: Import) -> Result<State> {
        import(of, FOLDER)
    }
}
