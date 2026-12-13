//! The module runtime (ADR 0004, ADR 0030, ADR 0031, ADR 0032): the manifest loader, the
//! declarative mappings, the bounded JavaScript engine and the module test runner. The
//! core knows no module and no name a module reports: a module declares them in its
//! manifest, and the loader checks names for form only.

pub mod codes;
mod copy;
pub mod engine;
pub mod generic;
pub mod loader;
pub mod manifest;
pub mod mapping;
pub mod run;
pub mod static_check;
pub mod testrunner;
mod yaml;

pub use codes::{Outcome, Refusal, RefusalCode};
pub use loader::{Entry, Module, Origin, Status, Summary, load_dir, load_roots};
pub use manifest::Manifest;
pub use run::{
    Answer, Call, Collected, CollectionRunner, Item, ParamValue, Parameters, Sample, SharedRunner,
    run_collection, run_collection_with_state,
};
pub use static_check::{Finding, static_check};
pub use testrunner::{ArrangedRunner, test_module};
