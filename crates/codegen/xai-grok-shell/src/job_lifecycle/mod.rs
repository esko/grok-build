//! Croc job lifecycle domain (CROC-022): commands, events, artifacts, ship
//! report renderer, coordinator tools, and CLI command stubs.
//!
//! Durable job truth lives in [`xai_grok_config::croc_job_store`] (CROC-021);
//! this layer never reimplements the event log, replay, idempotency, or
//! owner-epoch logic. Every entry point checks the `croc.jobs_core` gate
//! (CROC-020) and reads the same materialized state as the store, so the
//! CLI and the coordinator tools share one implementation and one schema.

pub mod approval_policy;
pub mod artifacts;
pub mod budget;
pub mod cli_commands;
pub mod coordinator_tools;
pub mod delivery;
pub mod delivery_pr;
pub mod evaluator_registry;
pub mod events;
pub mod executor;
pub mod findings;
pub mod observer;
pub mod repair_loop;
pub mod service;
pub mod ship_report;
pub mod topology;
pub mod types;

#[cfg(test)]
pub mod tests;

pub use approval_policy::*;
pub use artifacts::*;
pub use budget::*;
pub use cli_commands::*;
pub use coordinator_tools::*;
pub use delivery_pr::*;
pub use evaluator_registry::*;
pub use events::*;
pub use executor::*;
pub use findings::*;
pub use observer::*;
pub use service::*;
pub use ship_report::*;
pub use topology::*;
pub use types::*;
