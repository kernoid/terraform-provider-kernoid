// SPDX-License-Identifier: MIT
//! What the resources have in common: attributes, checks of values, and the way between attributes and JSON.

use kernoid_codec::{time::Time, x509::pem};
use kernoid_tofu::{
    Attribute, Context, Diagnostic, Error, Import, Maybe, Number, Object, Path, Plan, Result, State, Value,
};
use serde_json::{Map, Value as Json};

use crate::client::{self, Client};

/// What a check of a value says: what the value must be, if it is not.
pub type Checked = std::result::Result<(), String>;

/// The tenant an object belongs to.
pub fn tenant() -> Attribute {
    id_of(
        "tenant",
        "The id of the tenant it belongs to. Without it: the provider's `tenant`, else the tenant of the login.",
    )
    .optional_computed()
    .keeps()
    .replaces()
}

/// The id kernoid gives.
pub fn id() -> Attribute {
    Attribute::string("id").computed().keeps().describe("Its id.")
}

/// An attribute with the id of another object.
pub fn id_of(name: &str, description: &str) -> Attribute {
    Attribute::string(name).describe(description).check(|value| match value {
        Value::String(id) if is_id(id) => Ok(()),
        _ => Err("must be an id: a UUID in lower case".into()),
    })
}

pub fn is_id(text: &str) -> bool {
    let dash = |at| matches!(at, 8 | 13 | 18 | 23);
    let hex = |b: u8| matches!(b, b'0'..=b'9' | b'a'..=b'f');
    text.len() == 36 && text.bytes().enumerate().all(|(at, b)| if dash(at) { b == b'-' } else { hex(b) })
}

/// A name people read. kernoid cuts spaces around it, so the state could not be what was configured.
pub fn name(description: &str) -> Attribute {
    Attribute::string("name").describe(description).check(is_name)
}

pub fn is_name(value: &Value) -> Checked {
    match value {
        Value::String(name)
            if name.trim() == name
                && (1..=200).contains(&name.chars().count())
                && !name.chars().any(char::is_control) =>
        {
            Ok(())
        }
        _ => Err("must have 1 to 200 characters, without spaces around them".into()),
    }
}

/// A whole number within bounds.
pub fn whole(least: i64, most: i64) -> impl Fn(&Value) -> Checked + Send + Sync + 'static {
    move |value| match value {
        Value::Number(number)
            if number.as_i128().is_some_and(|n| (i128::from(least)..=i128::from(most)).contains(&n)) =>
        {
            Ok(())
        }
        _ if most == i64::MAX => Err(format!("must be a whole number, {least} or more")),
        _ => Err(format!("must be a whole number from {least} to {most}")),
    }
}

/// Text that is one certificate. The server says whether it is of use.
pub fn is_certificate(value: &Value) -> Checked {
    match value {
        Value::String(text) if pem::decode(text.as_bytes(), "CERTIFICATE").is_some() => Ok(()),
        _ => Err("must be a certificate as PEM (BEGIN CERTIFICATE)".into()),
    }
}

/// The name of a domain as kernoid keeps it.
pub fn is_domain(value: &Value) -> Checked {
    let label = |label: &str| {
        (1..=63).contains(&label.len())
            && label.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && !label.starts_with('-')
            && !label.ends_with('-')
    };
    match value {
        Value::String(name) if name.len() <= 253 && name.contains('.') && name.split('.').all(label) => Ok(()),
        _ => Err("must be a domain name in lower case and ASCII (xn--…), such as example.org".into()),
    }
}

/// An address as kernoid keeps it; whether it is one the server decides.
pub fn is_address(value: &Value) -> Checked {
    match value {
        Value::String(address)
            if address.contains('@') && address.trim() == address && address.to_lowercase() == *address =>
        {
            Ok(())
        }
        _ => Err("must be an address in lower case, such as someone@example.org".into()),
    }
}

/// A check of every element of a set or list.
pub fn each(check: fn(&Value) -> Checked) -> impl Fn(&Value) -> Checked + Send + Sync + 'static {
    move |value| match value {
        Value::List(elements) => elements
            .iter()
            .filter(|element| !element.is_unknown())
            .try_for_each(|element| check(element).map_err(|message| format!("has an element that {message}"))),
        _ => Ok(()),
    }
}

/// `account` or `group`: who gets something.
pub fn principal_kind() -> Attribute {
    Attribute::string("principal_kind")
        .required()
        .replaces()
        .one_of(&["account", "group"])
        .describe("Who gets it: `account` (a service account too) or `group`.")
}

pub fn principal() -> Attribute {
    id_of("principal", "The id of the account or the group.").required().replaces()
}

/// The number whose change says that a write-only attribute has a new value.
pub fn version_of(secret: &str) -> Attribute {
    Attribute::number(format!("{secret}_version"))
        .describe(format!("Any number; `{secret}` is set again when it changes, since nobody can see that otherwise."))
}

/// Fills in the tenant of a new object that names none, so that the plan shows it.
pub async fn plan_tenant(cx: &Context<Client>, plan: &mut Plan) -> Result<()> {
    if plan.planned.value("tenant").is_unknown() && plan.config.value("tenant").is_null() && cx.client().is_ok() {
        plan.planned.set("tenant", client::instance(cx)?.default_tenant().await?);
    }
    Ok(())
}

/// A value of the API as an attribute's. Lists are what the schema says: a set's order does not matter to OpenTofu.
pub fn value(json: &Json) -> Value {
    match json {
        Json::Null => Value::Null,
        Json::Bool(value) => (*value).into(),
        Json::String(text) => text.as_str().into(),
        Json::Number(number) => Number::parse(&number.to_string()).map_or(Value::Null, Value::Number),
        Json::Array(elements) => Value::List(elements.iter().map(value).collect()),
        Json::Object(members) => {
            Value::Map(members.iter().map(|(name, member)| (name.clone(), value(member))).collect())
        }
    }
}

/// An attribute's value for the API. Nothing unknown gets here: a change is applied when everything is known.
pub fn json(value: &Value) -> Json {
    match value {
        Value::Null | Value::Unknown(_) => Json::Null,
        Value::Bool(value) => (*value).into(),
        Value::String(text) => text.as_str().into(),
        Value::Number(number) => serde_json::from_str(&number.to_string()).unwrap_or_default(),
        Value::List(elements) => elements.iter().map(json).collect(),
        Value::Map(members) => members.iter().map(|(name, member)| (name.clone(), json(member))).collect(),
        Value::Dynamic(inner) => json(&inner.1),
    }
}

/// The members `names` of an object from the API into the attributes of the same names.
pub fn fill(attributes: &mut Object, object: &Json, names: &[&str]) {
    for name in names {
        attributes.set(*name, value(&object[*name]));
    }
}

/// The attributes `names` as members of a request's body.
pub fn body(attributes: &Object, names: &[&str]) -> Json {
    names.iter().map(|name| ((*name).to_owned(), json(attributes.value(name)))).collect::<Map<_, _>>().into()
}

/// Those of `names` that differ from the state before, for a request that changes only what is in it.
pub fn changes(prior: Option<&Object>, planned: &Object, names: &[&str]) -> Json {
    let differs = |name: &&&str| prior.is_none_or(|prior| prior.value(name) != planned.value(name));
    body(planned, &names.iter().filter(differs).copied().collect::<Vec<_>>())
}

/// Whether an attribute differs from the state before; in a new object, whether it is set.
pub fn differs(prior: Option<&Object>, planned: &Object, name: &str) -> bool {
    prior.map_or(&Value::Null, |prior| prior.value(name)) != planned.value(name)
}

/// The elements of a set of strings; none for null.
pub fn strings(object: &Object, name: &str) -> Result<Vec<String>> {
    Ok(object.get::<Option<Vec<String>>>(name)?.unwrap_or_default())
}

/// Sets attributes the server knows nothing of, and an imported object therefore lacks, to their defaults.
pub fn default_if_null(attributes: &mut Object, defaults: &[(&str, Value)]) {
    for (name, default) in defaults {
        if attributes.value(name).is_null() {
            attributes.set(*name, default.clone());
        }
    }
}

/// The state of an object to import, from its id: `<key>/…`, before it the tenant if it is not the provider's.
pub fn import(of: Import, keys: &[&str]) -> Result<State> {
    let id = match of {
        Import::Identity(identity) => return Ok(identity.into()),
        Import::Id(id) => id,
    };
    let parts: Vec<&str> = if id.is_empty() { Vec::new() } else { id.split('/').collect() };
    let mut state = Object::new();
    let named = match parts.len().checked_sub(keys.len()) {
        Some(0) => parts.as_slice(),
        Some(1) => {
            state.set("tenant", parts[0]);
            &parts[1..]
        }
        _ => &[],
    };
    if named.len() != keys.len() || parts.iter().any(|part| part.is_empty()) {
        let keys: Vec<_> = keys.iter().map(|key| format!("<{key}>")).collect();
        let form = keys.join("/");
        let form = if keys.is_empty() { "<tenant>".into() } else { format!("{form} or <tenant>/{form}") };
        return Err(Error::new("Not an id to import", format!("The id has the form {form}.")));
    }
    if let Some(tenant) = state.get::<Option<String>>("tenant")?
        && !is_id(&tenant)
    {
        return Err(Error::new("Not an id to import", "The tenant's id, before the first slash, is a UUID."));
    }
    for (key, part) in keys.iter().zip(named) {
        state.set(*key, *part);
    }
    Ok(state.into())
}

/// A write-only secret and the number that says it is new.
pub struct Secret<'a> {
    pub name: &'a str,
    pub version: &'a str,
}

impl Secret<'_> {
    /// Neither goes without the other.
    pub fn validate(&self, config: &Object, found: &mut Vec<Diagnostic>) {
        let (secret, version) = (config.value(self.name), config.value(self.version));
        if !secret.is_null() && version.is_null() {
            let detail = format!("Without {} a new value would never be set.", self.version);
            found.push(Diagnostic::error("Missing version", detail).at(Path::attribute(self.name)));
        }
    }

    /// The secret to send, if this change says that there is a new one.
    pub fn changed(&self, prior: Option<&Object>, planned: &Object, config: &Object) -> Result<Option<Option<String>>> {
        Ok(if differs(prior, planned, self.version) { Some(config.get(self.name)?) } else { None })
    }
}

/// An import of something that is the instance's: there is no tenant before the first slash.
pub fn import_of_instance(of: Import, keys: &[&str]) -> Result<State> {
    if let Ok(state) = import(of, keys)
        && state.attributes.value("tenant").is_null()
    {
        return Ok(state);
    }
    let keys: Vec<_> = keys.iter().map(|key| format!("<{key}>")).collect();
    let detail = format!("It belongs to no tenant. The id has the form {}.", keys.join("/"));
    Err(Error::new("Not an id to import", detail))
}

/// Whether a value is a time as kernoid takes it.
pub fn is_time(value: &Value) -> Checked {
    match value {
        Value::String(text) if Time::parse_rfc3339(text).is_some() => Ok(()),
        _ => Err("must be a time in UTC, such as 2027-01-31T00:00:00Z".into()),
    }
}

/// A time of the API into an attribute, in its own words if they mean the same.
pub fn fill_time(attributes: &mut Object, name: &str, time: &Json) {
    let unix = |text: &str| Time::parse_rfc3339(text).map(|time| time.unix());
    let same = matches!((attributes.value(name), time), (Value::String(ours), Json::String(theirs))
        if unix(ours).is_some() && unix(ours) == unix(theirs));
    if !same {
        attributes.set(name, value(time));
    }
}

/// Certificates of the API into an attribute, in its own words if they are the same ones: kernoid writes PEM anew.
pub fn fill_certificates(attributes: &mut Object, name: &str, there: &Json) {
    let der = |text: &str| pem::decode(text.as_bytes(), "CERTIFICATE").unwrap_or_else(|| text.as_bytes().to_vec());
    let theirs: Vec<_> = there.as_array().into_iter().flatten().filter_map(Json::as_str).map(der).collect();
    let ours = attributes.get::<Option<Vec<String>>>(name).ok().flatten();
    if ours.is_none_or(|ours| ours.iter().map(|text| der(text)).collect::<Vec<_>>() != theirs) {
        attributes.set(name, if there.is_null() { Value::List(Vec::new()) } else { value(there) });
    }
}

/// Whether a value is set, or may turn out to be.
pub fn is_set(object: &Object, name: &str) -> bool {
    !matches!(object.get::<Maybe<Value>>(name), Ok(Maybe::Null))
}
