//! Entities and what they carry (ADR 0006, ADR 0019, ADR 0028).

use crate::names::{Ident, Key, Name};
use crate::software::{Software, well_formed_path};
use crate::strict::{present, unique_map};
use crate::text::UntrustedText;
use crate::unit::Unit;
use crate::value::{TypedValue, ValueKind, Wire};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The four entity types of ADR 0006.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntityType {
    Equipment,
    Guest,
    Service,
    Network,
}

impl EntityType {
    /// Every type.
    pub const ALL: [EntityType; 4] = [
        EntityType::Equipment,
        EntityType::Guest,
        EntityType::Service,
        EntityType::Network,
    ];
}

/// The four coverage degrees of ADR 0006, in order: declared is 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Coverage {
    Declared,
    SeenFromOutside,
    ModuleInRead,
    ModuleWithRoles,
}

impl Coverage {
    /// Every degree, from 1 to 4.
    pub const ALL: [Coverage; 4] = [
        Coverage::Declared,
        Coverage::SeenFromOutside,
        Coverage::ModuleInRead,
        Coverage::ModuleWithRoles,
    ];

    /// The number of the degree, 1 to 4.
    pub fn degree(self) -> u8 {
        match self {
            Coverage::Declared => 1,
            Coverage::SeenFromOutside => 2,
            Coverage::ModuleInRead => 3,
            Coverage::ModuleWithRoles => 4,
        }
    }
}

/// Whether an identifier merges on its own (ADR 0006). Never carried on the wire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strength {
    Strong,
    Weak,
}

/// The strength of a scheme: the two strong schemes of ADR 0006, weak for any other.
pub fn strength_of(scheme: &Ident) -> Strength {
    match scheme.as_str() {
        "machine_id" | "serial_number" => Strength::Strong,
        _ => Strength::Weak,
    }
}

/// An identifier: a scheme and an untrusted value.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identifier {
    pub scheme: Ident,
    pub value: UntrustedText,
}

impl Identifier {
    /// The strength given by the scheme.
    pub fn strength(&self) -> Strength {
        strength_of(&self.scheme)
    }
}

/// A numeric measure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Measure {
    pub name: Name,
    pub value: f64,
    pub unit: Unit,
    #[serde(default, deserialize_with = "present", skip_serializing_if = "Option::is_none")]
    pub component: Option<UntrustedText>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawState {
    name: Name,
    #[serde(rename = "type")]
    kind: ValueKind,
    value: Wire,
    #[serde(default, deserialize_with = "present")]
    unit: Option<Unit>,
}

/// A non-numeric state of an entity.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct State {
    pub name: Name,
    #[serde(flatten)]
    pub value: TypedValue,
}

impl<'de> Deserialize<'de> for State {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = RawState::deserialize(deserializer)?;
        if !ValueKind::STATE_KINDS.contains(&raw.kind) {
            return Err(D::Error::custom("a state cannot be a quantity: numbers are measures"));
        }
        let value =
            TypedValue::from_parts(raw.kind, raw.value, raw.unit).map_err(D::Error::custom)?;
        Ok(State { name: raw.name, value })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRecord {
    dataset: Name,
    #[serde(deserialize_with = "unique_map")]
    fields: BTreeMap<Ident, TypedValue>,
}

/// One row of a dataset the module declares.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RawRecord")]
pub struct Record {
    pub dataset: Name,
    pub fields: BTreeMap<Ident, TypedValue>,
}

impl TryFrom<RawRecord> for Record {
    type Error = String;

    fn try_from(raw: RawRecord) -> Result<Self, String> {
        if raw.fields.is_empty() {
            return Err("a record needs at least one field".to_owned());
        }
        Ok(Record { dataset: raw.dataset, fields: raw.fields })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEntity {
    #[serde(rename = "type")]
    kind: EntityType,
    #[serde(default, deserialize_with = "present")]
    key: Option<Key>,
    #[serde(default, deserialize_with = "present")]
    name: Option<UntrustedText>,
    #[serde(default)]
    identifiers: Vec<Identifier>,
    coverage: Coverage,
    #[serde(default)]
    measures: Vec<Measure>,
    #[serde(default)]
    states: Vec<State>,
    #[serde(default)]
    records: Vec<Record>,
    #[serde(default)]
    software: Vec<Software>,
    #[serde(default)]
    not_provided: Vec<String>,
}

/// An entity of a collector output.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RawEntity")]
pub struct Entity {
    #[serde(rename = "type")]
    pub kind: EntityType,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub key: Option<Key>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<UntrustedText>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub identifiers: Vec<Identifier>,
    pub coverage: Coverage,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub measures: Vec<Measure>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<State>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<Record>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub software: Vec<Software>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_provided: Vec<String>,
}

impl TryFrom<RawEntity> for Entity {
    type Error = String;

    fn try_from(raw: RawEntity) -> Result<Self, String> {
        let entity = Entity {
            kind: raw.kind,
            key: raw.key,
            name: raw.name,
            identifiers: raw.identifiers,
            coverage: raw.coverage,
            measures: raw.measures,
            states: raw.states,
            records: raw.records,
            software: raw.software,
            not_provided: raw.not_provided,
        };
        let mut state_names = BTreeSet::new();
        for state in &entity.states {
            if !state_names.insert(&state.name) {
                return Err(format!("two states named `{}` on one entity", state.name));
            }
        }
        let mut listed = BTreeSet::new();
        for path in &entity.not_provided {
            if !well_formed_path(path) {
                return Err(format!("not_provided: `{path}` is not a well-formed path"));
            }
            if !listed.insert(path.as_str()) {
                return Err(format!("not_provided: `{path}` is listed twice"));
            }
            let present = if path == "name" {
                entity.name.is_some()
            } else if let Some(measure) = path.strip_prefix("measures.") {
                entity.measures.iter().any(|m| m.name.as_str() == measure)
            } else if let Some(state) = path.strip_prefix("states.") {
                state_names.iter().any(|n| n.as_str() == state)
            } else if let Some(dataset) = path.strip_prefix("records.") {
                // A dataset whose records could not be collected (ADR 0028): listed
                // only when the entity carries no record of that dataset.
                entity.records.iter().any(|r| r.dataset.as_str() == dataset)
            } else {
                return Err(format!("not_provided: `{path}` is not a providable path"));
            };
            if present {
                return Err(format!("not_provided: `{path}` is both present and listed"));
            }
        }
        if entity.name.is_none() && !listed.contains("name") {
            return Err("`name` is absent and not listed in not_provided".to_owned());
        }
        Ok(entity)
    }
}
