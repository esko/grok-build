//! CROC-025 lifecycle observers: a stable, typed, fire-and-forget event
//! stream for read-only consumers (Herdr and others).
//!
//! Every job lifecycle transition emits a [`LifecycleEvent`] to the
//! observers registered on [`JobLifecycleService`]. The events are
//! **transient**: the CROC-021 event log and the artifact store remain the
//! only durable records. Observer absence never affects job correctness
//! (with zero observers nothing is constructed or dispatched on the notify
//! path), and observer failure never affects it either — each observer runs
//! inside `catch_unwind`, so a panicking observer is logged and skipped
//! while the job transition proceeds.
//!
//! Registration happens at construction time (`register_observer` takes
//! `&mut self`); the transition methods only ever read the observer list.

use serde::{Deserialize, Serialize};
use xai_grok_config::croc_job_store::JobId;

use super::findings::GateOutcome;
use super::repair_loop::RepairOutcome;

/// A lifecycle observer that receives typed events. Observers are
/// registered on the service at construction time and called at each
/// transition point. `on_event` must not block for long: notifications are
/// synchronous and fire-and-forget.
pub trait LifecycleObserver: Send + Sync {
    fn on_event(&self, event: &LifecycleEvent);
}

/// A typed lifecycle event (CROC-025). The schema is stable for consumers:
/// every variant is tagged (`"type"`), fields are `deny_unknown_fields`,
/// and the vocabulary matches the job's durable lifecycle — the event is
/// emitted exactly when the corresponding store transition is applied.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum LifecycleEvent {
    /// The job moved to Running (emitted on the applied `JobStarted`
    /// transition, not on an idempotent retry).
    JobStarted {
        job_id: JobId,
        name: String,
        intent: String,
    },
    JobPaused {
        job_id: JobId,
        reason: String,
    },
    JobResumed {
        job_id: JobId,
    },
    JobCancelled {
        job_id: JobId,
        reason: String,
    },
    /// A gate result was persisted (the coordinator's seam is
    /// `JobLifecycleService::record_gate_result`; the repair loop persists
    /// reruns through the same seam). `outcome` is the stable wire name:
    /// `pass`, `auto_fix`, `ask_user`, `no_op`, or `fail`.
    GateEvaluated {
        job_id: JobId,
        gate_name: String,
        outcome: String,
    },
    /// A repair-loop attempt was recorded. `outcome` is the stable wire
    /// name: `fixed`, `retry`, `exhausted`, or `escalated`.
    RepairAttempted {
        job_id: JobId,
        attempt: usize,
        outcome: String,
    },
    /// A delivery side-effect boundary became durable-observable: stage is
    /// `worktree_created`, `branch_created`, `staged`, `committed`, or
    /// `failed`; `commit_sha` is present from the commit boundary on.
    DeliveryProgress {
        job_id: JobId,
        stage: String,
        commit_sha: Option<String>,
    },
    JobSucceeded {
        job_id: JobId,
    },
    JobFailed {
        job_id: JobId,
        error: String,
    },
}

/// Stable wire name of a gate outcome, matching the quality-gates doc
/// vocabulary.
pub fn gate_outcome_name(outcome: &GateOutcome) -> &'static str {
    match outcome {
        GateOutcome::Pass => "pass",
        GateOutcome::AutoFix(_) => "auto_fix",
        GateOutcome::AskUser(_) => "ask_user",
        GateOutcome::NoOp(_) => "no_op",
        GateOutcome::Fail(_) => "fail",
    }
}

/// Stable wire name of a repair outcome.
pub fn repair_outcome_name(outcome: RepairOutcome) -> &'static str {
    match outcome {
        RepairOutcome::Fixed => "fixed",
        RepairOutcome::Retry => "retry",
        RepairOutcome::Exhausted => "exhausted",
        RepairOutcome::Escalated => "escalated",
    }
}
