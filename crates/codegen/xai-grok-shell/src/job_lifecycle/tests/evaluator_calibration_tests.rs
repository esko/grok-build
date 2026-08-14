//! Tests for the CROC-066 evaluator calibration surface: noise
//! estimation, reliability, widening refusal, selection protocols recorded
//! before results, held-out exclusion, and meaningful-improvement gating.
//!
//! Calibration decisions are exercised with deterministic synthetic run
//! data (no processes, no wall-clock dependence in decisions);
//! `recorded_at_ms` is caller-supplied so the "recorded before results"
//! ordering is asserted on durable state, not timestamps.

use crate::croc::job_lifecycle::evaluator_calibration::{
    CalibrationError, CalibrationExpectation, CalibrationRun, EvaluatorCalibration,
    SelectionProtocol,
};
use crate::croc::job_lifecycle::executor::EvaluationRun;
use crate::croc::job_lifecycle::findings::{
    Finding, FindingAction, FindingCategory, FindingSeverity, FindingStatus, GateOutcome,
    GateResult,
};
use crate::croc::job_lifecycle::types::now_ms;
use crate::croc::job_lifecycle::JobLifecycleError;

use super::TestEnv;

/// A synthetic calibration run: passed iff the exit code is 0.
fn run(exit_code: i32) -> CalibrationRun {
    CalibrationRun {
        exit_code,
        duration_ms: 100,
        finding_count: if exit_code == 0 { 0 } else { 1 },
        passed: exit_code == 0,
    }
}

/// A synthetic pass run for the known-good baseline.
fn good() -> CalibrationRun {
    run(0)
}

/// A synthetic fail run for the known-bad baseline.
fn bad() -> CalibrationRun {
    run(1)
}

// ---------------------------------------------------------------------------
// Noise estimation (acceptance: "Noisy metrics use repeated measurements")
// ---------------------------------------------------------------------------

#[test]
fn noise_estimate_from_multiple_runs() {
    // Uncalibrated: noise is unknown (1.0), not reliable.
    let mut calibration = EvaluatorCalibration::new("tests");
    assert_eq!(calibration.noise_estimate, 1.0);
    assert!(!calibration.is_reliable);

    // Clean calibration: 2 known-good passes + 2 known-bad fails, no
    // contradictions → noise 0.0, reliable.
    calibration.record_run(good(), CalibrationExpectation::KnownGood);
    calibration.record_run(good(), CalibrationExpectation::KnownGood);
    calibration.record_run(bad(), CalibrationExpectation::KnownBad);
    calibration.record_run(bad(), CalibrationExpectation::KnownBad);
    assert_eq!(calibration.noise_estimate, 0.0);
    assert!(calibration.is_reliable);

    // A known-good run that failed is a contradiction: 1 of 4 runs
    // contradicts its declared baseline → noise 0.25, not reliable.
    let mut noisy = EvaluatorCalibration::new("tests");
    noisy.record_run(good(), CalibrationExpectation::KnownGood);
    noisy.record_run(run(1), CalibrationExpectation::KnownGood);
    noisy.record_run(bad(), CalibrationExpectation::KnownBad);
    noisy.record_run(bad(), CalibrationExpectation::KnownBad);
    assert_eq!(noisy.noise_estimate, 0.25);
    assert!(!noisy.is_reliable);

    // A known-bad run that passed is a contradiction too.
    let mut flaky = EvaluatorCalibration::new("tests");
    flaky.record_run(good(), CalibrationExpectation::KnownGood);
    flaky.record_run(good(), CalibrationExpectation::KnownGood);
    flaky.record_run(bad(), CalibrationExpectation::KnownBad);
    flaky.record_run(run(0), CalibrationExpectation::KnownBad);
    assert_eq!(flaky.noise_estimate, 0.25);
    assert!(!flaky.is_reliable);
}

#[test]
fn repeated_measurement_required_when_noise_is_estimated() {
    // A perfectly clean calibration is the only one whose single
    // measurement is trusted.
    let mut clean = EvaluatorCalibration::new("tests");
    for _ in 0..2 {
        clean.record_run(good(), CalibrationExpectation::KnownGood);
        clean.record_run(bad(), CalibrationExpectation::KnownBad);
    }
    assert_eq!(clean.noise_estimate, 0.0);
    assert!(!clean.requires_repeated_measurement());

    // Any estimated noise (or unknown noise) demands repeated measurement.
    let mut noisy = EvaluatorCalibration::new("tests");
    noisy.record_run(run(1), CalibrationExpectation::KnownGood);
    noisy.record_run(bad(), CalibrationExpectation::KnownBad);
    assert!(noisy.requires_repeated_measurement());

    let uncalibrated = EvaluatorCalibration::new("tests");
    assert!(uncalibrated.requires_repeated_measurement());
}

// ---------------------------------------------------------------------------
// Widening refusal (acceptance: "Automatic widening is refused when
// calibration is unreliable")
// ---------------------------------------------------------------------------

#[test]
fn reliable_calibration_allows_widening() {
    let mut calibration = EvaluatorCalibration::new("tests");
    calibration.record_run(good(), CalibrationExpectation::KnownGood);
    calibration.record_run(good(), CalibrationExpectation::KnownGood);
    calibration.record_run(bad(), CalibrationExpectation::KnownBad);
    calibration.record_run(bad(), CalibrationExpectation::KnownBad);
    assert!(calibration.is_reliable);
    assert!(!calibration.refuse_automatic_widening());
}

#[test]
fn unreliable_calibration_refuses_widening() {
    // Uncalibrated: widening must fail toward human review.
    let uncalibrated = EvaluatorCalibration::new("tests");
    assert!(uncalibrated.refuse_automatic_widening());

    // Under-sampled: both baselines present but fewer than
    // MIN_CALIBRATION_RUNS total runs.
    let mut under_sampled = EvaluatorCalibration::new("tests");
    under_sampled.record_run(good(), CalibrationExpectation::KnownGood);
    under_sampled.record_run(bad(), CalibrationExpectation::KnownBad);
    assert!(under_sampled.refuse_automatic_widening());

    // One baseline never measured: the failure mode is unknown.
    let mut one_sided = EvaluatorCalibration::new("tests");
    for _ in 0..4 {
        one_sided.record_run(good(), CalibrationExpectation::KnownGood);
    }
    assert!(one_sided.refuse_automatic_widening());

    // Too noisy: a known-good run failed (noise 0.25 > 0.2).
    let mut noisy = EvaluatorCalibration::new("tests");
    noisy.record_run(good(), CalibrationExpectation::KnownGood);
    noisy.record_run(run(1), CalibrationExpectation::KnownGood);
    noisy.record_run(bad(), CalibrationExpectation::KnownBad);
    noisy.record_run(bad(), CalibrationExpectation::KnownBad);
    assert!(noisy.refuse_automatic_widening());
}

// ---------------------------------------------------------------------------
// Meaningful improvement thresholds (acceptance: "A fixture detects
// visible-score improvement with held-out regression")
// ---------------------------------------------------------------------------

#[test]
fn meaningful_improvement_threshold_gates_changes() {
    let calibration = EvaluatorCalibration::new("tests");
    assert_eq!(calibration.min_improvement_threshold, 0.05);

    // A gain of exactly the threshold is meaningful; anything below is not.
    assert!(calibration.improvement_meets_threshold(0.80, 0.85));
    assert!(!calibration.improvement_meets_threshold(0.80, 0.8499));
    // A regression is never meaningful.
    assert!(!calibration.improvement_meets_threshold(0.85, 0.80));
}

#[test]
fn confidence_aware_selection_requires_larger_gain_when_noisy() {
    // Clean evaluator: the confidence-aware margin equals the threshold.
    let mut clean = EvaluatorCalibration::new("tests");
    clean.record_run(good(), CalibrationExpectation::KnownGood);
    clean.record_run(good(), CalibrationExpectation::KnownGood);
    clean.record_run(bad(), CalibrationExpectation::KnownBad);
    clean.record_run(bad(), CalibrationExpectation::KnownBad);
    assert_eq!(clean.noise_estimate, 0.0);
    assert!(clean.confidence_aware_improvement(0.80, 0.85));
    assert!(!clean.confidence_aware_improvement(0.80, 0.8499));

    // Noisy evaluator (noise 0.25): the same 5% gain no longer clears the
    // confidence-aware margin; 30% (threshold + noise) does.
    let mut noisy = EvaluatorCalibration::new("tests");
    noisy.record_run(good(), CalibrationExpectation::KnownGood);
    noisy.record_run(run(1), CalibrationExpectation::KnownGood);
    noisy.record_run(bad(), CalibrationExpectation::KnownBad);
    noisy.record_run(bad(), CalibrationExpectation::KnownBad);
    assert_eq!(noisy.noise_estimate, 0.25);
    assert!(!noisy.confidence_aware_improvement(0.80, 0.85));
    assert!(noisy.confidence_aware_improvement(0.50, 0.80));
}

#[test]
fn held_out_regression_detects_gamed_improvement() {
    let mut calibration = EvaluatorCalibration::new("tests");
    calibration.record_run(good(), CalibrationExpectation::KnownGood);
    calibration.record_run(good(), CalibrationExpectation::KnownGood);
    calibration.record_run(bad(), CalibrationExpectation::KnownBad);
    calibration.record_run(bad(), CalibrationExpectation::KnownBad);

    // A visible-score improvement with the held-out score intact is
    // accepted.
    assert!(calibration.candidate_improves_with_held_out(
        0.80, 0.90, // visible: +10%
        0.70, 0.70, // held out: unchanged
    ));

    // The same visible improvement that regresses the held-out score is
    // refused: an improvement overfitted to the visible tests is detected.
    assert!(!calibration.candidate_improves_with_held_out(
        0.80, 0.90, // visible: +10%
        0.70, 0.65, // held out: -5%
    ));

    // A visible improvement below the meaningful threshold is refused
    // regardless of the held-out scores.
    assert!(!calibration.candidate_improves_with_held_out(
        0.80, 0.82, // visible: +2%
        0.70, 0.70,
    ));
}

// ---------------------------------------------------------------------------
// Selection protocol (acceptance: "Selection protocol is recorded before
// results"; "Held-out evaluators excluded from selection")
// ---------------------------------------------------------------------------

fn protocol(recorded_at_ms: u64) -> SelectionProtocol {
    SelectionProtocol {
        evaluator_order: vec![
            "tests".to_string(),
            "build".to_string(),
            "lint".to_string(),
        ],
        held_out_evaluators: vec!["regression".to_string()],
        recorded_at_ms,
    }
}

#[test]
fn selection_protocol_validate_rejects_malformed_protocols() {
    // Valid: held-out evaluators are disjoint from the selection order.
    protocol(1).validate().unwrap();

    // Empty selection order.
    let mut empty = protocol(1);
    empty.evaluator_order.clear();
    assert!(matches!(
        empty.validate(),
        Err(CalibrationError::EmptyEvaluatorOrder)
    ));

    // Zero recorded_at cannot prove the protocol preceded any result.
    let mut zero = protocol(0);
    zero.recorded_at_ms = 0;
    assert!(matches!(zero.validate(), Err(CalibrationError::ZeroRecordedAt)));

    // Duplicate names in the selection order.
    let mut duplicate = protocol(1);
    duplicate.evaluator_order.push("tests".to_string());
    assert!(matches!(
        duplicate.validate(),
        Err(CalibrationError::DuplicateEvaluator { name }) if name == "tests"
    ));

    // A held-out evaluator appearing in the selection order is excluded
    // from selection by construction: refused.
    let mut included = protocol(1);
    included.evaluator_order.push("regression".to_string());
    assert!(matches!(
        included.validate(),
        Err(CalibrationError::HeldOutInEvaluatorOrder { name }) if name == "regression"
    ));
}

#[test]
fn selection_protocol_round_trips_and_denies_unknown_fields() {
    let protocol = protocol(1);
    let json = serde_json::to_string(&protocol).unwrap();
    let parsed: SelectionProtocol = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed, protocol);

    let error = serde_json::from_str::<SelectionProtocol>(
        r#"{
            "evaluator_order": ["tests"],
            "held_out_evaluators": [],
            "recorded_at_ms": 1,
            "retries": 3
        }"#,
    )
    .unwrap_err();
    assert!(error.to_string().contains("unknown field"));
}

#[test]
fn calibration_round_trips_and_denies_unknown_fields() {
    let mut calibration = EvaluatorCalibration::new("tests");
    calibration.record_run(good(), CalibrationExpectation::KnownGood);
    calibration.record_run(bad(), CalibrationExpectation::KnownBad);
    let json = serde_json::to_string(&calibration).unwrap();
    let parsed: EvaluatorCalibration = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed, calibration);

    let error = serde_json::from_str::<EvaluatorCalibration>(
        r#"{
            "evaluator_name": "tests",
            "known_good_results": [],
            "known_bad_results": [],
            "noise_estimate": 1.0,
            "min_improvement_threshold": 0.05,
            "is_reliable": false,
            "trust": "full"
        }"#,
    )
    .unwrap_err();
    assert!(error.to_string().contains("unknown field"));
}

// ---------------------------------------------------------------------------
// EvaluationRun bridge (CROC-033/065 vocabulary)
// ---------------------------------------------------------------------------

#[test]
fn calibration_run_bridges_evaluation_run() {
    let passed = EvaluationRun {
        evaluator: "cargo".to_string(),
        gate_name: "tests".to_string(),
        exit_code: 0,
        stdout: String::new(),
        stderr: String::new(),
        duration_ms: 42,
        gate_result: GateResult {
            gate_name: "tests".to_string(),
            outcome: GateOutcome::Pass,
            findings: Vec::new(),
            evaluator_version: "croc-gate-0.1.0".to_string(),
            evaluated_at_ms: 1,
        },
    };
    let run = CalibrationRun::from(&passed);
    assert_eq!(run.exit_code, 0);
    assert_eq!(run.duration_ms, 42);
    assert_eq!(run.finding_count, 0);
    assert!(run.passed);

    let failed = EvaluationRun {
        evaluator: "cargo".to_string(),
        gate_name: "tests".to_string(),
        exit_code: 1,
        stdout: String::new(),
        stderr: "boom".to_string(),
        duration_ms: 7,
        gate_result: GateResult {
            gate_name: "tests".to_string(),
            outcome: GateOutcome::Fail("boom".to_string()),
            findings: vec![Finding {
                id: "f-1".to_string(),
                severity: FindingSeverity::High,
                action: FindingAction::NoOp,
                category: FindingCategory::Other("evaluator_exit".to_string()),
                description: "failed".to_string(),
                evidence: "boom".to_string(),
                affected_location: None,
                violated_criterion: None,
                permitted_repair_scope: Vec::new(),
                status: FindingStatus::Open,
            }],
            evaluator_version: "croc-gate-0.1.0".to_string(),
            evaluated_at_ms: 1,
        },
    };
    let run = CalibrationRun::from(&failed);
    assert_eq!(run.exit_code, 1);
    assert_eq!(run.duration_ms, 7);
    assert_eq!(run.finding_count, 1);
    assert!(!run.passed);
}

// ---------------------------------------------------------------------------
// Service wiring: durability, widening decisions, protocol ordering
// ---------------------------------------------------------------------------

#[test]
fn service_records_calibration_and_allows_widening_when_reliable() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("calibrate");

    for _ in 0..2 {
        env.service
            .record_calibration_run(
                &job_id,
                "tests",
                good(),
                CalibrationExpectation::KnownGood,
            )
            .unwrap();
        env.service
            .record_calibration_run(&job_id, "tests", bad(), CalibrationExpectation::KnownBad)
            .unwrap();
    }

    let calibration = env
        .service
        .calibration(&job_id, "tests")
        .expect("calibration reads back");
    assert_eq!(calibration.noise_estimate, 0.0);
    assert!(calibration.is_reliable);
    assert!(env
        .service
        .widening_allowed(&job_id, "tests")
        .expect("widening decision reads back"));

    // Durability: a process-equivalent reopen sees the same calibration.
    let reopened = env.reopen();
    let calibration = reopened
        .calibration(&job_id, "tests")
        .expect("calibration survives reopen");
    assert_eq!(calibration.noise_estimate, 0.0);
    assert!(calibration.is_reliable);
}

#[test]
fn service_refuses_widening_when_calibration_unreliable() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("calibrate-noisy");

    // Uncalibrated: refused.
    assert!(!env
        .service
        .widening_allowed(&job_id, "tests")
        .expect("uncalibrated decision reads back"));

    // A known-good run that failed makes the calibration noisy (0.25).
    env.service
        .record_calibration_run(&job_id, "tests", good(), CalibrationExpectation::KnownGood)
        .unwrap();
    env.service
        .record_calibration_run(&job_id, "tests", run(1), CalibrationExpectation::KnownGood)
        .unwrap();
    env.service
        .record_calibration_run(&job_id, "tests", bad(), CalibrationExpectation::KnownBad)
        .unwrap();
    env.service
        .record_calibration_run(&job_id, "tests", bad(), CalibrationExpectation::KnownBad)
        .unwrap();
    assert!(!env
        .service
        .widening_allowed(&job_id, "tests")
        .expect("noisy decision reads back"));
}

#[test]
fn service_rejects_empty_evaluator_name() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("calibrate-name");
    assert!(matches!(
        env.service
            .record_calibration_run(
                &job_id,
                "  ",
                good(),
                CalibrationExpectation::KnownGood
            ),
        Err(JobLifecycleError::Calibration(
            CalibrationError::EmptyEvaluatorName
        ))
    ));
}

#[test]
fn selection_protocol_recorded_before_results_is_durable() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("protocol");

    let fixed_at = now_ms() - 10;
    let protocol = protocol(fixed_at);
    env.service
        .record_selection_protocol(&job_id, &protocol)
        .expect("protocol recorded before any results");

    // Read back: the protocol is the fixed selection surface, with the
    // held-out evaluators excluded from the order.
    let read = env
        .service
        .selection_protocol(&job_id)
        .expect("protocol reads back")
        .expect("protocol exists");
    assert_eq!(read, protocol);
    assert_eq!(read.recorded_at_ms, fixed_at);

    // A protocol is fixed: a second protocol for the same job is refused.
    assert!(matches!(
        env.service.record_selection_protocol(&job_id, &protocol),
        Err(JobLifecycleError::Calibration(
            CalibrationError::SelectionProtocolAlreadyRecorded { .. }
        ))
    ));

    // Durability: a process-equivalent reopen still sees the fixed
    // protocol, and the job's calibration artifact exists alongside it.
    let reopened = env.reopen();
    let read = reopened
        .selection_protocol(&job_id)
        .expect("protocol survives reopen")
        .expect("protocol still exists");
    assert_eq!(read.recorded_at_ms, fixed_at);
    assert!(reopened
        .calibration(&job_id, "tests")
        .expect("calibration reads back")
        .known_good_results
        .is_empty());
}

#[test]
fn selection_protocol_cannot_be_recorded_after_results() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("protocol-late");

    // Results first: recording the protocol afterwards is refused — the
    // protocol must precede results, enforced durably.
    env.service
        .record_calibration_run(&job_id, "tests", good(), CalibrationExpectation::KnownGood)
        .unwrap();
    assert!(matches!(
        env.service.record_selection_protocol(&job_id, &protocol(now_ms())),
        Err(JobLifecycleError::Calibration(
            CalibrationError::SelectionProtocolAfterResults { .. }
        ))
    ));
    assert!(env
        .service
        .selection_protocol(&job_id)
        .expect("read back")
        .is_none());
}
