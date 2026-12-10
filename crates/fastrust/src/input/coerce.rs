//! Field-level HTTP input adapters. Add `#[serde(with = "coerce::Bool")]` or
//! `#[serde(with = "coerce::Int::<i64>")]` to a model field. It still has its
//! native Rust type and serializes canonically. Other fields are unaffected.
use std::{borrow::Cow, fmt, marker::PhantomData};

use schemars::{JsonSchema, Schema, SchemaGenerator, json_schema};
use serde::{
    Deserializer, Serialize, Serializer,
    de::{Error, Visitor},
};

/// Accept Pydantic's common boolean representations without trimming strings.
pub struct Bool;

impl Bool {
    pub fn serialize<S: Serializer>(v: &bool, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_bool(*v)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
        d.deserialize_any(BoolVisitor)
    }
}
struct BoolVisitor;
impl Visitor<'_> for BoolVisitor {
    type Value = bool;
    fn expecting(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt.write_str("a boolean, 0 or 1, or a recognized boolean string")
    }
    fn visit_bool<E: Error>(self, v: bool) -> Result<bool, E> {
        Ok(v)
    }
    fn visit_i64<E: Error>(self, v: i64) -> Result<bool, E> {
        match v {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(E::custom("invalid boolean value")),
        }
    }
    fn visit_u64<E: Error>(self, v: u64) -> Result<bool, E> {
        match v {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(E::custom("invalid boolean value")),
        }
    }
    fn visit_f64<E: Error>(self, v: f64) -> Result<bool, E> {
        if v == 0.0 {
            Ok(false)
        } else if v == 1.0 {
            Ok(true)
        } else {
            Err(E::custom("invalid boolean value"))
        }
    }
    fn visit_str<E: Error>(self, v: &str) -> Result<bool, E> {
        if ["true", "t", "1", "yes", "y", "on"]
            .iter()
            .any(|s| v.eq_ignore_ascii_case(s))
        {
            Ok(true)
        } else if ["false", "f", "0", "no", "n", "off"]
            .iter()
            .any(|s| v.eq_ignore_ascii_case(s))
        {
            Ok(false)
        } else {
            Err(E::custom("invalid boolean value"))
        }
    }
}
impl JsonSchema for Bool {
    fn inline_schema() -> bool {
        true
    }
    fn schema_name() -> Cow<'static, str> {
        "CoercedBool".into()
    }
    fn json_schema(g: &mut SchemaGenerator) -> Schema {
        if g.contract().is_serialize() {
            return bool::json_schema(g);
        }
        json_schema!({"anyOf":[{"type":"boolean"},{"type":"integer","enum":[0,1]},
            {"type":"string","pattern":"^([01]|[Tt]([Rr][Uu][Ee])?|[Ff]([Aa][Ll][Ss][Ee])?|[Yy]([Ee][Ss])?|[Nn]([Oo])?|[Oo]([Nn]|[Ff][Ff]))$"}]})
    }
}

/// Accept integer-compatible JSON numbers, booleans and signed decimal text.
/// The integer width is explicit, so overflow is a rejection. Large integers
/// must be sent as integer tokens or strings rather than floating-point tokens.
pub struct Int<T = i64>(PhantomData<T>);

fn decimal(input: &str) -> Option<i128> {
    let s = input.trim();
    let (negative, rest) = if let Some(s) = s.strip_prefix('-') {
        (true, s)
    } else {
        (false, s.strip_prefix('+').unwrap_or(s))
    };
    let digits = match rest.split_once('.') {
        Some((digits, zeros)) if !zeros.is_empty() && zeros.bytes().all(|b| b == b'0') => digits,
        Some(_) => return None,
        None => rest,
    };
    let mut n: i128 = 0;
    let mut digit = false;
    for b in digits.bytes() {
        if b.is_ascii_digit() {
            n = n.checked_mul(10)?.checked_add(i128::from(b - b'0'))?;
            digit = true;
        } else if b == b'_' && digit {
            digit = false;
        } else {
            return None;
        }
    }
    digit.then_some(if negative { -n } else { n })
}

struct IntVisitor<T>(PhantomData<T>);
impl<T: TryFrom<i128>> Visitor<'_> for IntVisitor<T> {
    type Value = T;
    fn expecting(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt.write_str("an integer in range for the field")
    }
    fn visit_bool<E: Error>(self, v: bool) -> Result<T, E> {
        self.visit_i128(i128::from(v))
    }
    fn visit_i64<E: Error>(self, v: i64) -> Result<T, E> {
        self.visit_i128(i128::from(v))
    }
    fn visit_u64<E: Error>(self, v: u64) -> Result<T, E> {
        self.visit_i128(i128::from(v))
    }
    fn visit_i128<E: Error>(self, v: i128) -> Result<T, E> {
        T::try_from(v).map_err(|_| E::custom("integer out of range"))
    }
    fn visit_f64<E: Error>(self, v: f64) -> Result<T, E> {
        // A number beyond 2^53-1 may already have been rounded by a JSON decoder,
        // including a bare integer that overflowed its internal signed/unsigned type.
        const MAX_SAFE: f64 = 9_007_199_254_740_991.0;
        if v.fract() != 0.0 || v.abs() > MAX_SAFE {
            return Err(E::custom("expected an exactly representable integer"));
        }
        self.visit_i128(v as i128)
    }
    fn visit_str<E: Error>(self, v: &str) -> Result<T, E> {
        self.visit_i128(decimal(v).ok_or_else(|| E::custom("invalid integer string"))?)
    }
}

// Use Unicode White_Space for the text syntax, as str::trim does. Express the
// numeric range on the integer branch; JSON Schema can't compare a numeric
// string against a numeric bound.
const INTEGER_TEXT: &str = r"^[\u0009-\u000D\u0020\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000]*[+-]?[0-9](_?[0-9])*(\.0+)?[\u0009-\u000D\u0020\u0085\u00A0\u1680\u2000-\u200A\u2028\u2029\u202F\u205F\u3000]*$";
macro_rules! integers {
    ($($ty:ty),+) => {$(
        impl Int<$ty> {
            pub fn serialize<S: Serializer>(v: &$ty, s: S) -> Result<S::Ok, S::Error> {
                v.serialize(s)
            }
            pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<$ty, D::Error> {
                d.deserialize_any(IntVisitor(PhantomData))
            }
        }
        impl JsonSchema for Int<$ty> {
            fn inline_schema() -> bool { true }
            fn schema_name() -> Cow<'static, str> {
                concat!("Coerced", stringify!($ty)).into()
            }
            fn json_schema(g: &mut SchemaGenerator) -> Schema {
                if g.contract().is_serialize() {
                    return <$ty>::json_schema(g);
                }
                json_schema!({"anyOf": [
                    {"type": "integer", "minimum": <$ty>::MIN, "maximum": <$ty>::MAX},
                    {"type": "boolean"},
                    {"type": "string", "pattern": INTEGER_TEXT}
                ]})
            }
        }
    )+};
}
integers!(i8, i16, i32, i64, u8, u16, u32, u64);
