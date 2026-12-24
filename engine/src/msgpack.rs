// SPDX-License-Identifier: MIT
//! Values as MessagePack, the way OpenTofu's `object-wire-format.md` maps them: the type decides how bytes are read
//! and written. Unknown values are extensions – type 12 with refinements, any other without.

use std::collections::BTreeMap;

use crate::value::{Invalid, Number, Refinement, Type, Value};

/// How deep a value may nest – only a dynamic one is deeper than its schema.
const MAX_DEPTH: usize = 100;

const REFINED: i8 = 12;

fn invalid<T>(what: &str) -> Result<T, Invalid> {
    Err(Invalid(format!("invalid MessagePack: {what}")))
}

/// Reads one value of type `ty`; nothing may follow it.
pub fn decode(bytes: &[u8], ty: &Type) -> Result<Value, Invalid> {
    let mut reader = Reader(bytes);
    let value = reader.value(ty, 0)?;
    if reader.0.is_empty() { Ok(value) } else { invalid("bytes after the value") }
}

/// One item as the format has it; a collection's elements follow.
enum Token<'a> {
    Nil,
    Bool(bool),
    Unsigned(u64),
    Signed(i64),
    Float(f64),
    Str(&'a [u8]),
    Bin(&'a [u8]),
    Array(usize),
    Map(usize),
    Ext(i8, &'a [u8]),
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], Invalid> {
        match self.0.split_at_checked(count) {
            Some((taken, rest)) => {
                self.0 = rest;
                Ok(taken)
            }
            None => invalid("truncated"),
        }
    }

    /// A big-endian number of `bytes` bytes.
    fn number(&mut self, bytes: usize) -> Result<u64, Invalid> {
        Ok(self.take(bytes)?.iter().fold(0, |number, byte| number << 8 | u64::from(*byte)))
    }

    fn length(&mut self, bytes: usize) -> Result<usize, Invalid> {
        self.number(bytes)?.try_into().or_else(|_| invalid("truncated"))
    }

    fn ext(&mut self, length: usize) -> Result<Token<'a>, Invalid> {
        let kind = self.take(1)?[0] as i8;
        Ok(Token::Ext(kind, self.take(length)?))
    }

    fn token(&mut self) -> Result<Token<'a>, Invalid> {
        let first = self.take(1)?[0];
        Ok(match first {
            0x00..=0x7f => Token::Unsigned(first.into()),
            0x80..=0x8f => Token::Map((first & 0x0f).into()),
            0x90..=0x9f => Token::Array((first & 0x0f).into()),
            0xa0..=0xbf => Token::Str(self.take((first & 0x1f).into())?),
            0xc0 => Token::Nil,
            0xc1 => return invalid("the byte that is never used"),
            0xc2 | 0xc3 => Token::Bool(first == 0xc3),
            0xc4..=0xc6 => {
                let length = self.length(1 << (first - 0xc4))?;
                Token::Bin(self.take(length)?)
            }
            0xc7..=0xc9 => {
                let length = self.length(1 << (first - 0xc7))?;
                self.ext(length)?
            }
            0xca => Token::Float(f32::from_bits(self.number(4)? as u32).into()),
            0xcb => Token::Float(f64::from_bits(self.number(8)?)),
            0xcc..=0xcf => Token::Unsigned(self.number(1 << (first - 0xcc))?),
            0xd0 => Token::Signed((self.number(1)? as i8).into()),
            0xd1 => Token::Signed((self.number(2)? as i16).into()),
            0xd2 => Token::Signed((self.number(4)? as i32).into()),
            0xd3 => Token::Signed(self.number(8)? as i64),
            0xd4..=0xd8 => self.ext(1 << (first - 0xd4))?,
            0xd9..=0xdb => {
                let length = self.length(1 << (first - 0xd9))?;
                Token::Str(self.take(length)?)
            }
            0xdc | 0xdd => Token::Array(self.length(if first == 0xdc { 2 } else { 4 })?),
            0xde | 0xdf => Token::Map(self.length(if first == 0xde { 2 } else { 4 })?),
            0xe0..=0xff => Token::Signed((first as i8).into()),
        })
    }

    fn string(&mut self) -> Result<String, Invalid> {
        match self.token()? {
            Token::Str(bytes) => text(bytes),
            _ => invalid("a string was expected"),
        }
    }

    fn value(&mut self, ty: &Type, depth: usize) -> Result<Value, Invalid> {
        if depth > MAX_DEPTH {
            return invalid("nested too deeply");
        }
        let token = self.token()?;
        match (token, ty) {
            (Token::Nil, _) => Ok(Value::Null),
            (Token::Ext(REFINED, payload), _) => Ok(Value::Unknown(Box::new(refinement(payload)?))),
            (Token::Ext(..), _) => Ok(Value::unknown()),
            (Token::Str(bytes), Type::String) => Ok(Value::String(text(bytes)?)),
            (Token::Bool(value), Type::Bool) => Ok(Value::Bool(value)),
            (token, Type::Number) => Ok(Value::Number(number(token)?)),
            (Token::Array(count), Type::List(element)) => self.elements(count, element, depth).map(Value::List),
            (Token::Array(count), Type::Set(element)) => {
                let mut elements = self.elements(count, element, depth)?;
                sort_set(&mut elements, element)?;
                Ok(Value::List(elements))
            }
            (Token::Array(count), Type::Tuple(types)) if count == types.len() => {
                Ok(Value::List(types.iter().map(|ty| self.value(ty, depth + 1)).collect::<Result<_, _>>()?))
            }
            (Token::Map(count), Type::Map(element)) => {
                let mut elements = BTreeMap::new();
                for _ in 0..count {
                    let key = self.string()?;
                    let value = self.value(element, depth + 1)?;
                    if elements.insert(key, value).is_some() {
                        return invalid("a key twice");
                    }
                }
                Ok(Value::Map(elements))
            }
            (Token::Map(count), Type::Object(types)) => {
                let mut attributes: BTreeMap<_, _> = types.keys().map(|name| (name.clone(), Value::Null)).collect();
                for _ in 0..count {
                    let name = self.string()?;
                    let Some(ty) = types.get(&name) else { return invalid("an attribute the type does not have") };
                    attributes.insert(name, self.value(ty, depth + 1)?);
                }
                Ok(Value::Map(attributes))
            }
            (Token::Array(2), Type::Dynamic) => {
                let (Token::Bin(ty) | Token::Str(ty)) = self.token()? else { return invalid("a type was expected") };
                let ty = serde_json::from_slice(ty).or_else(|_| invalid("a type that is not JSON"))?;
                let ty = Type::from_json(&ty)?;
                let value = self.value(&ty, depth + 1)?;
                Ok(Value::Dynamic(Box::new((ty, value))))
            }
            _ => invalid("a value of another type than the schema's"),
        }
    }

    fn elements(&mut self, count: usize, ty: &Type, depth: usize) -> Result<Vec<Value>, Invalid> {
        // No room is made for what the length only claims.
        let mut elements = Vec::new();
        for _ in 0..count {
            elements.push(self.value(ty, depth + 1)?);
        }
        Ok(elements)
    }
}

fn text(bytes: &[u8]) -> Result<String, Invalid> {
    std::str::from_utf8(bytes).map(str::to_owned).or_else(|_| invalid("a string that is not UTF-8"))
}

fn number(token: Token<'_>) -> Result<Number, Invalid> {
    let number = match token {
        Token::Unsigned(number) => Number::parse(&number.to_string()),
        Token::Signed(number) => Number::parse(&number.to_string()),
        Token::Float(number) => Number::from_f64_exact(number),
        Token::Str(text) => std::str::from_utf8(text).ok().and_then(Number::parse),
        _ => None,
    };
    number.map_or_else(|| invalid("a number was expected"), Ok)
}

/// The payload of an unknown value; refinements of later versions are passed over.
fn refinement(payload: &[u8]) -> Result<Refinement, Invalid> {
    let mut reader = Reader(payload);
    let mut refinement = Refinement::default();
    let Token::Map(count) = reader.token()? else { return invalid("refinements are a map") };
    for _ in 0..count {
        let Token::Unsigned(key) = reader.token()? else { return invalid("a refinement's key is a number") };
        match key {
            1 => refinement.not_null = matches!(reader.token()?, Token::Bool(false)),
            2 => refinement.prefix = Some(reader.string()?),
            3 | 4 => {
                let Token::Array(2) = reader.token()? else { return invalid("a bound is a pair") };
                let bound = number(reader.token()?)?;
                let Token::Bool(inclusive) = reader.token()? else { return invalid("a bound is a pair") };
                let target = if key == 3 { &mut refinement.min } else { &mut refinement.max };
                *target = Some((bound, inclusive));
            }
            5 | 6 => {
                let Token::Unsigned(length) = reader.token()? else { return invalid("a length is a number") };
                let target = if key == 5 { &mut refinement.min_length } else { &mut refinement.max_length };
                *target = Some(length);
            }
            _ => reader.skip(0)?,
        }
    }
    Ok(refinement)
}

impl Reader<'_> {
    fn skip(&mut self, depth: usize) -> Result<(), Invalid> {
        if depth > MAX_DEPTH {
            return invalid("nested too deeply");
        }
        let count = match self.token()? {
            Token::Array(count) => count,
            Token::Map(count) => count.saturating_mul(2),
            _ => 0,
        };
        for _ in 0..count {
            self.skip(depth + 1)?;
        }
        Ok(())
    }
}

/// Writes `value` as a value of type `ty`; an error names what does not fit, never the content.
pub fn encode(value: &Value, ty: &Type) -> Result<Vec<u8>, Invalid> {
    let mut out = Vec::new();
    write(&mut out, value, ty, "")?;
    Ok(out)
}

/// A set's elements in the one order the engine keeps them in, each once – so that equal sets are equal values.
pub(crate) fn sort_set(elements: &mut Vec<Value>, ty: &Type) -> Result<(), Invalid> {
    let mut keyed = elements.drain(..).map(|value| Ok((encode(&value, ty)?, value))).collect::<Result<Vec<_>, _>>()?;
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    // Two unknown elements may turn out different: they stay two.
    keyed.dedup_by(|a, b| a.0 == b.0 && a.1.is_wholly_known());
    elements.extend(keyed.into_iter().map(|(_, value)| value));
    Ok(())
}

fn write(out: &mut Vec<u8>, value: &Value, ty: &Type, at: &str) -> Result<(), Invalid> {
    let below = |name: &str| if at.is_empty() { name.to_owned() } else { format!("{at}.{name}") };
    match (value, ty) {
        (Value::Null, _) => out.push(0xc0),
        (Value::Unknown(refinement), _) => write_unknown(out, refinement),
        (Value::Dynamic(inner), Type::Dynamic) => {
            out.push(0x92);
            let ty = inner.0.to_json().to_string();
            write_length(out, ty.len(), None, [0xc4, 0xc5, 0xc6]);
            out.extend_from_slice(ty.as_bytes());
            write(out, &inner.1, &inner.0, at)?;
        }
        (Value::String(text), Type::String) => write_string(out, text),
        (Value::Bool(value), Type::Bool) => out.push(if *value { 0xc3 } else { 0xc2 }),
        (Value::Number(number), Type::Number) => write_number(out, number),
        (Value::List(elements), Type::List(element)) => {
            write_length(out, elements.len(), Some((0x90, 15)), [0, 0xdc, 0xdd]);
            for value in elements {
                write(out, value, element, at)?;
            }
        }
        (Value::List(elements), Type::Set(element)) => {
            let mut elements = elements.clone();
            sort_set(&mut elements, element)?;
            write(out, &Value::List(elements), &Type::List(element.clone()), at)?;
        }
        (Value::List(elements), Type::Tuple(types)) if elements.len() == types.len() => {
            write_length(out, elements.len(), Some((0x90, 15)), [0, 0xdc, 0xdd]);
            for (value, ty) in elements.iter().zip(types) {
                write(out, value, ty, at)?;
            }
        }
        (Value::Map(elements), Type::Map(element)) => {
            write_length(out, elements.len(), Some((0x80, 15)), [0, 0xde, 0xdf]);
            for (key, value) in elements {
                write_string(out, key);
                write(out, value, element, &below(key))?;
            }
        }
        (Value::Map(attributes), Type::Object(types)) => {
            if let Some(name) = attributes.keys().find(|name| !types.contains_key(*name)) {
                return Err(Invalid(format!("\"{}\" is not in the schema", below(name))));
            }
            write_length(out, types.len(), Some((0x80, 15)), [0, 0xde, 0xdf]);
            for (name, ty) in types {
                write_string(out, name);
                write(out, attributes.get(name).unwrap_or(&Value::Null), ty, &below(name))?;
            }
        }
        _ => {
            let at = if at.is_empty() { "the value" } else { at };
            return Err(Invalid(format!("\"{at}\" has a value of another type than the schema's")));
        }
    }
    Ok(())
}

/// A length: in the first byte if the format has room there (its base, the most it holds), else after the marker for
/// one, two or four bytes; a marker 0 does not exist.
fn write_length(out: &mut Vec<u8>, length: usize, fixed: Option<(u8, usize)>, markers: [u8; 3]) {
    match fixed {
        Some((base, most)) if length <= most => out.push(base | length as u8),
        _ if length <= 0xff && markers[0] != 0 => out.extend([markers[0], length as u8]),
        _ if length <= 0xffff => {
            out.push(markers[1]);
            out.extend((length as u16).to_be_bytes());
        }
        _ => {
            out.push(markers[2]);
            out.extend((length as u32).to_be_bytes());
        }
    }
}

fn write_string(out: &mut Vec<u8>, text: &str) {
    write_length(out, text.len(), Some((0xa0, 31)), [0xd9, 0xda, 0xdb]);
    out.extend_from_slice(text.as_bytes());
}

fn write_unsigned(out: &mut Vec<u8>, number: u64) {
    match number {
        0..=0x7f => out.push(number as u8),
        0x80..=0xff => out.extend([0xcc, number as u8]),
        0x100..=0xffff => {
            out.push(0xcd);
            out.extend((number as u16).to_be_bytes());
        }
        0x1_0000..=0xffff_ffff => {
            out.push(0xce);
            out.extend((number as u32).to_be_bytes());
        }
        _ => {
            out.push(0xcf);
            out.extend(number.to_be_bytes());
        }
    }
}

/// Whole numbers of 64 bits as integers, everything else as decimal text – a float would change 0.1.
fn write_number(out: &mut Vec<u8>, number: &Number) {
    let whole = number.as_i128();
    if let Some(number) = whole.and_then(|n| u64::try_from(n).ok()) {
        write_unsigned(out, number);
    } else if let Some(number) = whole.and_then(|n| i64::try_from(n).ok()) {
        if number >= -32 {
            out.push(number as i8 as u8);
        } else {
            out.push(0xd3);
            out.extend(number.to_be_bytes());
        }
    } else {
        write_string(out, &number.to_string());
    }
}

fn write_unknown(out: &mut Vec<u8>, refinement: &Refinement) {
    let mut payload = Vec::new();
    let mut count = 0;
    let mut key = |payload: &mut Vec<u8>, key: u8| {
        payload.push(key);
        count += 1;
    };
    if refinement.not_null {
        key(&mut payload, 1);
        payload.push(0xc2);
    }
    if let Some(prefix) = &refinement.prefix {
        key(&mut payload, 2);
        write_string(&mut payload, prefix);
    }
    for (number, bound) in [(3, &refinement.min), (4, &refinement.max)] {
        if let Some((bound, inclusive)) = bound {
            key(&mut payload, number);
            payload.push(0x92);
            write_number(&mut payload, bound);
            payload.push(if *inclusive { 0xc3 } else { 0xc2 });
        }
    }
    for (number, length) in [(5, refinement.min_length), (6, refinement.max_length)] {
        if let Some(length) = length {
            key(&mut payload, number);
            write_unsigned(&mut payload, length);
        }
    }
    if count == 0 {
        // Without refinements always the older form: fixext 1, type 0.
        out.extend([0xd4, 0, 0]);
        return;
    }
    write_length(out, payload.len() + 1, None, [0xc7, 0xc8, 0xc9]);
    out.push(REFINED as u8);
    out.push(0x80 | count);
    out.extend(payload);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(attributes: &[(&str, Type)]) -> Type {
        Type::Object(attributes.iter().map(|(name, ty)| (name.to_string(), ty.clone())).collect())
    }

    fn map(elements: &[(&str, Value)]) -> Value {
        Value::Map(elements.iter().map(|(name, value)| (name.to_string(), value.clone())).collect())
    }

    #[track_caller]
    fn both(value: Value, ty: Type, bytes: &[u8]) {
        assert_eq!(encode(&value, &ty).unwrap(), bytes);
        assert!(decode(bytes, &ty).unwrap() == value);
    }

    fn number(text: &str) -> Value {
        Value::Number(Number::parse(text).unwrap())
    }

    #[test]
    fn the_simple_values() {
        both(Value::Null, Type::String, &[0xc0]);
        both(Value::Bool(true), Type::Bool, &[0xc3]);
        both(Value::Bool(false), Type::Bool, &[0xc2]);
        both("abc".into(), Type::String, b"\xa3abc");
        both("é".into(), Type::String, b"\xa2\xc3\xa9");
        both("x".repeat(32).into(), Type::String, &[b"\xd9\x20".as_slice(), &[b'x'; 32]].concat());
        both("x".repeat(256).into(), Type::String, &[b"\xda\x01\x00".as_slice(), &[b'x'; 256]].concat());
        both("x".repeat(65536).into(), Type::String, &[b"\xdb\x00\x01\x00\x00".as_slice(), &[b'x'; 65536]].concat());
    }

    #[test]
    fn numbers_of_every_size() {
        both(number("0"), Type::Number, &[0]);
        both(number("127"), Type::Number, &[0x7f]);
        both(number("128"), Type::Number, &[0xcc, 0x80]);
        both(number("256"), Type::Number, &[0xcd, 1, 0]);
        both(number("65536"), Type::Number, &[0xce, 0, 1, 0, 0]);
        both(number("18446744073709551615"), Type::Number, &[0xcf, 255, 255, 255, 255, 255, 255, 255, 255]);
        both(number("-1"), Type::Number, &[0xff]);
        both(number("-32"), Type::Number, &[0xe0]);
        both(number("-33"), Type::Number, &[0xd3, 255, 255, 255, 255, 255, 255, 255, 0xdf]);
        // Beyond 64 bits and with a fraction: text, so that nothing is lost.
        both(number("18446744073709551616"), Type::Number, b"\xb418446744073709551616");
        both(number("0.1"), Type::Number, b"\xa30.1");
        // The other forms are read.
        for (bytes, text) in [
            (vec![0xd0, 0x80], "-128"),
            (vec![0xd1, 0xff, 0], "-256"),
            (vec![0xd2, 0xff, 0xff, 0, 0], "-65536"),
            (vec![0xca, 0x3f, 0x80, 0, 0], "1"),
            (vec![0xcb, 0x3f, 0xe0, 0, 0, 0, 0, 0, 0], "0.5"),
            (b"\xa51.5e3".to_vec(), "1500"),
        ] {
            assert!(decode(&bytes, &Type::Number).unwrap() == number(text), "{text}");
        }
    }

    #[test]
    fn collections() {
        both(vec!["a", "b"].into(), Type::list(Type::String), b"\x92\xa1a\xa1b");
        both(map(&[("k", 1i64.into())]), Type::map(Type::Number), b"\x81\xa1k\x01");
        both(Value::List(vec!["a".into(), true.into()]), Type::Tuple(vec![Type::String, Type::Bool]), b"\x92\xa1a\xc3");
        let ty = object(&[("a", Type::String), ("b", Type::Bool)]);
        both(map(&[("a", "x".into()), ("b", Value::Null)]), ty.clone(), b"\x82\xa1a\xa1x\xa1b\xc0");
        // What a provider leaves out is null; what the schema does not have is refused.
        assert_eq!(encode(&map(&[]), &ty).unwrap(), b"\x82\xa1a\xc0\xa1b\xc0");
        assert!(encode(&map(&[("c", Value::Null)]), &ty).unwrap_err().0.contains("\"c\""));
        let long = Value::from(vec![1i64; 70_000]);
        let bytes = encode(&long, &Type::list(Type::Number)).unwrap();
        assert_eq!(bytes[..5], [0xdd, 0, 1, 0x11, 0x70]);
        assert!(decode(&bytes, &Type::list(Type::Number)).unwrap() == long);
        assert_eq!(encode(&vec![1i64; 16].into(), &Type::list(Type::Number)).unwrap()[..3], [0xdc, 0, 16]);
    }

    #[test]
    fn a_set_has_one_order() {
        let ty = Type::set(Type::String);
        let bytes = encode(&vec!["b", "a", "b"].into(), &ty).unwrap();
        assert_eq!(bytes, b"\x92\xa1a\xa1b");
        assert!(decode(b"\x92\xa1b\xa1a", &ty).unwrap() == decode(&bytes, &ty).unwrap());
        let unknown = Value::List(vec![Value::unknown(), Value::unknown()]);
        assert!(decode(&encode(&unknown, &ty).unwrap(), &ty).unwrap() == unknown);
    }

    #[test]
    fn dynamic_values_carry_their_type() {
        let value = Value::Dynamic(Box::new((Type::list(Type::Bool), Value::List(vec![true.into()]))));
        both(value, Type::Dynamic, b"\x92\xc4\x0f[\"list\",\"bool\"]\x91\xc3");
        both(Value::Null, Type::Dynamic, &[0xc0]);
        both(Value::unknown(), Type::Dynamic, &[0xd4, 0, 0]);
        // A plain value where the type is to be named.
        assert!(encode(&"x".into(), &Type::Dynamic).is_err());
        // Dynamic within dynamic ends somewhere.
        let deep: Vec<u8> = b"\x92\xc4\x09\"dynamic\"".repeat(200).into_iter().chain([0xc0]).collect();
        assert!(decode(&deep, &Type::Dynamic).unwrap_err().0.contains("too deeply"));
    }

    #[test]
    fn unknown_values_and_refinements() {
        both(Value::unknown(), Type::String, &[0xd4, 0, 0]);
        let refined = |change: fn(&mut Refinement)| {
            let mut refinement = Refinement::default();
            change(&mut refinement);
            Value::Unknown(Box::new(refinement))
        };
        both(refined(|r| r.not_null = true), Type::String, &[0xc7, 3, 12, 0x81, 1, 0xc2]);
        both(
            refined(|r| {
                r.not_null = true;
                r.prefix = Some("ab".into());
            }),
            Type::String,
            b"\xc7\x07\x0c\x82\x01\xc2\x02\xa2ab",
        );
        both(
            refined(|r| {
                r.min = Some((Number::parse("1").unwrap(), true));
                r.max = Some((Number::parse("2.5").unwrap(), false));
            }),
            Type::Number,
            b"\xc7\x0c\x0c\x82\x03\x92\x01\xc3\x04\x92\xa32.5\xc2",
        );
        both(
            refined(|r| {
                r.min_length = Some(1);
                r.max_length = Some(300);
            }),
            Type::list(Type::String),
            &[0xc7, 7, 12, 0x82, 5, 1, 6, 0xcd, 1, 44],
        );
        // Refinements of a later version are passed over, other extensions are unknown values too.
        let later = [0xc7, 7, 12, 0x82, 9, 0x92, 1, 0x80, 1, 0xc2];
        assert!(decode(&later, &Type::String).unwrap() == refined(|r| r.not_null = true));
        assert!(decode(&[0xd5, 77, 1, 2], &Type::Bool).unwrap() == Value::unknown());
    }

    #[test]
    fn what_is_refused() {
        let list = Type::list(Type::String);
        for (bytes, ty) in [
            (&b""[..], &Type::String),
            (b"\xa3ab", &Type::String),
            (b"\xa1\xff", &Type::String),
            (b"\xc1", &Type::String),
            (b"\x01", &Type::String),
            (b"\xa1a\xa1b", &Type::String),
            (b"\xdb\xff\xff\xff\xff", &Type::String),
            (b"\xdd\xff\xff\xff\xff", &list),
            (b"\xa3Inf", &Type::Number),
            (b"\xcb\x7f\xf0\0\0\0\0\0\0", &Type::Number),
            (b"\xc3", &Type::Number),
            (b"\x91\xc3", &Type::Tuple(vec![])),
            (b"\x82\xa1a\x01\xa1a\x02", &Type::map(Type::Number)),
            (b"\x81\x01\x02", &Type::map(Type::Number)),
            (b"\x81\xa1z\x02", &object(&[("a", Type::Number)])),
            (b"\x92\xc4\x01{\xc0", &Type::Dynamic),
            (b"\xc7\x01\x0c\x01", &Type::String),
            (b"\xc7\x03\x0c\x81\x03\x01", &Type::Number),
        ] {
            assert!(decode(bytes, ty).is_err(), "{bytes:?}");
        }
        let error =
            encode(&map(&[("a", map(&[("b", "secret".into())]))]), &object(&[("a", object(&[("b", Type::Bool)]))]));
        let error = error.unwrap_err().0;
        assert!(error.contains("a.b") && !error.contains("secret"), "{error}");
    }

    /// Whatever arrives, reading ends without a panic.
    #[test]
    fn noise() {
        let ty = object(&[("a", Type::Dynamic), ("b", Type::set(Type::Number)), ("c", Type::map(Type::String))]);
        let mut state = 1u32;
        for _ in 0..200_000 {
            let bytes: Vec<u8> = (0..24)
                .map(|_| {
                    state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (state >> 24) as u8
                })
                .collect();
            let _ = decode(&bytes, &ty);
            let _ = decode(&bytes, &Type::Dynamic);
            let _ = refinement(&bytes);
        }
    }
}
