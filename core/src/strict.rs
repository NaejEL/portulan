//! Strict JSON reading (Q6): duplicate keys, unknown fields (by the types) and trailing
//! data are rejected.

use serde::de::{self, DeserializeOwned, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fmt;

/// Walks a JSON value and fails on a key repeated in an object.
struct NoDuplicate;

impl<'de> Deserialize<'de> for NoDuplicate {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(NoDuplicateVisitor)
    }
}

struct NoDuplicateVisitor;

impl<'de> Visitor<'de> for NoDuplicateVisitor {
    type Value = NoDuplicate;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("any JSON value")
    }

    fn visit_bool<E: de::Error>(self, _: bool) -> Result<NoDuplicate, E> {
        Ok(NoDuplicate)
    }

    fn visit_i64<E: de::Error>(self, _: i64) -> Result<NoDuplicate, E> {
        Ok(NoDuplicate)
    }

    fn visit_u64<E: de::Error>(self, _: u64) -> Result<NoDuplicate, E> {
        Ok(NoDuplicate)
    }

    fn visit_f64<E: de::Error>(self, _: f64) -> Result<NoDuplicate, E> {
        Ok(NoDuplicate)
    }

    fn visit_str<E: de::Error>(self, _: &str) -> Result<NoDuplicate, E> {
        Ok(NoDuplicate)
    }

    fn visit_unit<E: de::Error>(self) -> Result<NoDuplicate, E> {
        Ok(NoDuplicate)
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<NoDuplicate, A::Error> {
        while seq.next_element::<NoDuplicate>()?.is_some() {}
        Ok(NoDuplicate)
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<NoDuplicate, A::Error> {
        let mut seen = HashSet::new();
        while let Some(key) = map.next_key::<String>()? {
            if !seen.insert(key.clone()) {
                return Err(de::Error::custom(format!("duplicate key `{key}`")));
            }
            map.next_value::<NoDuplicate>()?;
        }
        Ok(NoDuplicate)
    }
}

/// Deserialises an optional field that is absent or present, never `null`: a value that
/// is not provided has its field absent (ADR 0028). Used with `#[serde(default)]`, an
/// absent field is `None` and an explicit `null` is an error.
pub(crate) fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// Deserialises a JSON object into a map and fails on a repeated key, so the guarantee
/// of Q6 holds for the types themselves, not only through [`from_str`].
pub(crate) fn unique_map<'de, D, K, V>(deserializer: D) -> Result<BTreeMap<K, V>, D::Error>
where
    D: Deserializer<'de>,
    K: Deserialize<'de> + Ord,
    V: Deserialize<'de>,
{
    struct UniqueMapVisitor<K, V>(std::marker::PhantomData<(K, V)>);

    impl<'de, K: Deserialize<'de> + Ord, V: Deserialize<'de>> Visitor<'de>
        for UniqueMapVisitor<K, V>
    {
        type Value = BTreeMap<K, V>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a JSON object")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Self::Value, A::Error> {
            let mut map = BTreeMap::new();
            while let Some((key, value)) = access.next_entry::<K, V>()? {
                if map.insert(key, value).is_some() {
                    return Err(de::Error::custom("duplicate key in an object"));
                }
            }
            Ok(map)
        }
    }

    deserializer.deserialize_map(UniqueMapVisitor(std::marker::PhantomData))
}

/// Reads a JSON text strictly. A repeated key, an unknown field and data after the
/// top-level value are errors, and so is a number that overflows f64. The model types
/// refuse a repeated key themselves, so `serde_json::from_str` gives the same answer;
/// this function stays the supported entry point and checks every object of the text
/// before any type is built.
pub fn from_str<T: DeserializeOwned>(text: &str) -> Result<T, serde_json::Error> {
    serde_json::from_str::<NoDuplicate>(text)?;
    serde_json::from_str(text)
}

/// Writes a value as JSON.
pub fn to_string<T: Serialize>(value: &T) -> Result<String, serde_json::Error> {
    serde_json::to_string(value)
}
