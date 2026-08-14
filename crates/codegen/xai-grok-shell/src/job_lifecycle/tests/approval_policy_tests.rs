//! Tests for the CROC-036 approval policy: risk, findings, and gate
//! outcomes map to auto-complete or require-user-decision, and the
//! `complete()` path enforces the decision before any durable write.

use super::TestEnv;
use crate::croc::job_lifecycle::approval_policy::{ApprovalDecision, ApprovalPolicy, evaluate};
use crate::croc::job_lifecycle::artifacts::ArtifactKind;
use crate::croc::job_lifecycle::findings::{
    Finding, FindingAction, FindingCategory, FindingSeverity, FindingStatus, GateOutcome,
    GateResult,
};
use crate::croc::job_lifecycle::ship_report::{SHIP_REPORT_SCHEMA_VERSION, ShipReport};
use crate::croc::job_lifecycle::types::JobLifecycleError;
use xai_grok_config::croc_job_store::JobState;
use xai_grok_config::croc_project_registry::ProjectRisk;

/// A valid finding; auto-fix findings declare a repair scope.
fn finding(id: &str, severity: FindingSeverity, action: FindingAction) -> Finding {
    Finding {
        id: id.to_string(),
        severity,
        action,
        category: FindingCategory::Correctness,
        description: format!("finding {id}"),
        evidence: "test evidence".to_string(),
        affected_location: None,
        violated_criterion: None,
        permitted_repair_scope: vec!["src/lib.rs".to_string()],
        status: FindingStatus::Open,
    }
}

/// A gate result carrying no findings of its own.
fn gate_result(name: &str, outcome: GateOutcome) -> GateResult {
    GateResult {
        gate_name: name.to_string(),
        outcome,
        findings: Vec::new(),
        evaluator_version: "croc-gate-0.1.0".to_string(),
        evaluated_at_ms: 1_700_000_000_000,
    }
}

fn sample_report() -> ShipReport {
    ShipReport {
        schema_version: SHIP_REPORT_SCHEMA_VERSION,
        outcome: "shipped".to_string(),
        behavior_change: "x changed".to_string(),
        verification: "tests pass".to_string(),
        risk: "low".to_string(),
        findings: "none".to_string(),
        unresolved_items: "none".to_string(),
        delivery_pointer: "branch main".to_string(),
    }
}

fn requires_approval(decision: ApprovalDecision) -> Vec<String> {
    match decision {
        ApprovalDecision::RequiresApproval { reasons } => reasons,
        ApprovalDecision::AutoComplete => panic!("expected RequiresApproval, got AutoComplete"),
    }
}

fn auto_completes(decision: ApprovalDecision) {
    assert_eq!(decision, ApprovalDecision::AutoComplete);
}

// ---------------------------------------------------------------------------
// evaluate(): pure policy decisions
// ---------------------------------------------------------------------------

#[test]
fn low_risk_project_with_only_auto_fix_findings_auto_completes() {
    let policy = ApprovalPolicy::default();
    let auto_fix = finding("f-1", FindingSeverity::Medium, FindingAction::AutoFix);
    let no_op = finding("f-2", FindingSeverity::Low, FindingAction::NoOp);
    let gate = gate_result("tests", GateOutcome::AutoFix(vec![auto_fix.clone()]));
    let findings = vec![auto_fix, no_op];
    auto_completes(evaluate(&policy, ProjectRisk::Low, &[gate], &findings));
}

#[test]
fn high_risk_project_with_auto_fix_findings_requires_approval() {
    let policy = ApprovalPolicy::default();
    let auto_fix = finding("f-1", FindingSeverity::Medium, FindingAction::AutoFix);
    let reasons = requires_approval(evaluate(&policy, ProjectRisk::High, &[], &[auto_fix]));
    assert!(
        reasons
            .iter()
            .any(|reason| reason.contains("project risk is high")),
        "unexpected reasons: {reasons:?}"
    );
}

#[test]
fn blocker_findings_require_approval() {
    let policy = ApprovalPolicy::default();
    for severity in [FindingSeverity::High, FindingSeverity::Critical] {
        let blocker = finding("f-1", severity, FindingAction::AutoFix);
        let reasons = requires_approval(evaluate(&policy, ProjectRisk::Low, &[], &[blocker]));
        assert!(
            reasons
                .iter()
                .any(|reason| reason.contains(&format!("blocker severity {severity:?}"))),
            "severity {severity:?}: unexpected reasons: {reasons:?}"
        );
    }
}

#[test]
fn ask_user_findings_always_require_approval() {
    let policy = ApprovalPolicy::default();
    // Even a low-severity ask_user finding must go to a human.
    let ask_user = finding("f-1", FindingSeverity::Low, FindingAction::AskUser);
    let reasons = requires_approval(evaluate(&policy, ProjectRisk::Low, &[], &[ask_user]));
    assert!(
        reasons
            .iter()
            .any(|reason| reason.contains("has action ask_user")),
        "unexpected reasons: {reasons:?}"
    );
}

#[test]
fn fail_gate_outcome_requires_approval() {
    let policy = ApprovalPolicy::default();
    // A fail outcome must carry a blocker finding documenting it.
    let blocker = finding("f-1", FindingSeverity::High, FindingAction::AutoFix);
    let gate = GateResult {
        findings: vec![blocker],
        ..gate_result(
            "build",
            GateOutcome::Fail("build script exited 1".to_string()),
        )
    };
    let reasons = requires_approval(evaluate(&policy, ProjectRisk::Low, &[gate], &[]));
    assert!(
        reasons
            .iter()
            .any(|reason| reason.contains("gate 'build' failed: build script exited 1")),
        "unexpected reasons: {reasons:?}"
    );
}

#[test]
fn empty_findings_pass_gate_low_risk_auto_completes() {
    let policy = ApprovalPolicy::default();
    let gate = gate_result("tests", GateOutcome::Pass);
    auto_completes(evaluate(&policy, ProjectRisk::Low, &[gate], &[]));
}

#[test]
fn auto_fix_findings_require_approval_when_policy_forbids_them() {
    let policy = ApprovalPolicy {
        auto_fix_allows_completion: false,
        ..ApprovalPolicy::default()
    };
    let auto_fix = finding("f-1", FindingSeverity::Medium, FindingAction::AutoFix);
    let reasons = requires_approval(evaluate(&policy, ProjectRisk::Low, &[], &[auto_fix]));
    assert!(
        reasons.iter().any(|reason| reason.contains("is auto-fix")),
        "unexpected reasons: {reasons:?}"
    );
}

#[test]
fn duplicate_findings_do_not_duplicate_reasons() {
    let policy = ApprovalPolicy::default();
    let blocker = finding("f-1", FindingSeverity::High, FindingAction::AutoFix);
    // The same finding appears both inside the gate result and in the
    // job-level findings slice.
    let gate = GateResult {
        findings: vec![blocker.clone()],
        ..gate_result("tests", GateOutcome::AutoFix(vec![blocker.clone()]))
    };
    let reasons = requires_approval(evaluate(&policy, ProjectRisk::Low, &[gate], &[blocker]));
    assert_eq!(reasons.len(), 1, "unexpected reasons: {reasons:?}");
}

#[test]
fn policy_and_decision_serde_deny_unknown_fields_and_round_trip() {
    let json = r#"{"high_risk_requires_approval": false, "auto_fix_allows_completion": false}"#;
    let policy: ApprovalPolicy = serde_json::from_str(json).unwrap();
    assert!(!policy.high_risk_requires_approval);
    assert!(!policy.auto_fix_allows_completion);
    // Missing fields fall back to the fail-safe defaults.
    assert!(policy.blocker_requires_approval);
    assert!(policy.ask_user_requires_approval);
    assert!(policy.gate_fail_requires_approval);
    assert!(serde_json::from_str::<ApprovalPolicy>(r#"{"bogus": true}"#).is_err());

    let decision = ApprovalDecision::RequiresApproval {
        reasons: vec!["project risk is high".to_string()],
    };
    let json = serde_json::to_string(&decision).unwrap();
    assert_eq!(
        serde_json::from_str::<ApprovalDecision>(&json).unwrap(),
        decision
    );
}

// ---------------------------------------------------------------------------
// complete() wiring: enforcement before any durable write
// ---------------------------------------------------------------------------

#[test]
fn approval_artifact_round_trip_allows_completion_when_required() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("approval");
    // A gate result with a blocker finding forces RequiresApproval.
    let blocker = finding("f-1", FindingSeverity::High, FindingAction::AutoFix);
    let gate = GateResult {
        findings: vec![blocker.clone()],
        ..gate_result("tests", GateOutcome::AutoFix(vec![blocker]))
    };
    env.service
        .write_artifact_json(&job_id, ArtifactKind::GateResult, &gate)
        .unwrap();

    // Without an approval artifact the completion fails closed: the job
    // stays Running and no ship report is published.
    let error = env
        .service
        .complete(&job_id, &env.coordinator(), &sample_report())
        .unwrap_err();
    assert!(
        matches!(error, JobLifecycleError::ApprovalRequired { .. }),
        "unexpected error: {error:?}"
    );
    let message = error.to_string();
    assert!(
        message.contains("requires human approval") && message.contains("blocker severity High"),
        "unexpected error message: {message}"
    );
    assert_eq!(
        env.service.current(&job_id).unwrap().state,
        JobState::Running
    );
    assert!(
        env.service
            .read_ship_report_markdown(&job_id)
            .unwrap()
            .is_none()
    );

    // Recording the approval artifact (CROC-022) satisfies the policy:
    // the same completion now succeeds.
    env.service
        .approve(
            &job_id,
            "human-reviewer",
            "approved",
            "blocker reviewed and accepted",
        )
        .unwrap();
    let outcome = env
        .service
        .complete(&job_id, &env.coordinator(), &sample_report())
        .unwrap();
    assert_eq!(outcome.state, JobState::Succeeded);
}
