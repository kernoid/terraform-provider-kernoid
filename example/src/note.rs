// SPDX-License-Identifier: MIT
use std::{collections::BTreeMap, time::Duration};

use kernoid_tofu::{
    Attribute, Change, Context, DataSource, Diagnostic, Error, Import, Maybe, Moved, Nesting, Object, Path, Plan,
    Resource, Result, Schema, State, Type, Value,
};
use serde_json::{Value as Json, json};

use crate::Directory;

/// A note: one file.
pub struct Note;

impl Resource for Note {
    type Client = Directory;

    fn schema(&self) -> Schema {
        Schema::new("A note.")
            .version(1)
            .attribute(Attribute::string("name").required().replaces().describe("The name of the file.").check(
                |name| match name {
                    Value::String(name) if !name.contains('/') => Ok(()),
                    _ => Err("must not contain a slash".into()),
                },
            ))
            .attribute(Attribute::string("text").required().describe("What it says."))
            .attribute(
                Attribute::string("format").default("plain").one_of(&["plain", "markdown"]).describe("How to read it."),
            )
            .attribute(Attribute::new("labels", Type::map(Type::String)).describe("Labels."))
            .attribute(Attribute::new("tags", Type::set(Type::String)).describe("Tags."))
            .attribute(Attribute::new("extra", Type::Dynamic).describe("Anything."))
            .attribute(Attribute::number("weight").describe("Any number."))
            .attribute(
                Attribute::nested(
                    "links",
                    Nesting::List,
                    vec![
                        Attribute::string("url").required().describe("Where to."),
                        Attribute::string("title").default("").describe("What it is called."),
                        Attribute::number("number").computed().keeps().describe("Given by the provider."),
                    ],
                )
                .describe("Links."),
            )
            .attribute(Attribute::string("password").write_only().sensitive().describe("Needed to read it."))
            .attribute(Attribute::number("password_version").describe("Raise it to set the password again."))
            .attribute(Attribute::number("wait").describe("Milliseconds writing takes."))
            .attribute(Attribute::string("id").computed().keeps().describe("Its id."))
            .attribute(Attribute::number("revision").computed().describe("Counts the changes."))
    }

    fn identity(&self) -> &'static [&'static str] {
        &["name"]
    }

    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        let set = |name| !config.value(name).is_null();
        if set("password") && !set("password_version") {
            let detail = "Without password_version a new password would never be set.";
            found.push(Diagnostic::error("Missing version", detail).at(Path::attribute("password")));
        }
    }

    async fn plan(&self, _cx: &Context<Directory>, plan: &mut Plan) -> Result<()> {
        // Known in advance: the id of a new note.
        if plan.prior.is_none()
            && let Maybe::Known(name) = plan.planned.get::<Maybe<String>>("name")?
        {
            plan.planned.set("id", format!("note:{name}"));
        }
        Ok(())
    }

    async fn create(&self, cx: &Context<Directory>, change: Change) -> Result<State> {
        let name: String = change.planned.get("name")?;
        if cx.client()?.load(&name)?.is_some() {
            let detail = format!("There is a note \"{name}\" already. Import it, or choose another name.");
            return Err(Diagnostic::error("The note exists", detail).at(Path::attribute("name")).into());
        }
        write(cx, change, 1).await
    }

    async fn read(&self, cx: &Context<Directory>, mut state: State) -> Result<Option<State>> {
        let name: String = state.attributes.get("name")?;
        let Some(note) = cx.client()?.load(&name)? else { return Ok(None) };
        fill(&mut state.attributes, &name, &note);
        Ok(Some(state))
    }

    async fn update(&self, cx: &Context<Directory>, change: Change) -> Result<State> {
        let revision = change.prior.as_ref().map_or(Ok(0), |prior| prior.get::<i64>("revision"))? + 1;
        write(cx, change, revision).await
    }

    async fn delete(&self, cx: &Context<Directory>, state: State) -> Result<()> {
        cx.client()?.remove(&state.attributes.get::<String>("name")?)
    }

    async fn import(&self, _cx: &Context<Directory>, of: Import) -> Result<State> {
        let name = match of {
            Import::Id(name) => name,
            Import::Identity(identity) => identity.get("name")?,
        };
        Ok(Object::new().with("name", name).into())
    }

    fn upgrade(&self, _version: i64, mut state: Json) -> Result<Json> {
        // Version 0 called the text "content".
        if let Some(text) = state.as_object_mut().and_then(|state| state.remove("content")) {
            state["text"] = text;
        }
        Ok(state)
    }

    fn take_over(&self, from: Moved) -> Option<Result<State>> {
        (from.resource == "example_memo").then(|| {
            let text = |name: &str| from.state[name].as_str().map(str::to_owned);
            Ok(Object::new().with("name", text("name")).with("text", text("text")).into())
        })
    }
}

async fn write(cx: &Context<Directory>, change: Change, revision: i64) -> Result<State> {
    let directory = cx.client()?;
    let planned = &change.planned;
    let name: String = planned.get("name")?;
    if let Some(wait) = planned.get::<Option<u64>>("wait")? {
        directory.log(&format!("waiting for {name}"));
        tokio::select! {
            () = tokio::time::sleep(Duration::from_millis(wait)) => {}
            () = cx.cancel.cancelled() => {
                directory.log(&format!("cancelled {name}"));
                return Err(Error::new("Cancelled", format!("The note \"{name}\" was not written.")));
            }
        }
    }
    // A new password only with a new version; else the one there is stays.
    let old = directory.load(&name)?.unwrap_or_default();
    let version = |of: &Object| of.get::<Option<i64>>("password_version");
    let same = change.prior.as_ref().map(version).transpose()? == Some(version(planned)?);
    let password = if same { old["password"].clone() } else { json!(change.config.get::<Option<String>>("password")?) };
    let text: String = planned.get("text")?;
    let mut links: Vec<Object> = planned.get::<Option<_>>("links")?.unwrap_or_default();
    for (link, number) in links.iter_mut().zip(1i64..) {
        if link.value("number").is_unknown() {
            link.set("number", number);
        }
    }
    let has_links = !planned.value("links").is_null();
    let note = json!({ "text": text, "revision": revision, "password": password,
        "format": planned.get::<String>("format")?, "labels": planned.get::<Option<BTreeMap<String, String>>>("labels")? });
    directory.save(&name, &note)?;
    if text.contains("empty") {
        cx.warn("The note says little", format!("The note \"{name}\" is about nothing."));
    }
    let mut state = change.into_state();
    if has_links {
        state.attributes.set("links", links);
    }
    state.attributes.set("id", format!("note:{name}")).set("revision", revision);
    state.private.0.insert("written_by".into(), json!("example"));
    if text.contains("break after writing") {
        return Err(Error::new("Broken afterwards", "The note is there, what follows is not.").with_state(state));
    }
    if text.contains("crash") {
        panic!("with the password {password}");
    }
    Ok(state)
}

/// What the file says, into the attributes; those it does not hold stay as they are.
fn fill(attributes: &mut Object, name: &str, note: &Json) {
    let text = |key: &str| note[key].as_str().map(str::to_owned);
    let labels: Option<BTreeMap<String, String>> = serde_json::from_value(note["labels"].clone()).unwrap_or_default();
    attributes
        .set("text", text("text"))
        .set("format", text("format"))
        .set("labels", labels)
        .set("id", format!("note:{name}"))
        .set("revision", note["revision"].as_i64());
}

/// A note that is only read.
pub struct Lookup;

impl DataSource for Lookup {
    type Client = Directory;

    fn schema(&self) -> Schema {
        Schema::new("Reads a note.")
            .attribute(Attribute::string("name").required().describe("Its name."))
            .attribute(Attribute::string("text").computed().describe("What it says."))
            .attribute(Attribute::string("format").computed().describe("How to read it."))
            .attribute(Attribute::new("labels", Type::map(Type::String)).computed().describe("Labels."))
            .attribute(Attribute::string("id").computed().describe("Its id."))
            .attribute(Attribute::number("revision").computed().describe("Counts the changes."))
    }

    async fn read(&self, cx: &Context<Directory>, mut config: Object) -> Result<Object> {
        let name: String = config.get("name")?;
        let Some(note) = cx.client()?.load(&name)? else {
            let detail = format!("There is no note \"{name}\".");
            return Err(Diagnostic::error("Not found", detail).at(Path::attribute("name")).into());
        };
        fill(&mut config, &name, &note);
        Ok(config)
    }
}
