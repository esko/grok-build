//! Tests for the CROC-034 typed findings and gate outcomes, and the
//! CROC-037 gate-failure classification wiring.

use crate::croc::job_lifecycle::artifacts::ArtifactKind;
use crate::croc::job_lifecycle::findings::{
    Finding, FindingAction, FindingCategory, FindingSeverity, FindingStatus, FindingsError,
    GateOutcome, GateResult, InfrastructureFailure, classify_gate_failure,
    classify_infrastructure_failure,
};
use crate::croc::job_lifecycle::types::JobLifecycleError;
use xai_grok_config::croc_job_store::JobId;

use super::TestEnv;

/// A valid auto-fix finding with a declared repair scope.
fn sample_finding(id: &str) -> Finding {
    Finding {
        id: id.to_string(),
        severity: FindingSeverity::High,
        action: FindingAction::AutoFix,
        category: FindingCategory::Correctness,
        description: "unwrap on a user-controlled path panics".to_string(),
        evidence: "crates/api/src/parse.rs:41; repro: unit test below".to_string(),
        affected_location: Some("crates/api/src/parse.rs:41".to_string()),
        violated_criterion: Some("input validation rejects malformed payloads".to_string()),
        permitted_repair_scope: vec!["crates/api/src/parse.rs".to_string()],
        status: FindingStatus::Open,
    }
}

/// A valid gate result over one or more auto-fix findings.
fn sample_gate_result(findings: Vec<Finding>) -> GateResult {
    GateResult {
        gate_name: "tests".to_string(),
        outcome: GateOutcome::AutoFix(findings.clone()),
        findings,
        evaluator_version: "croc-gate-0.1.0".to_string(),
        evaluated_at_ms: 1_700_000_000_000,
    }
}

// ---------------------------------------------------------------------------
// Finding validation
// ---------------------------------------------------------------------------

#[test]
fn finding_validation_rejects_empty_required_fields() {
    let mut id_empty = sample_finding("f-1");
    id_empty.id = "   ".to_string();
    assert!(matches!(id_empty.validate(), Err(FindingsError::EmptyId)));

    let mut description_empty = sample_finding("f-1");
    description_empty.description = String::new();
    assert!(matches!(
        description_empty.validate(),
        Err(FindingsError::EmptyDescription)
    ));

    let mut evidence_empty = sample_finding("f-1");
    evidence_empty.evidence = " ".to_string();
    assert!(matches!(
        evidence_empty.validate(),
        Err(FindingsError::EmptyEvidence)
    ));
}

#[test]
fn finding_validation_rejects_empty_optional_fields_when_present() {
    let mut empty_location = sample_finding("f-1");
    empty_location.affected_location = Some("  ".to_string());
    assert!(matches!(
        empty_location.validate(),
        Err(FindingsError::EmptyAffectedLocation)
    ));

    let mut empty_criterion = sample_finding("f-1");
    empty_criterion.violated_criterion = Some(String::new());
    assert!(matches!(
        empty_criterion.validate(),
        Err(FindingsError::EmptyViolatedCriterion)
    ));

    let mut empty_other = sample_finding("f-1");
    empty_other.category = FindingCategory::Other("  ".to_string());
    assert!(matches!(
        empty_other.validate(),
        Err(FindingsError::EmptyOtherCategory)
    ));
}

#[test]
fn finding_validation_rejects_empty_repair_scope_entries() {
    let mut finding = sample_finding("f-1");
    finding.permitted_repair_scope = vec!["crates/api".to_string(), " ".to_string()];
    assert!(matches!(
        finding.validate(),
        Err(FindingsError::EmptyRepairScopeEntry { index: 1 })
    ));
}

#[test]
fn auto_fix_finding_requires_non_empty_repair_scope() {
    let mut finding = sample_finding("f-1");
    finding.permitted_repair_scope = vec![];
    assert!(matches!(
        finding.validate(),
        Err(FindingsError::AutoFixWithoutRepairScope)
    ));

    // Non-auto-fix findings may carry an empty scope.
    finding.action = FindingAction::NoOp;
    finding.validate().unwrap();
    finding.action = FindingAction::AskUser;
    finding.validate().unwrap();
}

#[test]
fn finding_is_blocker_requires_high_or_critical_severity() {
    for severity in [
        FindingSeverity::Info,
        FindingSeverity::Low,
        FindingSeverity::Medium,
    ] {
        let mut finding = sample_finding("f-1");
        finding.severity = severity;
        assert!(!finding.is_blocker(), "{severity:?} must not block");
    }
    for severity in [FindingSeverity::High, FindingSeverity::Critical] {
        let mut finding = sample_finding("f-1");
        finding.severity = severity;
        assert!(finding.is_blocker(), "{severity:?} must block");
    }
}

#[test]
fn finding_denies_unknown_fields() {
    let json = r#"{
  "id": "f-1",
  "severity": "high",
  "action": "auto_fix",
  "category": "correctness",
  "description": "d",
  "evidence": "e",
  "affected_location": "a.rs:1",
  "violated_criterion": "c",
  "permitted_repair_scope": ["a.rs"],
  "status": "open",
  "surprise": "nope"
}"#;
    let error = Finding::from_json(json).unwrap_err();
    assert!(error.to_string().contains("unknown field"));
}

#[test]
fn finding_round_trips_through_json() {
    let finding = sample_finding("f-1");
    let json = finding.to_json().unwrap();
    let restored = Finding::from_json(&json).unwrap();
    assert_eq!(restored, finding);
}

#[test]
fn finding_round_trip_with_other_category_and_options() {
    let finding = Finding {
        id: "f-2".to_string(),
        severity: FindingSeverity::Low,
        action: FindingAction::NoOp,
        category: FindingCategory::Other("accessibility".to_string()),
        description: "alt text missing on diagram".to_string(),
        evidence: "ui/traces/gate-1.json".to_string(),
        affected_location: None,
        violated_criterion: None,
        permitted_repair_scope: vec![],
        status: FindingStatus::Deferred,
    };
    finding.validate().unwrap();
    let json = finding.to_json().unwrap();
    assert!(json.contains("\"other\": \"accessibility\""));
    let restored = Finding::from_json(&json).unwrap();
    assert_eq!(restored, finding);
}

// ---------------------------------------------------------------------------
// GateResult validation
// ---------------------------------------------------------------------------

#[test]
fn gate_result_pass_allows_empty_findings() {
    let result = GateResult {
        gate_name: "build".to_string(),
        outcome: GateOutcome::Pass,
        findings: vec![],
        evaluator_version: "croc-gate-0.1.0".to_string(),
        evaluated_at_ms: 1_700_000_000_000,
    };
    result.validate().unwrap();
}

#[test]
fn gate_result_fail_requires_at_least_one_blocker_finding() {
    // No findings at all: rejected.
    let result = GateResult {
        gate_name: "tests".to_string(),
        outcome: GateOutcome::Fail("ci runner cancelled: no space left on device".to_string()),
        findings: vec![],
        evaluator_version: "croc-gate-0.1.0".to_string(),
        evaluated_at_ms: 1_700_000_000_000,
    };
    assert!(matches!(
        result.validate(),
        Err(FindingsError::FailWithoutBlocker)
    ));

    // Only non-blocker findings: rejected.
    let mut low = sample_finding("f-1");
    low.severity = FindingSeverity::Low;
    let result = GateResult {
        gate_name: "tests".to_string(),
        outcome: GateOutcome::Fail("build crashed".to_string()),
        findings: vec![low],
        evaluator_version: "croc-gate-0.1.0".to_string(),
        evaluated_at_ms: 1_700_000_000_000,
    };
    assert!(matches!(
        result.validate(),
        Err(FindingsError::FailWithoutBlocker)
    ));

    // At least one high/critical finding: accepted.
    let result = GateResult {
        gate_name: "tests".to_string(),
        outcome: GateOutcome::Fail("build crashed".to_string()),
        findings: vec![sample_finding("f-1")],
        evaluator_version: "croc-gate-0.1.0".to_string(),
        evaluated_at_ms: 1_700_000_000_000,
    };
    result.validate().unwrap();
}

#[test]
fn gate_result_fail_rejects_empty_reason() {
    let result = GateResult {
        gate_name: "tests".to_string(),
        outcome: GateOutcome::Fail("  ".to_string()),
        findings: vec![sample_finding("f-1")],
        evaluator_version: "croc-gate-0.1.0".to_string(),
        evaluated_at_ms: 1_700_000_000_000,
    };
    assert!(matches!(
        result.validate(),
        Err(FindingsError::EmptyFailReason)
    ));
}

#[test]
fn gate_result_auto_fix_outcome_requires_auto_fix_findings() {
    // A carried ask-user finding inside an auto-fix outcome: rejected.
    let mut ask_user = sample_finding("f-1");
    ask_user.action = FindingAction::AskUser;
    let result = sample_gate_result(vec![ask_user]);
    assert!(matches!(
        result.validate(),
        Err(FindingsError::OutcomeActionMismatch {
            outcome,
            id,
            found: FindingAction::AskUser,
            expected: FindingAction::AutoFix,
        }) if outcome == "auto_fix" && id == "f-1"
    ));

    // Mixed auto-fix + no-op findings: rejected on the no-op one.
    let mut no_op = sample_finding("f-2");
    no_op.action = FindingAction::NoOp;
    let result = sample_gate_result(vec![sample_finding("f-1"), no_op]);
    assert!(matches!(
        result.validate(),
        Err(FindingsError::OutcomeActionMismatch { .. })
    ));

    // All auto-fix: accepted.
    sample_gate_result(vec![sample_finding("f-1"), sample_finding("f-2")])
        .validate()
        .unwrap();
}

#[test]
fn gate_result_ask_user_and_no_op_outcomes_require_matching_actions() {
    let mut ask_user = sample_finding("f-1");
    ask_user.action = FindingAction::AskUser;
    ask_user.permitted_repair_scope = vec![];
    ask_user.description = "irreversible deletion of prod rows".to_string();
    let result = GateResult {
        gate_name: "policy".to_string(),
        outcome: GateOutcome::AskUser(vec![ask_user.clone()]),
        findings: vec![ask_user],
        evaluator_version: "croc-gate-0.1.0".to_string(),
        evaluated_at_ms: 1_700_000_000_000,
    };
    result.validate().unwrap();

    let mut mismatch = result;
    mismatch.outcome = GateOutcome::AskUser(vec![sample_finding("f-2")]);
    assert!(matches!(
        mismatch.validate(),
        Err(FindingsError::OutcomeActionMismatch { .. })
    ));

    let mut no_op = sample_finding("f-1");
    no_op.action = FindingAction::NoOp;
    no_op.permitted_repair_scope = vec![];
    let result = GateResult {
        gate_name: "lint".to_string(),
        outcome: GateOutcome::NoOp(vec![no_op.clone()]),
        findings: vec![no_op],
        evaluator_version: "croc-gate-0.1.0".to_string(),
        evaluated_at_ms: 1_700_000_000_000,
    };
    result.validate().unwrap();
}

#[test]
fn gate_result_validation_rejects_empty_metadata() {
    let mut no_gate_name = sample_gate_result(vec![sample_finding("f-1")]);
    no_gate_name.gate_name = " ".to_string();
    assert!(matches!(
        no_gate_name.validate(),
        Err(FindingsError::EmptyGateName)
    ));

    let mut no_version = sample_gate_result(vec![sample_finding("f-1")]);
    no_version.evaluator_version = String::new();
    assert!(matches!(
        no_version.validate(),
        Err(FindingsError::EmptyEvaluatorVersion)
    ));

    let mut no_timestamp = sample_gate_result(vec![sample_finding("f-1")]);
    no_timestamp.evaluated_at_ms = 0;
    assert!(matches!(
        no_timestamp.validate(),
        Err(FindingsError::ZeroEvaluatedAtMs)
    ));
}

#[test]
fn gate_result_validates_carried_findings() {
    let mut broken = sample_finding("f-1");
    broken.evidence = String::new();
    let result = sample_gate_result(vec![broken]);
    assert!(matches!(
        result.validate(),
        Err(FindingsError::EmptyEvidence)
    ));
}

#[test]
fn gate_result_denies_unknown_fields() {
    let json = r#"{
  "gate_name": "tests",
  "outcome": "pass",
  "findings": [],
  "evaluator_version": "croc-gate-0.1.0",
  "evaluated_at_ms": 1700000000000,
  "surprise": "nope"
}"#;
    let error = GateResult::from_json(json).unwrap_err();
    assert!(error.to_string().contains("unknown field"));
}

#[test]
fn gate_result_round_trips_through_json() {
    let result = sample_gate_result(vec![sample_finding("f-1")]);
    let json = result.to_json().unwrap();
    let restored = GateResult::from_json(&json).unwrap();
    assert_eq!(restored, result);
}

#[test]
fn gate_outcome_pass_and_fail_predicates() {
    assert!(GateOutcome::Pass.is_pass());
    assert!(!GateOutcome::Pass.is_fail());
    assert!(GateOutcome::Fail("x".to_string()).is_fail());
    assert!(!GateOutcome::Fail("x".to_string()).is_pass());
    assert!(!GateOutcome::AutoFix(vec![]).is_pass());
}

// ---------------------------------------------------------------------------
// Infrastructure failure classification
// ---------------------------------------------------------------------------

#[test]
fn classify_infrastructure_failure_recognizes_each_class() {
    assert_eq!(
        classify_infrastructure_failure("ci run cancelled by user"),
        InfrastructureFailure::CancelledCI
    );
    assert_eq!(
        classify_infrastructure_failure("cancelled"),
        InfrastructureFailure::CancelledCI
    );
    assert_eq!(
        classify_infrastructure_failure("flaky test infra: connection reset by peer"),
        InfrastructureFailure::FlakyInfrastructure
    );
    assert_eq!(
        classify_infrastructure_failure("transient: retry succeeds"),
        InfrastructureFailure::FlakyInfrastructure
    );
    assert_eq!(
        classify_infrastructure_failure("timed out after 3600s"),
        InfrastructureFailure::FlakyInfrastructure
    );
    assert_eq!(
        classify_infrastructure_failure("provider outage: 503 Service Unavailable"),
        InfrastructureFailure::ProviderOutage
    );
    assert_eq!(
        classify_infrastructure_failure("rate limit exceeded: 429"),
        InfrastructureFailure::ProviderOutage
    );
    assert_eq!(
        classify_infrastructure_failure("upstream internal server error"),
        InfrastructureFailure::ProviderOutage
    );
    assert_eq!(
        classify_infrastructure_failure("no space left on device"),
        InfrastructureFailure::EnvironmentExhaustion
    );
    assert_eq!(
        classify_infrastructure_failure("disk quota exhausted"),
        InfrastructureFailure::EnvironmentExhaustion
    );
    assert_eq!(
        classify_infrastructure_failure("out of memory: oom-killer"),
        InfrastructureFailure::EnvironmentExhaustion
    );
}

#[test]
fn classify_infrastructure_failure_is_case_insensitive() {
    assert_eq!(
        classify_infrastructure_failure("ENOSPC: No Space Left On Device"),
        InfrastructureFailure::EnvironmentExhaustion
    );
    assert_eq!(
        classify_infrastructure_failure("RATE LIMIT EXCEEDED"),
        InfrastructureFailure::ProviderOutage
    );
}

#[test]
fn classify_infrastructure_failure_unknown_for_code_defects() {
    assert_eq!(
        classify_infrastructure_failure("assertion failed: expected Some, got None"),
        InfrastructureFailure::Unknown
    );
    assert_eq!(
        classify_infrastructure_failure("compile error: missing semicolon"),
        InfrastructureFailure::Unknown
    );
    assert_eq!(
        classify_infrastructure_failure(""),
        InfrastructureFailure::Unknown
    );
}

#[test]
fn classify_infrastructure_failure_prefers_outage_over_environment() {
    // "quota" appears in the environment list; the provider phrase must
    // still win when both match (documented precedence).
    assert_eq!(
        classify_infrastructure_failure("provider quota exceeded (503)"),
        InfrastructureFailure::ProviderOutage
    );
}

// ---------------------------------------------------------------------------
// CROC-037 gate failure classification wiring
// ---------------------------------------------------------------------------

/// A fail gate result over an ENOSPC-style infrastructure reason.
fn infra_fail_gate_result() -> GateResult {
    GateResult {
        gate_name: "tests".to_string(),
        outcome: GateOutcome::Fail("ENOSPC: no space left on device".to_string()),
        findings: vec![sample_finding("f-1")],
        evaluator_version: "croc-gate-0.1.0".to_string(),
        evaluated_at_ms: 1_700_000_000_000,
    }
}

/// A fail gate result over a code-defect reason.
fn code_defect_fail_gate_result() -> GateResult {
    GateResult {
        gate_name: "tests".to_string(),
        outcome: GateOutcome::Fail("assertion failed: expected Some, got None".to_string()),
        findings: vec![sample_finding("f-1")],
        evaluator_version: "croc-gate-0.1.0".to_string(),
        evaluated_at_ms: 1_700_000_000_000,
    }
}

/// A passing gate result with no findings.
fn pass_gate_result() -> GateResult {
    GateResult {
        gate_name: "build".to_string(),
        outcome: GateOutcome::Pass,
        findings: vec![],
        evaluator_version: "croc-gate-0.1.0".to_string(),
        evaluated_at_ms: 1_700_000_000_000,
    }
}

#[test]
fn classify_gate_failure_classifies_only_fail_outcomes() {
    // ENOSPC infrastructure reason: environment exhaustion, not a code defect.
    assert_eq!(
        classify_gate_failure(&infra_fail_gate_result()),
        InfrastructureFailure::EnvironmentExhaustion
    );
    // Code-defect reason: unknown, a repair worker may run.
    assert_eq!(
        classify_gate_failure(&code_defect_fail_gate_result()),
        InfrastructureFailure::Unknown
    );
    // Non-fail outcomes have no failure to classify.
    assert_eq!(
        classify_gate_failure(&pass_gate_result()),
        InfrastructureFailure::Unknown
    );
    assert_eq!(
        classify_gate_failure(&sample_gate_result(vec![sample_finding("f-1")])),
        InfrastructureFailure::Unknown
    );
}

#[test]
fn gate_result_is_infrastructure_failure_predicate() {
    assert!(infra_fail_gate_result().is_infrastructure_failure());
    assert!(!code_defect_fail_gate_result().is_infrastructure_failure());
    assert!(!pass_gate_result().is_infrastructure_failure());
    assert!(!sample_gate_result(vec![sample_finding("f-1")]).is_infrastructure_failure());
}

#[test]
fn annotate_infrastructure_failure_appends_no_op_blocker() {
    let mut result = infra_fail_gate_result();
    assert!(result.annotate_infrastructure_failure());

    let infra = result
        .findings
        .iter()
        .find(|finding| finding.category == FindingCategory::Other("infrastructure".to_string()))
        .expect("infrastructure-classified blocker finding present");
    // Infrastructure failures are never auto-fixed: no-op action with an
    // empty repair scope is the enforcement.
    assert_eq!(infra.action, FindingAction::NoOp);
    assert!(infra.permitted_repair_scope.is_empty());
    assert_eq!(infra.severity, FindingSeverity::High);
    assert!(infra.is_blocker());
    assert!(infra.description.contains("EnvironmentExhaustion"));
    assert!(infra.evidence.contains("ENOSPC"));

    // The annotated result still validates: the fail-outcome blocker rule
    // is satisfied and a no-op finding needs no repair scope.
    result.validate().unwrap();
}

#[test]
fn annotate_infrastructure_failure_is_idempotent() {
    let mut result = infra_fail_gate_result();
    assert!(result.annotate_infrastructure_failure());
    // A second enrichment appends nothing.
    assert!(!result.annotate_infrastructure_failure());
    let infra_count = result
        .findings
        .iter()
        .filter(|finding| finding.category == FindingCategory::Other("infrastructure".to_string()))
        .count();
    assert_eq!(infra_count, 1);
}

#[test]
fn annotate_infrastructure_failure_leaves_code_defects_untouched() {
    let mut code = code_defect_fail_gate_result();
    assert!(!code.annotate_infrastructure_failure());
    assert_eq!(code.findings.len(), 1);

    let mut pass = pass_gate_result();
    assert!(!pass.annotate_infrastructure_failure());
    assert!(pass.findings.is_empty());
}

#[test]
fn multiple_gate_results_classify_independently() {
    let infra = infra_fail_gate_result();
    let code = code_defect_fail_gate_result();
    assert_eq!(
        classify_gate_failure(&infra),
        InfrastructureFailure::EnvironmentExhaustion
    );
    assert_eq!(classify_gate_failure(&code), InfrastructureFailure::Unknown);
    // One infrastructure, one code defect: the coordinator can distinguish
    // per gate and must repair only the code one.
    assert!(infra.is_infrastructure_failure());
    assert!(!code.is_infrastructure_failure());
}

// ---------------------------------------------------------------------------
// CROC-037 service-level gate failure classification
// ---------------------------------------------------------------------------

#[test]
fn has_infrastructure_failure_reads_persisted_gate_result() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("gate-infra");
    env.service
        .write_artifact_json(&job_id, ArtifactKind::GateResult, &infra_fail_gate_result())
        .unwrap();

    assert_eq!(
        env.service.classify_gate_failure(&job_id).unwrap(),
        InfrastructureFailure::EnvironmentExhaustion
    );
    assert!(env.service.has_infrastructure_failure(&job_id).unwrap());
}

#[test]
fn has_infrastructure_failure_is_false_for_code_defect_and_missing_gate_result() {
    let env = TestEnv::enabled();

    let code_job = env.start_job("gate-code");
    env.service
        .write_artifact_json(
            &code_job,
            ArtifactKind::GateResult,
            &code_defect_fail_gate_result(),
        )
        .unwrap();
    assert_eq!(
        env.service.classify_gate_failure(&code_job).unwrap(),
        InfrastructureFailure::Unknown
    );
    assert!(!env.service.has_infrastructure_failure(&code_job).unwrap());

    // A job that never ran a gate has no failure to classify.
    let empty_job = env.start_job("gate-none");
    assert_eq!(
        env.service.classify_gate_failure(&empty_job).unwrap(),
        InfrastructureFailure::Unknown
    );
    assert!(!env.service.has_infrastructure_failure(&empty_job).unwrap());
}

#[test]
fn has_infrastructure_failure_gates_on_jobs_core() {
    let env = TestEnv::disabled();
    let job_id: JobId = "00000000-0000-0000-0000-000000000000".parse().unwrap();
    assert!(matches!(
        env.service.has_infrastructure_failure(&job_id),
        Err(JobLifecycleError::JobsCoreDisabled)
    ));
}
