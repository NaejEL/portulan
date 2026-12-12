//! Portulan http executor: HTTP API collections next to the core (ADR 0023).
//!
//! It speaks the base wire profile of `docs/protocol/executor-base.md` (ADR 0036) on
//! stdin and stdout and adds the `http` capability of `docs/protocol/executor-http.md`.
//! The crate is a library so that its tests can use the strict JSON parser; the
//! executor is the binary `portulan-executor-http`.

pub mod audit;
pub mod client;
pub mod json;
pub mod pattern;
pub mod policy;
pub mod session;
pub mod sse;
pub mod steps;
pub mod text;
pub mod tls;
pub mod util;
