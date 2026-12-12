//! Portulan stream receiver: an executor next to the core that listens for pushed
//! messages and hands them over undecoded (ADR 0041, ADR 0042).
//!
//! It speaks the base wire profile of `docs/protocol/executor-base.md` (ADR 0036) on
//! stdin and stdout and adds the `streams` capability of
//! `docs/protocol/executor-streams.md`. The crate is a library so that its tests can use
//! the strict JSON parser and the sender check; the executor is the binary
//! `portulan-executor-stream`.

pub mod audit;
pub mod framing;
pub mod json;
pub mod pattern;
pub mod policy;
pub mod receiver;
pub mod session;
pub mod steps;
pub mod text;
pub mod util;
