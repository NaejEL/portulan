//! What a collection declares it returns (ADR 0005, ADR 0022), and the check of a
//! collector output against it. The manifest file format that produces a declaration
//! is not here.

use crate::entity::{Coverage, EntityType};
use crate::names::{Ident, Name};
use crate::output::CollectorOutput;
use crate::software::SoftwareLevel;
use crate::unit::Unit;
use crate::value::{TypedValue, ValueKind};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// The declared type of a state or of a record field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValueDecl {
    pub kind: ValueKind,
    /// For a `word`: the words the module declares.
    pub words: BTreeSet<Ident>,
    /// For a `quantity`: the declared unit.
    pub unit: Option<Unit>,
}

impl ValueDecl {
    fn plain(kind: ValueKind) -> Self {
        ValueDecl { kind, words: BTreeSet::new(), unit: None }
    }

    /// A boolean.
    pub fn boolean() -> Self {
        Self::plain(ValueKind::Boolean)
    }

    /// A word taken from the given words.
    pub fn word<I: IntoIterator<Item = Ident>>(words: I) -> Self {
        ValueDecl { words: words.into_iter().collect(), ..Self::plain(ValueKind::Word) }
    }

    /// An untrusted text.
    pub fn text() -> Self {
        Self::plain(ValueKind::Text)
    }

    /// A timestamp.
    pub fn timestamp() -> Self {
        Self::plain(ValueKind::Timestamp)
    }

    /// A quantity in the given unit.
    pub fn quantity(unit: Unit) -> Self {
        ValueDecl { unit: Some(unit), ..Self::plain(ValueKind::Quantity) }
    }
}

/// What a collection declares it returns.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Declaration {
    pub measures: BTreeMap<Name, Unit>,
    pub states: BTreeMap<Name, ValueDecl>,
    pub datasets: BTreeMap<Name, BTreeMap<Ident, ValueDecl>>,
    pub link_types: BTreeSet<Ident>,
    pub software_levels: BTreeSet<SoftwareLevel>,
    /// The coverage degree the module brings to each entity type.
    pub coverage: BTreeMap<EntityType, Coverage>,
    /// The datasets whose records are events: each one names its time field.
    pub events: BTreeMap<Name, EventMarker>,
}

/// The marker of a dataset of events: the field that holds each record's instant, and
/// how long the records are kept, in seconds, when the module says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventMarker {
    pub time: Ident,
    pub keep_for: Option<u64>,
}

/// The first difference between a collector output and a declaration.
#[derive(Clone, Debug, PartialEq)]
pub enum Mismatch {
    UndeclaredCoverage { entity_type: EntityType },
    CoverageDiffers { entity_type: EntityType, declared: Coverage, found: Coverage },
    UndeclaredMeasure { name: String },
    MeasureUnitDiffers { name: String, declared: Unit, found: Unit },
    UndeclaredState { name: String },
    StateTypeDiffers { name: String, declared: ValueKind, found: ValueKind },
    UndeclaredStateWord { name: String, word: String },
    UndeclaredDataset { name: String },
    UndeclaredField { dataset: String, field: String },
    FieldTypeDiffers { dataset: String, field: String, declared: ValueKind, found: ValueKind },
    UndeclaredFieldWord { dataset: String, field: String, word: String },
    FieldUnitDiffers { dataset: String, field: String, declared: Unit, found: Unit },
    UndeclaredLinkType { name: String },
    UndeclaredSoftwareLevel { level: SoftwareLevel },
    EventWithoutTime { dataset: String, field: String },
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Mismatch::UndeclaredCoverage { entity_type } => {
                write!(f, "no coverage degree is declared for the entity type {entity_type:?}")
            }
            Mismatch::CoverageDiffers { entity_type, declared, found } => write!(
                f,
                "entity type {entity_type:?} declares coverage {declared:?}, found {found:?}"
            ),
            Mismatch::UndeclaredMeasure { name } => write!(f, "undeclared measure `{name}`"),
            Mismatch::MeasureUnitDiffers { name, declared, found } => {
                write!(f, "measure `{name}` declares unit {declared:?}, found {found:?}")
            }
            Mismatch::UndeclaredState { name } => write!(f, "undeclared state `{name}`"),
            Mismatch::StateTypeDiffers { name, declared, found } => {
                write!(f, "state `{name}` declares type {declared:?}, found {found:?}")
            }
            Mismatch::UndeclaredStateWord { name, word } => {
                write!(f, "state `{name}` does not declare the word `{word}`")
            }
            Mismatch::UndeclaredDataset { name } => write!(f, "undeclared dataset `{name}`"),
            Mismatch::UndeclaredField { dataset, field } => {
                write!(f, "dataset `{dataset}` does not declare the field `{field}`")
            }
            Mismatch::FieldTypeDiffers { dataset, field, declared, found } => write!(
                f,
                "field `{field}` of dataset `{dataset}` declares type {declared:?}, found {found:?}"
            ),
            Mismatch::UndeclaredFieldWord { dataset, field, word } => write!(
                f,
                "field `{field}` of dataset `{dataset}` does not declare the word `{word}`"
            ),
            Mismatch::FieldUnitDiffers { dataset, field, declared, found } => write!(
                f,
                "field `{field}` of dataset `{dataset}` declares unit {declared:?}, found {found:?}"
            ),
            Mismatch::UndeclaredLinkType { name } => write!(f, "undeclared link type `{name}`"),
            Mismatch::UndeclaredSoftwareLevel { level } => {
                write!(f, "undeclared software level {level:?}")
            }
            Mismatch::EventWithoutTime { dataset, field } => {
                write!(f, "a record of the event dataset `{dataset}` lacks its time field `{field}`")
            }
        }
    }
}

impl std::error::Error for Mismatch {}

fn check_word(declared: &ValueDecl, word: &Ident) -> bool {
    declared.words.contains(word)
}

/// Checks a collector output against a declaration and names the first mismatch.
pub fn check(output: &CollectorOutput, declaration: &Declaration) -> Result<(), Mismatch> {
    for entity in &output.entities {
        match declaration.coverage.get(&entity.kind) {
            None => return Err(Mismatch::UndeclaredCoverage { entity_type: entity.kind }),
            Some(declared) if *declared != entity.coverage => {
                return Err(Mismatch::CoverageDiffers {
                    entity_type: entity.kind,
                    declared: *declared,
                    found: entity.coverage,
                });
            }
            Some(_) => {}
        }
        // A measure or a state listed as not provided must be declared too.
        for path in &entity.not_provided {
            if let Some(measure) = path.strip_prefix("measures.")
                && !declaration.measures.keys().any(|n| n.as_str() == measure)
            {
                return Err(Mismatch::UndeclaredMeasure { name: measure.to_owned() });
            }
            if let Some(state) = path.strip_prefix("states.")
                && !declaration.states.keys().any(|n| n.as_str() == state)
            {
                return Err(Mismatch::UndeclaredState { name: state.to_owned() });
            }
        }
        for measure in &entity.measures {
            let name = measure.name.to_string();
            match declaration.measures.get(&measure.name) {
                None => return Err(Mismatch::UndeclaredMeasure { name }),
                Some(unit) if *unit != measure.unit => {
                    return Err(Mismatch::MeasureUnitDiffers {
                        name,
                        declared: *unit,
                        found: measure.unit,
                    });
                }
                Some(_) => {}
            }
        }
        for state in &entity.states {
            let name = state.name.to_string();
            let Some(declared) = declaration.states.get(&state.name) else {
                return Err(Mismatch::UndeclaredState { name });
            };
            if declared.kind != state.value.kind() {
                return Err(Mismatch::StateTypeDiffers {
                    name,
                    declared: declared.kind,
                    found: state.value.kind(),
                });
            }
            if let TypedValue::Word(word) = &state.value
                && !check_word(declared, word)
            {
                return Err(Mismatch::UndeclaredStateWord { name, word: word.to_string() });
            }
        }
        for record in &entity.records {
            let dataset = record.dataset.to_string();
            let Some(fields) = declaration.datasets.get(&record.dataset) else {
                return Err(Mismatch::UndeclaredDataset { name: dataset });
            };
            if let Some(marker) = declaration.events.get(&record.dataset)
                && !record.fields.contains_key(&marker.time)
            {
                return Err(Mismatch::EventWithoutTime { dataset, field: marker.time.to_string() });
            }
            for (field_name, value) in &record.fields {
                let field = field_name.to_string();
                let Some(declared) = fields.get(field_name) else {
                    return Err(Mismatch::UndeclaredField { dataset, field });
                };
                if declared.kind != value.kind() {
                    return Err(Mismatch::FieldTypeDiffers {
                        dataset,
                        field,
                        declared: declared.kind,
                        found: value.kind(),
                    });
                }
                match value {
                    TypedValue::Word(word) if !check_word(declared, word) => {
                        return Err(Mismatch::UndeclaredFieldWord {
                            dataset,
                            field,
                            word: word.to_string(),
                        });
                    }
                    TypedValue::Quantity { unit, .. } if declared.unit != Some(*unit) => {
                        return Err(Mismatch::FieldUnitDiffers {
                            dataset,
                            field,
                            declared: declared.unit.unwrap_or(Unit::One),
                            found: *unit,
                        });
                    }
                    _ => {}
                }
            }
        }
        for item in &entity.software {
            if !declaration.software_levels.contains(&item.level) {
                return Err(Mismatch::UndeclaredSoftwareLevel { level: item.level });
            }
        }
    }
    for link in &output.links {
        if !declaration.link_types.contains(&link.kind) {
            return Err(Mismatch::UndeclaredLinkType { name: link.kind.to_string() });
        }
    }
    Ok(())
}
