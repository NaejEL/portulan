//! The tests of SPEC-policy-generation-and-enrolment: policies generated from manifests,
//! the touches report, activation, the pasted commands, the appliance enrolment, the API
//! and its published schema. Run as one test binary; the data is in `core/tests/enrolment/`.

mod api;
mod commands;
mod common;
mod docs;
mod generation;
mod listening;
mod targets;
