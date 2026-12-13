//! Tests of collection scheduling, source availability and storage in PostgreSQL
//! (SPEC-collection-scheduling-and-storage). They need a PostgreSQL server: see
//! `docs/collection-and-storage.md`, "Running the storage tests".

mod availability;
mod database;
mod docs;
mod endtoend;
mod events;
mod executor;
mod exposure;
mod fakes;
mod helpers;
mod merging;
mod scheduling;
mod server;
mod streams;
