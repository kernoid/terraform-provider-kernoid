// SPDX-License-Identifier: MIT
//! What a change will do, before it is done – the rules of OpenTofu's `resource-instance-change-lifecycle.md`:
//!
//! - what the configuration sets stays as it is; write-only attributes are null;
//! - an attribute without a value gets its default;
//! - if nothing differs from the state, nothing is planned;
//! - else what the provider computes is unknown until the apply – unless the attribute keeps its value;
//! - a changed attribute that `replaces` replaces the resource.

use crate::{
    diagnostics::{Path, Step},
    provider::Private,
    schema::{Attribute, Kind, elements},
    value::{Object, Value},
};

/// A planned change of a resource, for `Resource::plan` to look at and adjust. Only attributes that are computed and
/// null in the configuration may be set to anything; the others stay, or go back to their value in the state where
/// that means the same.
#[derive(Debug)]
#[non_exhaustive]
pub struct Plan {
    /// The state; none when the resource is created.
    pub prior: Option<Object>,
    /// The configuration, with unknown values and with write-only ones.
    pub config: Object,
    /// What is planned.
    pub planned: Object,
    /// Attributes whose change replaces the resource; OpenTofu passes over those that do not change.
    pub replaces: Vec<Path>,
    /// Handed to the apply, and saved with the state.
    pub private: Private,
}

/// The planned state from OpenTofu's proposal.
pub(crate) fn planned(attributes: &[Attribute], prior: Option<&Object>, config: &Object, proposed: Object) -> Object {
    let mut planned = proposed;
    defaults(attributes, config, &mut planned);
    if prior != Some(&planned) {
        computed(attributes, prior, config, &mut planned);
    }
    planned
}

/// Where the parts of a nested value in the configuration, the state and the plan are the same element.
fn pairs<'a>(
    attribute: &'a Attribute,
    prior: &Value,
    config: &Value,
    planned: &mut Value,
    mut each: impl FnMut(&'a [Attribute], Option<Object>, Object, &mut Object),
) {
    let Kind::Nested(nesting, attributes) = &attribute.kind else { return };
    let prior = elements(*nesting, prior);
    for (step, config) in elements(*nesting, config) {
        let planned = match (&step, &mut *planned) {
            (None, planned) => Some(planned),
            (Some(Step::Index(index)), Value::List(elements)) => elements.get_mut(*index as usize),
            (Some(Step::Key(key)), Value::Map(elements)) => elements.get_mut(key),
            _ => None,
        };
        let (Value::Map(config), Some(Value::Map(planned))) = (config, planned) else { continue };
        let prior = prior.iter().find_map(|(at, value)| match value {
            Value::Map(prior) if *at == step => Some(Object(prior.clone())),
            _ => None,
        });
        let mut object = Object(std::mem::take(planned));
        each(attributes, prior, Object(config.clone()), &mut object);
        *planned = object.0;
    }
}

fn defaults(attributes: &[Attribute], config: &Object, planned: &mut Object) {
    for attribute in attributes {
        let name = &attribute.name;
        let set = config.value(name);
        if attribute.write_only {
            planned.set(name, Value::Null);
        } else if set.is_null() {
            if let Some(default) = &attribute.default {
                planned.set(name, default.clone());
            }
        } else if let Some(value) = planned.0.get_mut(name) {
            pairs(attribute, &Value::Null, set, value, |attributes, _, config, planned| {
                defaults(attributes, &config, planned)
            });
        }
    }
}

fn computed(attributes: &[Attribute], prior: Option<&Object>, config: &Object, planned: &mut Object) {
    for attribute in attributes {
        let name = &attribute.name;
        let set = config.value(name);
        let before = prior.map_or(&Value::Null, |prior| prior.value(name));
        if !set.is_null() {
            if let Some(value) = planned.0.get_mut(name) {
                pairs(attribute, before, set, value, |attributes, prior, config, planned| {
                    computed(attributes, prior.as_ref(), &config, planned)
                });
            }
        } else if attribute.computed && attribute.default.is_none() {
            let kept = attribute.keeps && !before.is_null();
            planned.set(name, if kept { before.clone() } else { Value::unknown() });
        }
    }
}

/// The attributes whose planned change replaces the resource.
pub(crate) fn replaced(attributes: &[Attribute], prior: &Object, planned: &Object, at: &Path, found: &mut Vec<Path>) {
    for attribute in attributes {
        let (before, after) = (prior.value(&attribute.name), planned.value(&attribute.name));
        if before == after {
            continue;
        }
        let at = at.then(Step::Attribute(attribute.name.clone()));
        if attribute.replaces {
            found.push(at);
            continue;
        }
        let Kind::Nested(nesting, attributes) = &attribute.kind else { continue };
        let before = elements(*nesting, before);
        for (step, after) in elements(*nesting, after) {
            let before = before.iter().find(|(at, _)| *at == step).map(|(_, value)| *value);
            // An element that is new or gone replaces nothing by itself: the attribute around it may.
            if let (Value::Map(after), Some(Value::Map(before))) = (after, before) {
                let at = step.map_or_else(|| at.clone(), |step| at.then(step));
                replaced(attributes, &Object(before.clone()), &Object(after.clone()), &at, found);
            }
        }
    }
}

/// Write-only attributes to null: no state has them, whatever a provider hands back.
pub(crate) fn without_write_only(attributes: &[Attribute], object: &mut Object) {
    for attribute in attributes {
        let Some(value) = object.0.get_mut(&attribute.name) else { continue };
        if attribute.write_only {
            *value = Value::Null;
        } else {
            let same = value.clone();
            pairs(attribute, &Value::Null, &same, value, |attributes, _, _, object| {
                without_write_only(attributes, object)
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::Nesting;

    fn attributes() -> Vec<Attribute> {
        vec![
            Attribute::string("name").required(),
            Attribute::string("region").replaces(),
            Attribute::string("id").computed().keeps(),
            Attribute::string("etag").computed(),
            Attribute::string("login").optional_computed(),
            Attribute::string("mode").default("rw"),
            Attribute::string("secret").write_only(),
            Attribute::nested(
                "rules",
                Nesting::List,
                vec![
                    Attribute::string("to").required().replaces(),
                    Attribute::string("id").computed().keeps(),
                    Attribute::string("mode").default("r"),
                    Attribute::string("key").write_only(),
                ],
            ),
        ]
    }

    fn state() -> Object {
        Object::new()
            .with("name", "a")
            .with("region", "eu")
            .with("id", "1")
            .with("etag", "x")
            .with("login", "chosen")
            .with("mode", "rw")
            .with("secret", Value::Null)
            .with("rules", vec![rule("t", Some("r1"), "r")])
    }

    fn rule(to: &str, id: Option<&str>, mode: &str) -> Object {
        Object::new().with("to", to).with("id", id).with("mode", mode).with("key", Value::Null)
    }

    fn config() -> Object {
        let mut config = Object::new().with("name", "a").with("region", "eu").with("secret", "s");
        for name in ["id", "etag", "login", "mode"] {
            config.set(name, Value::Null);
        }
        config.with("rules", vec![config_rule("t")])
    }

    fn config_rule(to: &str) -> Object {
        Object::new().with("to", to).with("id", Value::Null).with("mode", Value::Null).with("key", "k")
    }

    /// OpenTofu's proposal: the configuration, and the state where it is null.
    fn proposed(prior: &Object, config: &Object) -> Object {
        let mut proposed = config.clone();
        for (name, value) in &prior.0 {
            if proposed.value(name).is_null() {
                proposed.set(name, value.clone());
            }
        }
        proposed
    }

    fn paths(prior: &Object, planned: &Object) -> Vec<Path> {
        let mut found = Vec::new();
        replaced(&attributes(), prior, planned, &Path::default(), &mut found);
        found
    }

    #[test]
    fn a_new_resource() {
        let planned = planned(&attributes(), None, &config(), config());
        for name in ["id", "etag", "login"] {
            assert!(planned.value(name).is_unknown(), "{name}");
        }
        assert!(*planned.value("mode") == "rw".into() && planned.value("secret").is_null());
        let rules: Vec<Object> = planned.get("rules").unwrap();
        assert!(rules[0].value("id").is_unknown() && rules[0].value("key").is_null());
        assert!(*rules[0].value("mode") == "r".into());
    }

    #[test]
    fn nothing_changed_plans_nothing() {
        let mut proposed = proposed(&state(), &config());
        // OpenTofu proposes a nested element with what the state has of it.
        proposed.set("rules", vec![rule("t", Some("r1"), "r").with("key", "k")]);
        let planned = planned(&attributes(), Some(&state()), &config(), proposed);
        assert!(planned == state(), "{planned:?}");
        assert_eq!(paths(&state(), &planned), []);
    }

    #[test]
    fn a_change_makes_unknown_what_it_may_change() {
        let config = config().with("name", "b").with("rules", vec![config_rule("t"), config_rule("u")]);
        let planned = planned(&attributes(), Some(&state()), &config, proposed(&state(), &config));
        assert!(*planned.value("id") == "1".into());
        assert!(planned.value("etag").is_unknown() && planned.value("login").is_unknown());
        let rules: Vec<Object> = planned.get("rules").unwrap();
        assert!(*rules[0].value("id") == "r1".into() && rules[1].value("id").is_unknown());
        // Not for an element that is new.
        assert_eq!(paths(&state(), &planned), []);
    }

    #[test]
    fn a_default_comes_back() {
        let prior = state().with("mode", "ro");
        let planned = planned(&attributes(), Some(&prior), &config(), proposed(&prior, &config()));
        assert!(*planned.value("mode") == "rw".into());
    }

    #[test]
    fn replacing() {
        let config = config().with("region", Value::unknown()).with("rules", vec![config_rule("v")]);
        let planned = planned(&attributes(), Some(&state()), &config, proposed(&state(), &config));
        let to = Path::attribute("rules").then(Step::Index(0)).then(Step::Attribute("to".into()));
        assert_eq!(paths(&state(), &planned), [Path::attribute("region"), to]);
    }

    #[test]
    fn no_state_has_what_is_write_only() {
        let mut object = state().with("secret", "s").with("rules", vec![config_rule("t")]);
        without_write_only(&attributes(), &mut object);
        assert!(object.value("secret").is_null());
        assert!(object.get::<Vec<Object>>("rules").unwrap()[0].value("key").is_null());
    }
}
