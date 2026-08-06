//! End-to-end tests of the shared service against the real CROC-021 store:
//! lifecycle transitions, durability, idempotency, fencing, gating, and
//! artifact/steer persistence.

use super::TestEnv;
use crate::croc::job_lifecycle::artifacts::{
    Approval, ArtifactKind, ArtifactStore, IntentArtifact, read_steer_records,
};
use crate::croc::job_lifecycle::ship_report::{SHIP_REPORT_SCHEMA_VERSION, ShipReport};
use crate::croc::job_lifecycle::types::{JobLifecycleError, is_terminal_state};
use serde_json::json;
use xai_grok_config::croc_job_store::{JobId, JobState, JobStoreError};

fn sample_report() -> ShipReport {
    ShipReport {
        schema_version: SHIP_REPORT_SCHEMA_VERSION,
        outcome: "implemented the job lifecycle domain".to_string(),
        behavior_change: "croc job commands now record durable lifecycle transitions".to_string(),
        verification: "unit tests pass".to_string(),
        risk: "no supervisor yet; execution lands in a later issue".to_string(),
        findings: "none".to_string(),
        unresolved_items: "detached supervisor is a non-goal".to_string(),
        delivery_pointer: "branch fm/croc022-reasonix-core".to_string(),
    }
}

#[test]
fn full_lifecycle_start_pause_resume_cancel() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("lifecycle");

    let view = env.service.show(&job_id).unwrap();
    assert_eq!(view.state, JobState::Running);
    assert_eq!(view.metadata.as_ref().unwrap().name, "lifecycle");
    assert_eq!(view.event_count, 2);
    assert_eq!(view.events[0].event_type, "job_created");
    assert_eq!(view.events[1].event_type, "job_started");

    let epoch = view.owner_epoch;
    env.service
        .pause(&job_id, &env.user(), "pause:1", epoch, "low quota")
        .unwrap();
    assert_eq!(env.service.show(&job_id).unwrap().state, JobState::Paused);

    let epoch = env.service.current(&job_id).unwrap().owner_epoch;
    env.service
        .resume(&job_id, &env.user(), "resume:1", epoch)
        .unwrap();
    assert_eq!(env.service.show(&job_id).unwrap().state, JobState::Running);

    let epoch = env.service.current(&job_id).unwrap().owner_epoch;
    env.service
        .cancel(
            &job_id,
            &env.user(),
            "cancel:1",
            epoch,
            "accepted elsewhere",
        )
        .unwrap();
    let final_view = env.service.show(&job_id).unwrap();
    assert!(is_terminal_state(final_view.state));
    assert_eq!(final_view.state, JobState::Cancelled);
}

#[test]
fn durable_acceptance_precedes_success() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("durable");
    // A process-equivalent reopen must observe the same durable state.
    let reopened = env.reopen();
    let view = reopened.show(&job_id).unwrap();
    assert_eq!(view.state, JobState::Running);
    assert!(env.job_dir(&job_id).join("events.jsonl").is_file());
    assert!(env.job_dir(&job_id).join("job.json").is_file());
}

#[test]
fn show_reads_the_same_materialized_state_as_the_store() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("same-state");
    let view = env.service.show(&job_id).unwrap();
    let stored = env.service.current(&job_id).unwrap();
    assert_eq!(view.state, stored.state);
    assert_eq!(view.owner_epoch, stored.owner_epoch);
    assert_eq!(view.last_sequence, stored.last_sequence);
    assert_eq!(view.created_at_ms, stored.created_at_ms);
    assert_eq!(view.updated_at_ms, stored.updated_at_ms);
}

#[test]
fn duplicate_idempotency_key_is_already_applied() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("idempotent");
    let epoch = env.service.current(&job_id).unwrap().owner_epoch;
    env.service
        .pause(&job_id, &env.user(), "pause:dup", epoch, "reason one")
        .unwrap();
    let first_sequence = env.service.current(&job_id).unwrap().last_sequence;
    // Same key, different reason: the request is identical, so the store
    // returns the original sequence and writes nothing.
    env.service
        .pause(&job_id, &env.user(), "pause:dup", epoch, "reason two")
        .unwrap();
    let second_sequence = env.service.current(&job_id).unwrap().last_sequence;
    assert_eq!(first_sequence, second_sequence);
    let view = env.service.show(&job_id).unwrap();
    assert_eq!(view.event_count, 3); // created, started, paused — no fourth event
}

#[test]
fn stale_owner_epoch_is_rejected_then_acquire_bumps_it() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("fencing");
    let epoch_before = env.service.current(&job_id).unwrap().owner_epoch;

    let (epoch_after, _) = env
        .service
        .acquire_ownership(&job_id, &env.user(), "acquire:1")
        .unwrap();
    assert_eq!(epoch_after, epoch_before + 1);

    let error = env
        .service
        .pause(&job_id, &env.user(), "pause:stale", epoch_before, "stale")
        .unwrap_err();
    assert!(
        matches!(
            error,
            JobLifecycleError::JobStore(JobStoreError::StaleOwner { .. })
        ),
        "unexpected error: {error:?}"
    );

    env.service
        .pause(&job_id, &env.user(), "pause:current", epoch_after, "fresh")
        .unwrap();
    assert_eq!(env.service.show(&job_id).unwrap().state, JobState::Paused);
}

#[test]
fn invalid_transition_from_terminal_state_is_rejected() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("terminal");
    let epoch = env.service.current(&job_id).unwrap().owner_epoch;
    env.service
        .cancel(&job_id, &env.user(), "cancel:term", epoch, "done")
        .unwrap();

    let epoch = env.service.current(&job_id).unwrap().owner_epoch;
    let error = env
        .service
        .pause(
            &job_id,
            &env.user(),
            "pause:after-cancel",
            epoch,
            "too late",
        )
        .unwrap_err();
    assert!(
        matches!(
            error,
            JobLifecycleError::JobStore(JobStoreError::InvalidTransition { .. })
        ),
        "unexpected error: {error:?}"
    );
}

#[test]
fn succeed_and_fail_are_durable_transitions() {
    let env = TestEnv::enabled();
    let ok_job = env.start_job("succeeds");
    let epoch = env.service.current(&ok_job).unwrap().owner_epoch;
    env.service
        .succeed(&ok_job, &env.user(), "succeed:1", epoch, "all green")
        .unwrap();
    assert_eq!(
        env.service.show(&ok_job).unwrap().state,
        JobState::Succeeded
    );

    let fail_job = env.start_job("fails");
    let epoch = env.service.current(&fail_job).unwrap().owner_epoch;
    env.service
        .fail(&fail_job, &env.user(), "fail:1", epoch, "boom", Some(2))
        .unwrap();
    assert_eq!(env.service.show(&fail_job).unwrap().state, JobState::Failed);
}

#[test]
fn approve_and_steer_are_durable_across_reopen() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("steerable");

    let approval = env
        .service
        .approve(&job_id, "reviewer", "approved", "looks good")
        .unwrap();
    assert_eq!(approval.decision, "approved");
    env.service
        .steer(&job_id, &env.coordinator(), "retry with a smaller diff")
        .unwrap();
    env.service
        .steer(&job_id, &env.coordinator(), "then run the fixture")
        .unwrap();

    let reopened = env.reopen();
    let view = reopened.show(&job_id).unwrap();
    assert_eq!(view.approvals.len(), 1);
    assert_eq!(view.approvals[0].approver, "reviewer");
    assert_eq!(view.steer_count, 2);
    assert_eq!(
        view.last_steer.as_ref().unwrap().instruction,
        "then run the fixture"
    );
    assert_eq!(view.last_steer.as_ref().unwrap().sequence, 2);

    // The steer log is a plain JSONL file beside the event log.
    let records = read_steer_records(&env.job_dir(&job_id)).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].sequence, 1);
    assert_eq!(records[0].actor.id, "test-coordinator");

    // The approval artifact is addressable by kind.
    let store = ArtifactStore::new(env.job_dir(&job_id));
    let stored: Approval = store
        .read_json(ArtifactKind::Approval)
        .unwrap()
        .expect("approval artifact present");
    assert_eq!(stored.decision, "approved");
}

#[test]
fn publish_ship_report_writes_markdown_artifact() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("shipped");
    let rendered = env
        .service
        .publish_ship_report(&job_id, &sample_report())
        .unwrap();
    assert!(rendered.contains("## Outcome"));
    assert!(rendered.contains("Report schema version: 1"));

    let view = env.service.show(&job_id).unwrap();
    assert!(view.ship_report_present);
    let artifacts = env.service.artifacts(&job_id).unwrap();
    assert!(artifacts.iter().any(|a| a.kind == ArtifactKind::ShipReport));
    let ship_report = artifacts
        .iter()
        .find(|a| a.kind == ArtifactKind::ShipReport)
        .unwrap();
    assert_eq!(ship_report.file_name, "ship_report.md");
}

#[test]
fn write_artifact_round_trips_typed_and_raw() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("artifacts");
    env.service
        .write_artifact(&job_id, ArtifactKind::Diff, "diff --git a/x b/x\n")
        .unwrap();
    env.service
        .write_artifact_json(
            &job_id,
            ArtifactKind::Intent,
            &IntentArtifact {
                objective: "ship CROC-022".to_string(),
                acceptance_criteria: vec!["tests pass".to_string()],
                constraints: vec![],
                explicit_exclusions: vec![],
                decisions: vec![],
                open_questions: vec![],
            },
        )
        .unwrap();
    let artifacts = env.service.artifacts(&job_id).unwrap();
    assert_eq!(artifacts.len(), 2);
    let diff = artifacts
        .iter()
        .find(|a| a.kind == ArtifactKind::Diff)
        .unwrap();
    assert_eq!(diff.file_name, "diff.patch");
    assert!(diff.bytes > 0);
}

#[test]
fn list_reports_all_jobs() {
    let env = TestEnv::enabled();
    let first = env.start_job("first");
    let second = env.start_job("second");
    let jobs = env.service.list().unwrap();
    assert_eq!(jobs.len(), 2);
    assert!(jobs.iter().any(|j| j.job_id == first));
    assert!(jobs.iter().any(|j| j.job_id == second));
    assert!(jobs.iter().all(|j| j.state == JobState::Running));
}

#[test]
fn gate_disabled_rejects_every_operation() {
    let env = TestEnv::disabled();
    let job_id: JobId = "00000000-0000-7000-8000-000000000001".parse().unwrap();
    let user = env.user();

    assert!(matches!(
        env.service.start(&user, "k", "n", "i", json!(null)),
        Err(JobLifecycleError::JobsCoreDisabled)
    ));
    assert!(matches!(
        env.service.show(&job_id),
        Err(JobLifecycleError::JobsCoreDisabled)
    ));
    assert!(matches!(
        env.service.current(&job_id),
        Err(JobLifecycleError::JobsCoreDisabled)
    ));
    assert!(matches!(
        env.service.pause(&job_id, &user, "k", 1, "r"),
        Err(JobLifecycleError::JobsCoreDisabled)
    ));
    assert!(matches!(
        env.service.resume(&job_id, &user, "k", 1),
        Err(JobLifecycleError::JobsCoreDisabled)
    ));
    assert!(matches!(
        env.service.cancel(&job_id, &user, "k", 1, "r"),
        Err(JobLifecycleError::JobsCoreDisabled)
    ));
    assert!(matches!(
        env.service.artifacts(&job_id),
        Err(JobLifecycleError::JobsCoreDisabled)
    ));
    assert!(matches!(
        env.service.list(),
        Err(JobLifecycleError::JobsCoreDisabled)
    ));
    assert!(matches!(
        env.service.steer(&job_id, &user, "go"),
        Err(JobLifecycleError::JobsCoreDisabled)
    ));
    assert!(matches!(
        env.service.approve(&job_id, "reviewer", "approved", ""),
        Err(JobLifecycleError::JobsCoreDisabled)
    ));
}

#[test]
fn paths_with_spaces_work_end_to_end() {
    let env = TestEnv::enabled_with_spaces();
    let job_id = env.start_job("spaces");
    let view = env.service.show(&job_id).unwrap();
    assert_eq!(view.state, JobState::Running);
    let epoch = view.owner_epoch;
    env.service
        .pause(&job_id, &env.user(), "pause:spaces", epoch, "r")
        .unwrap();
    assert_eq!(env.service.show(&job_id).unwrap().state, JobState::Paused);
}
