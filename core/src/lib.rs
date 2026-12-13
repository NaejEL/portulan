//! Portulan core: the data model and the collector output contract.
//!
//! The core fixes the shape of what a collector emits and the few sets that an ADR
//! closes (entity types, coverage degrees, units, software levels, the state ranking).
//! It never fixes a measure name, a state name, a word, a dataset, a field or a link
//! type: those are declared by modules (ADR 0002, ADR 0005, ADR 0030).
//!
//! The core also schedules collections, keeps the availability of each source and stores
//! the results in PostgreSQL (ADR 0013): see `collect` and `store`.

pub mod auth;
pub mod availability;
pub mod clock;
pub mod collect;
pub mod datetime;
pub mod declaration;
pub mod display;
pub mod enrolment;
pub mod entity;
pub mod http;
pub mod module;
pub mod names;
pub mod output;
pub mod software;
pub mod store;
pub mod stream;
pub mod strict;
pub mod text;
pub mod unit;
pub mod value;

pub use datetime::{PartialDate, Timestamp};
pub use declaration::{Declaration, EventMarker, Mismatch, ValueDecl, check};
pub use display::{DisplayState, Severity, needs_attention, worst_of};
pub use entity::{
    Coverage, Entity, EntityType, Identifier, Measure, Record, State, Strength, strength_of,
};
pub use names::{Ident, Key, Name, NameError};
pub use output::{CollectorOutput, Link};
pub use software::{
    Installed, Latest, Maintenance, ProvidedDate, Series, Software, SoftwareLevel,
};
pub use strict::{from_str, to_string};
pub use text::{PlainText, Provenance, UntrustedText};
pub use unit::{Unit, to_canonical};
pub use value::{TypedValue, ValueKind};
