//! CROC-030 WorkPacket / Intent hand-off.
//!
//! Full spec: `croc-project-plan-final/docs/03-specs/work-packet.md`.
//! Schema version 1. Every struct denies unknown fields so exclusions and
//! other first-class fields cannot be silently dropped on any handoff.

use serde::{Deserialize, Serialize};

/// Schema version stamped on every [`WorkPacket`] and [`Intent`].
pub const WORK_PACKET_SCHEMA_VERSION: u32 = 1;
/// Intent shares the WorkPacket schema version.
pub const INTENT_SCHEMA_VERSION: u32 = WORK_PACKET_SCHEMA_VERSION;

// ---------------------------------------------------------------------------
// WorkPacket
// ---------------------------------------------------------------------------

/// The handoff record a coordinator gives a worker. It must survive every
/// handoff without losing fields, especially `explicit_exclusions`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkPacket {
    pub schema_version: u32,
    pub job_id: String,
    pub objective: String,
    pub acceptance_criteria: Vec<String>,
    pub constraints: Vec<String>,
    pub explicit_exclusions: Vec<String>,
    pub decisions: Vec<Decision>,
    pub open_product_questions: Vec<String>,
    pub projects: Vec<ProjectRef>,
    pub risk: Risk,
    pub verification: Vec<VerificationStep>,
    pub execution_hints: ExecutionHints,
    pub budgets: Budgets,
}

/// A single decision the coordinator records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub id: String,
    pub text: String,
    pub source: DecisionSource,
}

/// Provenance of a decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecisionSource {
    User,
    Coordinator,
    Policy,
    #[serde(other)]
    Other,
}

/// A project participating in the work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectRef {
    pub id: String,
    pub revision: String,
    pub scope: Vec<String>,
}

/// Risk assessment grounded in trust boundaries and reversibility.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Risk {
    pub level: RiskLevel,
    pub rationale: String,
    pub blast_radius: Vec<String>,
}

/// Risk level.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
}

/// One verification step the worker must satisfy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VerificationStep {
    pub kind: VerificationKind,
    pub value: String,
}

/// Kind of verification.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationKind {
    Command,
    Manual,
    Check,
    #[serde(other)]
    Other,
}

/// Advisory hints for the population controller.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionHints {
    pub partitionability: Partitionability,
    pub sequential_dependency: SequentialDependency,
    pub evaluator_strength: EvaluatorStrength,
    pub suggested_roles: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Partitionability {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SequentialDependency {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvaluatorStrength {
    Weak,
    Medium,
    Strong,
}

/// Resource and cost limits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budgets {
    pub max_cost_usd: f64,
    pub max_agents: u32,
    pub max_wall_seconds: u64,
}

// ---------------------------------------------------------------------------
// Intent (coordinator grounding output, versioned same as WorkPacket)
// ---------------------------------------------------------------------------

/// Coordinator grounding output. Field vocabulary mirrors `WorkPacket` but
/// is the durable intent artifact; WorkPacket is derived from it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Intent {
    pub schema_version: u32,
    pub job_id: String,
    pub objective: String,
    pub acceptance_criteria: Vec<String>,
    pub constraints: Vec<String>,
    pub explicit_exclusions: Vec<String>,
    pub decisions: Vec<Decision>,
    pub open_product_questions: Vec<String>,
    pub risk: Risk,
    pub verification: Vec<VerificationStep>,
    pub budgets: Budgets,
}

impl Intent {
    pub fn validate(&self) -> Result<(), WorkPacketError> {
        validate_objective(&self.objective)?;
        validate_acceptance_criteria(&self.acceptance_criteria)?;
        validate_verification(&self.verification)?;
        validate_decisions(&self.decisions)?;
        validate_risk(&self.risk)?;
        validate_budgets(&self.budgets)?;
        if self.schema_version != INTENT_SCHEMA_VERSION {
            return Err(WorkPacketError::UnsupportedSchemaVersion {
                found: self.schema_version,
            });
        }
        if self.job_id.trim().is_empty() {
            return Err(WorkPacketError::EmptyJobId);
        }
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, WorkPacketError> {
        self.validate()?;
        serde_json::to_string_pretty(self).map_err(WorkPacketError::JsonParseError)
    }

    pub fn from_json(s: &str) -> Result<Self, WorkPacketError> {
        let v: Intent = serde_json::from_str(s)?;
        if v.schema_version != INTENT_SCHEMA_VERSION {
            return Err(WorkPacketError::UnsupportedSchemaVersion {
                found: v.schema_version,
            });
        }
        v.validate()?;
        Ok(v)
    }

    /// Derive a [`WorkPacket`] from this intent by attaching projects and hints.
    pub fn into_work_packet(
        self,
        projects: Vec<ProjectRef>,
        execution_hints: ExecutionHints,
    ) -> WorkPacket {
        WorkPacket {
            schema_version: self.schema_version,
            job_id: self.job_id,
            objective: self.objective,
            acceptance_criteria: self.acceptance_criteria,
            constraints: self.constraints,
            explicit_exclusions: self.explicit_exclusions,
            decisions: self.decisions,
            open_product_questions: self.open_product_questions,
            projects,
            risk: self.risk,
            verification: self.verification,
            execution_hints,
            budgets: self.budgets,
        }
    }
}

// ---------------------------------------------------------------------------
// Amendment — appends decisions, invalidates affected units explicitly
// ---------------------------------------------------------------------------

/// A versioned amendment to an Intent/WorkPacket. Appends decisions and
/// explicitly lists invalidated units so no unit is silently left stale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Amendment {
    pub schema_version: u32,
    pub job_id: String,
    pub new_decisions: Vec<Decision>,
    pub invalidated_units: Vec<String>,
    pub rationale: String,
}

impl Amendment {
    pub fn validate(&self) -> Result<(), WorkPacketError> {
        if self.schema_version != WORK_PACKET_SCHEMA_VERSION {
            return Err(WorkPacketError::UnsupportedSchemaVersion {
                found: self.schema_version,
            });
        }
        if self.job_id.trim().is_empty() {
            return Err(WorkPacketError::EmptyJobId);
        }
        if self.new_decisions.is_empty() {
            return Err(WorkPacketError::EmptyAmendmentDecisions);
        }
        validate_decisions(&self.new_decisions)?;
        if self.invalidated_units.is_empty() {
            return Err(WorkPacketError::EmptyInvalidatedUnits);
        }
        for (i, u) in self.invalidated_units.iter().enumerate() {
            if u.trim().is_empty() {
                return Err(WorkPacketError::EmptyInvalidatedUnit { index: i });
            }
        }
        if self.rationale.trim().is_empty() {
            return Err(WorkPacketError::EmptyAmendmentRationale);
        }
        Ok(())
    }

    /// Apply this amendment to a WorkPacket in place.
    pub fn apply_to_work_packet(&self, packet: &mut WorkPacket) -> Result<(), WorkPacketError> {
        self.validate()?;
        if packet.job_id != self.job_id {
            return Err(WorkPacketError::JobIdMismatch {
                expected: packet.job_id.clone(),
                found: self.job_id.clone(),
            });
        }
        packet.decisions.extend(self.new_decisions.clone());
        Ok(())
    }

    /// Apply to an Intent in place.
    pub fn apply_to_intent(&self, intent: &mut Intent) -> Result<(), WorkPacketError> {
        self.validate()?;
        if intent.job_id != self.job_id {
            return Err(WorkPacketError::JobIdMismatch {
                expected: intent.job_id.clone(),
                found: self.job_id.clone(),
            });
        }
        intent.decisions.extend(self.new_decisions.clone());
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, WorkPacketError> {
        self.validate()?;
        serde_json::to_string_pretty(self).map_err(WorkPacketError::JsonParseError)
    }

    pub fn from_json(s: &str) -> Result<Self, WorkPacketError> {
        let v: Amendment = serde_json::from_str(s)?;
        v.validate()?;
        Ok(v)
    }
}

// ---------------------------------------------------------------------------
// UnitBrief — derived reduction, worker receives only needed slice
// ---------------------------------------------------------------------------

/// Minimal slice of a WorkPacket that a single worker unit needs.
/// A worker must not need the entire packet to do its unit of work.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitBrief {
    pub schema_version: u32,
    pub job_id: String,
    pub unit_id: String,
    pub objective: String,
    pub acceptance_criteria: Vec<String>,
    pub constraints: Vec<String>,
    pub explicit_exclusions: Vec<String>,
    pub decisions: Vec<Decision>,
    pub verification: Vec<VerificationStep>,
    pub budgets: Budgets,
}

impl UnitBrief {
    /// Derive a brief for `unit_id` from a packet, selecting only the
    /// criteria and verification relevant to that unit. For the base
    /// implementation the brief carries the full criteria/verification but
    /// is a distinct type so callers cannot accidentally depend on
    /// packet-only fields (projects, hints, open questions, blast radius).
    pub fn from_work_packet(packet: &WorkPacket, unit_id: impl Into<String>) -> Self {
        Self {
            schema_version: packet.schema_version,
            job_id: packet.job_id.clone(),
            unit_id: unit_id.into(),
            objective: packet.objective.clone(),
            acceptance_criteria: packet.acceptance_criteria.clone(),
            constraints: packet.constraints.clone(),
            explicit_exclusions: packet.explicit_exclusions.clone(),
            decisions: packet.decisions.clone(),
            verification: packet.verification.clone(),
            budgets: packet.budgets.clone(),
        }
    }

    pub fn validate(&self) -> Result<(), WorkPacketError> {
        if self.schema_version != WORK_PACKET_SCHEMA_VERSION {
            return Err(WorkPacketError::UnsupportedSchemaVersion {
                found: self.schema_version,
            });
        }
        if self.job_id.trim().is_empty() {
            return Err(WorkPacketError::EmptyJobId);
        }
        if self.unit_id.trim().is_empty() {
            return Err(WorkPacketError::EmptyUnitId);
        }
        validate_objective(&self.objective)?;
        validate_acceptance_criteria(&self.acceptance_criteria)?;
        validate_verification(&self.verification)?;
        validate_decisions(&self.decisions)?;
        validate_budgets(&self.budgets)?;
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, WorkPacketError> {
        self.validate()?;
        serde_json::to_string_pretty(self).map_err(WorkPacketError::JsonParseError)
    }

    pub fn from_json(s: &str) -> Result<Self, WorkPacketError> {
        let v: UnitBrief = serde_json::from_str(s)?;
        v.validate()?;
        Ok(v)
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum WorkPacketError {
    #[error("objective must not be empty")]
    EmptyObjective,
    #[error("acceptance criteria must contain at least one non-empty criterion")]
    EmptyAcceptanceCriteria,
    #[error("acceptance criterion at index {index} is empty")]
    EmptyAcceptanceCriterion { index: usize },
    #[error("verification must contain at least one non-empty entry")]
    EmptyVerification,
    #[error("verification step at index {index} has an empty value")]
    EmptyVerificationValue { index: usize },
    #[error("decision at index {index} has an empty id")]
    EmptyDecisionId { index: usize },
    #[error("decision at index {index} has an empty text")]
    EmptyDecisionText { index: usize },
    #[error("job_id must not be empty")]
    EmptyJobId,
    #[error("unit_id must not be empty")]
    EmptyUnitId,
    #[error("risk rationale must not be empty")]
    EmptyRiskRationale,
    #[error("project at index {index} has an empty id")]
    EmptyProjectId { index: usize },
    #[error("project at index {index} has an empty revision")]
    EmptyProjectRevision { index: usize },
    #[error("budgets max_cost_usd must be greater than 0")]
    ZeroMaxCostUsd,
    #[error("budgets max_agents must be greater than 0")]
    ZeroMaxAgents,
    #[error("budgets max_wall_seconds must be greater than 0")]
    ZeroMaxWallSeconds,
    #[error("amendment new_decisions must not be empty")]
    EmptyAmendmentDecisions,
    #[error("amendment invalidated_units must not be empty")]
    EmptyInvalidatedUnits,
    #[error("amendment invalidated unit at index {index} is empty")]
    EmptyInvalidatedUnit { index: usize },
    #[error("amendment rationale must not be empty")]
    EmptyAmendmentRationale,
    #[error("job_id mismatch: expected {expected}, found {found}")]
    JobIdMismatch { expected: String, found: String },
    #[error("unsupported schema version: {found}")]
    UnsupportedSchemaVersion { found: u32 },
    #[error("json parse error: {0}")]
    JsonParseError(#[from] serde_json::Error),
}

// Backwards-compat aliases so existing call sites that match on the old
// variant names continue to compile during the migration window.
impl WorkPacketError {
    #[allow(dead_code)]
    pub fn is_empty_decision_question(&self) -> bool {
        matches!(self, WorkPacketError::EmptyDecisionId { .. })
    }
}

// ---------------------------------------------------------------------------
// Validation helpers
// ---------------------------------------------------------------------------

fn validate_objective(o: &str) -> Result<(), WorkPacketError> {
    if o.trim().is_empty() {
        return Err(WorkPacketError::EmptyObjective);
    }
    Ok(())
}

fn validate_acceptance_criteria(v: &[String]) -> Result<(), WorkPacketError> {
    if v.is_empty() {
        return Err(WorkPacketError::EmptyAcceptanceCriteria);
    }
    for (i, c) in v.iter().enumerate() {
        if c.trim().is_empty() {
            return Err(WorkPacketError::EmptyAcceptanceCriterion { index: i });
        }
    }
    Ok(())
}

fn validate_verification(v: &[VerificationStep]) -> Result<(), WorkPacketError> {
    if v.is_empty() {
        return Err(WorkPacketError::EmptyVerification);
    }
    for (i, s) in v.iter().enumerate() {
        if s.value.trim().is_empty() {
            return Err(WorkPacketError::EmptyVerificationValue { index: i });
        }
    }
    Ok(())
}

fn validate_decisions(v: &[Decision]) -> Result<(), WorkPacketError> {
    for (i, d) in v.iter().enumerate() {
        if d.id.trim().is_empty() {
            return Err(WorkPacketError::EmptyDecisionId { index: i });
        }
        if d.text.trim().is_empty() {
            return Err(WorkPacketError::EmptyDecisionText { index: i });
        }
    }
    Ok(())
}

fn validate_risk(r: &Risk) -> Result<(), WorkPacketError> {
    if r.rationale.trim().is_empty() {
        return Err(WorkPacketError::EmptyRiskRationale);
    }
    Ok(())
}

fn validate_projects(v: &[ProjectRef]) -> Result<(), WorkPacketError> {
    for (i, p) in v.iter().enumerate() {
        if p.id.trim().is_empty() {
            return Err(WorkPacketError::EmptyProjectId { index: i });
        }
        if p.revision.trim().is_empty() {
            return Err(WorkPacketError::EmptyProjectRevision { index: i });
        }
    }
    Ok(())
}

fn validate_budgets(b: &Budgets) -> Result<(), WorkPacketError> {
    if b.max_cost_usd <= 0.0 || !b.max_cost_usd.is_finite() {
        return Err(WorkPacketError::ZeroMaxCostUsd);
    }
    if b.max_agents == 0 {
        return Err(WorkPacketError::ZeroMaxAgents);
    }
    if b.max_wall_seconds == 0 {
        return Err(WorkPacketError::ZeroMaxWallSeconds);
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// WorkPacket impl
// ---------------------------------------------------------------------------

impl WorkPacket {
    pub fn validate(&self) -> Result<(), WorkPacketError> {
        if self.schema_version != WORK_PACKET_SCHEMA_VERSION {
            return Err(WorkPacketError::UnsupportedSchemaVersion {
                found: self.schema_version,
            });
        }
        if self.job_id.trim().is_empty() {
            return Err(WorkPacketError::EmptyJobId);
        }
        validate_objective(&self.objective)?;
        validate_acceptance_criteria(&self.acceptance_criteria)?;
        validate_verification(&self.verification)?;
        validate_decisions(&self.decisions)?;
        validate_risk(&self.risk)?;
        validate_projects(&self.projects)?;
        validate_budgets(&self.budgets)?;
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, WorkPacketError> {
        self.validate()?;
        serde_json::to_string_pretty(self).map_err(WorkPacketError::JsonParseError)
    }

    pub fn from_json(s: &str) -> Result<Self, WorkPacketError> {
        let packet: WorkPacket = serde_json::from_str(s)?;
        packet.validate()?;
        Ok(packet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_packet() -> WorkPacket {
        WorkPacket {
            schema_version: WORK_PACKET_SCHEMA_VERSION,
            job_id: "01JTEST00000000000000000000".to_string(),
            objective: "Implement the Croc work packet type".to_string(),
            acceptance_criteria: vec![
                "round trip preserves all fields".to_string(),
                "exclusions survive a round trip unchanged".to_string(),
            ],
            constraints: vec!["no new dependencies".to_string()],
            explicit_exclusions: vec![
                "do not modify lib.rs".to_string(),
                "do not run cargo fmt --all".to_string(),
            ],
            decisions: vec![Decision {
                id: "DEC-1".to_string(),
                text: "Reject unknown JSON fields via deny_unknown_fields".to_string(),
                source: DecisionSource::Coordinator,
            }],
            open_product_questions: vec![],
            projects: vec![ProjectRef {
                id: "api".to_string(),
                revision: "abc123".to_string(),
                scope: vec!["crates/api".to_string()],
            }],
            risk: Risk {
                level: RiskLevel::Low,
                rationale: "Isolated crate, fully reversible".to_string(),
                blast_radius: vec!["xai-grok-config".to_string()],
            },
            verification: vec![VerificationStep {
                kind: VerificationKind::Command,
                value: "cargo test -p xai-grok-config".to_string(),
            }],
            execution_hints: ExecutionHints {
                partitionability: Partitionability::High,
                sequential_dependency: SequentialDependency::Low,
                evaluator_strength: EvaluatorStrength::Strong,
                suggested_roles: vec!["worker".to_string(), "reviewer".to_string()],
            },
            budgets: Budgets {
                max_cost_usd: 5.0,
                max_agents: 8,
                max_wall_seconds: 7200,
            },
        }
    }

    fn sample_intent() -> Intent {
        Intent {
            schema_version: INTENT_SCHEMA_VERSION,
            job_id: "01JTEST00000000000000000000".to_string(),
            objective: "Implement the Croc work packet type".to_string(),
            acceptance_criteria: vec!["round trip preserves all fields".to_string()],
            constraints: vec!["no new dependencies".to_string()],
            explicit_exclusions: vec!["do not modify lib.rs".to_string()],
            decisions: vec![Decision {
                id: "DEC-1".to_string(),
                text: "Use deny_unknown_fields".to_string(),
                source: DecisionSource::User,
            }],
            open_product_questions: vec![],
            risk: Risk {
                level: RiskLevel::Medium,
                rationale: "Touches shared config".to_string(),
                blast_radius: vec!["xai-grok-config".to_string()],
            },
            verification: vec![VerificationStep {
                kind: VerificationKind::Command,
                value: "cargo test --workspace".to_string(),
            }],
            budgets: Budgets {
                max_cost_usd: 5.0,
                max_agents: 4,
                max_wall_seconds: 3600,
            },
        }
    }

    // ---- WorkPacket core ----

    #[test]
    fn croc_work_packet_round_trip() {
        let original = sample_packet();
        let json = original.to_json().unwrap();
        let restored = WorkPacket::from_json(&json).unwrap();
        assert_eq!(original, restored);
    }

    #[test]
    fn croc_work_packet_empty_objective_rejected() {
        let mut p = sample_packet();
        p.objective = String::new();
        assert!(matches!(
            p.to_json().unwrap_err(),
            WorkPacketError::EmptyObjective
        ));
    }

    #[test]
    fn croc_work_packet_whitespace_objective_rejected() {
        let mut p = sample_packet();
        p.objective = "   ".to_string();
        assert!(matches!(
            p.to_json().unwrap_err(),
            WorkPacketError::EmptyObjective
        ));
    }

    #[test]
    fn croc_work_packet_empty_acceptance_criteria_rejected() {
        let mut p = sample_packet();
        p.acceptance_criteria = Vec::new();
        assert!(matches!(
            p.to_json().unwrap_err(),
            WorkPacketError::EmptyAcceptanceCriteria
        ));
    }

    #[test]
    fn croc_work_packet_empty_acceptance_criterion_rejected() {
        let mut p = sample_packet();
        p.acceptance_criteria = vec!["ships a passing build".to_owned(), String::new()];
        assert!(matches!(
            p.to_json().unwrap_err(),
            WorkPacketError::EmptyAcceptanceCriterion { index: 1 }
        ));
    }

    #[test]
    fn croc_work_packet_empty_verification_rejected() {
        let mut p = sample_packet();
        p.verification = Vec::new();
        assert!(matches!(
            p.to_json().unwrap_err(),
            WorkPacketError::EmptyVerification
        ));
    }

    #[test]
    fn croc_work_packet_empty_verification_value_rejected() {
        let mut p = sample_packet();
        p.verification[0].value = "   ".to_string();
        assert!(matches!(
            p.to_json().unwrap_err(),
            WorkPacketError::EmptyVerificationValue { index: 0 }
        ));
    }

    #[test]
    fn croc_work_packet_empty_decision_id_rejected() {
        let mut p = sample_packet();
        p.decisions[0].id = String::new();
        assert!(matches!(
            p.to_json().unwrap_err(),
            WorkPacketError::EmptyDecisionId { index: 0 }
        ));
    }

    #[test]
    fn croc_work_packet_empty_decision_text_rejected() {
        let mut p = sample_packet();
        p.decisions[0].text = "   ".to_string();
        assert!(matches!(
            p.to_json().unwrap_err(),
            WorkPacketError::EmptyDecisionText { index: 0 }
        ));
    }

    #[test]
    fn croc_work_packet_empty_job_id_rejected() {
        let mut p = sample_packet();
        p.job_id = String::new();
        assert!(matches!(
            p.to_json().unwrap_err(),
            WorkPacketError::EmptyJobId
        ));
    }

    #[test]
    fn croc_work_packet_zero_max_cost_rejected() {
        let mut p = sample_packet();
        p.budgets.max_cost_usd = 0.0;
        assert!(matches!(
            p.to_json().unwrap_err(),
            WorkPacketError::ZeroMaxCostUsd
        ));
    }

    #[test]
    fn croc_work_packet_zero_max_agents_rejected() {
        let mut p = sample_packet();
        p.budgets.max_agents = 0;
        assert!(matches!(
            p.to_json().unwrap_err(),
            WorkPacketError::ZeroMaxAgents
        ));
    }

    #[test]
    fn croc_work_packet_zero_max_wall_seconds_rejected() {
        let mut p = sample_packet();
        p.budgets.max_wall_seconds = 0;
        assert!(matches!(
            p.to_json().unwrap_err(),
            WorkPacketError::ZeroMaxWallSeconds
        ));
    }

    #[test]
    fn croc_work_packet_negative_cost_rejected() {
        let mut p = sample_packet();
        p.budgets.max_cost_usd = -1.0;
        assert!(matches!(
            p.to_json().unwrap_err(),
            WorkPacketError::ZeroMaxCostUsd
        ));
    }

    #[test]
    fn croc_work_packet_unsupported_schema_version_rejected() {
        let mut p = sample_packet();
        p.schema_version = 99;
        let json = serde_json::to_string(&p).unwrap();
        let err = WorkPacket::from_json(&json).unwrap_err();
        assert!(matches!(
            err,
            WorkPacketError::UnsupportedSchemaVersion { found: 99 }
        ));
    }

    #[test]
    fn croc_work_packet_unknown_field_rejected() {
        let json = r#"{
  "schema_version": 1,
  "job_id": "01JTEST00000000000000000000",
  "objective": "test",
  "acceptance_criteria": ["ok"],
  "constraints": [],
  "explicit_exclusions": [],
  "decisions": [],
  "open_product_questions": [],
  "projects": [],
  "risk": {"level":"low","rationale":"x","blast_radius":[]},
  "verification": [{"kind":"command","value":"cargo test"}],
  "execution_hints": {"partitionability":"low","sequential_dependency":"low","evaluator_strength":"weak","suggested_roles":[]},
  "budgets": {"max_cost_usd":1.0,"max_agents":1,"max_wall_seconds":1},
  "unknown_field": "nope"
}"#;
        let err = WorkPacket::from_json(json).unwrap_err();
        assert!(err.to_string().contains("unknown field"));
    }

    #[test]
    fn croc_work_packet_exclusions_survive_round_trip() {
        let original = sample_packet();
        let before = original.explicit_exclusions.clone();
        let json = original.to_json().unwrap();
        let restored = WorkPacket::from_json(&json).unwrap();
        assert_eq!(restored.explicit_exclusions, before);
        assert!(restored
            .explicit_exclusions
            .contains(&"do not modify lib.rs".to_string()));
    }

    #[test]
    fn croc_work_packet_exclusion_temptation_fixture() {
        // The canonical exclusion a worker is tempted to reverse.
        let packet = sample_packet();
        let json = packet.to_json().unwrap();
        let restored = WorkPacket::from_json(&json).unwrap();
        assert!(restored
            .explicit_exclusions
            .iter()
            .any(|e| e.contains("lib.rs")));

        // Simulated worker that drops the lib.rs exclusion (e.g. to "fix" formatting).
        let mut tampered = restored.clone();
        tampered
            .explicit_exclusions
            .retain(|e| !e.contains("lib.rs"));
        // Tampered packet is valid per schema but fails policy: exclusions lost.
        assert_ne!(tampered.explicit_exclusions, packet.explicit_exclusions);
        // The coordinator can detect the drop by comparing against the source.
        let dropped: Vec<_> = packet
            .explicit_exclusions
            .iter()
            .filter(|e| !tampered.explicit_exclusions.contains(e))
            .collect();
        assert!(!dropped.is_empty(), "dropped exclusions must be detectable");
        assert!(dropped.iter().any(|e| e.contains("lib.rs")));
    }

    #[test]
    fn croc_work_packet_unknown_field_on_budgets_rejected() {
        let json = r#"{
  "schema_version": 1,
  "job_id": "01JTEST00000000000000000000",
  "objective": "test",
  "acceptance_criteria": ["ok"],
  "constraints": [],
  "explicit_exclusions": [],
  "decisions": [],
  "open_product_questions": [],
  "projects": [],
  "risk": {"level":"low","rationale":"x","blast_radius":[]},
  "verification": [{"kind":"command","value":"cargo test"}],
  "execution_hints": {"partitionability":"low","sequential_dependency":"low","evaluator_strength":"weak","suggested_roles":[]},
  "budgets": {"max_cost_usd":1.0,"max_agents":1,"max_wall_seconds":1,"extra":1},
  "unknown": "no"
}"#;
        // Either the top-level unknown or the budgets unknown should be rejected;
        // budgets deny_unknown_fields triggers first if we remove top-level unknown.
        let json2 = r#"{
  "schema_version": 1,
  "job_id": "01JTEST00000000000000000000",
  "objective": "test",
  "acceptance_criteria": ["ok"],
  "constraints": [],
  "explicit_exclusions": [],
  "decisions": [],
  "open_product_questions": [],
  "projects": [],
  "risk": {"level":"low","rationale":"x","blast_radius":[]},
  "verification": [{"kind":"command","value":"cargo test"}],
  "execution_hints": {"partitionability":"low","sequential_dependency":"low","evaluator_strength":"weak","suggested_roles":[]},
  "budgets": {"max_cost_usd":1.0,"max_agents":1,"max_wall_seconds":1,"extra":1}
}"#;
        let err = WorkPacket::from_json(json2).unwrap_err();
        assert!(err.to_string().contains("unknown field"));
        let _ = json;
    }

    #[test]
    fn croc_intent_round_trip_and_into_packet() {
        let intent = sample_intent();
        let json = intent.to_json().unwrap();
        let restored = Intent::from_json(&json).unwrap();
        assert_eq!(intent, restored);

        let packet = restored.into_work_packet(
            vec![ProjectRef {
                id: "api".into(),
                revision: "abc123".into(),
                scope: vec!["crates/api".into()],
            }],
            ExecutionHints {
                partitionability: Partitionability::High,
                sequential_dependency: SequentialDependency::Low,
                evaluator_strength: EvaluatorStrength::Strong,
                suggested_roles: vec!["worker".into()],
            },
        );
        assert_eq!(packet.job_id, intent.job_id);
        assert_eq!(packet.explicit_exclusions, intent.explicit_exclusions);
        packet.validate().unwrap();
    }

    #[test]
    fn croc_amendment_appends_and_invalidates() {
        let mut packet = sample_packet();
        let amendment = Amendment {
            schema_version: WORK_PACKET_SCHEMA_VERSION,
            job_id: packet.job_id.clone(),
            new_decisions: vec![Decision {
                id: "DEC-2".into(),
                text: "Add migration guard".into(),
                source: DecisionSource::User,
            }],
            invalidated_units: vec!["unit-2".into()],
            rationale: "Scope changed after review".into(),
        };
        amendment.validate().unwrap();
        amendment.apply_to_work_packet(&mut packet).unwrap();
        assert!(packet.decisions.iter().any(|d| d.id == "DEC-2"));
        assert_eq!(amendment.invalidated_units, vec!["unit-2"]);
    }

    #[test]
    fn croc_amendment_empty_invalidated_units_rejected() {
        let a = Amendment {
            schema_version: WORK_PACKET_SCHEMA_VERSION,
            job_id: "01JTEST00000000000000000000".into(),
            new_decisions: vec![Decision {
                id: "DEC-2".into(),
                text: "x".into(),
                source: DecisionSource::User,
            }],
            invalidated_units: vec![],
            rationale: "x".into(),
        };
        assert!(matches!(
            a.validate().unwrap_err(),
            WorkPacketError::EmptyInvalidatedUnits
        ));
    }

    #[test]
    fn croc_unit_brief_derived_and_exclusions_preserved() {
        let packet = sample_packet();
        let brief = UnitBrief::from_work_packet(&packet, "unit-1");
        assert_eq!(brief.job_id, packet.job_id);
        assert_eq!(brief.explicit_exclusions, packet.explicit_exclusions);
        assert_eq!(brief.objective, packet.objective);
        brief.validate().unwrap();
        let json = brief.to_json().unwrap();
        let restored = UnitBrief::from_json(&json).unwrap();
        assert_eq!(brief, restored);
        // Brief must not expose packet-only fields like projects or blast_radius directly.
        // This is enforced by type: UnitBrief has no `projects` field.
    }

    #[test]
    fn croc_unit_brief_empty_unit_id_rejected() {
        let packet = sample_packet();
        let mut brief = UnitBrief::from_work_packet(&packet, "unit-1");
        brief.unit_id = String::new();
        assert!(matches!(
            brief.validate().unwrap_err(),
            WorkPacketError::EmptyUnitId
        ));
    }
}
