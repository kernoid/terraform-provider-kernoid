// SPDX-License-Identifier: MIT
//! Log lines OpenTofu understands: one JSON object per line on stderr (hclog's form), shown with `TF_LOG`.
//!
//! The engine logs methods, types of resources, durations and outcomes – never values, configuration or state. A
//! provider keeps to the same rule: what it passes here is written as it is.

use std::{io::Write, sync::OnceLock};

use kernoid_codec::time::Time;
use serde_json::{Map, Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

/// The least level written: `TF_LOG_PROVIDER`, else `TF_LOG`, else warnings – without either OpenTofu shows none.
fn least() -> Level {
    static LEAST: OnceLock<Level> = OnceLock::new();
    *LEAST.get_or_init(|| {
        let set = |name| std::env::var(name).ok().filter(|value| !value.is_empty());
        match set("TF_LOG_PROVIDER").or_else(|| set("TF_LOG")).map(|level| level.to_ascii_uppercase()).as_deref() {
            Some("TRACE" | "JSON") => Level::Trace,
            Some("DEBUG") => Level::Debug,
            Some("INFO") => Level::Info,
            Some("ERROR" | "OFF") => Level::Error,
            _ => Level::Warn,
        }
    })
}

/// Writes a line with `fields`.
pub fn log(level: Level, message: &str, fields: &[(&str, &str)]) {
    if level >= least() {
        // One write per line, so that lines of concurrent requests do not mix. Nobody listening is no failure.
        let _ = std::io::stderr().lock().write_all(line(level, message, fields, Time::now()).as_bytes());
    }
}

fn line(level: Level, message: &str, fields: &[(&str, &str)], now: Time) -> String {
    let civil = now.civil();
    let timestamp = format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:06}Z",
        civil.year,
        civil.month,
        civil.day,
        civil.hour,
        civil.minute,
        civil.second,
        civil.nanos / 1000
    );
    let level = match level {
        Level::Trace => "trace",
        Level::Debug => "debug",
        Level::Info => "info",
        Level::Warn => "warn",
        Level::Error => "error",
    };
    let mut line = Map::new();
    line.insert("@level".into(), json!(level));
    line.insert("@message".into(), json!(message));
    line.insert("@module".into(), json!("provider"));
    line.insert("@timestamp".into(), json!(timestamp));
    for (name, value) in fields {
        line.insert((*name).to_owned(), json!(value));
    }
    format!("{}\n", Value::Object(line))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_as_hclog_writes_it() {
        let now = Time::parse_rfc3339("2026-12-22T16:38:05.000042Z").unwrap();
        assert_eq!(
            line(Level::Warn, "a \"b\"\n", &[("type", "x")], now),
            "{\"@level\":\"warn\",\"@message\":\"a \\\"b\\\"\\n\",\"@module\":\"provider\",\
             \"@timestamp\":\"2026-12-22T16:38:05.000042Z\",\"type\":\"x\"}\n"
        );
    }
}
