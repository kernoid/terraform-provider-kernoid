// SPDX-License-Identifier: MIT
//! A provider that keeps notes as files in a directory – no server, no network. It uses everything the engine has, so
//! it is both an example to copy from and what `tests/tofu.rs` runs with the real `tofu`.

mod memo;
mod note;
mod token;

use std::{io, path::PathBuf, process::ExitCode};

use kernoid_tofu::{Attribute, Context, Error, Object, Path, Plugin, Provider, Result, Schema, run};
use serde_json::Value as Json;

#[derive(Debug)]
pub struct Example;

/// What stands in for a client: the directory.
#[derive(Debug)]
pub struct Directory(PathBuf);

impl Provider for Example {
    type Client = Directory;

    fn schema(&self) -> Schema {
        Schema::new("Keeps notes as files.")
            .attribute(Attribute::string("directory").required().describe("Where the notes are. It must exist."))
    }

    async fn configure(&self, _cx: &Context<()>, config: Object) -> Result<Directory> {
        let directory = PathBuf::from(config.get::<String>("directory")?);
        if !directory.is_dir() {
            let diagnostic = kernoid_tofu::Diagnostic::error("No such directory", "The notes need an existing one.");
            return Err(diagnostic.at(Path::attribute("directory")).into());
        }
        Ok(Directory(directory))
    }
}

impl Directory {
    fn path(&self, name: &str) -> PathBuf {
        self.0.join(format!("{name}.json"))
    }

    fn load(&self, name: &str) -> Result<Option<Json>> {
        match std::fs::read(self.path(name)) {
            Ok(text) => serde_json::from_slice(&text).map(Some).map_err(|_| Error::new("Unreadable note", name)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(Error::new("Reading a note", error.to_string())),
        }
    }

    fn save(&self, name: &str, note: &Json) -> Result<()> {
        std::fs::write(self.path(name), note.to_string()).map_err(|e| Error::new("Writing a note", e.to_string()))
    }

    fn remove(&self, name: &str) -> Result<()> {
        match std::fs::remove_file(self.path(name)) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => {
                Err(Error::new("Removing a note", error.to_string()))
            }
            _ => Ok(()),
        }
    }

    /// Notes down what was done, for the tests.
    fn log(&self, what: &str) {
        use std::io::Write;
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(self.0.join("log")) {
            let _ = writeln!(file, "{what}");
        }
    }
}

fn plugin() -> Plugin<Example> {
    Plugin::new(Example)
        .resource("example_note", note::Note)
        .resource("example_memo", memo::Memo)
        .data_source("example_note", note::Lookup)
        .ephemeral("example_token", token::Token)
}

#[tokio::main]
async fn main() -> ExitCode {
    run(plugin(), "registry.opentofu.org/kernoid/example").await
}

#[test]
fn the_schemas_are_sound() {
    assert_eq!(plugin().problems(), Vec::<String>::new());
}
