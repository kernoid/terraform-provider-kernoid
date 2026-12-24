// SPDX-License-Identifier: MIT
use std::time::{Duration, SystemTime};

use kernoid_tofu::{Attribute, Context, Ephemeral, Object, Opened, Private, Renewed, Result, Schema};
use serde_json::json;

use crate::Directory;

/// A login for one run.
pub struct Token;

impl Ephemeral for Token {
    type Client = Directory;

    fn schema(&self) -> Schema {
        Schema::new("A token that is gone when the run ends.")
            .attribute(Attribute::string("name").required().describe("Whose."))
            .attribute(Attribute::string("token").computed().sensitive().describe("The token."))
    }

    async fn open(&self, cx: &Context<Directory>, mut config: Object) -> Result<Opened> {
        let name: String = config.get("name")?;
        cx.client()?.log(&format!("opened {name}"));
        config.set("token", format!("token-of-{name}"));
        let private = Private([("name".to_owned(), json!(name))].into());
        Ok(Opened { result: config, private, renew_at: Some(SystemTime::now() + Duration::from_secs(1)) })
    }

    async fn renew(&self, cx: &Context<Directory>, private: Private) -> Result<Renewed> {
        cx.client()?.log(&format!("renewed {}", private.0["name"]));
        Ok(Renewed { private, renew_at: None })
    }

    async fn close(&self, cx: &Context<Directory>, private: Private) -> Result<()> {
        cx.client()?.log(&format!("closed {}", private.0["name"]));
        Ok(())
    }
}
