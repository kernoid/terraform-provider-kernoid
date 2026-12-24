// SPDX-License-Identifier: MIT
//! A tenant's defaults for the notices kernoid and programs send its people.

use kernoid_tofu::{Attribute, Diagnostic, Nesting, Object, Path, Result, Schema, Type, Value};
use serde_json::{Value as Json, json};

use super::{entry::Entry, group::keys};
use crate::{
    client::{Answer, Api},
    common::{self, is_set},
};

pub struct Default;

const DEFAULT: &[&str] = &["program", "kind"];
/// The attributes and what the API calls them in a setting.
const SETTING: &[(&str, &str)] = &[
    ("channels", "channels"),
    ("delivery", "delivery"),
    ("quiet", "quiet"),
    ("time_zone", "timeZone"),
    ("mandatory", "mandatory"),
    ("mail_text", "mailText"),
];

fn at(name: &str, description: &str) -> Attribute {
    Attribute::string(name)
        .check(|value| {
            let two = |text: &str, below: u8| {
                text.len() == 2 && text.bytes().all(|b| b.is_ascii_digit()) && text.parse().is_ok_and(|n: u8| n < below)
            };
            match value {
                Value::String(text) if text.split_once(':').is_some_and(|(h, m)| two(h, 24) && two(m, 60)) => Ok(()),
                _ => Err("must be a time of day such as 08:30".into()),
            }
        })
        .describe(description)
}

impl Entry for Default {
    const WHAT: &'static str = "A default for this kind";
    const KEYS: &'static [&'static str] = DEFAULT;
    const IDENTITY: &'static [&'static str] = &["tenant", "program", "kind"];
    const NAMES: &'static [&'static str] = &["channels", "delivery", "quiet", "time_zone", "mandatory", "mail_text"];
    const WORDS: &'static [(&'static str, &'static str)] =
        &[("time zone", "time_zone"), ("program", "program"), ("", "kind")];

    fn schema(&self) -> Schema {
        Schema::new(
            "How the people of a tenant get a kind of notice unless they choose themselves. What is not set here the \
             kind's own default says, which the program declares. Destroying it lets that hold again. The login needs \
             `tenant.notify.manage`.",
        )
        .attribute(
            Attribute::string("program")
                .required()
                .replaces()
                .describe("Who sends it: `kernoid`, or the id of a program's project."),
        )
        .attribute(
            Attribute::string("kind")
                .required()
                .replaces()
                .check(|value| match value {
                    Value::String(kind)
                        if !kind.is_empty()
                            && kind.bytes().all(|b| {
                                b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-')
                            }) =>
                    {
                        Ok(())
                    }
                    _ => Err("must have lowercase letters, digits, dots, dashes and underscores".into()),
                })
                .describe("The kind of notice."),
        )
        .attribute(
            Attribute::new("channels", Type::set(Type::String))
                .check(common::each(|channel| match channel {
                    Value::String(name) if name == "mail" || name == "push" => Ok(()),
                    _ => Err("must be mail or push".into()),
                }))
                .describe("Where it goes beside the inbox, which it always goes to: `mail`, `push`."),
        )
        .attribute(
            Attribute::nested(
                "delivery",
                Nesting::Single,
                vec![
                    Attribute::string("every")
                        .required()
                        .one_of(&["now", "hourly", "daily", "weekly"])
                        .describe("`now` – at once –, or collected into one mail: `hourly`, `daily`, `weekly`."),
                    at("at", "At what time, with `daily` and `weekly`."),
                    Attribute::string("day")
                        .one_of(&["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday"])
                        .describe("On what day, with `weekly`."),
                ],
            )
            .describe("When mail goes."),
        )
        .attribute(
            Attribute::nested(
                "quiet",
                Nesting::Single,
                vec![
                    at("start", "When they begin.").required(),
                    at("end", "When they end, on the next day if that is earlier.").required(),
                ],
            )
            .describe("Hours in which nothing is pushed or mailed."),
        )
        .attribute(
            Attribute::string("time_zone").describe("The time zone of these times, such as `Europe/Berlin`. Else UTC."),
        )
        .attribute(
            Attribute::bool("mandatory")
                .describe("Whether people cannot switch these channels off, if the kind allows that."),
        )
        .attribute(Attribute::bool("mail_text").describe("Whether mail shows the title and the text of the notice."))
    }

    fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        if !SETTING.iter().any(|(name, _)| is_set(config, name)) {
            let detail = "Set at least one of \"channels\", \"delivery\", \"quiet\", \"time_zone\", \"mandatory\" and \
                          \"mail_text\".";
            found.push(Diagnostic::error("A default that says nothing", detail).at(Path::attribute("channels")));
        }
        let Some(delivery) = config.get::<Option<Object>>("delivery").ok().flatten() else { return };
        let Value::String(every) = delivery.value("every") else { return };
        for (name, needed) in [("at", every == "daily" || every == "weekly"), ("day", every == "weekly")] {
            if is_set(&delivery, name) != needed {
                let does = if needed { "needs" } else { "does not take" };
                let detail = format!("Delivery \"{every}\" {does} \"{name}\".");
                found.push(Diagnostic::error("When mail goes", detail).at(Path::attribute("delivery")));
            }
        }
    }

    async fn read(&self, api: &Api<'_>, attributes: &Object) -> Result<Option<Json>> {
        let [program, kind] = keys(attributes, DEFAULT)?;
        let there = api
            .find(&["tenant", "notify", "defaults"], |default| {
                default["program"] == program.as_str() && default["kind"] == kind.as_str()
            })
            .await?;
        let Some(there) = there else { return Ok(None) };
        let members = SETTING.iter().map(|(name, member)| ((*name).to_owned(), read(name, &there["setting"][*member])));
        Ok(Some(members.collect::<serde_json::Map<_, _>>().into()))
    }

    async fn write(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        let mut setting = json!({});
        for (name, member) in SETTING {
            if !attributes.value(name).is_null() {
                setting[*member] = common::json(attributes.value(name));
            }
        }
        if let Some(delivery) = setting["delivery"].as_object_mut() {
            delivery.retain(|_, value| !value.is_null());
        }
        set(api, attributes, setting).await
    }

    async fn remove(&self, api: &Api<'_>, attributes: &Object) -> Result<Answer<()>> {
        set(api, attributes, Json::Null).await
    }
}

async fn set(api: &Api<'_>, attributes: &Object, setting: Json) -> Result<Answer<()>> {
    let [program, kind] = keys(attributes, DEFAULT)?;
    let default = json!({ "program": program, "kind": kind, "setting": setting });
    Ok(api.put(&["tenant", "notify", "defaults"], Some(&default)).await.map(drop))
}

/// Times of day as the configuration writes them, with all attributes of the object.
fn read(name: &str, value: &Json) -> Json {
    let short = |time: &Json| time.as_str().map(|text| text.get(..5).unwrap_or(text).to_owned());
    match name {
        "delivery" if !value.is_null() => {
            json!({ "every": value["every"], "at": short(&value["at"]), "day": value["day"] })
        }
        "quiet" if !value.is_null() => json!({ "start": short(&value["start"]), "end": short(&value["end"]) }),
        _ => value.clone(),
    }
}
