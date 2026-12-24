// SPDX-License-Identifier: MIT
//! The reference of a schema as Markdown, for a provider's pages in the registry.

use std::fmt::Write as _;

use crate::{
    schema::{Attribute, Kind, Nesting, Schema},
    value::{Type, Value},
};

impl Schema {
    /// What it describes, in Markdown.
    pub fn description(&self) -> &str {
        &self.description
    }

    /// Its attributes as Markdown lists: what has to be set, what can be, what is read.
    pub fn reference(&self) -> String {
        let mut text = String::new();
        let mut nested = Vec::new();
        section(&self.attributes, "", "##", &mut text, &mut nested);
        while !nested.is_empty() {
            for (path, attributes) in std::mem::take(&mut nested) {
                let _ = write!(text, "\n## Attributes of `{path}`\n");
                section(attributes, &path, "###", &mut text, &mut nested);
            }
        }
        text.trim_start().to_owned()
    }
}

fn section<'a>(
    attributes: &'a [Attribute],
    path: &str,
    level: &str,
    text: &mut String,
    nested: &mut Vec<(String, &'a [Attribute])>,
) {
    type Belongs = fn(&Attribute) -> bool;
    let kinds: [(&str, Belongs); 3] = [
        ("Required", |attribute| attribute.required),
        ("Optional", |attribute| attribute.optional && !attribute.required),
        ("Read-only", |attribute| !attribute.optional && !attribute.required),
    ];
    for (title, belongs) in kinds {
        let mut of_kind: Vec<_> = attributes.iter().filter(|attribute| belongs(attribute)).collect();
        of_kind.sort_by_key(|attribute| &attribute.name);
        if of_kind.is_empty() {
            continue;
        }
        let _ = write!(text, "\n{level} {title}\n\n");
        for attribute in of_kind {
            line(attribute, text);
            if let Kind::Nested(_, inner) = &attribute.kind {
                let path = if path.is_empty() { attribute.name.clone() } else { format!("{path}.{}", attribute.name) };
                nested.push((path, inner));
            }
        }
    }
}

fn line(attribute: &Attribute, text: &mut String) {
    let ty = match &attribute.kind {
        Kind::Plain(ty) => type_name(ty),
        Kind::Nested(Nesting::Single, _) => "object".into(),
        Kind::Nested(Nesting::List, _) => "list of objects".into(),
        Kind::Nested(Nesting::Set, _) => "set of objects".into(),
        Kind::Nested(Nesting::Map, _) => "map of objects".into(),
    };
    let _ = write!(text, "- `{}` ({ty}", attribute.name);
    for (holds, word) in [
        (attribute.sensitive && !attribute.write_only, "sensitive"),
        (attribute.write_only, "write-only"),
        (attribute.deprecated.is_some(), "deprecated"),
    ] {
        text.push_str(if holds { ", " } else { "" });
        text.push_str(if holds { word } else { "" });
    }
    let _ = write!(text, ") {}", attribute.description.replace('\n', "\n  "));
    if let Some(default) = &attribute.default {
        let _ = write!(text, " Default: `{}`.", literal(default));
    }
    if attribute.replaces {
        text.push_str(" A change replaces the object.");
    }
    if let Some(instead) = &attribute.deprecated {
        let _ = write!(text, " Deprecated: {instead}");
    }
    text.push('\n');
}

fn type_name(ty: &Type) -> String {
    match ty {
        Type::String => "string".into(),
        Type::Number => "number".into(),
        Type::Bool => "bool".into(),
        Type::Dynamic => "any".into(),
        Type::List(of) => format!("list of {}", type_name(of)),
        Type::Set(of) => format!("set of {}", type_name(of)),
        Type::Map(of) => format!("map of {}", type_name(of)),
        Type::Object(_) => "object".into(),
        Type::Tuple(_) => "tuple".into(),
    }
}

/// A value as a configuration writes it.
fn literal(value: &Value) -> String {
    let list = |values: &[Value]| values.iter().map(literal).collect::<Vec<_>>().join(", ");
    match value {
        Value::Null | Value::Unknown(..) => "null".into(),
        Value::String(text) => format!("{text:?}"),
        Value::Number(number) => number.to_string(),
        Value::Bool(value) => value.to_string(),
        Value::List(values) => format!("[{}]", list(values)),
        Value::Map(values) => {
            let entries: Vec<_> = values.iter().map(|(name, value)| format!("{name} = {}", literal(value))).collect();
            if entries.is_empty() { "{}".into() } else { format!("{{ {} }}", entries.join(", ")) }
        }
        Value::Dynamic(..) => "…".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reference() {
        let schema = Schema::new("A thing.")
            .attribute(Attribute::string("name").required().replaces().describe("Its name."))
            .attribute(Attribute::new("tags", Type::set(Type::String)).default(vec!["a"]).describe("Tags."))
            .attribute(Attribute::string("secret").write_only().sensitive().describe("Its secret."))
            .attribute(Attribute::string("id").computed().describe("Its id."))
            .attribute(
                Attribute::nested(
                    "rule",
                    Nesting::List,
                    vec![Attribute::bool("on").default(true).describe("Whether.")],
                )
                .describe("Rules."),
            );
        assert_eq!(schema.description(), "A thing.");
        assert_eq!(
            schema.reference(),
            "## Required\n\n\
             - `name` (string) Its name. A change replaces the object.\n\n\
             ## Optional\n\n\
             - `rule` (list of objects) Rules.\n\
             - `secret` (string, write-only) Its secret.\n\
             - `tags` (set of string) Tags. Default: `[\"a\"]`.\n\n\
             ## Read-only\n\n\
             - `id` (string) Its id.\n\n\
             ## Attributes of `rule`\n\n\
             ### Optional\n\n\
             - `on` (bool) Whether. Default: `true`.\n"
        );
    }
}
