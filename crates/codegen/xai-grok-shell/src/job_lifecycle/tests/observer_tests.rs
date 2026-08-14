//! Tests for the CROC-025 lifecycle observer stream.
//!
//! Observers are registered on a `reopen()`ed service (registration takes
//! `&mut self`, so it happens before the service is shared). Every test
//! uses scripted in-process observers; the delivery test needs a real git
//! repo and is `#[serial]` with a private `GROK_HOME`, like the delivery
//! tests.

use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex};

use serial_test::serial;
use xai_grok_config::croc_project_registry::{
    AddProjectRequest, ProjectRegistry, ProjectRisk,
};
use xai_grok_test_support::EnvGuard;

use crate::croc::job_lifecycle::artifacts::ArtifactKind;
use crate::croc::job_lifecycle::findings::{
    Finding, FindingAction, FindingCategory, FindingSeverity, FindingStatus, GateOutcome,
    GateResult,
};
use crate::croc::job_lifecycle::observer::{LifecycleEvent, LifecycleObserver};
use crate::croc::job_lifecycle::repair_loop::RepairLoopConfig;
use crate::croc::job_lifecycle::ship_report::{SHIP_REPORT_SCHEMA_VERSION, ShipReport};
use crate::croc::job_lifecycle::tests::TestEnv;
use crate::croc::job_lifecycle::JobId;

/// Records every event it receives, for assertions.
#[derive(Debug, Default)]
struct RecordingObserver {
    events: Mutex<Vec<LifecycleEvent>>,
}

impl RecordingObserver {
    fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    fn events(&self) -> Vec<LifecycleEvent> {
        self.events.lock().unwrap().clone()
    }
}

impl LifecycleObserver for RecordingObserver {
    fn on_event(&self, event: &LifecycleEvent) {
        self.events.lock().unwrap().push(event.clone());
    }
}

/// Always panics; must never break the job or the other observers.
struct PanickingObserver;

impl LifecycleObserver for PanickingObserver {
    fn on_event(&self, _event: &LifecycleEvent) {
        panic!("observer boom");
    }
}

fn count(events: &[LifecycleEvent], predicate: impl Fn(&LifecycleEvent) -> bool) -> usize {
    events.iter().filter(|event| predicate(event)).count()
}

fn sample_report() -> ShipReport {
    ShipReport {
        schema_version: SHIP_REPORT_SCHEMA_VERSION,
        outcome: "delivered".to_string(),
        behavior_change: "seed updated".to_string(),
        verification: "git show".to_string(),
        risk: "low".to_string(),
        findings: "none".to_string(),
        unresolved_items: "none".to_string(),
        delivery_pointer: "main".to_string(),
    }
}

fn auto_fix_finding() -> Finding {
    Finding {
        id: "F-1".to_string(),
        severity: FindingSeverity::Medium,
        action: FindingAction::AutoFix,
        category: FindingCategory::Correctness,
        description: "seed is wrong".to_string(),
        evidence: "git show".to_string(),
        affected_location: None,
        violated_criterion: None,
        permitted_repair_scope: vec!["src/".to_string()],
        status: FindingStatus::Open,
    }
}

fn gate_result(gate_name: &str, outcome: GateOutcome, findings: Vec<Finding>) -> GateResult {
    GateResult {
        gate_name: gate_name.to_string(),
        outcome,
        findings,
        evaluator_version: "croc-test-0.1.0".to_string(),
        evaluated_at_ms: 1_700_000_000_000,
    }
}

#[test]
fn job_started_emitted_on_start() {
    let env = TestEnv::enabled();
    let mut service = env.reopen();
    let observer = RecordingObserver::new();
    service.register_observer(observer.clone());

    let started = service
        .start(&env.user(), "observer:start:1", "observer job", "observe me", serde_json::json!({}))
        .unwrap();

    let events = observer.events();
    assert_eq!(count(&events, |e| matches!(e, LifecycleEvent::JobStarted { .. })), 1);
    match &events[0] {
        LifecycleEvent::JobStarted { job_id, name, intent } => {
            assert_eq!(*job_id, started.job_id);
            assert_eq!(name, "observer job");
            assert_eq!(intent, "observe me");
        }
        other => panic!("expected JobStarted, got {other:?}"),
    }
}

#[test]
fn transitions_emit_and_idempotent_retries_do_not_reemit() {
    let env = TestEnv::enabled();
    let mut service = env.reopen();
    let observer = RecordingObserver::new();
    service.register_observer(observer.clone());

    let job_id = service
        .start(&env.user(), "observer:start:2", "t", "i", serde_json::json!({}))
        .unwrap()
        .job_id;
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    service
        .pause(&job_id, &env.user(), "observer:pause:1", epoch, "waiting")
        .unwrap();
    // Idempotent retry of the same pause: the store dedups and the observer
    // stream must not re-emit.
    service
        .pause(&job_id, &env.user(), "observer:pause:1", epoch, "waiting")
        .unwrap();
    service
        .resume(&job_id, &env.user(), "observer:resume:1", epoch)
        .unwrap();
    service
        .cancel(&job_id, &env.user(), "observer:cancel:1", epoch, "done")
        .unwrap();

    let events = observer.events();
    assert_eq!(count(&events, |e| matches!(e, LifecycleEvent::JobPaused { .. })), 1);
    assert_eq!(count(&events, |e| matches!(e, LifecycleEvent::JobResumed { .. })), 1);
    assert_eq!(
        count(&events, |e| matches!(e, LifecycleEvent::JobCancelled { .. })),
        1
    );
    match events
        .iter()
        .find(|e| matches!(e, LifecycleEvent::JobPaused { .. }))
        .unwrap()
    {
        LifecycleEvent::JobPaused { reason, .. } => assert_eq!(reason, "waiting"),
        other => panic!("expected JobPaused, got {other:?}"),
    }
}

#[test]
fn job_succeeded_emitted_on_complete() {
    let env = TestEnv::enabled();
    let mut service = env.reopen();
    let observer = RecordingObserver::new();
    service.register_observer(observer.clone());

    let job_id = service
        .start(&env.user(), "observer:start:3", "t", "i", serde_json::json!({}))
        .unwrap()
        .job_id;
    service.complete(&job_id, &env.user(), &sample_report()).unwrap();

    let events = observer.events();
    assert_eq!(
        count(&events, |e| matches!(e, LifecycleEvent::JobSucceeded { .. })),
        1
    );
    assert!(matches!(
        events.last().unwrap(),
        LifecycleEvent::JobSucceeded { job_id: seen } if *seen == job_id
    ));
}

#[test]
fn job_failed_emitted_on_fail() {
    let env = TestEnv::enabled();
    let mut service = env.reopen();
    let observer = RecordingObserver::new();
    service.register_observer(observer.clone());

    let job_id = service
        .start(&env.user(), "observer:start:4", "t", "i", serde_json::json!({}))
        .unwrap()
        .job_id;
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    service
        .fail(&job_id, &env.user(), "observer:fail:1", epoch, "boom", Some(1))
        .unwrap();

    let events = observer.events();
    match events.last().unwrap() {
        LifecycleEvent::JobFailed { job_id: seen, error } => {
            assert_eq!(*seen, job_id);
            assert_eq!(error, "boom");
        }
        other => panic!("expected JobFailed, got {other:?}"),
    }
}

#[test]
fn panicking_observer_does_not_crash_service() {
    let env = TestEnv::enabled();
    let mut service = env.reopen();
    let recording = RecordingObserver::new();
    service.register_observer(Arc::new(PanickingObserver));
    service.register_observer(recording.clone());

    let job_id = service
        .start(&env.user(), "observer:start:5", "t", "i", serde_json::json!({}))
        .unwrap()
        .job_id;
    service.complete(&job_id, &env.user(), &sample_report()).unwrap();

    // The panicking observer was skipped; the recording observer and the
    // job transition both survived.
    let events = recording.events();
    assert_eq!(count(&events, |e| matches!(e, LifecycleEvent::JobStarted { .. })), 1);
    assert_eq!(
        count(&events, |e| matches!(e, LifecycleEvent::JobSucceeded { .. })),
        1
    );
    assert_eq!(service.current(&job_id).unwrap().state, crate::croc::job_lifecycle::JobState::Succeeded);
}

#[test]
fn no_observers_job_completes_normally() {
    let env = TestEnv::enabled();
    let service = env.reopen(); // no observers registered
    let job_id = service
        .start(&env.user(), "observer:start:6", "t", "i", serde_json::json!({}))
        .unwrap()
        .job_id;
    let completed = service.complete(&job_id, &env.user(), &sample_report()).unwrap();
    assert_eq!(
        completed.state,
        crate::croc::job_lifecycle::JobState::Succeeded
    );
}

#[test]
fn multiple_observers_all_receive_the_same_event() {
    let env = TestEnv::enabled();
    let mut service = env.reopen();
    let first = RecordingObserver::new();
    let second = RecordingObserver::new();
    service.register_observer(first.clone());
    service.register_observer(second.clone());

    service
        .start(&env.user(), "observer:start:7", "t", "i", serde_json::json!({}))
        .unwrap();

    assert_eq!(first.events(), second.events());
    assert_eq!(first.events().len(), 1);
}

#[test]
fn events_round_trip_through_json_and_deny_unknown_fields() {
    let job_id: JobId = "01800000-0000-7000-8000-000000000000".parse().unwrap();
    let events = vec![
        LifecycleEvent::JobStarted {
            job_id,
            name: "n".to_string(),
            intent: "i".to_string(),
        },
        LifecycleEvent::JobPaused {
            job_id,
            reason: "r".to_string(),
        },
        LifecycleEvent::JobResumed { job_id },
        LifecycleEvent::JobCancelled {
            job_id,
            reason: "r".to_string(),
        },
        LifecycleEvent::GateEvaluated {
            job_id,
            gate_name: "tests".to_string(),
            outcome: "pass".to_string(),
        },
        LifecycleEvent::RepairAttempted {
            job_id,
            attempt: 2,
            outcome: "retry".to_string(),
        },
        LifecycleEvent::DeliveryProgress {
            job_id,
            stage: "committed".to_string(),
            commit_sha: Some("abc123".to_string()),
        },
        LifecycleEvent::JobSucceeded { job_id },
        LifecycleEvent::JobFailed {
            job_id,
            error: "boom".to_string(),
        },
    ];
    for event in events {
        let json = serde_json::to_string(&event).unwrap();
        let restored: LifecycleEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(restored, event, "round trip for {json}");
        // The type tag is the stable snake_case wire name. Not every event
        // is a job event (gate_evaluated, delivery_progress,
        // repair_attempted), so the tag is asserted present rather than
        // job-prefixed; the round-trip equality above already proves the
        // tag maps to the right variant.
        assert!(json.contains("\"type\":\""));
    }

    // Unknown fields are denied.
    let error: serde_json::Error = serde_json::from_str::<LifecycleEvent>(
        r#"{"type":"job_paused","job_id":"01800000-0000-7000-8000-000000000000","reason":"r","surprise":1}"#,
    )
    .unwrap_err();
    assert!(
        error.to_string().contains("unknown field"),
        "expected unknown-field rejection, got {error}"
    );
}

#[test]
fn gate_evaluated_emitted_on_record_gate_result() {
    let env = TestEnv::enabled();
    let mut service = env.reopen();
    let observer = RecordingObserver::new();
    service.register_observer(observer.clone());

    let job_id = service
        .start(&env.user(), "observer:start:8", "t", "i", serde_json::json!({}))
        .unwrap()
        .job_id;
    service
        .record_gate_result(&job_id, &gate_result("tests", GateOutcome::Pass, vec![]))
        .unwrap();
    service
        .record_gate_result(
            &job_id,
            &gate_result("tests", GateOutcome::Fail("provider outage".to_string()), vec![Finding {
                id: "F-1".to_string(),
                severity: FindingSeverity::High,
                action: FindingAction::NoOp,
                category: FindingCategory::Correctness,
                description: "gate failed".to_string(),
                evidence: "logs".to_string(),
                affected_location: None,
                violated_criterion: None,
                permitted_repair_scope: vec![],
                status: FindingStatus::Open,
            }]),
        )
        .unwrap();

    let events = observer.events();
    let evaluated: Vec<&LifecycleEvent> = events
        .iter()
        .filter(|e| matches!(e, LifecycleEvent::GateEvaluated { .. }))
        .collect();
    assert_eq!(evaluated.len(), 2);
    match evaluated[0] {
        LifecycleEvent::GateEvaluated { gate_name, outcome, .. } => {
            assert_eq!(gate_name, "tests");
            assert_eq!(outcome, "pass");
        }
        other => panic!("expected GateEvaluated, got {other:?}"),
    }
    match evaluated[1] {
        LifecycleEvent::GateEvaluated { outcome, .. } => assert_eq!(outcome, "fail"),
        other => panic!("expected GateEvaluated, got {other:?}"),
    }

    // An invalid result fails closed: no write, no event.
    let before = observer.events().len();
    let malformed = gate_result(
        "tests",
        GateOutcome::AskUser(vec![auto_fix_finding()]), // ask_user carrying auto_fix
        vec![],
    );
    assert!(service.record_gate_result(&job_id, &malformed).is_err());
    assert_eq!(observer.events().len(), before);
}

#[test]
fn repair_attempted_and_rerun_gate_events_emitted() {
    let env = TestEnv::enabled();
    let mut service = env.reopen();
    let observer = RecordingObserver::new();
    service.register_observer(observer.clone());

    let job_id = service
        .start(&env.user(), "observer:start:9", "t", "i", serde_json::json!({}))
        .unwrap()
        .job_id;
    let f1 = auto_fix_finding();
    let initial = gate_result("tests", GateOutcome::AutoFix(vec![f1.clone()]), vec![f1]);
    service.record_gate_result(&job_id, &initial).unwrap();

    let rerun = gate_result("tests", GateOutcome::Pass, vec![]);
    let result = service
        .run_repair_loop(&job_id, &RepairLoopConfig::default(), |_| {
            Ok((vec!["src/lib.rs".to_string()], rerun.clone()))
        })
        .unwrap();

    assert!(matches!(
        result,
        crate::croc::job_lifecycle::repair_loop::RepairLoopResult::Repaired {
            outcome: crate::croc::job_lifecycle::repair_loop::RepairOutcome::Fixed,
            ..
        }
    ));
    let events = observer.events();
    // GateEvaluated for the initial result, GateEvaluated for the rerun
    // (persisted through the same seam), and the attempt itself.
    assert_eq!(count(&events, |e| matches!(e, LifecycleEvent::GateEvaluated { .. })), 2);
    let attempted: Vec<&LifecycleEvent> = events
        .iter()
        .filter(|e| matches!(e, LifecycleEvent::RepairAttempted { .. }))
        .collect();
    assert_eq!(attempted.len(), 1);
    match attempted[0] {
        LifecycleEvent::RepairAttempted { attempt, outcome, .. } => {
            assert_eq!(*attempt, 1);
            assert_eq!(outcome, "fixed");
        }
        other => panic!("expected RepairAttempted, got {other:?}"),
    }
}

/// Delivery emits a DeliveryProgress event per side-effect boundary, in
/// state-machine order. Requires a real delivery (git + worktree), so it
/// follows the delivery-test conventions: serialized with a private
/// `GROK_HOME`.
#[test]
#[serial]
fn delivery_progress_events_emitted_during_delivery() {
    let env = TestEnv::enabled();
    let _grok_home = EnvGuard::set("GROK_HOME", env._dir.path().join("grok-home"));
    let mut service = env.reopen();
    let observer = RecordingObserver::new();
    service.register_observer(observer.clone());

    // Minimal registered project with one committed file.
    let repo = env.work_dir().join("project");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(&repo)
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };
    git(&["init"]);
    git(&["config", "user.email", "test@croc.local"]);
    git(&["config", "user.name", "Croc Test"]);
    git(&["config", "commit.gpgsign", "false"]);
    std::fs::write(repo.join("README.md"), "# Test project\n").unwrap();
    git(&["add", "README.md"]);
    git(&["commit", "-m", "initial commit"]);
    ProjectRegistry::new(env.config.clone())
        .add(AddProjectRequest {
            id: "obs-proj".parse().unwrap(),
            path: repo.clone(),
            default_branch: None,
            risk: ProjectRisk::Low,
        })
        .unwrap();

    let job_id = service
        .start(&env.user(), "observer:start:10", "t", "i", serde_json::json!({}))
        .unwrap()
        .job_id;
    service
        .write_artifact(
            &job_id,
            ArtifactKind::Diff,
            "diff --git a/README.md b/README.md\n\
             --- a/README.md\n\
             +++ b/README.md\n\
             @@ -1 +1 @@\n\
             -# Test project\n\
             +# Test project (patched)\n",
        )
        .unwrap();
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    service
        .deliver(&job_id, &env.user(), "observer:deliver:1", epoch, "obs-proj")
        .expect("delivery must succeed");

    let events = observer.events();
    let stages: Vec<&str> = events
        .iter()
        .filter_map(|event| match event {
            LifecycleEvent::DeliveryProgress { stage, .. } => Some(stage.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        stages,
        ["worktree_created", "branch_created", "staged", "committed"],
        "each delivery boundary must notify observers in order"
    );
}
