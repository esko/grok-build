//! Tests for the transition view: the domain mapping must agree with the
//! store's real behavior for every (state, transition) pair.

use crate::croc::job_lifecycle::events::Payload;
use crate::croc::job_lifecycle::types::{
    ALL_JOB_STATES, ALL_JOB_TRANSITIONS, AppendOutcome, JobTransition, is_active_state,
    is_suspended_state, is_terminal_state, state_name, transition_accepted,
};
use xai_grok_config::croc_job_store::{
    Actor, ActorKind, CrocJobPaths, JobEventType, JobId, JobState, JobStore,
};

fn actor() -> Actor {
    Actor {
        kind: ActorKind::Coordinator,
        id: "types-test".to_string(),
    }
}

#[test]
fn transition_maps_onto_store_event_types() {
    assert_eq!(
        JobTransition::Start.store_event_type(),
        JobEventType::JobStarted
    );
    assert_eq!(
        JobTransition::Pause.store_event_type(),
        JobEventType::JobPaused
    );
    assert_eq!(
        JobTransition::Resume.store_event_type(),
        JobEventType::JobResumed
    );
    assert_eq!(
        JobTransition::Cancel.store_event_type(),
        JobEventType::JobCancelled
    );
    assert_eq!(
        JobTransition::Succeed.store_event_type(),
        JobEventType::JobSucceeded
    );
    assert_eq!(
        JobTransition::Fail.store_event_type(),
        JobEventType::JobFailed
    );
    assert_eq!(
        JobTransition::AcquireOwnership.store_event_type(),
        JobEventType::OwnershipAcquired
    );
}

#[test]
fn state_views_classify_states() {
    for state in ALL_JOB_STATES {
        assert_eq!(
            is_terminal_state(state),
            matches!(
                state,
                JobState::Cancelled | JobState::Succeeded | JobState::Failed
            )
        );
        assert_eq!(is_active_state(state), state == JobState::Running);
        assert_eq!(
            is_suspended_state(state),
            matches!(state, JobState::Created | JobState::Paused)
        );
    }
}

#[test]
fn state_names_match_store_serialization() {
    assert_eq!(state_name(JobState::Created), "created");
    assert_eq!(state_name(JobState::Running), "running");
    assert_eq!(state_name(JobState::Paused), "paused");
    assert_eq!(state_name(JobState::Cancelled), "cancelled");
    assert_eq!(state_name(JobState::Succeeded), "succeeded");
    assert_eq!(state_name(JobState::Failed), "failed");
}

/// Appends an event that must succeed, moving the job one step through its
/// history toward `target`.
fn append_ok(store: &JobStore, job_id: JobId, event: JobEventType) {
    let (_, materialized) = store.replay(&job_id).unwrap();
    let outcome = store
        .append(
            &job_id,
            event,
            &actor(),
            &format!("reach:{job_id}:{event:?}"),
            materialized.owner_epoch,
            Payload::new(),
        )
        .unwrap();
    assert!(
        matches!(outcome, AppendOutcome::Appended(_)),
        "expected Appended for {event:?}"
    );
}

/// Walks a fresh job from `Created` into `target` using only store-legal
/// transitions.
fn reach_state(store: &JobStore, job_id: JobId, target: JobState) {
    match target {
        JobState::Created => {}
        JobState::Running => append_ok(store, job_id, JobEventType::JobStarted),
        JobState::Paused => {
            append_ok(store, job_id, JobEventType::JobStarted);
            append_ok(store, job_id, JobEventType::JobPaused);
        }
        JobState::Cancelled => append_ok(store, job_id, JobEventType::JobCancelled),
        JobState::Succeeded => {
            append_ok(store, job_id, JobEventType::JobStarted);
            append_ok(store, job_id, JobEventType::JobSucceeded);
        }
        JobState::Failed => {
            append_ok(store, job_id, JobEventType::JobStarted);
            append_ok(store, job_id, JobEventType::JobFailed);
        }
    }
}

/// The core invariant: `transition_accepted` is a correct view of the
/// store's materialize transition table. Each pair uses a fresh job so the
/// prior history is exactly `state`.
#[test]
fn transition_view_agrees_with_store() {
    for state in ALL_JOB_STATES {
        for transition in ALL_JOB_TRANSITIONS {
            let dir = tempfile::tempdir().unwrap();
            let store = JobStore::new(CrocJobPaths::new(dir.path().to_path_buf()));
            let (job_id, _) = store.create(&actor(), "create").unwrap();
            reach_state(&store, job_id, state);
            let expected = transition_accepted(state, transition);
            let (_, materialized) = store.replay(&job_id).unwrap();
            let outcome = store.append(
                &job_id,
                transition.store_event_type(),
                &actor(),
                &format!("check:{state:?}:{transition:?}"),
                materialized.owner_epoch,
                Payload::new(),
            );
            let observed = outcome.is_ok();
            assert_eq!(
                observed, expected,
                "state={state:?} transition={transition:?}"
            );
        }
    }
}
