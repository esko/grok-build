//! Tests for the CROC-033 typed execution primitives: evaluator runs
//! (exit 0 → pass, exit 1 → fail, infrastructure classification, timeout,
//! spawn failure) and repair runs (in-scope allowed, out-of-scope
//! rejected, empty scope rejected, no-change reporting), plus the
//! `JobLifecycleService` gate/job wiring.
//!
//! Every command is a deterministic process (`true`, `false`, or a
//! `sh -c` script); nothing here touches a network or a provider. The
//! `sh`-based fixtures are `#[cfg(unix)]`, matching the existing registry
//! tests.

use std::time::Duration;

use crate::croc::job_lifecycle::executor::{
    EVALUATOR_TIMEOUT, ExecutorError, EvaluationRun, RepairRun, run_evaluator_with_timeout,
    run_repair_with_timeout,
};
use crate::croc::job_lifecycle::findings::{FindingAction, FindingCategory, GateOutcome};
use crate::croc::job_lifecycle::types::JobLifecycleError;
use xai_grok_config::croc_job_store::JobId;

use super::TestEnv;

const GATE: &str = "tests";
const EVALUATOR_VERSION: &str = "croc-gate-0.1.0";

/// A job id for a started job in the env.
fn job_id(env: &TestEnv) -> JobId {
    env.start_job("executor-test")
}

fn sh(script: &str) -> Vec<String> {
    vec!["sh".to_string(), "-c".to_string(), script.to_string()]
}

// ---------------------------------------------------------------------------
// Evaluator runs
// ---------------------------------------------------------------------------

#[test]
fn evaluator_exit_zero_produces_pass() {
    let env = TestEnv::enabled();
    let run = run_evaluator_with_timeout(
        &job_id(&env),
        env.work_dir(),
        &["true".to_string()],
        GATE,
        EVALUATOR_VERSION,
        EVALUATOR_TIMEOUT,
    )
    .unwrap();
    assert_eq!(run.exit_code, 0);
    assert_eq!(run.evaluator, "true");
    assert_eq!(run.gate_name, GATE);
    assert!(run.stdout.is_empty());
    assert_eq!(run.gate_result.outcome, GateOutcome::Pass);
    assert!(run.gate_result.findings.is_empty());
    run.gate_result.validate().unwrap();
    assert!(run.gate_result.evaluated_at_ms > 0);
    // The run is a first-class typed record: JSON round-trips.
    let parsed: EvaluationRun = serde_json::from_str(&serde_json::to_string(&run).unwrap()).unwrap();
    assert_eq!(parsed, run);
}

#[cfg(unix)]
#[test]
fn evaluator_exit_one_produces_fail() {
    let env = TestEnv::enabled();
    let run = run_evaluator_with_timeout(
        &job_id(&env),
        env.work_dir(),
        &sh("echo 'tests failed' >&2; exit 1"),
        GATE,
        EVALUATOR_VERSION,
        EVALUATOR_TIMEOUT,
    )
    .unwrap();
    assert_eq!(run.exit_code, 1);
    assert!(run.gate_result.outcome.is_fail());
    assert!(matches!(&run.gate_result.outcome, GateOutcome::Fail(reason) if reason.contains("tests failed")));
    // A code defect, not infrastructure: the fail must not be classified.
    assert!(!run.gate_result.is_infrastructure_failure());
    // The fail outcome carries the CROC-034 blocker finding.
    run.gate_result.validate().unwrap();
    assert!(run.gate_result.findings.iter().any(|finding| finding.is_blocker()));
}

#[cfg(unix)]
#[test]
fn evaluator_enospc_classified_as_infrastructure_failure() {
    let env = TestEnv::enabled();
    let run = run_evaluator_with_timeout(
        &job_id(&env),
        env.work_dir(),
        &sh("echo 'no space left on device' >&2; exit 1"),
        "build",
        EVALUATOR_VERSION,
        EVALUATOR_TIMEOUT,
    )
    .unwrap();
    assert_eq!(run.exit_code, 1);
    assert!(run.gate_result.outcome.is_fail());
    assert!(run.gate_result.is_infrastructure_failure());
    run.gate_result.validate().unwrap();
    let infra = run
        .gate_result
        .findings
        .iter()
        .any(|finding| {
            finding.category == FindingCategory::Other("infrastructure".to_string())
                && finding.action == FindingAction::NoOp
        });
    assert!(infra, "infrastructure failure must carry the no_op infra blocker");
    // Idempotent annotation: a second annotation adds nothing.
    let mut annotated = run.gate_result.clone();
    let count = annotated.findings.len();
    assert!(!annotated.annotate_infrastructure_failure());
    assert_eq!(annotated.findings.len(), count);
}

#[cfg(unix)]
#[test]
fn evaluator_timeout_kills_and_fails_closed() {
    let env = TestEnv::enabled();
    let error = run_evaluator_with_timeout(
        &job_id(&env),
        env.work_dir(),
        &["sleep".to_string(), "30".to_string()],
        GATE,
        EVALUATOR_VERSION,
        Duration::from_millis(150),
    )
    .unwrap_err();
    assert!(matches!(
        &error,
        ExecutorError::Timeout { program, .. } if program == "sleep"
    ));
}

#[test]
fn evaluator_missing_program_fails_closed() {
    let env = TestEnv::enabled();
    let error = run_evaluator_with_timeout(
        &job_id(&env),
        env.work_dir(),
        &["croc-no-such-evaluator-xyz".to_string()],
        GATE,
        EVALUATOR_VERSION,
        EVALUATOR_TIMEOUT,
    )
    .unwrap_err();
    assert!(matches!(error, ExecutorError::Spawn { .. }));
}

#[test]
fn evaluator_empty_command_rejected() {
    let env = TestEnv::enabled();
    let error = run_evaluator_with_timeout(
        &job_id(&env),
        env.work_dir(),
        &[],
        GATE,
        EVALUATOR_VERSION,
        EVALUATOR_TIMEOUT,
    )
    .unwrap_err();
    assert!(matches!(error, ExecutorError::EmptyCommand));
}

// ---------------------------------------------------------------------------
// Repair runs
// ---------------------------------------------------------------------------

#[cfg(unix)]
#[test]
fn repair_respects_permitted_scope() {
    let env = TestEnv::enabled();
    let work = env.work_dir().to_path_buf();
    std::fs::create_dir_all(work.join("crates/api/src")).unwrap();
    std::fs::write(work.join("crates/api/src/lib.rs"), "orig\n").unwrap();

    let run = run_repair_with_timeout(
        &job_id(&env),
        &work,
        &sh("echo fixed > crates/api/src/lib.rs"),
        &["crates/api".to_string()],
        EVALUATOR_TIMEOUT,
    )
    .unwrap();
    assert_eq!(run.exit_code, 0);
    assert_eq!(run.changed_paths, ["crates/api/src/lib.rs"]);
    assert_eq!(
        std::fs::read_to_string(work.join("crates/api/src/lib.rs")).unwrap(),
        "fixed\n"
    );
    // The run is a first-class typed record: JSON round-trips.
    let parsed: RepairRun = serde_json::from_str(&serde_json::to_string(&run).unwrap()).unwrap();
    assert_eq!(parsed, run);
}

#[cfg(unix)]
#[test]
fn repair_rejects_out_of_scope_changes() {
    let env = TestEnv::enabled();
    let work = env.work_dir().to_path_buf();
    std::fs::create_dir_all(work.join("crates/api/src")).unwrap();
    std::fs::write(work.join("crates/api/src/lib.rs"), "orig\n").unwrap();

    let error = run_repair_with_timeout(
        &job_id(&env),
        &work,
        &sh("echo x > crates/api/src/lib.rs; echo y > outside.txt"),
        &["crates/api".to_string()],
        EVALUATOR_TIMEOUT,
    )
    .unwrap_err();
    assert!(matches!(
        &error,
        ExecutorError::ScopeViolation { path, .. } if path == "outside.txt"
    ));
}

#[cfg(unix)]
#[test]
fn repair_scope_dot_covers_whole_work_tree() {
    let env = TestEnv::enabled();
    let work = env.work_dir().to_path_buf();
    std::fs::create_dir_all(work.join("crates/api/src")).unwrap();
    std::fs::write(work.join("crates/api/src/lib.rs"), "orig\n").unwrap();

    let run = run_repair_with_timeout(
        &job_id(&env),
        &work,
        &sh("echo new > crates/api/src/lib.rs"),
        &[".".to_string()],
        EVALUATOR_TIMEOUT,
    )
    .unwrap();
    assert_eq!(run.exit_code, 0);
    assert_eq!(run.changed_paths, ["crates/api/src/lib.rs"]);
}

#[test]
fn repair_empty_scope_fails_closed_before_side_effects() {
    let env = TestEnv::enabled();
    let work = env.work_dir().to_path_buf();
    let marker = work.join("ran-marker");

    let error = run_repair_with_timeout(
        &job_id(&env),
        &work,
        &sh(&format!("touch {}", marker.display())),
        &[],
        EVALUATOR_TIMEOUT,
    )
    .unwrap_err();
    assert!(matches!(error, ExecutorError::EmptyRepairScope));
    assert!(!marker.exists(), "an empty scope must reject before the command runs");

    let whitespace_only = run_repair_with_timeout(
        &job_id(&env),
        &work,
        &sh(&format!("touch {}", marker.display())),
        &["   ".to_string()],
        EVALUATOR_TIMEOUT,
    )
    .unwrap_err();
    assert!(matches!(whitespace_only, ExecutorError::EmptyRepairScope));
    assert!(!marker.exists());
}

#[cfg(unix)]
#[test]
fn repair_with_no_changes_reports_empty_paths() {
    let env = TestEnv::enabled();
    let run = run_repair_with_timeout(
        &job_id(&env),
        env.work_dir(),
        &sh("true"),
        &[".".to_string()],
        EVALUATOR_TIMEOUT,
    )
    .unwrap();
    assert_eq!(run.exit_code, 0);
    assert!(run.changed_paths.is_empty());
}

// ---------------------------------------------------------------------------
// Service wiring
// ---------------------------------------------------------------------------

#[test]
fn service_run_evaluator_is_gated_and_requires_job() {
    let disabled = TestEnv::disabled();
    // The gate is checked before any store lookup, so a synthetic job id is
    // enough here (a real job cannot even be started with the gate off).
    let any_job: JobId = "11111111-1111-1111-1111-111111111111".parse().unwrap();
    let error = disabled
        .service
        .run_evaluator(&any_job, &["true".to_string()], GATE, EVALUATOR_VERSION)
        .unwrap_err();
    assert!(matches!(error, JobLifecycleError::JobsCoreDisabled));

    let enabled = TestEnv::enabled();
    let run = enabled
        .service
        .run_evaluator(&job_id(&enabled), &["true".to_string()], GATE, EVALUATOR_VERSION)
        .unwrap();
    assert_eq!(run.gate_result.outcome, GateOutcome::Pass);

    let unknown: JobId = "00000000-0000-0000-0000-000000000000".parse().unwrap();
    let missing = enabled
        .service
        .run_evaluator(&unknown, &["true".to_string()], GATE, EVALUATOR_VERSION)
        .unwrap_err();
    assert!(matches!(missing, JobLifecycleError::JobStore(_)));
}

#[cfg(unix)]
#[test]
fn service_run_repair_is_gated_and_enforces_scope() {
    let disabled = TestEnv::disabled();
    // The gate is checked before any store lookup; a synthetic job id is
    // enough (a real job cannot even be started with the gate off).
    let any_job: JobId = "11111111-1111-1111-1111-111111111111".parse().unwrap();
    let error = disabled
        .service
        .run_repair(&any_job, &sh("true"), &[".".to_string()])
        .unwrap_err();
    assert!(matches!(error, JobLifecycleError::JobsCoreDisabled));

    let enabled = TestEnv::enabled();
    let work = enabled.work_dir().to_path_buf();
    std::fs::create_dir_all(work.join("crates/api/src")).unwrap();
    std::fs::write(work.join("crates/api/src/lib.rs"), "orig\n").unwrap();
    let job = job_id(&enabled);
    let run = enabled
        .service
        .run_repair(&job, &sh("echo fixed > crates/api/src/lib.rs"), &["crates/api".to_string()])
        .unwrap();
    assert_eq!(run.changed_paths, ["crates/api/src/lib.rs"]);

    let violation = enabled
        .service
        .run_repair(&job, &sh("echo y > outside.txt"), &["crates/api".to_string()])
        .unwrap_err();
    assert!(matches!(
        &violation,
        JobLifecycleError::Executor(ExecutorError::ScopeViolation { path, .. }) if path == "outside.txt"
    ));
}
