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
pub mod capability_profile;
pub mod cli_commands;
pub mod coordinator_tools;
pub mod dedup;
pub mod delivery;
pub mod delivery_pr;
pub mod dispatcher;
pub mod doc_traceability;
pub mod evaluator_calibration;
pub mod evaluator_registry;
pub mod events;
pub mod headless;
pub mod hotspot;
pub mod migration;
pub mod integrator;
pub mod executor;
pub mod extension_surface;
pub mod findings;
pub mod observer;
pub mod population_policy;
pub mod program_queue;
pub mod project_policy;
pub mod prompt_fragments;
pub mod reduction;
pub mod release_checklist;
pub mod release_verify;
pub mod repair_loop;
pub mod resource_scheduler;
pub mod security;
pub mod service;
pub mod setup_diagnostics;
pub mod ship_report;
pub mod storage_lifecycle;
pub mod status_surface;
pub mod supervisor;
pub mod topology;
pub mod types;
pub mod unit_operations;

#[cfg(test)]
pub mod tests;

pub use approval_policy::*;
pub use artifacts::*;
pub use budget::*;
pub use capability_profile::*;
pub use cli_commands::*;
pub use coordinator_tools::*;
pub use dedup::*;
pub use delivery_pr::*;
pub use dispatcher::*;
pub use doc_traceability::*;
pub use evaluator_calibration::*;
pub use evaluator_registry::*;
pub use events::*;
pub use executor::*;
pub use extension_surface::*;
pub use findings::*;
pub use headless::*;
pub use hotspot::*;
pub use migration::*;
pub use integrator::*;
pub use observer::*;
pub use population_policy::*;
pub use program_queue::*;
pub use project_policy::*;
pub use prompt_fragments::*;
pub use reduction::*;
pub use release_checklist::*;
pub use release_verify::*;
pub use repair_loop::*;
pub use resource_scheduler::*;
// Security items are re-exported explicitly: `security::redact_secrets`
// (builtin-pattern redaction, CROC-056) would collide with
// `project_policy::redact_secrets` (policy-rule redaction, CROC-070) under
// a glob; reach it via the `security` module path.
pub use security::{
    API_KEY_PATTERN, AWS_ACCESS_KEY_PATTERN, AWS_SECRET_KEY_PATTERN, CredentialAudit,
    CredentialLeak, GITHUB_TOKEN_PATTERN, JWT_PATTERN, PRIVATE_KEY_PATTERN, SK_KEY_PATTERN,
    SecretPattern, ThreatModel, ThreatModelRisk, audit_artifacts, builtin_patterns,
    threat_model_check,
};
pub use service::*;
pub use setup_diagnostics::*;
pub use ship_report::*;
pub use storage_lifecycle::*;
pub use status_surface::*;
pub use supervisor::*;
pub use topology::*;
pub use types::*;
pub use unit_operations::*;
