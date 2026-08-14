//! Typed payload builders and event views for the CROC-021 job store.
//!
//! The store persists every event payload as a free-form
//! `serde_json::Map<String, Value>`. This module owns the *vocabulary* of
//! payload fields the lifecycle layer writes, so the CLI and coordinator
//! tools never hand-build maps and field names cannot drift.

use serde::{Deserialize, Serialize};
use xai_grok_config::croc_job_store::{ActorKind, JobEvent, JobEventType};

pub const FIELD_NAME: &str = "name";
pub const FIELD_INTENT: &str = "intent";
pub const FIELD_PARAMETERS: &str = "parameters";
pub const FIELD_REASON: &str = "reason";
pub const FIELD_RESULT_SUMMARY: &str = "result_summary";
pub const FIELD_ERROR: &str = "error";
pub const FIELD_EXIT_CODE: &str = "exit_code";
pub const FIELD_DELIVERY_STAGE: &str = "stage";
pub const FIELD_DELIVERY_BRANCH: &str = "branch";
pub const FIELD_DELIVERY_COMMIT_SHA: &str = "commit_sha";
pub const FIELD_DELIVERY_WORKTREE_PATH: &str = "worktree_path";

/// Event payload as persisted by the store.
pub type Payload = serde_json::Map<String, serde_json::Value>;

/// Payload for a `JobStarted` event: the job's start metadata.
pub fn start_payload(name: &str, intent: &str, parameters: serde_json::Value) -> Payload {
    let mut payload = Payload::new();
    payload.insert(
        FIELD_NAME.to_string(),
        serde_json::Value::String(name.to_string()),
    );
    payload.insert(
        FIELD_INTENT.to_string(),
        serde_json::Value::String(intent.to_string()),
    );
    payload.insert(FIELD_PARAMETERS.to_string(), parameters);
    payload
}

/// Payload for a `JobPaused` event.
pub fn pause_payload(reason: &str) -> Payload {
    let mut payload = Payload::new();
    payload.insert(
        FIELD_REASON.to_string(),
        serde_json::Value::String(reason.to_string()),
    );
    payload
}

/// Payload for a `JobResumed` event.
pub fn resume_payload() -> Payload {
    Payload::new()
}

/// Payload for a `JobCancelled` event.
pub fn cancel_payload(reason: &str) -> Payload {
    let mut payload = Payload::new();
    payload.insert(
        FIELD_REASON.to_string(),
        serde_json::Value::String(reason.to_string()),
    );
    payload
}

/// Payload for a `JobSucceeded` event.
pub fn succeed_payload(result_summary: &str) -> Payload {
    let mut payload = Payload::new();
    payload.insert(
        FIELD_RESULT_SUMMARY.to_string(),
        serde_json::Value::String(result_summary.to_string()),
    );
    payload
}

/// Payload for a `JobFailed` event.
pub fn fail_payload(error: &str, exit_code: Option<i32>) -> Payload {
    let mut payload = Payload::new();
    payload.insert(
        FIELD_ERROR.to_string(),
        serde_json::Value::String(error.to_string()),
    );
    if let Some(code) = exit_code {
        payload.insert(FIELD_EXIT_CODE.to_string(), serde_json::Value::from(code));
    }
    payload
}

/// Payload for a `DeliveryProgress` event (CROC-060): which state-machine
/// boundary was durably observed, plus the delivery facts known at that
/// boundary. `error` marks the `failed` escape. Field names are stable and
/// key-scanned by the store's credential-shape rejection like every other
/// payload.
pub fn delivery_progress_payload(
    stage: &str,
    branch: Option<&str>,
    commit_sha: Option<&str>,
    worktree_path: Option<&str>,
    error: Option<&str>,
) -> Payload {
    let mut payload = Payload::new();
    payload.insert(
        FIELD_DELIVERY_STAGE.to_string(),
        serde_json::Value::String(stage.to_string()),
    );
    for (field, value) in [
        (FIELD_DELIVERY_BRANCH, branch),
        (FIELD_DELIVERY_COMMIT_SHA, commit_sha),
        (FIELD_DELIVERY_WORKTREE_PATH, worktree_path),
        (FIELD_ERROR, error),
    ] {
        if let Some(value) = value {
            payload.insert(field.to_string(), serde_json::Value::String(value.to_string()));
        }
    }
    payload
}

/// Start metadata recorded in the `JobStarted` payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobMetadata {
    pub name: String,
    pub intent: String,
    pub parameters: serde_json::Value,
}

/// Reads start metadata from a job's event history. Returns `None` when no
/// `JobStarted` event carries the `name`/`intent` fields.
pub fn metadata_from_events(events: &[JobEvent]) -> Option<JobMetadata> {
    for event in events {
        if event.event_type != JobEventType::JobStarted {
            continue;
        }
        let name = event.payload.get(FIELD_NAME)?.as_str()?;
        let intent = event.payload.get(FIELD_INTENT)?.as_str()?;
        let parameters = event
            .payload
            .get(FIELD_PARAMETERS)
            .cloned()
            .unwrap_or(serde_json::Value::Null);
        return Some(JobMetadata {
            name: name.to_string(),
            intent: intent.to_string(),
            parameters,
        });
    }
    None
}

/// Machine-readable event type name, matching the store's serde
/// `rename_all = "snake_case"` serialization.
pub fn event_type_name(event_type: JobEventType) -> &'static str {
    match event_type {
        JobEventType::JobCreated => "job_created",
        JobEventType::OwnershipAcquired => "ownership_acquired",
        JobEventType::DeliveryProgress => "delivery_progress",
        JobEventType::JobStarted => "job_started",
        JobEventType::JobPaused => "job_paused",
        JobEventType::JobResumed => "job_resumed",
        JobEventType::JobCancelled => "job_cancelled",
        JobEventType::JobSucceeded => "job_succeeded",
        JobEventType::JobFailed => "job_failed",
    }
}

/// Machine-readable actor kind name, matching the store's serde
/// `rename_all = "snake_case"` serialization.
pub fn actor_kind_name(kind: ActorKind) -> &'static str {
    match kind {
        ActorKind::Coordinator => "coordinator",
        ActorKind::Worker => "worker",
        ActorKind::User => "user",
        ActorKind::System => "system",
    }
}

/// Compact, display-friendly event summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventSummary {
    pub sequence: u64,
    pub event_type: String,
    pub recorded_at_ms: u64,
    pub actor_kind: String,
    pub actor_id: String,
    pub idempotency_key: String,
    pub owner_epoch: u64,
}

impl EventSummary {
    pub fn from_event(event: &JobEvent) -> Self {
        Self {
            sequence: event.sequence,
            event_type: event_type_name(event.event_type).to_string(),
            recorded_at_ms: event.recorded_at_ms,
            actor_kind: actor_kind_name(event.actor.kind).to_string(),
            actor_id: event.actor.id.clone(),
            idempotency_key: event.idempotency_key.clone(),
            owner_epoch: event.owner_epoch,
        }
    }
}

/// Event summaries for an event history, oldest first.
pub fn event_summaries(events: &[JobEvent]) -> Vec<EventSummary> {
    events.iter().map(EventSummary::from_event).collect()
}
