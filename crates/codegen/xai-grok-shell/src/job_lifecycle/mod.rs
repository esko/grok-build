//! Croc job lifecycle domain (CROC-022): commands, events, artifacts, ship
//! report renderer, coordinator tools, and CLI command stubs.
//!
//! Durable job truth lives in [`xai_grok_config::croc_job_store`] (CROC-021);
//! this layer never reimplements the event log, replay, idempotency, or
//! owner-epoch logic. Every entry point checks the `croc.jobs_core` gate
//! (CROC-020) and reads the same materialized state as the store, so the
//! CLI and the coordinator tools share one implementation and one schema.

pub mod artifacts;
pub mod cli_commands;
pub mod coordinator_tools;
pub mod events;
pub mod service;
pub mod ship_report;
pub mod types;

#[cfg(test)]
pub mod tests;

pub use artifacts::*;
pub use cli_commands::*;
pub use coordinator_tools::*;
pub use events::*;
pub use service::*;
pub use ship_report::*;
pub use types::*;
