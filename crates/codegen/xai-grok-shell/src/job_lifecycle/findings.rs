//! CROC-034 typed findings and gate outcomes.
//!
//! This module owns the finding/gate schema: the typed finding an evaluator
//! or reviewer records (severity, action, category, evidence, repair scope),
//! the gate outcome vocabulary (`pass`, `auto-fix`, `ask-user`, `no-op`,
//! `fail`), and the durable per-gate [`GateResult`] artifact. The field
//! vocabulary matches the FINDING.md template
//! (`croc-project-plan-final/templates/FINDING.md`) and the quality-gate
//! docs (`croc-user-docs-final/docs/concepts/quality-gates.md`).
//!
//! Every struct denies unknown fields so a forward or foreign writer cannot
//! silently drop first-class fields on any handoff, matching the CROC-030
//! work packet convention. Every type carries a `validate()` that must be
//! called before persistence.
//!
//! This slice is types, failure classification, and the CROC-037 gate
//! failure wiring: the predicates and enrichment the coordinator uses so a
//! transient infrastructure failure is surfaced as an infrastructure
//! finding (`action = no_op`, never auto-fixed) instead of a code defect.
//! The gate *engine* (running evaluators, dispatching findings to repair
//! workers, and wiring outcomes into the coordinator) is a later step.

use serde::{Deserialize, Serialize};

/// The action an evaluator assigns to a finding, per the FINDING.md
/// template: what (if anything) may happen as a result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingAction {
    /// Objective, evidenced finding within the permitted repair scope; a
    /// separate repair worker may fix it and the gate reruns.
    AutoFix,
    /// Product choice, irreversible action, policy ambiguity, or
    /// high-risk uncertainty; the user must decide.
    AskUser,
    /// Useful observation that does not block the current objective.
    NoOp,
}

/// Severity of a finding. `High` and `Critical` are blockers: a `fail` gate
/// outcome must carry at least one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingSeverity {
    Info,
    Low,
    Medium,
    High,
    Critical,
}

/// What a finding is about. `Other` carries a free-form name so a rubric
/// can introduce a category without a schema change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingCategory {
    Correctness,
    Security,
    Performance,
    Style,
    TestCoverage,
    Documentation,
    Architecture,
    Other(String),
}

/// Lifecycle status of a finding, tracked from discovery through repair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingStatus {
    Open,
    Accepted,
    Rejected,
    Fixed,
    Verified,
    Deferred,
}

/// A typed finding (CROC-034). Replaces the CROC-022 string-fields stub;
/// the gate engine and the repair worker consume this schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finding {
    /// Stable finding identifier (e.g. `F-1`).
    pub id: String,
    pub severity: FindingSeverity,
    pub action: FindingAction,
    pub category: FindingCategory,
    /// The observed problem, without proposing an unrelated redesign.
    pub description: String,
    /// Exact files, lines, logs, evaluator results, or reproduction steps.
    pub evidence: String,
    /// File/line reference, when a single location applies (e.g.
    /// `crates/api/src/lib.rs:42`).
    pub affected_location: Option<String>,
    /// Which acceptance criterion the finding violates, when one applies.
    pub violated_criterion: Option<String>,
    /// What the repair worker is allowed to change. An `auto-fix` finding
    /// must declare a non-empty scope.
    pub permitted_repair_scope: Vec<String>,
    pub status: FindingStatus,
}

impl Finding {
    /// Validates every field that can be checked before persistence.
    pub fn validate(&self) -> Result<(), FindingsError> {
        if self.id.trim().is_empty() {
            return Err(FindingsError::EmptyId);
        }
        if self.description.trim().is_empty() {
            return Err(FindingsError::EmptyDescription);
        }
        if self.evidence.trim().is_empty() {
            return Err(FindingsError::EmptyEvidence);
        }
        if let Some(location) = &self.affected_location {
            if location.trim().is_empty() {
                return Err(FindingsError::EmptyAffectedLocation);
            }
        }
        if let Some(criterion) = &self.violated_criterion {
            if criterion.trim().is_empty() {
                return Err(FindingsError::EmptyViolatedCriterion);
            }
        }
        if let FindingCategory::Other(name) = &self.category {
            if name.trim().is_empty() {
                return Err(FindingsError::EmptyOtherCategory);
            }
        }
        for (index, scope) in self.permitted_repair_scope.iter().enumerate() {
            if scope.trim().is_empty() {
                return Err(FindingsError::EmptyRepairScopeEntry { index });
            }
        }
        if self.action == FindingAction::AutoFix && self.permitted_repair_scope.is_empty() {
            return Err(FindingsError::AutoFixWithoutRepairScope);
        }
        Ok(())
    }

    /// Whether this finding blocks the gate: severity `high` or `critical`.
    /// A `fail` outcome must carry at least one blocker finding.
    pub fn is_blocker(&self) -> bool {
        matches!(
            self.severity,
            FindingSeverity::High | FindingSeverity::Critical
        )
    }

    /// Validates and serializes as pretty JSON.
    pub fn to_json(&self) -> Result<String, FindingsError> {
        self.validate()?;
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Parses and validates from JSON.
    pub fn from_json(text: &str) -> Result<Self, FindingsError> {
        let finding: Finding = serde_json::from_str(text)?;
        finding.validate()?;
        Ok(finding)
    }
}

/// The outcome of one gate evaluation, per the quality-gates doc:
/// pass, auto-fix, ask-user, no-op, or fail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateOutcome {
    /// Continue or complete.
    Pass,
    /// Objective, evidenced findings within allowed repair scope; the
    /// carried findings must all have `action = auto_fix`.
    AutoFix(Vec<Finding>),
    /// Product choice, irreversible action, or policy ambiguity; the
    /// carried findings must all have `action = ask_user`.
    AskUser(Vec<Finding>),
    /// Observations that do not block the objective; the carried findings
    /// must all have `action = no_op`.
    NoOp(Vec<Finding>),
    /// Unrecoverable infrastructure or gate failure. The reason names the
    /// failure; the result's `findings` must contain at least one blocker
    /// finding documenting it.
    Fail(String),
}

impl GateOutcome {
    pub fn is_pass(&self) -> bool {
        matches!(self, GateOutcome::Pass)
    }

    pub fn is_fail(&self) -> bool {
        matches!(self, GateOutcome::Fail(_))
    }
}

/// The durable record of one gate evaluation: which gate ran, with which
/// evaluator, when, and what it concluded. Persisted as the
/// `gate_result.json` artifact (CROC-034).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GateResult {
    /// Canonical gate name (e.g. `tests`, `build`, `security`).
    pub gate_name: String,
    pub outcome: GateOutcome,
    /// Every finding the gate recorded, including the blocker(s) behind a
    /// `fail` outcome.
    pub findings: Vec<Finding>,
    /// Evaluator that produced the result (e.g. `croc-gate-0.1.0`).
    pub evaluator_version: String,
    /// Milliseconds since the Unix epoch.
    pub evaluated_at_ms: u64,
}

impl GateResult {
    /// Validates the result before persistence:
    /// - `gate_name`, `evaluator_version`, and `evaluated_at_ms` are
    ///   required;
    /// - every finding validates;
    /// - `auto_fix`/`ask_user`/`no_op` outcomes carry only findings whose
    ///   action matches the outcome;
    /// - a `fail` outcome names a reason and carries at least one blocker
    ///   finding (severity `high` or `critical`).
    pub fn validate(&self) -> Result<(), FindingsError> {
        if self.gate_name.trim().is_empty() {
            return Err(FindingsError::EmptyGateName);
        }
        if self.evaluator_version.trim().is_empty() {
            return Err(FindingsError::EmptyEvaluatorVersion);
        }
        if self.evaluated_at_ms == 0 {
            return Err(FindingsError::ZeroEvaluatedAtMs);
        }
        for finding in &self.findings {
            finding.validate()?;
        }
        match &self.outcome {
            GateOutcome::Pass => {}
            GateOutcome::AutoFix(findings) => {
                validate_outcome_findings("auto_fix", findings, FindingAction::AutoFix)?;
            }
            GateOutcome::AskUser(findings) => {
                validate_outcome_findings("ask_user", findings, FindingAction::AskUser)?;
            }
            GateOutcome::NoOp(findings) => {
                validate_outcome_findings("no_op", findings, FindingAction::NoOp)?;
            }
            GateOutcome::Fail(reason) => {
                if reason.trim().is_empty() {
                    return Err(FindingsError::EmptyFailReason);
                }
                if !self.findings.iter().any(Finding::is_blocker) {
                    return Err(FindingsError::FailWithoutBlocker);
                }
            }
        }
        Ok(())
    }

    /// Validates and serializes as pretty JSON.
    pub fn to_json(&self) -> Result<String, FindingsError> {
        self.validate()?;
        Ok(serde_json::to_string_pretty(self)?)
    }

    /// Parses and validates from JSON.
    pub fn from_json(text: &str) -> Result<Self, FindingsError> {
        let result: GateResult = serde_json::from_str(text)?;
        result.validate()?;
        Ok(result)
    }

    /// Whether this result's `fail` outcome classifies as an
    /// infrastructure failure (anything but `Unknown`, CROC-037). The
    /// coordinator checks this before dispatching a repair worker: an
    /// infrastructure failure must never trigger code repair.
    pub fn is_infrastructure_failure(&self) -> bool {
        classify_gate_failure(self) != InfrastructureFailure::Unknown
    }

    /// Enriches a `fail` result whose reason classifies as an
    /// infrastructure failure (CROC-037) with the infrastructure blocker
    /// finding: `category = other("infrastructure")`, `action = no_op`
    /// (infrastructure failures are never auto-fixed), severity `high`
    /// (satisfying the fail-outcome blocker rule).
    ///
    /// Idempotent: returns `false` and appends nothing when the outcome is
    /// not a classified infrastructure failure or the finding is already
    /// present, so repeated enrichment before persistence can never
    /// duplicate the blocker.
    pub fn annotate_infrastructure_failure(&mut self) -> bool {
        let class = classify_gate_failure(self);
        if class == InfrastructureFailure::Unknown {
            return false;
        }
        if self.findings.iter().any(|finding| {
            finding.category == FindingCategory::Other("infrastructure".to_string())
                && finding.action == FindingAction::NoOp
        }) {
            return false;
        }
        let GateOutcome::Fail(reason) = &self.outcome else {
            unreachable!("classify_gate_failure is non-Unknown only for a Fail outcome");
        };
        self.findings.push(Finding {
            id: "infra-1".to_string(),
            severity: FindingSeverity::High,
            action: FindingAction::NoOp,
            category: FindingCategory::Other("infrastructure".to_string()),
            description: format!(
                "Infrastructure failure classified as {class:?}: {reason}; transient infrastructure failures must not trigger code repair"
            ),
            evidence: reason.clone(),
            affected_location: None,
            violated_criterion: None,
            permitted_repair_scope: vec![],
            status: FindingStatus::Open,
        });
        true
    }
}

/// Checks that every carried finding validates and matches the outcome's
/// action.
fn validate_outcome_findings(
    outcome: &str,
    findings: &[Finding],
    expected: FindingAction,
) -> Result<(), FindingsError> {
    for finding in findings {
        finding.validate()?;
        if finding.action != expected {
            return Err(FindingsError::OutcomeActionMismatch {
                outcome: outcome.to_string(),
                id: finding.id.clone(),
                found: finding.action,
                expected,
            });
        }
    }
    Ok(())
}

/// Classification of an infrastructure failure, per CROC-037: used to
/// distinguish infrastructure failures from code defects so that a
/// transient infrastructure failure never triggers code repair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InfrastructureFailure {
    /// The CI run was cancelled (user or system).
    CancelledCI,
    /// Flaky or transient infrastructure: retries may succeed.
    FlakyInfrastructure,
    /// Provider or service outage (5xx, rate limits, upstream errors).
    ProviderOutage,
    /// The environment is exhausted: disk, memory, quota, descriptors.
    EnvironmentExhaustion,
    /// Not recognized as an infrastructure failure; treat as a code defect
    /// (fail toward human review, not silent acceptance).
    #[serde(other)]
    Unknown,
}

/// Classifies a gate failure message as an infrastructure failure or
/// `Unknown` (a code defect). Deterministic, case-insensitive keyword
/// matching; the gate engine must not trigger code repair for anything but
/// `Unknown`-with-code-evidence.
pub fn classify_infrastructure_failure(error: &str) -> InfrastructureFailure {
    let text = error.to_lowercase();
    if contains_any(
        &text,
        &[
            "503",
            "502",
            "429",
            "rate limit",
            "rate_limit",
            "provider",
            "outage",
            "service unavailable",
            "internal server error",
            "upstream",
        ],
    ) {
        return InfrastructureFailure::ProviderOutage;
    }
    if contains_any(
        &text,
        &[
            "no space",
            "enospc",
            "disk",
            "out of memory",
            "oom",
            "memory limit",
            "quota",
            "exhaust",
            "too many open files",
        ],
    ) {
        return InfrastructureFailure::EnvironmentExhaustion;
    }
    if contains_any(&text, &["cancel"]) {
        return InfrastructureFailure::CancelledCI;
    }
    if contains_any(
        &text,
        &[
            "flaky",
            "transient",
            "intermittent",
            "spurious",
            "timeout",
            "timed out",
            "connection reset",
            "connection refused",
            "retry",
        ],
    ) {
        return InfrastructureFailure::FlakyInfrastructure;
    }
    InfrastructureFailure::Unknown
}

fn contains_any(text: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| text.contains(needle))
}

// ---------------------------------------------------------------------------
// Gate failure classification wiring (CROC-037)
// ---------------------------------------------------------------------------

/// Classifies a gate result's `fail` outcome as an infrastructure failure
/// or `Unknown` (a code defect), delegating to
/// [`classify_infrastructure_failure`]. Non-fail outcomes classify as
/// `Unknown`: there is nothing to distinguish.
///
/// CROC-037: the coordinator uses this (via
/// [`GateResult::is_infrastructure_failure`]) to decide whether a failed
/// gate may trigger code repair. Anything but `Unknown` must never
/// dispatch a repair worker.
pub fn classify_gate_failure(result: &GateResult) -> InfrastructureFailure {
    match &result.outcome {
        GateOutcome::Fail(reason) => classify_infrastructure_failure(reason),
        _ => InfrastructureFailure::Unknown,
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum FindingsError {
    #[error("finding id must not be empty")]
    EmptyId,
    #[error("finding description must not be empty")]
    EmptyDescription,
    #[error("finding evidence must not be empty")]
    EmptyEvidence,
    #[error("finding affected_location must not be empty when present")]
    EmptyAffectedLocation,
    #[error("finding violated_criterion must not be empty when present")]
    EmptyViolatedCriterion,
    #[error("finding category other must not be empty")]
    EmptyOtherCategory,
    #[error("finding permitted_repair_scope entry at index {index} must not be empty")]
    EmptyRepairScopeEntry { index: usize },
    #[error("auto-fix finding must declare a non-empty permitted_repair_scope")]
    AutoFixWithoutRepairScope,
    #[error("gate_name must not be empty")]
    EmptyGateName,
    #[error("evaluator_version must not be empty")]
    EmptyEvaluatorVersion,
    #[error("evaluated_at_ms must be greater than 0")]
    ZeroEvaluatedAtMs,
    #[error("fail outcome requires at least one blocker finding (severity high or critical)")]
    FailWithoutBlocker,
    #[error("fail reason must not be empty")]
    EmptyFailReason,
    #[error(
        "outcome {outcome} carries finding '{id}' with action {found:?}; expected {expected:?}"
    )]
    OutcomeActionMismatch {
        outcome: String,
        id: String,
        found: FindingAction,
        expected: FindingAction,
    },
    #[error("json parse error: {0}")]
    JsonParse(#[from] serde_json::Error),
}
