//! Typed values of states and record fields (Q25). The core knows the value types
//! only; the names, and the words of a `word`, are the module's.

use crate::datetime::Timestamp;
use crate::names::Ident;
use crate::text::UntrustedText;
use crate::unit::Unit;
use crate::strict::present;
use serde::de::{self, Error as _, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

/// The type of a typed value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueKind {
    Boolean,
    Word,
    Text,
    Timestamp,
    Quantity,
}

impl ValueKind {
    /// The types a state may have.
    pub const STATE_KINDS: [ValueKind; 4] = [
        ValueKind::Boolean,
        ValueKind::Word,
        ValueKind::Text,
        ValueKind::Timestamp,
    ];

    /// The types a record field may have.
    pub const FIELD_KINDS: [ValueKind; 5] = [
        ValueKind::Boolean,
        ValueKind::Word,
        ValueKind::Text,
        ValueKind::Timestamp,
        ValueKind::Quantity,
    ];
}

/// A typed, non-numeric value, or a quantity (record fields only).
#[derive(Clone, Debug, PartialEq)]
pub enum TypedValue {
    Boolean(bool),
    /// A word the module's manifest declares.
    Word(Ident),
    Text(UntrustedText),
    Timestamp(Timestamp),
    /// A finite number with a unit of the closed list.
    Quantity { value: f64, unit: Unit },
}

impl TypedValue {
    /// The type of this value.
    pub fn kind(&self) -> ValueKind {
        match self {
            TypedValue::Boolean(_) => ValueKind::Boolean,
            TypedValue::Word(_) => ValueKind::Word,
            TypedValue::Text(_) => ValueKind::Text,
            TypedValue::Timestamp(_) => ValueKind::Timestamp,
            TypedValue::Quantity { .. } => ValueKind::Quantity,
        }
    }

    /// Builds a value from the wire parts, checking that the JSON type matches `kind`.
    pub(crate) fn from_parts(
        kind: ValueKind,
        value: Wire,
        unit: Option<Unit>,
    ) -> Result<Self, String> {
        if kind != ValueKind::Quantity && unit.is_some() {
            return Err("`unit` is only allowed on a quantity".to_owned());
        }
        match (kind, value) {
            (ValueKind::Boolean, Wire::Bool(b)) => Ok(TypedValue::Boolean(b)),
            (ValueKind::Boolean, _) => Err("a boolean value must be a JSON boolean".to_owned()),
            (ValueKind::Word, Wire::Str(text)) => {
                Ident::new(&text).map(TypedValue::Word).map_err(|e| e.to_string())
            }
            (ValueKind::Word, _) => Err("a word value must be a JSON string".to_owned()),
            (ValueKind::Text, Wire::Envelope(text)) => Ok(TypedValue::Text(text)),
            (ValueKind::Text, _) => {
                Err("a text value must be an untrusted-text envelope".to_owned())
            }
            (ValueKind::Timestamp, Wire::Str(text)) => {
                Timestamp::new(&text).map(TypedValue::Timestamp).map_err(|e| e.to_string())
            }
            (ValueKind::Timestamp, _) => {
                Err("a timestamp value must be a JSON string".to_owned())
            }
            (ValueKind::Quantity, Wire::Num(number)) if number.is_finite() => {
                let unit = unit.ok_or_else(|| "a quantity needs a `unit`".to_owned())?;
                Ok(TypedValue::Quantity { value: number, unit })
            }
            (ValueKind::Quantity, _) => {
                Err("a quantity value must be a finite JSON number".to_owned())
            }
        }
    }
}

/// The `value` of a typed value as it arrives on the wire. Read through a visitor, so a
/// repeated key inside an envelope is an error (Q6) and `null` matches no case.
pub(crate) enum Wire {
    Bool(bool),
    Str(String),
    Num(f64),
    Envelope(UntrustedText),
}

struct WireVisitor;

impl<'de> Visitor<'de> for WireVisitor {
    type Value = Wire;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a boolean, a string, a number or an untrusted-text envelope")
    }

    fn visit_bool<E: de::Error>(self, v: bool) -> Result<Wire, E> {
        Ok(Wire::Bool(v))
    }

    fn visit_str<E: de::Error>(self, v: &str) -> Result<Wire, E> {
        Ok(Wire::Str(v.to_owned()))
    }

    fn visit_i64<E: de::Error>(self, v: i64) -> Result<Wire, E> {
        Ok(Wire::Num(v as f64))
    }

    fn visit_u64<E: de::Error>(self, v: u64) -> Result<Wire, E> {
        Ok(Wire::Num(v as f64))
    }

    fn visit_f64<E: de::Error>(self, v: f64) -> Result<Wire, E> {
        Ok(Wire::Num(v))
    }

    fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Wire, A::Error> {
        UntrustedText::deserialize(de::value::MapAccessDeserializer::new(map)).map(Wire::Envelope)
    }
}

impl<'de> Deserialize<'de> for Wire {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(WireVisitor)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTyped {
    #[serde(rename = "type")]
    kind: ValueKind,
    value: Wire,
    #[serde(default, deserialize_with = "present")]
    unit: Option<Unit>,
}

impl<'de> Deserialize<'de> for TypedValue {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = RawTyped::deserialize(deserializer)?;
        TypedValue::from_parts(raw.kind, raw.value, raw.unit).map_err(D::Error::custom)
    }
}

#[derive(Serialize)]
#[serde(untagged)]
enum WireValue<'a> {
    Boolean(bool),
    Text(&'a str),
    Envelope(&'a UntrustedText),
    Number(f64),
}

#[derive(Serialize)]
struct WireTyped<'a> {
    #[serde(rename = "type")]
    kind: ValueKind,
    value: WireValue<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    unit: Option<Unit>,
}

impl Serialize for TypedValue {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let (value, unit) = match self {
            TypedValue::Boolean(b) => (WireValue::Boolean(*b), None),
            TypedValue::Word(w) => (WireValue::Text(w.as_str()), None),
            TypedValue::Text(t) => (WireValue::Envelope(t), None),
            TypedValue::Timestamp(t) => (WireValue::Text(t.as_str()), None),
            TypedValue::Quantity { value, unit } => (WireValue::Number(*value), Some(*unit)),
        };
        WireTyped { kind: self.kind(), value, unit }.serialize(serializer)
    }
}
