//! Policy generation and enrolment (ADR 0008, ADR 0017, ADR 0025, ADR 0029, ADR 0035,
//! ADR 0037): the local policies generated from module manifests, the command the user
//! pastes on a target that runs an executor, the enrolment of an appliance read over
//! HTTP, the touches report shown before activation, and the opt-in beyond the default
//! method. The core knows no service: everything here comes from a manifest or from the
//! user (ADR 0002).
//!
//! The rules are in `docs/enrolment.md`; the published schema of the API is
//! `schemas/enrolment-api.schema.json`.

pub mod api;
pub mod command;
pub mod config;
pub mod error;
pub mod http_policy;
pub mod installs;
pub mod model;
pub mod report;
pub mod service;
pub mod shell_policy;
pub mod texts;

pub use command::{CommandSpec, enrolment_command};
pub use config::Config;
pub use error::{ApiError, Code};
pub use http_policy::{Appliance, HttpPolicy, http_policy};
pub use model::{
    FixedCatalog, HostKey, KeyPair, KeySource, MemoryStore, MemoryVault, ModuleCatalog, SshKeygen, State, Store,
    TargetKind, TargetRecord, Vault,
};
pub use service::Service;
pub use shell_policy::{ShellPolicy, shell_policy};
pub use texts::{HostKeyCheck, verify_host_key};
