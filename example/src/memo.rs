// SPDX-License-Identifier: MIT
use kernoid_tofu::{Attribute, Change, Context, Resource, Result, Schema, State};
use serde_json::json;

use crate::Directory;

/// The smallest resource there is: any change makes it anew. A `moved` block turns one into a note.
pub struct Memo;

impl Resource for Memo {
    type Client = Directory;

    fn schema(&self) -> Schema {
        Schema::new("A memo.")
            .deprecated("Use `example_note`.")
            .attribute(Attribute::string("name").required().replaces().describe("The name of the file."))
            .attribute(Attribute::string("title").deprecated("Use `text`.").describe("Does nothing."))
            .attribute(Attribute::string("text").required().replaces().describe("What it says."))
    }

    async fn create(&self, cx: &Context<Directory>, change: Change) -> Result<State> {
        let text: String = change.planned.get("text")?;
        let note = json!({ "text": text, "format": "plain", "revision": 1 });
        cx.client()?.save(&change.planned.get::<String>("name")?, &note)?;
        Ok(change.into_state())
    }

    async fn read(&self, cx: &Context<Directory>, mut state: State) -> Result<Option<State>> {
        let name: String = state.attributes.get("name")?;
        Ok(cx.client()?.load(&name)?.map(|note| {
            state.attributes.set("text", note["text"].as_str().map(str::to_owned));
            state
        }))
    }

    async fn update(&self, _cx: &Context<Directory>, change: Change) -> Result<State> {
        Ok(change.into_state())
    }

    async fn delete(&self, cx: &Context<Directory>, state: State) -> Result<()> {
        cx.client()?.remove(&state.attributes.get::<String>("name")?)
    }
}
