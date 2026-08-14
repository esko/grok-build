//! CROC-066 evaluator calibration and anti-gaming controls.
//!
//! This module owns the calibration surface the coordinator consults
//! before it widens a search or accepts an improvement claim:
//!
//! - [`EvaluatorCalibration`] accumulates known-good and known-bad
//!   baseline runs per evaluator (the CROC-004 fixture vocabulary:
//!   known-good patch vs buggy baseline), estimates the evaluator's noise
//!   as the fraction of runs whose observed outcome contradicts the
//!   declared baseline, and marks the calibration reliable only when both
//!   baselines are represented, the run count is sufficient, and the noise
//!   is within [`MAX_ACCEPTABLE_NOISE`].
//! - [`SelectionProtocol`] fixes, *before any results are observed*, which
//!   evaluators are in the selection order and which are held out (never
//!   eligible for selection). The job layer enforces the ordering
//!   durably: a protocol cannot be recorded after calibration results
//!   exist, and a job has exactly one fixed protocol.
//! - The selection helpers encode the anti-gaming invariants: an
//!   improvement must reach [`EvaluatorCalibration::min_improvement_threshold`]
//!   plus the estimated noise before a candidate is selected
//!   ([`EvaluatorCalibration::confidence_aware_improvement`]), any
//!   estimated noise demands repeated measurement
//!   ([`EvaluatorCalibration::requires_repeated_measurement`]), and a
//!   candidate that improves the visible score while regressing the
//!   held-out evaluators is refused
//!   ([`EvaluatorCalibration::candidate_improves_with_held_out`]) —
//!   an improvement overfitted to visible tests is detected, not
//!   accepted.
//!
//! The engine is pure (no I/O): [`super::service::JobLifecycleService`]
//! supplies the durability (reading/writing `calibration.json` and
//! `selection_protocol.json` through the artifact store) and the caller
//! supplies [`super::executor::EvaluationRun`] values; this module turns
//! them into [`CalibrationRun`]s via `From<&EvaluationRun>`.

use serde::{Deserialize, Serialize};

use super::executor::EvaluationRun;

/// Default minimum improvement a candidate must reach over the baseline
/// before it counts as a meaningful change (0.05 = 5%). Any gain below
/// this is measurement noise, not progress.
pub const DEFAULT_MIN_IMPROVEMENT_THRESHOLD: f64 = 0.05;

/// Highest acceptable noise fraction for a calibration to be considered
/// reliable (0.2 = 20% of runs contradict their declared baseline).
pub const MAX_ACCEPTABLE_NOISE: f64 = 0.2;

/// Minimum total calibration runs before a noise estimate is trusted at
/// all: 4 runs (2 per baseline) is the smallest sample that can express a
/// contradiction fraction.
pub const MIN_CALIBRATION_RUNS: usize = 4;

/// Any estimated noise above this fraction requires repeated measurement
/// before a single observation is trusted. Zero: a perfectly clean
/// calibration is the only one whose single measurement is trusted.
pub const NOISE_IGNORED_THRESHOLD: f64 = 0.0;

/// A candidate's held-out score may never fall below its baseline: any
/// regression refuses selection, so a visible-score gain gamed against the
/// visible tests is caught at the held-out boundary.
pub const HELD_OUT_REGRESSION_TOLERANCE: f64 = 0.0;

/// Epsilon absorbing binary floating-point representation error when
/// comparing decimal-derived scores (e.g. `0.85 - 0.80` parses to
/// `0.04999999999999999`). Not a measurement tolerance — measurement
/// noise is carried by `noise_estimate` and shrinks nothing.
pub const MEANINGFUL_GAIN_EPSILON: f64 = 1e-9;

/// The declared ground truth of one calibration run: which baseline the
/// evaluator ran against. The bucket is declared, never inferred from the
/// observed outcome — a known-good run that failed is a noise signal, not
/// a re-bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CalibrationExpectation {
    /// The run evaluated the known-good baseline (e.g. the fixture with
    /// `known-good.patch` applied); it is expected to pass.
    KnownGood,
    /// The run evaluated the known-bad baseline (e.g. the buggy fixture);
    /// it is expected to fail.
    KnownBad,
}

/// One calibration run of an evaluator against a declared baseline
/// (CROC-066). Carries exactly the observed outcome; the expectation is
/// carried by the bucket the run is recorded into.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CalibrationRun {
    /// Process exit code of the evaluator command.
    pub exit_code: i32,
    /// Wall time of the run in milliseconds.
    pub duration_ms: u64,
    /// Number of findings the run's gate result carried.
    pub finding_count: usize,
    /// Observed outcome: whether the gate passed.
    pub passed: bool,
}

impl From<&EvaluationRun> for CalibrationRun {
    /// Bridges the CROC-033/065 execution vocabulary: the observed outcome
    /// comes from the run's own `gate_result`, so the calibration sees the
    /// same truth the coordinator sees.
    fn from(run: &EvaluationRun) -> Self {
        Self {
            exit_code: run.exit_code,
            duration_ms: run.duration_ms,
            finding_count: run.gate_result.findings.len(),
            passed: run.gate_result.outcome.is_pass(),
        }
    }
}

/// Calibration state for one evaluator: known-good and known-bad baseline
/// results used to estimate noise and reliability (CROC-066).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvaluatorCalibration {
    /// Stable evaluator name, matching [`super::evaluator_registry::EvaluatorSpec::name`].
    pub evaluator_name: String,
    /// Runs of the evaluator against the known-good baseline.
    pub known_good_results: Vec<CalibrationRun>,
    /// Runs of the evaluator against the known-bad baseline.
    pub known_bad_results: Vec<CalibrationRun>,
    /// Fraction of unreliable results in 0.0–1.0: runs whose observed
    /// outcome contradicts their declared baseline. `1.0` when nothing is
    /// calibrated yet (unknown fails toward human review).
    pub noise_estimate: f64,
    /// Minimum improvement required before a candidate change is
    /// meaningful, e.g. 0.05 = 5% improvement required.
    pub min_improvement_threshold: f64,
    /// False when calibration is too noisy, under-sampled, or absent:
    /// automatic widening must be refused.
    pub is_reliable: bool,
}

impl EvaluatorCalibration {
    /// An uncalibrated evaluator: no runs, unknown noise (`1.0`), not
    /// reliable — widening is refused until calibration proves otherwise.
    pub fn new(evaluator_name: &str) -> Self {
        Self {
            evaluator_name: evaluator_name.to_string(),
            known_good_results: Vec::new(),
            known_bad_results: Vec::new(),
            noise_estimate: 1.0,
            min_improvement_threshold: DEFAULT_MIN_IMPROVEMENT_THRESHOLD,
            is_reliable: false,
        }
    }

    /// Records one run against the declared baseline and re-estimates
    /// noise and reliability. A contradiction (known-good run that failed,
    /// known-bad run that passed) raises the noise estimate rather than
    /// re-bucketing the run.
    pub fn record_run(&mut self, run: CalibrationRun, expectation: CalibrationExpectation) {
        match expectation {
            CalibrationExpectation::KnownGood => self.known_good_results.push(run),
            CalibrationExpectation::KnownBad => self.known_bad_results.push(run),
        }
        self.estimate_noise();
    }

    /// Recomputes `noise_estimate` and `is_reliable` from the current run
    /// data. The only field writer; the service calls it after every
    /// recorded run so the persisted fields never go stale.
    pub fn estimate_noise(&mut self) {
        let total = self.known_good_results.len() + self.known_bad_results.len();
        let contradictions = self
            .known_good_results
            .iter()
            .filter(|run| !run.passed)
            .count()
            + self
                .known_bad_results
                .iter()
                .filter(|run| run.passed)
                .count();
        self.noise_estimate = if total == 0 {
            1.0
        } else {
            contradictions as f64 / total as f64
        };
        self.is_reliable = self.compute_reliable(total);
    }

    /// Whether the current run data makes the calibration reliable; the
    /// single formula behind both the `is_reliable` field and
    /// [`Self::refuse_automatic_widening`], so the durable record and the
    /// decision can never diverge.
    fn compute_reliable(&self, total: usize) -> bool {
        !self.known_good_results.is_empty()
            && !self.known_bad_results.is_empty()
            && total >= MIN_CALIBRATION_RUNS
            && self.noise_estimate <= MAX_ACCEPTABLE_NOISE
    }

    /// True when automatic widening should be refused: calibration is
    /// absent, under-sampled, or too noisy. Recomputed from the run data
    /// (never trusted from a stale field); unclassified evaluators fail
    /// toward human review, not silent acceptance.
    pub fn refuse_automatic_widening(&self) -> bool {
        let total = self.known_good_results.len() + self.known_bad_results.len();
        !self.compute_reliable(total)
    }

    /// Whether a candidate's raw score gain reaches the meaningful
    /// improvement threshold. The deterministic boundary: a gain of
    /// exactly `min_improvement_threshold` is meaningful
    /// ([`MEANINGFUL_GAIN_EPSILON`] absorbs binary-float representation
    /// error of decimal-derived scores).
    pub fn improvement_meets_threshold(&self, baseline_score: f64, candidate_score: f64) -> bool {
        candidate_score - baseline_score + MEANINGFUL_GAIN_EPSILON
            >= self.min_improvement_threshold
    }

    /// Confidence-aware selection for noisy metrics (CROC-066): the
    /// candidate must beat the baseline by the meaningful threshold PLUS
    /// the estimated noise fraction before it is selected. A noisy
    /// evaluator therefore demands a larger observed gain than a clean
    /// one. The same representation epsilon applies; measurement
    /// uncertainty is the `noise_estimate` term, not an epsilon.
    pub fn confidence_aware_improvement(&self, baseline_score: f64, candidate_score: f64) -> bool {
        candidate_score - baseline_score + MEANINGFUL_GAIN_EPSILON
            >= self.min_improvement_threshold + self.noise_estimate
    }

    /// True when a single measurement of this evaluator is not enough to
    /// trust a selection decision: any estimated noise (or an uncalibrated
    /// evaluator, whose noise is unknown) demands repeated measurement and
    /// the confidence-aware comparison.
    pub fn requires_repeated_measurement(&self) -> bool {
        self.noise_estimate > NOISE_IGNORED_THRESHOLD || !self.is_reliable
    }

    /// The fixture-level anti-gaming check (CROC-066 acceptance: "a
    /// fixture detects visible-score improvement with held-out
    /// regression"): a candidate is selected only when the visible-score
    /// gain is confidence-aware meaningful AND the held-out scores do not
    /// regress beyond [`HELD_OUT_REGRESSION_TOLERANCE`] (0.0: any
    /// regression refuses). An improvement overfitted to the visible
    /// tests while breaking the held-out regression is detected and
    /// refused, not accepted.
    pub fn candidate_improves_with_held_out(
        &self,
        baseline_visible: f64,
        candidate_visible: f64,
        baseline_held_out: f64,
        candidate_held_out: f64,
    ) -> bool {
        if !self.confidence_aware_improvement(baseline_visible, candidate_visible) {
            return false;
        }
        candidate_held_out >= baseline_held_out - HELD_OUT_REGRESSION_TOLERANCE
    }
}

impl Default for EvaluatorCalibration {
    fn default() -> Self {
        Self::new("")
    }
}

/// Selection protocol recorded BEFORE evaluator results are observed
/// (CROC-066): which evaluators are in the selection order and which are
/// held out. The job layer persists exactly one per job, fixed before any
/// calibration result exists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectionProtocol {
    /// The evaluators eligible for selection, in the order the coordinator
    /// will consult them.
    pub evaluator_order: Vec<String>,
    /// Evaluators excluded from selection entirely (regression-only
    /// checks): disjoint from `evaluator_order`.
    pub held_out_evaluators: Vec<String>,
    /// Milliseconds since the Unix epoch; when the protocol was fixed.
    /// Caller-provided so the "recorded before results" ordering is a
    /// durable, testable invariant rather than a timestamp race.
    pub recorded_at_ms: u64,
}

impl SelectionProtocol {
    /// Fail-closed validation before persistence:
    /// - the selection order is non-empty and free of duplicates;
    /// - `recorded_at_ms` is set (a zero timestamp cannot prove the
    ///   protocol preceded any result);
    /// - held-out evaluators are excluded from selection: disjoint from
    ///   `evaluator_order`.
    pub fn validate(&self) -> Result<(), CalibrationError> {
        if self.evaluator_order.is_empty() {
            return Err(CalibrationError::EmptyEvaluatorOrder);
        }
        if self.recorded_at_ms == 0 {
            return Err(CalibrationError::ZeroRecordedAt);
        }
        let mut seen = std::collections::HashSet::new();
        for name in &self.evaluator_order {
            if name.trim().is_empty() {
                return Err(CalibrationError::EmptyEvaluatorName);
            }
            if !seen.insert(name.clone()) {
                return Err(CalibrationError::DuplicateEvaluator { name: name.clone() });
            }
        }
        for name in &self.held_out_evaluators {
            if self.evaluator_order.iter().any(|ordered| ordered == name) {
                return Err(CalibrationError::HeldOutInEvaluatorOrder {
                    name: name.clone(),
                });
            }
        }
        Ok(())
    }
}

/// Validation and job-layer enforcement failures of the calibration
/// surface (CROC-066). Every variant is typed so a coordinator or tool can
/// name the exact defect.
#[derive(Debug, thiserror::Error)]
pub enum CalibrationError {
    #[error("evaluator name must not be empty")]
    EmptyEvaluatorName,
    #[error("selection protocol evaluator_order must not be empty")]
    EmptyEvaluatorOrder,
    #[error("selection protocol recorded_at_ms must be greater than 0")]
    ZeroRecordedAt,
    #[error("evaluator '{name}' appears more than once in the selection order")]
    DuplicateEvaluator { name: String },
    #[error(
        "held-out evaluator '{name}' must be excluded from selection; remove it from evaluator_order"
    )]
    HeldOutInEvaluatorOrder { name: String },
    #[error(
        "job {job_id} already has a fixed selection protocol; a protocol cannot be amended after it is recorded"
    )]
    SelectionProtocolAlreadyRecorded { job_id: String },
    #[error(
        "job {job_id} already has calibration results; the selection protocol must be recorded before results are observed"
    )]
    SelectionProtocolAfterResults { job_id: String },
}
