// SPDX-License-Identifier: MIT
//! What a provider, a resource, a data source or an ephemeral resource looks like in the configuration.

use std::{collections::BTreeMap, fmt, sync::Arc};

use kernoid_codec::protobuf::Writer;

use crate::{
    diagnostics::{Diagnostic, Path, Step},
    value::{Object, Type, Value},
};

/// The attributes of a block, with a version that a resource's stored state is upgraded by.
#[derive(Debug, Clone, Default)]
pub struct Schema {
    pub(crate) version: i64,
    pub(crate) description: String,
    pub(crate) deprecated: Option<String>,
    pub(crate) attributes: Vec<Attribute>,
}

impl Schema {
    /// `description` is Markdown, as every description.
    pub fn new(description: impl Into<String>) -> Self {
        Self { description: description.into(), ..Self::default() }
    }

    /// Raised by one with every change old state does not fit; `Resource::upgrade` then converts it.
    pub fn version(mut self, version: i64) -> Self {
        self.version = version;
        self
    }

    /// Whoever uses it is warned.
    pub fn deprecated(mut self, instead: impl Into<String>) -> Self {
        self.deprecated = Some(instead.into());
        self
    }

    pub fn attribute(mut self, attribute: Attribute) -> Self {
        self.attributes.push(attribute);
        self
    }

    pub(crate) fn ty(&self) -> Type {
        object_type(&self.attributes)
    }

    /// Asks the checks of all attributes, and warns of what is deprecated – OpenTofu leaves that to the provider.
    pub(crate) fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        if let Some(instead) = &self.deprecated {
            found.push(Diagnostic::warning("Deprecated", instead));
        }
        validate(&self.attributes, config, &Path::default(), found);
    }

    pub(crate) fn write(&self, field: u32, out: &mut Writer) {
        out.message(field, |out| {
            out.int(1, self.version);
            out.message(2, |out| {
                out.int(1, self.version);
                self.attributes.iter().for_each(|attribute| attribute.write(2, out));
                out.string(4, &self.description);
                out.uint(5, MARKDOWN);
                if let Some(instead) = &self.deprecated {
                    out.bool(6, true);
                    out.string(7, instead);
                }
            });
        });
    }
}

const MARKDOWN: u64 = 1;

fn object_type(attributes: &[Attribute]) -> Type {
    Type::Object(attributes.iter().map(|attribute| (attribute.name.clone(), attribute.ty())).collect())
}

/// How the objects of a nested attribute are collected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nesting {
    Single = 1,
    List = 2,
    /// Without computed, defaulted or write-only attributes inside: its elements cannot be told apart.
    Set = 3,
    Map = 4,
}

#[derive(Debug, Clone)]
pub(crate) enum Kind {
    Plain(Type),
    Nested(Nesting, Vec<Attribute>),
}

type Check = Arc<dyn Fn(&Value) -> Result<(), String> + Send + Sync>;

/// One attribute. It is optional until told otherwise.
#[derive(Clone)]
pub struct Attribute {
    pub(crate) name: String,
    pub(crate) kind: Kind,
    pub(crate) description: String,
    pub(crate) required: bool,
    pub(crate) optional: bool,
    pub(crate) computed: bool,
    pub(crate) sensitive: bool,
    pub(crate) write_only: bool,
    pub(crate) deprecated: Option<String>,
    pub(crate) replaces: bool,
    pub(crate) keeps: bool,
    pub(crate) default: Option<Value>,
    checks: Vec<Check>,
}

impl fmt::Debug for Attribute {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Attribute").field("name", &self.name).field("kind", &self.kind).finish_non_exhaustive()
    }
}

impl Attribute {
    pub fn new(name: impl Into<String>, ty: Type) -> Self {
        Self::of(name, Kind::Plain(ty))
    }

    pub fn string(name: impl Into<String>) -> Self {
        Self::new(name, Type::String)
    }

    pub fn number(name: impl Into<String>) -> Self {
        Self::new(name, Type::Number)
    }

    pub fn bool(name: impl Into<String>) -> Self {
        Self::new(name, Type::Bool)
    }

    /// An object with attributes of its own, or a collection of such objects.
    pub fn nested(name: impl Into<String>, nesting: Nesting, attributes: Vec<Attribute>) -> Self {
        Self::of(name, Kind::Nested(nesting, attributes))
    }

    fn of(name: impl Into<String>, kind: Kind) -> Self {
        Self {
            name: name.into(),
            kind,
            description: String::new(),
            required: false,
            optional: true,
            computed: false,
            sensitive: false,
            write_only: false,
            deprecated: None,
            replaces: false,
            keeps: false,
            default: None,
            checks: Vec::new(),
        }
    }

    /// Markdown.
    pub fn describe(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    pub fn required(mut self) -> Self {
        (self.required, self.optional) = (true, false);
        self
    }

    /// Only the provider sets it.
    pub fn computed(mut self) -> Self {
        (self.optional, self.computed) = (false, true);
        self
    }

    /// The provider sets it where the configuration does not.
    pub fn optional_computed(mut self) -> Self {
        (self.optional, self.computed) = (true, true);
        self
    }

    /// Hidden in what OpenTofu shows – yet it is in the state, in plain text. A secret that must not be there is
    /// [`write_only`](Self::write_only), or comes from an ephemeral resource.
    pub fn sensitive(mut self) -> Self {
        self.sensitive = true;
        self
    }

    /// Given in the configuration, never in plan or state: an operation reads it from its `config`. Nobody can see that
    /// it changed, so it goes with an attribute that says so – by custom `<name>_version`, raised for a new value.
    pub fn write_only(mut self) -> Self {
        self.write_only = true;
        self
    }

    /// Whoever sets it is warned.
    pub fn deprecated(mut self, instead: impl Into<String>) -> Self {
        self.deprecated = Some(instead.into());
        self
    }

    /// A change of it replaces the resource: delete and create.
    pub fn replaces(mut self) -> Self {
        self.replaces = true;
        self
    }

    /// Computed once: an update leaves it as it is (ids, dates of creation). Without this, any change of the resource
    /// shows the attribute as known after the apply.
    pub fn keeps(mut self) -> Self {
        self.keeps = true;
        self
    }

    /// The value where the configuration has none – also when it had one before.
    pub fn default(mut self, value: impl Into<Value>) -> Self {
        self.default = Some(value.into());
        self.optional_computed()
    }

    /// A rule for the value, asked whenever it is known and not null. The message is shown: it does not quote a secret.
    pub fn check(mut self, check: impl Fn(&Value) -> Result<(), String> + Send + Sync + 'static) -> Self {
        self.checks.push(Arc::new(check));
        self
    }

    /// One of these strings.
    pub fn one_of(self, choices: &'static [&'static str]) -> Self {
        self.check(move |value| match value {
            Value::String(text) if choices.contains(&text.as_str()) => Ok(()),
            _ => Err(format!("must be one of: {}", choices.join(", "))),
        })
    }

    pub(crate) fn ty(&self) -> Type {
        match &self.kind {
            Kind::Plain(ty) => ty.clone(),
            Kind::Nested(Nesting::Single, attributes) => object_type(attributes),
            Kind::Nested(Nesting::List, attributes) => Type::list(object_type(attributes)),
            Kind::Nested(Nesting::Set, attributes) => Type::set(object_type(attributes)),
            Kind::Nested(Nesting::Map, attributes) => Type::map(object_type(attributes)),
        }
    }

    fn write(&self, field: u32, out: &mut Writer) {
        out.message(field, |out| {
            out.string(1, &self.name);
            match &self.kind {
                Kind::Plain(ty) => out.string(2, &ty.to_json().to_string()),
                Kind::Nested(nesting, attributes) => out.message(10, |out| {
                    attributes.iter().for_each(|attribute| attribute.write(1, out));
                    out.uint(3, *nesting as u64);
                }),
            }
            out.string(3, &self.description);
            for (field, set) in [
                (4, self.required),
                (5, self.optional),
                (6, self.computed),
                (7, self.sensitive),
                (9, self.deprecated.is_some()),
                (11, self.write_only),
            ] {
                if set {
                    out.bool(field, true);
                }
            }
            out.uint(8, MARKDOWN);
            if let Some(instead) = &self.deprecated {
                out.string(12, instead);
            }
        });
    }
}

/// The parts of a nested attribute's value, each with its step; none for a set.
pub(crate) fn elements(nesting: Nesting, value: &Value) -> Vec<(Option<Step>, &Value)> {
    match (nesting, value) {
        (Nesting::Single, Value::Map(_)) => vec![(None, value)],
        (Nesting::List, Value::List(elements)) => {
            elements.iter().enumerate().map(|(index, element)| (Some(Step::Index(index as i64)), element)).collect()
        }
        (Nesting::Map, Value::Map(elements)) => {
            elements.iter().map(|(key, element)| (Some(Step::Key(key.clone())), element)).collect()
        }
        _ => Vec::new(),
    }
}

fn validate(attributes: &[Attribute], object: &Object, at: &Path, found: &mut Vec<Diagnostic>) {
    for attribute in attributes {
        let value = object.value(&attribute.name);
        if value.is_null() {
            continue;
        }
        let at = at.then(Step::Attribute(attribute.name.clone()));
        if let Some(instead) = &attribute.deprecated {
            found.push(Diagnostic::warning("Deprecated attribute", instead).at(at.clone()));
        }
        if value.is_unknown() {
            continue;
        }
        for check in &attribute.checks {
            if let Err(message) = check(value) {
                let detail = format!("The attribute \"{}\" {message}.", attribute.name);
                found.push(Diagnostic::error("Invalid value", detail).at(at.clone()));
            }
        }
        let Kind::Nested(nesting, attributes) = &attribute.kind else { continue };
        let inside: Vec<_> = match (nesting, value) {
            // An element of a set has no path: the finding points at the set.
            (Nesting::Set, Value::List(elements)) => elements.iter().map(|element| (None, element)).collect(),
            _ => elements(*nesting, value),
        };
        for (step, element) in inside {
            if let Value::Map(element) = element {
                let at = step.map_or_else(|| at.clone(), |step| at.then(step));
                validate(attributes, &Object(element.clone()), &at, found);
            }
        }
    }
}

/// Where a schema is used; not every kind of attribute belongs everywhere.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Use {
    Provider,
    Resource,
    Other,
}

/// What is wrong with a schema: mistakes of the provider's author, found when the provider starts.
pub(crate) fn problems(attributes: &[Attribute], used: Use, within_set: bool, at: &str, found: &mut Vec<String>) {
    let mut names = BTreeMap::new();
    for attribute in attributes {
        let name = format!("{at}{}", attribute.name);
        let mut wrong = |what: &str| found.push(format!("{name}: {what}"));
        if names.insert(&attribute.name, ()).is_some() {
            wrong("there twice");
        }
        let valid = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_';
        if !attribute.name.starts_with(|c: char| c.is_ascii_lowercase()) || !attribute.name.bytes().all(valid) {
            wrong("a name has lowercase letters, digits and underscores, and starts with a letter");
        }
        if attribute.write_only && (attribute.computed || used != Use::Resource || within_set) {
            wrong("write-only is for what a resource's configuration sets, outside of sets");
        }
        if used == Use::Provider && attribute.computed {
            wrong("a provider's configuration has nothing computed");
        }
        if within_set && attribute.computed {
            wrong("nothing within a set is computed or has a default");
        }
        if attribute.replaces && used != Use::Resource || attribute.replaces && within_set {
            wrong("only a resource is replaced; within a set, mark the set");
        }
        if attribute.keeps && !attribute.computed {
            wrong("only what is computed is kept");
        }
        if attribute.description.is_empty() {
            wrong("without a description");
        }
        let ty = attribute.ty();
        if let Some(default) = &attribute.default
            && crate::msgpack::encode(default, &ty).is_err()
        {
            wrong("the default has another type");
        }
        match &attribute.kind {
            Kind::Plain(Type::Set(element)) if element.has_dynamic() => wrong("a set has no dynamic elements"),
            Kind::Plain(_) => {}
            Kind::Nested(nesting, attributes) => {
                if *nesting == Nesting::Set && ty.has_dynamic() {
                    wrong("a set has no dynamic elements");
                }
                problems(attributes, used, within_set || *nesting == Nesting::Set, &format!("{name}."), found);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(attributes: Vec<Attribute>, used: Use) -> Vec<String> {
        let mut found = Vec::new();
        problems(&attributes, used, false, "", &mut found);
        found
    }

    #[test]
    fn mistakes_in_schemas() {
        let string = |name: &str| Attribute::string(name).describe("x");
        for (attribute, used) in [
            (string("Name"), Use::Resource),
            (string("a").computed().write_only(), Use::Resource),
            (string("a").write_only(), Use::Other),
            (string("a").computed(), Use::Provider),
            (string("a").replaces(), Use::Other),
            (string("a").keeps(), Use::Resource),
            (string("a").default(1i64), Use::Resource),
            (Attribute::string("a"), Use::Resource),
            (Attribute::new("a", Type::set(Type::Dynamic)).describe("x"), Use::Resource),
            (Attribute::nested("a", Nesting::Set, vec![string("b").computed()]).describe("x"), Use::Resource),
            (Attribute::nested("a", Nesting::Set, vec![string("b").write_only()]).describe("x"), Use::Resource),
        ] {
            assert_eq!(found(vec![attribute.clone()], used).len(), 1, "{attribute:?}");
        }
        assert_eq!(found(vec![string("a"), string("a")], Use::Resource), ["a: there twice"]);
        let good = vec![
            string("a").required().replaces(),
            string("id").computed().keeps(),
            string("secret").write_only().sensitive(),
            Attribute::nested("list", Nesting::List, vec![string("b").default("x")]).describe("x"),
        ];
        assert_eq!(found(good, Use::Resource), Vec::<String>::new());
    }

    #[test]
    fn checks_point_at_what_they_find() {
        let kind = Attribute::string("kind").one_of(&["a", "b"]);
        let attributes = [
            kind.clone(),
            Attribute::nested("list", Nesting::List, vec![kind.clone()]),
            Attribute::nested("map", Nesting::Map, vec![kind.clone()]),
            Attribute::nested("set", Nesting::Set, vec![kind]),
        ];
        let element = |kind: &str| Object::new().with("kind", kind);
        let object = Object::new()
            .with("kind", Value::unknown())
            .with("list", vec![element("a"), element("c")])
            .with("map", BTreeMap::from([("k".to_owned(), element("c"))]))
            .with("set", vec![element("c")]);
        let mut found = Vec::new();
        validate(&attributes, &object, &Path::default(), &mut found);
        let step = |name: &str| Step::Attribute(name.into());
        let paths: Vec<_> = found.into_iter().map(|diagnostic| diagnostic.path.unwrap().0).collect();
        assert_eq!(
            paths,
            [
                vec![step("list"), Step::Index(1), step("kind")],
                vec![step("map"), Step::Key("k".into()), step("kind")],
                vec![step("set"), step("kind")],
            ]
        );
    }
}
