//! Tests for the CROC-063 supervisor (foreground and detached modes).
//!
//! Every test injects a scripted [`SupervisorDriver`], so the pipeline is
//! deterministic: no provider calls, no real evaluator commands, no git.

use std::sync::{Arc, Mutex};

use crate::croc::job_lifecycle::findings::{
    Finding, FindingAction, FindingCategory, FindingSeverity, FindingStatus, GateOutcome,
    GateResult,
};
use crate::croc::job_lifecycle::supervisor::{
    Supervisor, SupervisorConfig, SupervisorDriver, SupervisorEvent, SupervisorMode,
};
use crate::croc::job_lifecycle::tests::TestEnv;
use crate::croc::job_lifecycle::{JobId, JobState};

/// A scripted driver replaying a FIFO queue of gate results and recording
/// every call it receives.
struct ScriptedDriver {
    results: Vec<GateResult>,
    fail_with: Option<String>,
    calls: Arc<Mutex<Vec<String>>>,
}

impl ScriptedDriver {
    fn new(results: Vec<GateResult>, calls: Arc<Mutex<Vec<String>>>) -> Self {
        Self {
            results,
            fail_with: None,
            calls,
        }
    }

    fn failing(error: &str, calls: Arc<Mutex<Vec<String>>>) -> Self {
        Self {
            results: Vec::new(),
            fail_with: Some(error.to_string()),
            calls,
        }
    }

    fn record(&self, call: &str) {
        self.calls.lock().unwrap().push(call.to_string());
    }
}

impl SupervisorDriver for ScriptedDriver {
    fn evaluate(&mut self, _job_id: &JobId) -> Result<GateResult, String> {
        self.record("evaluate");
        if let Some(error) = &self.fail_with {
            return Err(error.clone());
        }
        if self.results.is_empty() {
            return Err("evaluate called more times than scripted".to_string());
        }
        Ok(self.results.remove(0))
    }

    fn repair(&mut self, _job_id: &JobId, findings: &[Finding]) -> Result<Vec<String>, String> {
        self.record(&format!("repair({})", findings.len()));
        Ok(vec!["src/".to_string()])
    }

    fn deliver(&mut self, _job_id: &JobId) -> Result<(), String> {
        self.record("deliver");
        Ok(())
    }
}

fn finding(id: &str, action: FindingAction, severity: FindingSeverity) -> Finding {
    Finding {
        id: id.to_string(),
        severity,
        action,
        category: FindingCategory::Correctness,
        description: format!("finding {id}"),
        evidence: format!("evidence for {id}"),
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

fn pass_result(gate_name: &str) -> GateResult {
    gate_result(gate_name, GateOutcome::Pass, vec![])
}

/// A foreground supervisor with an approval pre-recorded runs the job to
/// completion in one tick: evaluate → pass → approval → deliver → succeed.
#[test]
fn foreground_supervisor_runs_job_to_completion() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("foreground-complete");
    env.service
        .approve(&job_id, "test-approver", "approve", "deliver it")
        .unwrap();

    let calls = Arc::new(Mutex::new(Vec::new()));
    let driver = ScriptedDriver::new(vec![pass_result("tests")], calls.clone());
    let mut supervisor =
        Supervisor::with_driver(env.reopen(), SupervisorMode::Foreground, Box::new(driver));
    supervisor.poll_interval = std::time::Duration::from_millis(1);
    supervisor.attach_job(job_id).unwrap();

    supervisor.run().unwrap();

    assert_eq!(
        env.service.current(&job_id).unwrap().state,
        JobState::Succeeded
    );
    assert_eq!(
        *calls.lock().unwrap(),
        vec!["evaluate".to_string(), "deliver".to_string()]
    );
}

/// A detached supervisor returns from `run()` immediately; the caller polls
/// `tick()` and each tick advances the pipeline one stage and journals its
/// events to the log file.
#[test]
fn detached_supervisor_tick_advances_state() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("detached-tick");
    let log_file = env._dir.path().join("supervisor.log");

    let calls = Arc::new(Mutex::new(Vec::new()));
    let driver = ScriptedDriver::new(vec![pass_result("tests")], calls.clone());
    let mut supervisor = Supervisor::with_driver(
        env.reopen(),
        SupervisorMode::Detached {
            log_file: log_file.clone(),
        },
        Box::new(driver),
    );
    supervisor.attach_job(job_id).unwrap();

    // Detached run() returns immediately without ticking.
    supervisor.run().unwrap();
    assert_eq!(
        env.service.current(&job_id).unwrap().state,
        JobState::Running
    );
    assert!(calls.lock().unwrap().is_empty());

    // The caller polls tick() on its own schedule: the first tick advances
    // evaluation (gate recorded) and stops at the approval gate.
    let first = supervisor.tick().unwrap();
    assert_eq!(first.len(), 2, "evaluation then approval gate, got {first:?}");
    let SupervisorEvent::JobProgress { message, .. } = &first[0] else {
        panic!("expected a progress event, got {first:?}");
    };
    assert_eq!(message, "gate 'tests' evaluated: pass");
    let SupervisorEvent::JobProgress { message, .. } = &first[1] else {
        panic!("expected an approval-gate progress event, got {first:?}");
    };
    assert_eq!(
        message,
        "approval required before delivery; job waiting for approval.json"
    );
    assert_eq!(
        env.service.current(&job_id).unwrap().state,
        JobState::Running
    );

    // The second tick (after approval) completes the job.
    env.service
        .approve(&job_id, "test-approver", "approve", "ok")
        .unwrap();
    let second = supervisor.tick().unwrap();
    assert_eq!(second, vec![SupervisorEvent::JobCompleted { job_id }]);
    assert_eq!(
        env.service.current(&job_id).unwrap().state,
        JobState::Succeeded
    );
    assert_eq!(
        *calls.lock().unwrap(),
        vec!["evaluate".to_string(), "deliver".to_string()]
    );

    // Every tick journaled its events to the detached log file.
    let log = std::fs::read_to_string(&log_file).unwrap();
    assert!(log.contains("gate 'tests' evaluated: pass"), "log: {log}");
    assert!(
        log.contains("approval required before delivery"),
        "log: {log}"
    );
    assert!(log.contains(" completed"), "log: {log}");
}

/// An evaluator dispatch failure fails the job toward human review and does
/// not take the supervisor down.
#[test]
fn supervisor_survives_evaluator_failure() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("evaluator-boom");

    let calls = Arc::new(Mutex::new(Vec::new()));
    let driver = ScriptedDriver::failing("boom", calls.clone());
    let mut supervisor =
        Supervisor::with_driver(env.reopen(), SupervisorMode::Foreground, Box::new(driver));
    supervisor.attach_job(job_id).unwrap();

    let events = supervisor.tick().unwrap();
    assert_eq!(
        events,
        vec![SupervisorEvent::JobFailed {
            job_id,
            error: "evaluator dispatch failed: boom".to_string(),
        }]
    );
    assert_eq!(
        env.service.current(&job_id).unwrap().state,
        JobState::Failed
    );

    // The supervisor keeps running; a second tick has nothing to do and the
    // driver is never called again.
    assert!(supervisor.tick().unwrap().is_empty());
    assert_eq!(calls.lock().unwrap().len(), 1, "evaluate ran exactly once");
}

/// A job failed by another actor between ticks is observed as a terminal
/// event with the durable error text; the supervisor survives.
#[test]
fn supervisor_survives_external_failure() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("external-fail");

    let calls = Arc::new(Mutex::new(Vec::new()));
    let driver = ScriptedDriver::new(vec![pass_result("tests")], calls.clone());
    let mut supervisor =
        Supervisor::with_driver(env.reopen(), SupervisorMode::Foreground, Box::new(driver));
    supervisor.attach_job(job_id).unwrap();

    // Another actor fails the job with the current (fenced) epoch.
    let epoch = env.service.current(&job_id).unwrap().owner_epoch;
    env.service
        .fail(
            &job_id,
            &env.user(),
            "test:external-fail",
            epoch,
            "human says stop",
            Some(2),
        )
        .unwrap();

    let events = supervisor.tick().unwrap();
    assert_eq!(
        events,
        vec![SupervisorEvent::JobFailed {
            job_id,
            error: "human says stop".to_string(),
        }]
    );
    assert_eq!(
        env.service.current(&job_id).unwrap().state,
        JobState::Failed
    );
    assert!(
        calls.lock().unwrap().is_empty(),
        "no dispatch after the job is terminal"
    );
}

/// Attach/detach control exactly which jobs are dispatched; detaching stops
/// dispatch immediately and re-attaching re-fences.
#[test]
fn attach_and_detach_control_dispatch() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("attach-detach");

    let calls = Arc::new(Mutex::new(Vec::new()));
    let driver = ScriptedDriver::new(vec![pass_result("tests")], calls.clone());
    let mut supervisor =
        Supervisor::with_driver(env.reopen(), SupervisorMode::Foreground, Box::new(driver));

    supervisor.attach_job(job_id).unwrap();
    supervisor.detach_job(job_id);

    // A detached job is never dispatched.
    assert!(supervisor.tick().unwrap().is_empty());
    assert!(calls.lock().unwrap().is_empty());
    assert_eq!(
        env.service.current(&job_id).unwrap().state,
        JobState::Running
    );

    // Detaching an unknown job is a no-op; re-attaching re-fences.
    supervisor.detach_job(job_id);
    supervisor.attach_job(job_id).unwrap();
    assert_eq!(supervisor.managed_jobs(), &[job_id]);

    // Attaching a job that does not exist fails closed.
    let unknown: JobId = "00000000-0000-0000-0000-000000000000".parse().unwrap();
    assert!(supervisor.attach_job(unknown).is_err());
}

/// One tick can run the whole pipeline, including the repair loop: evaluate
/// → auto_fix → repair → rerun pass → approval (skipped) → deliver →
/// succeed, with a progress event per step.
#[test]
fn supervisor_emits_pipeline_events_through_repair() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("pipeline-events");
    let f = finding("F-1", FindingAction::AutoFix, FindingSeverity::Medium);

    let calls = Arc::new(Mutex::new(Vec::new()));
    let driver = ScriptedDriver::new(
        vec![
            gate_result("tests", GateOutcome::AutoFix(vec![f.clone()]), vec![f]),
            pass_result("tests"),
        ],
        calls.clone(),
    );
    let mut supervisor = Supervisor::with_driver_and_config(
        env.reopen(),
        SupervisorMode::Foreground,
        Box::new(driver),
        SupervisorConfig {
            require_approval_before_delivery: false,
            ..SupervisorConfig::default()
        },
    );
    supervisor.attach_job(job_id).unwrap();

    let events = supervisor.tick().unwrap();
    assert_eq!(
        events,
        vec![
            SupervisorEvent::JobProgress {
                job_id,
                message: "gate 'tests' evaluated: auto_fix".to_string(),
            },
            SupervisorEvent::JobProgress {
                job_id,
                message: "repair loop fixed in 1 attempt(s)".to_string(),
            },
            SupervisorEvent::JobCompleted { job_id },
        ]
    );
    assert_eq!(
        env.service.current(&job_id).unwrap().state,
        JobState::Succeeded
    );
    assert_eq!(
        *calls.lock().unwrap(),
        vec![
            "evaluate".to_string(),
            "repair(1)".to_string(),
            "evaluate".to_string(),
            "deliver".to_string(),
        ]
    );
}

/// Two supervisors cannot both dispatch the same job: the second attach
/// bumps the owner epoch and the first supervisor's next transition is
/// rejected as stale, quarantining the job for the first supervisor while
/// the current owner completes it.
#[test]
fn owner_epoch_prevents_two_supervisors_managing_the_same_job() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("fenced-job");
    env.service
        .approve(&job_id, "test-approver", "approve", "ok")
        .unwrap();

    let a_calls = Arc::new(Mutex::new(Vec::new()));
    let driver_a = ScriptedDriver::new(vec![pass_result("tests")], a_calls.clone());
    let mut supervisor_a =
        Supervisor::with_driver(env.reopen(), SupervisorMode::Foreground, Box::new(driver_a));
    supervisor_a.attach_job(job_id).unwrap();

    let b_calls = Arc::new(Mutex::new(Vec::new()));
    let driver_b = ScriptedDriver::new(Vec::new(), b_calls.clone());
    let mut supervisor_b =
        Supervisor::with_driver(env.reopen(), SupervisorMode::Foreground, Box::new(driver_b));
    supervisor_b.attach_job(job_id).unwrap();

    // A's epoch is now stale: B fenced it out. A's pipeline runs its gate,
    // then its completion transition is rejected as a stale-owner write and
    // the job is quarantined.
    let events_a = supervisor_a.tick().unwrap();
    assert_eq!(events_a.len(), 2, "progress then quarantine, got {events_a:?}");
    let SupervisorEvent::JobFailed { error, .. } = &events_a[1] else {
        panic!("expected a quarantine failure, got {events_a:?}");
    };
    assert!(error.contains("stale owner epoch"), "error: {error}");
    assert_eq!(
        env.service.current(&job_id).unwrap().state,
        JobState::Running,
        "the stale owner's write must not transition the job"
    );

    // A is quarantined: it no longer manages the job and never dispatches
    // for it again.
    assert!(supervisor_a.tick().unwrap().is_empty());
    assert_eq!(
        a_calls.lock().unwrap().len(),
        1,
        "A evaluated once before losing ownership"
    );

    // B, the current owner, completes the job.
    let events_b = supervisor_b.tick().unwrap();
    assert_eq!(events_b, vec![SupervisorEvent::JobCompleted { job_id }]);
    assert_eq!(
        env.service.current(&job_id).unwrap().state,
        JobState::Succeeded
    );
}
