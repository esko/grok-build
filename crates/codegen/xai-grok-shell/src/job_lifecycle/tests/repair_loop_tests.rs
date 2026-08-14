//! Tests for the CROC-035 read-only review and repair loop.
//!
//! The loop is pure orchestration: every test drives
//! `JobLifecycleService::run_repair_loop` with a scripted
//! repair-and-rerun closure, so no provider or git is involved.

use crate::croc::job_lifecycle::artifacts::{ArtifactKind, ArtifactStore};
use crate::croc::job_lifecycle::findings::{
    Finding, FindingAction, FindingCategory, FindingSeverity, FindingStatus, GateOutcome,
    GateResult,
};
use crate::croc::job_lifecycle::repair_loop::{
    RepairError, RepairLoopConfig, RepairLoopResult, RepairOutcome, check_repair_scope,
};
use crate::croc::job_lifecycle::tests::TestEnv;
use crate::croc::job_lifecycle::JobLifecycleError;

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

/// Persists the initial gate result and runs the loop with a scripted
/// closure that replays `reruns` (each returning `changed` paths).
fn run_loop(
    env: &TestEnv,
    job_id: &crate::croc::job_lifecycle::JobId,
    config: &RepairLoopConfig,
    initial: &GateResult,
    reruns: Vec<(Vec<String>, GateResult)>,
) -> Result<RepairLoopResult, JobLifecycleError> {
    env.service
        .write_artifact_json(&job_id, ArtifactKind::GateResult, initial)
        .unwrap();
    let mut queue = reruns.into_iter();
    env.service.run_repair_loop(job_id, config, |_findings| {
        let (changed, result) = queue
            .next()
            .expect("repair-and-rerun closure called more times than scripted");
        Ok((changed, result))
    })
}

#[test]
fn one_auto_fix_finding_repairs_and_passes() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("repair-fixed-test");
    let f1 = finding("F-1", FindingAction::AutoFix, FindingSeverity::Medium);
    let initial = gate_result(
        "tests",
        GateOutcome::AutoFix(vec![f1.clone()]),
        vec![f1],
    );
    let rerun = pass_result("tests");

    let result = run_loop(
        &env,
        &job_id,
        &RepairLoopConfig::default(),
        &initial,
        vec![(vec!["src/lib.rs".to_string()], rerun.clone())],
    )
    .expect("loop must succeed");

    let RepairLoopResult::Repaired { outcome, attempts } = result else {
        panic!("expected Repaired, got {result:?}");
    };
    assert_eq!(outcome, RepairOutcome::Fixed);
    assert_eq!(attempts.len(), 1, "exactly one repair attempt");
    assert_eq!(attempts[0].attempt, 1);
    assert_eq!(attempts[0].gate_name, "tests");
    assert_eq!(attempts[0].changed_paths, vec!["src/lib.rs"]);
    assert_eq!(attempts[0].outcome, RepairOutcome::Fixed);

    // The rerun is durable as the canonical gate result: a crash mid-loop
    // leaves the latest evaluation behind.
    let persisted: GateResult = ArtifactStore::new(env.job_dir(&job_id))
        .read_json(ArtifactKind::GateResult)
        .unwrap()
        .expect("rerun result must be persisted");
    assert_eq!(persisted, rerun);
}

#[test]
fn exhausts_max_attempts_without_pass() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("repair-exhausted-test");
    let f1 = finding("F-1", FindingAction::AutoFix, FindingSeverity::Medium);
    let f2 = finding("F-2", FindingAction::AutoFix, FindingSeverity::Medium);
    let initial = gate_result(
        "build",
        GateOutcome::AutoFix(vec![f1.clone()]),
        vec![f1],
    );
    let still_broken = gate_result(
        "build",
        GateOutcome::AutoFix(vec![f2.clone()]),
        vec![f2],
    );
    let config = RepairLoopConfig {
        max_attempts: 2,
        require_approval_between_attempts: false,
    };

    let result = run_loop(
        &env,
        &job_id,
        &config,
        &initial,
        vec![
            (vec!["src/a.rs".to_string()], still_broken.clone()),
            (vec!["src/b.rs".to_string()], still_broken.clone()),
        ],
    )
    .expect("loop must terminate");

    let RepairLoopResult::Repaired { outcome, attempts } = result else {
        panic!("expected Repaired, got {result:?}");
    };
    assert_eq!(outcome, RepairOutcome::Exhausted);
    assert_eq!(
        attempts.len(),
        2,
        "both scripted attempts must run before exhaustion"
    );
    assert!(attempts
        .iter()
        .all(|attempt| attempt.outcome == RepairOutcome::Retry));
}

#[test]
fn out_of_scope_change_is_rejected() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("repair-scope-test");
    let f1 = finding("F-1", FindingAction::AutoFix, FindingSeverity::Medium);
    let initial = gate_result(
        "tests",
        GateOutcome::AutoFix(vec![f1.clone()]),
        vec![f1],
    );

    let error = run_loop(
        &env,
        &job_id,
        &RepairLoopConfig::default(),
        &initial,
        // The worker touched a file outside permitted_repair_scope.
        vec![(
            vec!["src/lib.rs".to_string(), "other/secret.txt".to_string()],
            pass_result("tests"),
        )],
    )
    .expect_err("out-of-scope change must be rejected");

    match error {
        JobLifecycleError::Repair(RepairError::ScopeViolation { path, allowed }) => {
            assert_eq!(path, "other/secret.txt");
            assert_eq!(allowed, vec!["src/".to_string()]);
        }
        other => panic!("expected ScopeViolation, got {other}"),
    }
}

#[test]
fn ask_user_initial_escalates_without_any_repair() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("repair-ask-user-test");
    let f2 = finding("F-2", FindingAction::AskUser, FindingSeverity::Medium);
    let initial = gate_result("tests", GateOutcome::AskUser(vec![f2]), vec![]);

    let mut called = false;
    env.service
        .write_artifact_json(&job_id, ArtifactKind::GateResult, &initial)
        .unwrap();
    let result = env
        .service
        .run_repair_loop(&job_id, &RepairLoopConfig::default(), |_| {
            called = true;
            Ok((vec![], pass_result("tests")))
        })
        .expect("escalation is a result, not an error");

    assert!(!called, "no repair may run when a human decision is pending");
    match result {
        RepairLoopResult::Escalated { reasons } => {
            assert!(reasons.iter().any(|r| r.contains("F-2")));
        }
        other => panic!("expected Escalated, got {other:?}"),
    }
}

#[test]
fn pass_initial_enters_no_loop() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("repair-pass-test");
    let initial = pass_result("tests");

    let mut called = false;
    env.service
        .write_artifact_json(&job_id, ArtifactKind::GateResult, &initial)
        .unwrap();
    let result = env
        .service
        .run_repair_loop(&job_id, &RepairLoopConfig::default(), |_| {
            called = true;
            Ok((vec![], pass_result("tests")))
        })
        .expect("a passing gate must not error");

    assert!(!called, "no repair may run for a passing gate");
    assert_eq!(result, RepairLoopResult::NotNeeded);
}

#[test]
fn mixed_auto_fix_and_ask_user_repairs_then_escalates() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("repair-mixed-test");
    let f1 = finding("F-1", FindingAction::AutoFix, FindingSeverity::Medium);
    let f2 = finding("F-2", FindingAction::AskUser, FindingSeverity::Medium);
    // A gate may record ask-user findings next to the auto-fix outcome:
    // the auto-fix finding is repaired (bounded by scope) and the pending
    // human decision makes the terminal outcome Escalated.
    let initial = gate_result(
        "tests",
        GateOutcome::AutoFix(vec![f1.clone()]),
        vec![f1, f2],
    );

    let result = run_loop(
        &env,
        &job_id,
        &RepairLoopConfig::default(),
        &initial,
        vec![(vec!["src/lib.rs".to_string()], pass_result("tests"))],
    )
    .expect("loop must succeed");

    let RepairLoopResult::Repaired { outcome, attempts } = result else {
        panic!("expected Repaired, got {result:?}");
    };
    assert_eq!(outcome, RepairOutcome::Escalated);
    assert_eq!(attempts.len(), 1, "the auto-fix finding was handled");
    assert_eq!(attempts[0].outcome, RepairOutcome::Fixed);
}

#[test]
fn missing_between_attempt_approval_escalates() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("repair-approval-test");
    let f1 = finding("F-1", FindingAction::AutoFix, FindingSeverity::Medium);
    let f2 = finding("F-2", FindingAction::AutoFix, FindingSeverity::Medium);
    let initial = gate_result(
        "tests",
        GateOutcome::AutoFix(vec![f1.clone()]),
        vec![f1],
    );
    let still_broken = gate_result(
        "tests",
        GateOutcome::AutoFix(vec![f2.clone()]),
        vec![f2],
    );
    let config = RepairLoopConfig {
        max_attempts: 3,
        require_approval_between_attempts: true,
    };

    let result = run_loop(
        &env,
        &job_id,
        &config,
        &initial,
        vec![(vec!["src/lib.rs".to_string()], still_broken)],
    )
    .expect("missing approval escalates, it does not error");

    let RepairLoopResult::Repaired { outcome, attempts } = result else {
        panic!("expected Repaired, got {result:?}");
    };
    assert_eq!(outcome, RepairOutcome::Escalated);
    assert_eq!(attempts.len(), 1, "the second attempt must not run");

    // With an approval artifact present, the second attempt proceeds.
    env.service
        .approve(&job_id, "croc", "approved", "continue repair")
        .unwrap();
    let f3 = finding("F-3", FindingAction::AutoFix, FindingSeverity::Medium);
    let still_broken = gate_result(
        "tests",
        GateOutcome::AutoFix(vec![f3.clone()]),
        vec![f3],
    );
    let result = run_loop(
        &env,
        &job_id,
        &config,
        &still_broken,
        vec![(vec!["src/c.rs".to_string()], pass_result("tests"))],
    )
    .expect("approved second attempt must run");
    assert!(matches!(
        result,
        RepairLoopResult::Repaired {
            outcome: RepairOutcome::Fixed,
            ..
        }
    ));
}

#[test]
fn failed_gate_escalates_and_never_repairs() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("repair-fail-test");
    // A classified infrastructure failure (CROC-037): must never trigger
    // code repair.
    let blocker = finding("F-1", FindingAction::NoOp, FindingSeverity::High);
    let initial = gate_result(
        "tests",
        GateOutcome::Fail("provider outage: 503 upstream".to_string()),
        vec![blocker],
    );

    let mut called = false;
    env.service
        .write_artifact_json(&job_id, ArtifactKind::GateResult, &initial)
        .unwrap();
    let result = env
        .service
        .run_repair_loop(&job_id, &RepairLoopConfig::default(), |_| {
            called = true;
            Ok((vec![], pass_result("tests")))
        })
        .expect("a failed gate escalates, it does not error");

    assert!(!called, "infrastructure failures must never trigger repair");
    match result {
        RepairLoopResult::Escalated { reasons } => {
            assert!(reasons.iter().any(|r| r.contains("failed")));
        }
        other => panic!("expected Escalated, got {other:?}"),
    }
}

#[test]
fn invalid_rerun_fails_closed() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("repair-invalid-rerun-test");
    let f1 = finding("F-1", FindingAction::AutoFix, FindingSeverity::Medium);
    let initial = gate_result(
        "tests",
        GateOutcome::AutoFix(vec![f1.clone()]),
        vec![f1],
    );
    // An ask_user outcome carrying an auto_fix finding fails validate().
    let malformed = gate_result(
        "tests",
        GateOutcome::AskUser(vec![finding(
            "F-9",
            FindingAction::AutoFix,
            FindingSeverity::Medium,
        )]),
        vec![],
    );

    let error = run_loop(
        &env,
        &job_id,
        &RepairLoopConfig::default(),
        &initial,
        vec![(vec!["src/lib.rs".to_string()], malformed)],
    )
    .expect_err("an invalid rerun must fail closed");

    assert!(
        matches!(
            error,
            JobLifecycleError::Repair(RepairError::GateResultInvalid(_))
        ),
        "expected GateResultInvalid, got {error}"
    );
}

#[test]
fn zero_max_attempts_is_rejected() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("repair-config-test");
    let initial = pass_result("tests");
    let error = run_loop(
        &env,
        &job_id,
        &RepairLoopConfig {
            max_attempts: 0,
            require_approval_between_attempts: false,
        },
        &initial,
        vec![],
    )
    .expect_err("zero attempts cannot repair");

    assert!(
        matches!(
            error,
            JobLifecycleError::Repair(RepairError::InvalidMaxAttempts { max_attempts: 0 })
        ),
        "expected InvalidMaxAttempts, got {error}"
    );
}

#[test]
fn missing_gate_result_is_an_error() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("repair-no-result-test");
    // No gate_result.json artifact written.
    let error = env
        .service
        .run_repair_loop(&job_id, &RepairLoopConfig::default(), |_| {
            unreachable!("no repair may run without a gate result")
        })
        .expect_err("no gate result must fail closed");
    assert!(
        matches!(
            error,
            JobLifecycleError::Repair(RepairError::NoGateResult { .. })
        ),
        "expected NoGateResult, got {error}"
    );
}

// ---------------------------------------------------------------------------
// Pure scope enforcement
// ---------------------------------------------------------------------------

#[test]
fn repair_scope_matches_exact_path_and_directory_prefix() {
    let f1 = finding("F-1", FindingAction::AutoFix, FindingSeverity::Medium);
    let mut scoped = f1.clone();
    scoped.permitted_repair_scope = vec!["crates/api".to_string()];
    let f2 = finding("F-2", FindingAction::AutoFix, FindingSeverity::Medium);
    let mut other = f2.clone();
    other.permitted_repair_scope = vec!["docs/".to_string()];

    // Exact path and directory prefix both match.
    check_repair_scope(&[scoped.clone()], &["crates/api".to_string()]).unwrap();
    check_repair_scope(&[scoped.clone()], &["crates/api/src/lib.rs".to_string()]).unwrap();
    // Prefix boundary: crates/api2 is not under crates/api.
    assert!(matches!(
        check_repair_scope(&[scoped.clone()], &["crates/api2/x.rs".to_string()]),
        Err(RepairError::ScopeViolation { .. })
    ));
    // Union across findings.
    check_repair_scope(
        &[scoped.clone(), other.clone()],
        &["crates/api/a.rs".to_string(), "docs/guide.md".to_string()],
    )
    .unwrap();
    // "./" prefixes normalize.
    check_repair_scope(&[scoped], &["./crates/api/src/lib.rs".to_string()]).unwrap();
    // "." covers the whole repo.
    let mut whole = f1;
    whole.permitted_repair_scope = vec![".".to_string()];
    check_repair_scope(&[whole], &["anything/at/all.rs".to_string()]).unwrap();
}

#[test]
fn auto_fix_finding_without_scope_cannot_be_checked() {
    let f1 = finding("F-1", FindingAction::AutoFix, FindingSeverity::Medium);
    let mut unscoped = f1.clone();
    unscoped.permitted_repair_scope = vec![];
    assert!(matches!(
        check_repair_scope(&[unscoped], &["src/lib.rs".to_string()]),
        Err(RepairError::MissingRepairScope)
    ));
    // Sanity: a valid auto-fix finding validates (scope required).
    assert!(f1.validate().is_ok());
}
