// SPDX-License-Identifier: MIT
//! Values from JSON: the state as OpenTofu saved it, and the second encoding of `DynamicValue`. Read by type and from
//! the text of each part, so that numbers keep every digit.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::value::RawValue;

use crate::value::{Invalid, Number, Type, Value};

fn invalid<T>(what: &str) -> Result<T, Invalid> {
    Err(Invalid(format!("invalid JSON: {what}")))
}

/// Reads a value of type `ty`. An object's attributes the type does not have are passed over, missing ones are null: a
/// state may come from a version of the provider with other attributes.
pub fn decode(text: &[u8], ty: &Type) -> Result<Value, Invalid> {
    value(part(text)?, ty)
}

/// serde_json's errors may quote the text; these do not.
fn part<'a, T: Deserialize<'a>>(text: &'a [u8]) -> Result<T, Invalid> {
    serde_json::from_slice(text).or_else(|_| invalid("a value of another type than the schema's"))
}

fn value(raw: &RawValue, ty: &Type) -> Result<Value, Invalid> {
    let text = raw.get().as_bytes();
    if text == b"null" {
        return Ok(Value::Null);
    }
    let elements =
        |ty: &Type| part::<Vec<&RawValue>>(text)?.into_iter().map(|raw| value(raw, ty)).collect::<Result<Vec<_>, _>>();
    match ty {
        Type::String => Ok(Value::String(part(text)?)),
        Type::Bool => Ok(Value::Bool(part(text)?)),
        Type::Number => {
            // Some versions wrote large numbers as strings.
            let digits = raw.get().trim_matches('"');
            Number::parse(digits).map_or_else(|| invalid("a number was expected"), |number| Ok(Value::Number(number)))
        }
        Type::List(element) => elements(element).map(Value::List),
        Type::Set(element) => {
            let mut elements = elements(element)?;
            crate::msgpack::sort_set(&mut elements, element)?;
            Ok(Value::List(elements))
        }
        Type::Tuple(types) => {
            let parts: Vec<&RawValue> = part(text)?;
            if parts.len() != types.len() {
                return invalid("a tuple of another length");
            }
            Ok(Value::List(parts.into_iter().zip(types).map(|(raw, ty)| value(raw, ty)).collect::<Result<_, _>>()?))
        }
        Type::Map(element) => {
            let parts: BTreeMap<String, &RawValue> = part(text)?;
            let elements = parts.into_iter().map(|(key, raw)| Ok((key, value(raw, element)?)));
            Ok(Value::Map(elements.collect::<Result<_, Invalid>>()?))
        }
        Type::Object(types) => {
            let parts: BTreeMap<String, &RawValue> = part(text)?;
            let attributes = types
                .iter()
                .map(|(name, ty)| Ok((name.clone(), parts.get(name).map_or(Ok(Value::Null), |raw| value(raw, ty))?)));
            Ok(Value::Map(attributes.collect::<Result<_, Invalid>>()?))
        }
        Type::Dynamic => {
            let parts: BTreeMap<String, &RawValue> = part(text)?;
            let (Some(ty), Some(raw)) = (parts.get("type"), parts.get("value")) else {
                return invalid("a dynamic value without its type");
            };
            let ty = Type::from_json(&part(ty.get().as_bytes())?)?;
            let value = value(raw, &ty)?;
            Ok(Value::Dynamic(Box::new((ty, value))))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_state_by_its_schema() {
        let ty = Type::Object(BTreeMap::from([
            ("big".into(), Type::Number),
            ("tags".into(), Type::set(Type::String)),
            ("any".into(), Type::Dynamic),
            ("new".into(), Type::Bool),
        ]));
        let text = br#"{"big": 123456789012345678901234567890.125, "tags": ["b", "a", "b"], "gone": {"x": 1},
            "any": {"type": ["list", "number"], "value": [1, 2]}}"#;
        let Value::Map(state) = decode(text, &ty).unwrap() else { panic!() };
        let Value::Number(big) = &state["big"] else { panic!() };
        assert_eq!(big.to_string(), "123456789012345678901234567890.125");
        assert!(state["tags"] == vec!["a", "b"].into());
        assert!(state["new"].is_null() && !state.contains_key("gone"));
        assert!(state["any"] == Value::Dynamic(Box::new((Type::list(Type::Number), vec![1i64, 2].into()))));
    }

    #[test]
    fn refused_without_quoting() {
        for (text, ty) in [
            (r#""secret""#, Type::Bool),
            (r#"["secret"]"#, Type::Number),
            (r#"{"value": "secret"}"#, Type::Dynamic),
            (r#"["secret"]"#, Type::Tuple(vec![])),
            ("secret", Type::String),
        ] {
            let error = decode(text.as_bytes(), &ty).unwrap_err().0;
            assert!(!error.contains("secret"), "{error}");
        }
    }
}
