//! Tests for the event payload vocabulary and event views.

use crate::croc::job_lifecycle::events::{
    JobMetadata, actor_kind_name, cancel_payload, event_summaries, event_type_name, fail_payload,
    metadata_from_events, pause_payload, resume_payload, start_payload, succeed_payload,
};
use serde_json::json;
use xai_grok_config::croc_job_store::{Actor, ActorKind, JobEvent, JobEventType, JobId};

fn job_id() -> JobId {
    "00000000-0000-7000-8000-000000000001".parse().unwrap()
}

fn event(
    event_type: JobEventType,
    payload: serde_json::Map<String, serde_json::Value>,
) -> JobEvent {
    JobEvent {
        schema_version: 1,
        job_id: job_id(),
        sequence: 1,
        recorded_at_ms: 1,
        event_type,
        actor: Actor {
            kind: ActorKind::User,
            id: "event-test".to_string(),
        },
        idempotency_key: "k".to_string(),
        owner_epoch: 1,
        payload,
        unknown: Default::default(),
    }
}

#[test]
fn start_payload_carries_metadata_fields() {
    let payload = start_payload("my job", "do the thing", json!({"budget": 5}));
    assert_eq!(payload.get("name"), Some(&json!("my job")));
    assert_eq!(payload.get("intent"), Some(&json!("do the thing")));
    assert_eq!(payload.get("parameters"), Some(&json!({"budget": 5})));
}

#[test]
fn pause_and_cancel_payloads_carry_reason() {
    assert_eq!(
        pause_payload("low quota").get("reason"),
        Some(&json!("low quota"))
    );
    assert_eq!(
        cancel_payload("no longer needed").get("reason"),
        Some(&json!("no longer needed"))
    );
}

#[test]
fn resume_payload_is_empty() {
    assert!(resume_payload().is_empty());
}

#[test]
fn succeed_and_fail_payloads_carry_results() {
    assert_eq!(
        succeed_payload("all green").get("result_summary"),
        Some(&json!("all green"))
    );
    let failed = fail_payload("boom", Some(3));
    assert_eq!(failed.get("error"), Some(&json!("boom")));
    assert_eq!(failed.get("exit_code"), Some(&json!(3)));
    assert!(fail_payload("boom", None).get("exit_code").is_none());
}

#[test]
fn metadata_from_events_reads_start_payload() {
    let events = vec![
        event(JobEventType::JobCreated, Default::default()),
        event(
            JobEventType::JobStarted,
            start_payload("n", "i", json!({"a": 1})),
        ),
    ];
    let metadata = metadata_from_events(&events).unwrap();
    assert_eq!(
        metadata,
        JobMetadata {
            name: "n".to_string(),
            intent: "i".to_string(),
            parameters: json!({"a": 1}),
        }
    );
}

#[test]
fn metadata_from_events_returns_none_without_start_payload() {
    let events = vec![event(JobEventType::JobCreated, Default::default())];
    assert!(metadata_from_events(&events).is_none());
}

#[test]
fn event_type_and_actor_kind_names_match_store_serialization() {
    assert_eq!(event_type_name(JobEventType::JobCreated), "job_created");
    assert_eq!(
        event_type_name(JobEventType::OwnershipAcquired),
        "ownership_acquired"
    );
    assert_eq!(
        event_type_name(JobEventType::DeliveryProgress),
        "delivery_progress"
    );
    assert_eq!(event_type_name(JobEventType::JobStarted), "job_started");
    assert_eq!(event_type_name(JobEventType::JobPaused), "job_paused");
    assert_eq!(event_type_name(JobEventType::JobResumed), "job_resumed");
    assert_eq!(event_type_name(JobEventType::JobCancelled), "job_cancelled");
    assert_eq!(event_type_name(JobEventType::JobSucceeded), "job_succeeded");
    assert_eq!(event_type_name(JobEventType::JobFailed), "job_failed");
    assert_eq!(actor_kind_name(ActorKind::Coordinator), "coordinator");
    assert_eq!(actor_kind_name(ActorKind::Worker), "worker");
    assert_eq!(actor_kind_name(ActorKind::User), "user");
    assert_eq!(actor_kind_name(ActorKind::System), "system");
}

#[test]
fn event_summaries_are_oldest_first() {
    let events = vec![
        event(JobEventType::JobCreated, Default::default()),
        event(
            JobEventType::JobStarted,
            start_payload("n", "i", json!(null)),
        ),
    ];
    let summaries = event_summaries(&events);
    assert_eq!(summaries.len(), 2);
    assert_eq!(summaries[0].event_type, "job_created");
    assert_eq!(summaries[1].event_type, "job_started");
    assert_eq!(summaries[0].sequence, 1);
    assert_eq!(summaries[1].actor_id, "event-test");
    assert_eq!(summaries[1].actor_kind, "user");
}
