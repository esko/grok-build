//! Job lifecycle core types: the command→event mapping, a view of the
//! CROC-021 transition table, and the domain error type.
//!
//! The durable state machine lives in [`xai_grok_config::croc_job_store`]
//! (CROC-021). This module never reimplements the event log, replay,
//! idempotency, or owner-epoch logic; it maps domain transitions onto store
//! event types and exposes a *view* of the store's transition table that
//! `types_tests::transition_view_agrees_with_store` asserts agrees with the
//! store's real behavior.

use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::artifacts::ArtifactError;
use xai_grok_config::croc_project_registry::RegistryError;

// Re-exported so the CLI and coordinator tools consume one surface. The
// store types remain the durable authority; this module only widens the
// import path.
pub use xai_grok_config::croc_job_store::{
    Actor, ActorKind, AppendOutcome, CrocJobPaths, JobEvent, JobEventType, JobId, JobState,
    JobStore, JobStoreError, MaterializedJob,
};
pub use xai_grok_config::croc_project_registry::{CrocPaths, JobsCoreGate};

/// Every durable state the store can represent, for exhaustive iteration.
pub const ALL_JOB_STATES: [JobState; 6] = [
    JobState::Created,
    JobState::Running,
    JobState::Paused,
    JobState::Cancelled,
    JobState::Succeeded,
    JobState::Failed,
];

/// The domain transitions a caller can request. Each maps onto exactly one
/// store event type ([`JobEventType`]); the store remains the authority on
/// whether the transition is legal for the job's current state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobTransition {
    Start,
    Pause,
    Resume,
    Cancel,
    Succeed,
    Fail,
    AcquireOwnership,
}

impl JobTransition {
    /// The store event type this transition is recorded as.
    pub fn store_event_type(self) -> JobEventType {
        match self {
            JobTransition::Start => JobEventType::JobStarted,
            JobTransition::Pause => JobEventType::JobPaused,
            JobTransition::Resume => JobEventType::JobResumed,
            JobTransition::Cancel => JobEventType::JobCancelled,
            JobTransition::Succeed => JobEventType::JobSucceeded,
            JobTransition::Fail => JobEventType::JobFailed,
            JobTransition::AcquireOwnership => JobEventType::OwnershipAcquired,
        }
    }
}

/// Every domain transition, for exhaustive iteration in tests.
pub const ALL_JOB_TRANSITIONS: [JobTransition; 7] = [
    JobTransition::Start,
    JobTransition::Pause,
    JobTransition::Resume,
    JobTransition::Cancel,
    JobTransition::Succeed,
    JobTransition::Fail,
    JobTransition::AcquireOwnership,
];

/// Terminal states: a terminal job accepts no further events.
pub fn is_terminal_state(state: JobState) -> bool {
    matches!(
        state,
        JobState::Cancelled | JobState::Succeeded | JobState::Failed
    )
}

/// Active states: the job is executing work.
pub fn is_active_state(state: JobState) -> bool {
    matches!(state, JobState::Running)
}

/// Suspended states: the job is durable but not executing.
pub fn is_suspended_state(state: JobState) -> bool {
    matches!(state, JobState::Created | JobState::Paused)
}

/// Human/API-facing state name matching the store's serde
/// `rename_all = "snake_case"` serialization.
pub fn state_name(state: JobState) -> &'static str {
    match state {
        JobState::Created => "created",
        JobState::Running => "running",
        JobState::Paused => "paused",
        JobState::Cancelled => "cancelled",
        JobState::Succeeded => "succeeded",
        JobState::Failed => "failed",
    }
}

/// View of whether `transition` is accepted from `state`.
///
/// Mirrors `croc_job_store::materialize`'s transition table. The store is
/// the authority; `types_tests::transition_view_agrees_with_store` asserts
/// this view and the store agree for every (state, transition) pair, so a
/// store change that diverges from this view is caught by the suite.
pub fn transition_accepted(state: JobState, transition: JobTransition) -> bool {
    if is_terminal_state(state) {
        return false;
    }
    match (state, transition) {
        (JobState::Created, JobTransition::Start) => true,
        // A paused job may be restarted (JobStarted from Paused).
        (JobState::Paused, JobTransition::Start) => true,
        (JobState::Running, JobTransition::Pause) => true,
        (JobState::Paused, JobTransition::Resume) => true,
        (_, JobTransition::Cancel) => true,
        (JobState::Running, JobTransition::Succeed) => true,
        (JobState::Running, JobTransition::Fail) => true,
        (_, JobTransition::AcquireOwnership) => true,
        _ => false,
    }
}

/// Milliseconds since the Unix epoch, matching the job store's timestamp
/// convention (`recorded_at_ms`).
pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Domain error for the job lifecycle layer.
#[derive(Debug, thiserror::Error)]
pub enum JobLifecycleError {
    /// The `croc.jobs_core` gate (CROC-020) rejected the operation.
    #[error("Croc jobs core is disabled; set `croc.jobs_core = true` in Croc configuration")]
    JobsCoreDisabled,

    /// The underlying CROC-021 job store rejected the operation.
    #[error(transparent)]
    JobStore(#[from] JobStoreError),

    /// The CROC-020 registry/gate layer rejected the operation.
    #[error(transparent)]
    Registry(#[from] RegistryError),

    /// Artifact persistence failed.
    #[error(transparent)]
    Artifact(#[from] ArtifactError),

    /// A job exists but its history carries no start metadata.
    #[error(
        "job {job_id} has no start metadata; expected a JobStarted event carrying name and intent"
    )]
    MissingStartMetadata { job_id: JobId },

    /// Serialization failed while rendering a domain value.
    #[error("serialization error: {0}")]
    Serialize(String),

    /// I/O failure outside the store's own error vocabulary.
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}
