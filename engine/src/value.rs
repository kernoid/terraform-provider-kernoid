// SPDX-License-Identifier: MIT
//! The values of the OpenTofu language and their types: what configuration, plan and state are made of.
//!
//! `Debug` of a value never shows its content – it may be a secret, and it would end up in a log.

use std::{
    collections::BTreeMap,
    fmt::{self, Debug, Display},
};

use serde_json::{Value as Json, json};

use crate::diagnostics::{Diagnostic, Path};

/// A type constraint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    String,
    Number,
    Bool,
    /// Decided by the value: [`Value::Dynamic`] carries it.
    Dynamic,
    List(Box<Type>),
    Set(Box<Type>),
    Map(Box<Type>),
    Object(BTreeMap<String, Type>),
    Tuple(Vec<Type>),
}

impl Type {
    pub fn list(element: Type) -> Self {
        Type::List(Box::new(element))
    }

    pub fn set(element: Type) -> Self {
        Type::Set(Box::new(element))
    }

    pub fn map(element: Type) -> Self {
        Type::Map(Box::new(element))
    }

    /// The JSON form the protocol writes types in.
    pub fn to_json(&self) -> Json {
        match self {
            Type::String => json!("string"),
            Type::Number => json!("number"),
            Type::Bool => json!("bool"),
            Type::Dynamic => json!("dynamic"),
            Type::List(element) => json!(["list", element.to_json()]),
            Type::Set(element) => json!(["set", element.to_json()]),
            Type::Map(element) => json!(["map", element.to_json()]),
            Type::Object(attributes) => {
                let attributes: serde_json::Map<_, _> =
                    attributes.iter().map(|(name, ty)| (name.clone(), ty.to_json())).collect();
                json!(["object", attributes])
            }
            Type::Tuple(elements) => json!(["tuple", elements.iter().map(Type::to_json).collect::<Vec<_>>()]),
        }
    }

    pub fn from_json(json: &Json) -> Result<Self, Invalid> {
        let invalid = || Invalid("a type constraint is malformed".into());
        match json {
            Json::String(name) => match name.as_str() {
                "string" => Ok(Type::String),
                "number" => Ok(Type::Number),
                "bool" => Ok(Type::Bool),
                "dynamic" => Ok(Type::Dynamic),
                _ => Err(invalid()),
            },
            // An object may name its optional attributes in a third element, which means nothing for a value.
            Json::Array(parts) if parts.len() >= 2 => match (parts[0].as_str(), &parts[1]) {
                (Some("list"), element) => Ok(Type::list(Type::from_json(element)?)),
                (Some("set"), element) => Ok(Type::set(Type::from_json(element)?)),
                (Some("map"), element) => Ok(Type::map(Type::from_json(element)?)),
                (Some("object"), Json::Object(attributes)) => {
                    let attributes = attributes
                        .iter()
                        .map(|(name, ty)| Ok((name.clone(), Type::from_json(ty)?)))
                        .collect::<Result<_, Invalid>>()?;
                    Ok(Type::Object(attributes))
                }
                (Some("tuple"), Json::Array(elements)) => {
                    Ok(Type::Tuple(elements.iter().map(Type::from_json).collect::<Result<_, _>>()?))
                }
                _ => Err(invalid()),
            },
            _ => Err(invalid()),
        }
    }

    pub(crate) fn has_dynamic(&self) -> bool {
        match self {
            Type::Dynamic => true,
            Type::String | Type::Number | Type::Bool => false,
            Type::List(element) | Type::Set(element) | Type::Map(element) => element.has_dynamic(),
            Type::Object(attributes) => attributes.values().any(Type::has_dynamic),
            Type::Tuple(elements) => elements.iter().any(Type::has_dynamic),
        }
    }
}

/// Why bytes are not a value of the expected type, or a value not of its type. It never quotes the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invalid(pub String);

impl Display for Invalid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Invalid {}

/// A decimal number of any precision, as OpenTofu's are: `digits` × 10^`exponent`, in one form per number.
#[derive(Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Number {
    negative: bool,
    digits: String,
    exponent: i32,
}

/// The largest exponent read, either way; it also bounds the memory a number's text takes.
const MAX_EXPONENT: i64 = 10_000;

impl Number {
    /// Reads a decimal number, with an optional fraction and exponent.
    pub fn parse(text: &str) -> Option<Self> {
        let (negative, rest) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text.strip_prefix('+').unwrap_or(text)),
        };
        let (mantissa, exponent) = match rest.split_once(['e', 'E']) {
            Some((mantissa, exponent)) => (mantissa, exponent.parse::<i64>().ok()?),
            None => (rest, 0),
        };
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        if whole.len() + fraction.len() == 0 || !whole.bytes().chain(fraction.bytes()).all(|b| b.is_ascii_digit()) {
            return None;
        }
        let digits = format!("{whole}{fraction}");
        let trimmed = digits.trim_end_matches('0');
        let exponent = exponent.checked_sub(fraction.len() as i64)? + (digits.len() - trimmed.len()) as i64;
        let digits = trimmed.trim_start_matches('0').to_owned();
        if digits.is_empty() {
            return Some(Self::default());
        }
        if exponent.abs() > MAX_EXPONENT {
            return None;
        }
        Some(Self { negative, digits, exponent: exponent as i32 })
    }

    /// The number a person writes for `value` (the shortest that reads back as it): 0.1 is 0.1. None if not finite.
    pub fn from_f64(value: f64) -> Option<Self> {
        value.is_finite().then(|| Self::parse(&value.to_string()))?
    }

    /// Exactly the number `value` holds – what a float on the wire means. None if it is not finite.
    pub(crate) fn from_f64_exact(value: f64) -> Option<Self> {
        value.is_finite().then(|| Self::parse(&format!("{value:.1074}")))?
    }

    /// As an integer, if it is one and fits.
    pub fn as_i128(&self) -> Option<i128> {
        (0..=38).contains(&self.exponent).then(|| self.to_string().parse().ok())?
    }

    /// The nearest float.
    pub fn as_f64(&self) -> f64 {
        self.to_string().parse().unwrap_or(f64::NAN)
    }
}

impl Display for Number {
    /// Plain decimal, never with an exponent.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.digits.is_empty() {
            return f.write_str("0");
        }
        if self.negative {
            f.write_str("-")?;
        }
        if self.exponent >= 0 {
            return write!(f, "{}{}", self.digits, "0".repeat(self.exponent as usize));
        }
        let fraction = self.exponent.unsigned_abs() as usize;
        match self.digits.len().checked_sub(fraction) {
            Some(whole) if whole > 0 => write!(f, "{}.{}", &self.digits[..whole], &self.digits[whole..]),
            _ => write!(f, "0.{}{}", "0".repeat(fraction - self.digits.len()), self.digits),
        }
    }
}

impl Debug for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Number(…)")
    }
}

/// What is known of an unknown value (all optional): a promise the final value keeps.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Refinement {
    pub not_null: bool,
    pub prefix: Option<String>,
    /// A number's bounds, each with whether it is included.
    pub min: Option<(Number, bool)>,
    pub max: Option<(Number, bool)>,
    /// The bounds of a collection's length.
    pub min_length: Option<u64>,
    pub max_length: Option<u64>,
}

impl Debug for Refinement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Refinement(…)")
    }
}

/// A value.
#[derive(Clone, Default, PartialEq, Eq)]
pub enum Value {
    #[default]
    Null,
    /// Known only after the apply.
    Unknown(Box<Refinement>),
    String(String),
    Number(Number),
    Bool(bool),
    /// A list, a set or a tuple. A set read by the engine is sorted and has no duplicates.
    List(Vec<Value>),
    /// A map or an object.
    Map(BTreeMap<String, Value>),
    /// A value for [`Type::Dynamic`], with its type.
    Dynamic(Box<(Type, Value)>),
}

impl Value {
    pub fn unknown() -> Self {
        Value::Unknown(Box::default())
    }

    pub fn is_null(&self) -> bool {
        match self {
            Value::Null => true,
            Value::Dynamic(inner) => inner.1.is_null(),
            _ => false,
        }
    }

    pub fn is_unknown(&self) -> bool {
        match self {
            Value::Unknown(_) => true,
            Value::Dynamic(inner) => inner.1.is_unknown(),
            _ => false,
        }
    }

    /// Whether nothing in it is unknown.
    pub fn is_wholly_known(&self) -> bool {
        match self {
            Value::Unknown(_) => false,
            Value::List(elements) => elements.iter().all(Value::is_wholly_known),
            Value::Map(elements) => elements.values().all(Value::is_wholly_known),
            Value::Dynamic(inner) => inner.1.is_wholly_known(),
            _ => true,
        }
    }

    /// Unknown parts replaced by null – for a state that must be saved after a failure.
    pub(crate) fn unknown_as_null(&mut self) {
        match self {
            Value::Unknown(_) => *self = Value::Null,
            Value::List(elements) => elements.iter_mut().for_each(Value::unknown_as_null),
            Value::Map(elements) => elements.values_mut().for_each(Value::unknown_as_null),
            Value::Dynamic(inner) => inner.1.unknown_as_null(),
            _ => {}
        }
    }
}

impl Debug for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Value::Null => f.write_str("Null"),
            Value::Unknown(_) => f.write_str("Unknown"),
            Value::String(_) => f.write_str("String(…)"),
            Value::Number(_) => f.write_str("Number(…)"),
            Value::Bool(_) => f.write_str("Bool(…)"),
            Value::List(elements) => f.debug_list().entries(elements).finish(),
            Value::Map(elements) => f.debug_map().entries(elements).finish(),
            Value::Dynamic(inner) => f.debug_tuple("Dynamic").field(&inner.0).field(&inner.1).finish(),
        }
    }
}

/// The attributes of a resource, a data source, a nested object: names and values.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Object(pub(crate) BTreeMap<String, Value>);

impl Object {
    pub fn new() -> Self {
        Self::default()
    }

    /// The value of `name`; null if there is none.
    pub fn value(&self, name: &str) -> &Value {
        self.0.get(name).unwrap_or(&Value::Null)
    }

    /// The value of `name` as `T`, or a diagnostic that points at the attribute. `Option<T>` is `None` for null and for
    /// unknown; where the difference matters – validating, planning – ask for [`Maybe<T>`].
    pub fn get<T: FromValue>(&self, name: &str) -> Result<T, Diagnostic> {
        T::from_value(self.value(name)).map_err(|expected| {
            Diagnostic::error("Unexpected value", format!("The attribute \"{name}\" must be {expected}."))
                .at(Path::attribute(name))
        })
    }

    pub fn set(&mut self, name: impl Into<String>, value: impl Into<Value>) -> &mut Self {
        self.0.insert(name.into(), value.into());
        self
    }

    /// [`Object::set`] while building one.
    pub fn with(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.set(name, value);
        self
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.0.iter().map(|(name, value)| (name.as_str(), value))
    }

    pub fn is_wholly_known(&self) -> bool {
        self.0.values().all(Value::is_wholly_known)
    }
}

impl Debug for Object {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

/// A value that may be null or not known yet.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Maybe<T> {
    Known(T),
    Null,
    Unknown,
}

/// Rust types a [`Value`] is read as; the error says what was expected.
pub trait FromValue: Sized {
    fn from_value(value: &Value) -> Result<Self, &'static str>;
}

/// Without the wrapper of a dynamic value.
fn plain(value: &Value) -> &Value {
    match value {
        Value::Dynamic(inner) => plain(&inner.1),
        value => value,
    }
}

impl FromValue for Value {
    fn from_value(value: &Value) -> Result<Self, &'static str> {
        Ok(value.clone())
    }
}

impl FromValue for String {
    fn from_value(value: &Value) -> Result<Self, &'static str> {
        match plain(value) {
            Value::String(text) => Ok(text.clone()),
            _ => Err("a known string"),
        }
    }
}

impl FromValue for bool {
    fn from_value(value: &Value) -> Result<Self, &'static str> {
        match plain(value) {
            Value::Bool(value) => Ok(*value),
            _ => Err("known: true or false"),
        }
    }
}

impl FromValue for Number {
    fn from_value(value: &Value) -> Result<Self, &'static str> {
        match plain(value) {
            Value::Number(number) => Ok(number.clone()),
            _ => Err("a known number"),
        }
    }
}

macro_rules! integers {
    ($($ty:ty: $expected:literal),*) => {$(
        impl FromValue for $ty {
            fn from_value(value: &Value) -> Result<Self, &'static str> {
                match plain(value) {
                    Value::Number(number) => number.as_i128().and_then(|n| n.try_into().ok()).ok_or($expected),
                    _ => Err($expected),
                }
            }
        }

        impl From<$ty> for Value {
            fn from(value: $ty) -> Self {
                Value::Number(Number::parse(&value.to_string()).expect("an integer's text"))
            }
        }
    )*};
}
integers!(i64: "a whole number of 64 bits", u64: "a whole number of 64 bits, not negative",
    i32: "a whole number of 32 bits", u32: "a whole number of 32 bits, not negative");

impl<T: FromValue> FromValue for Vec<T> {
    fn from_value(value: &Value) -> Result<Self, &'static str> {
        match plain(value) {
            Value::List(elements) => elements.iter().map(T::from_value).collect(),
            _ => Err("a known list or set"),
        }
    }
}

impl<T: FromValue> FromValue for BTreeMap<String, T> {
    fn from_value(value: &Value) -> Result<Self, &'static str> {
        match plain(value) {
            Value::Map(elements) => elements.iter().map(|(k, v)| Ok((k.clone(), T::from_value(v)?))).collect(),
            _ => Err("a known map"),
        }
    }
}

impl FromValue for Object {
    fn from_value(value: &Value) -> Result<Self, &'static str> {
        match plain(value) {
            Value::Map(attributes) => Ok(Object(attributes.clone())),
            _ => Err("a known object"),
        }
    }
}

impl<T: FromValue> FromValue for Option<T> {
    fn from_value(value: &Value) -> Result<Self, &'static str> {
        if value.is_null() || value.is_unknown() { Ok(None) } else { T::from_value(value).map(Some) }
    }
}

impl<T: FromValue> FromValue for Maybe<T> {
    fn from_value(value: &Value) -> Result<Self, &'static str> {
        if value.is_null() {
            Ok(Maybe::Null)
        } else if value.is_unknown() {
            Ok(Maybe::Unknown)
        } else {
            T::from_value(value).map(Maybe::Known)
        }
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Value::String(text.to_owned())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Value::String(text)
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Value::Bool(value)
    }
}

impl From<Number> for Value {
    fn from(number: Number) -> Self {
        Value::Number(number)
    }
}

impl From<Object> for Value {
    fn from(object: Object) -> Self {
        Value::Map(object.0)
    }
}

impl<T: Into<Value>> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Self {
        value.map_or(Value::Null, Into::into)
    }
}

impl<T: Into<Value>> From<Vec<T>> for Value {
    fn from(elements: Vec<T>) -> Self {
        Value::List(elements.into_iter().map(Into::into).collect())
    }
}

impl<T: Into<Value>> From<BTreeMap<String, T>> for Value {
    fn from(elements: BTreeMap<String, T>) -> Self {
        Value::Map(elements.into_iter().map(|(key, value)| (key, value.into())).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_have_one_form() {
        for (text, plain) in [
            ("0", "0"),
            ("-0.00", "0"),
            ("0e99999", "0"),
            ("1.50", "1.5"),
            ("0150", "150"),
            ("1.5e3", "1500"),
            ("-1.5E-3", "-0.0015"),
            (".5", "0.5"),
            ("123456789012345678901234567890.5", "123456789012345678901234567890.5"),
        ] {
            let number = Number::parse(text).unwrap();
            assert_eq!(number.to_string(), plain, "{text}");
            assert!(Number::parse(plain).unwrap() == number);
        }
        for text in ["", "-", ".", "1e", "1x", "0x10", "1e999999", "1e-999999", "Inf", "1.2.3", "--1"] {
            assert!(Number::parse(text).is_none(), "{text}");
        }
        assert_eq!(Number::from_f64(0.1).unwrap().to_string(), "0.1");
        assert!(Number::from_f64_exact(0.1).unwrap().to_string().starts_with("0.1000000000000000055511151231257827"));
        assert_eq!(Number::from_f64_exact(-2.5).unwrap().to_string(), "-2.5");
        assert!(Number::from_f64(f64::NAN).is_none() && Number::from_f64_exact(f64::INFINITY).is_none());
        assert_eq!(Number::parse("1e3").unwrap().as_i128(), Some(1000));
        assert_eq!(Number::parse("1.5").unwrap().as_i128(), None);
    }

    #[test]
    fn types_as_json() {
        for text in [
            r#""string""#,
            r#"["list","number"]"#,
            r#"["map",["set","bool"]]"#,
            r#"["object",{"a":"dynamic","b":["tuple",["string","bool"]]}]"#,
        ] {
            let ty = Type::from_json(&serde_json::from_str(text).unwrap()).unwrap();
            assert_eq!(ty.to_json().to_string(), text);
        }
        let optional = serde_json::from_str(r#"["object",{"a":"string"},["a"]]"#).unwrap();
        assert!(Type::from_json(&optional).is_ok());
        for text in [r#""text""#, r#"["list"]"#, r#"["object",[]]"#, r#"["tuple","string"]"#, "7", r#"["vec","bool"]"#]
        {
            assert!(Type::from_json(&serde_json::from_str(text).unwrap()).is_err(), "{text}");
        }
    }

    #[test]
    fn reading_attributes() {
        let object = Object::new().with("n", 7i64).with("s", "x").with("u", Value::unknown()).with("l", vec!["a", "b"]);
        assert_eq!(object.get::<i64>("n").unwrap(), 7);
        assert_eq!(object.get::<Vec<String>>("l").unwrap(), ["a", "b"]);
        assert_eq!(object.get::<Option<String>>("u").unwrap(), None);
        assert_eq!(object.get::<Maybe<String>>("u").unwrap(), Maybe::Unknown);
        assert_eq!(object.get::<Maybe<String>>("missing").unwrap(), Maybe::Null);
        assert!(object.get::<String>("u").is_err());
        assert!(object.get::<bool>("s").is_err());
        assert!(Object::new().with("n", -1i64).get::<u64>("n").is_err());
    }

    #[test]
    fn debug_shows_no_content() {
        let object = Object::new().with("password", "hunter2").with("pin", 4711i64);
        let text = format!("{object:?}");
        assert!(text.contains("password") && !text.contains("hunter2") && !text.contains("4711"), "{text}");
    }
}
