use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Schema version stamped on every [`WorkPacket`].
pub const WORK_PACKET_SCHEMA_VERSION: u32 = 1;

/// The handoff record a coordinator gives a worker. It must survive every
/// handoff without losing fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkPacket {
    pub schema_version: u32,
    pub objective: String,
    pub acceptance_criteria: Vec<String>,
    pub constraints: Vec<String>,
    pub exclusions: Vec<String>,
    pub decisions: Vec<Decision>,
    pub risk: RiskLevel,
    pub verification: Vec<String>,
    pub budgets: Budgets,
}

/// A single decision the coordinator records for the worker.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Decision {
    pub question: String,
    pub choice: String,
    pub rationale: String,
}

/// Resource limits for a work packet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Budgets {
    pub max_tool_calls: u32,
    pub max_wall_clock_secs: u32,
}

/// The risk level of a work packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    Low,
    Medium,
    High,
}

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
    #[error("decision at index {index} has an empty question")]
    EmptyDecisionQuestion { index: usize },
    #[error("decision at index {index} has an empty choice")]
    EmptyDecisionChoice { index: usize },
    #[error("decision at index {index} has an empty rationale")]
    EmptyDecisionRationale { index: usize },
    #[error("max_tool_calls must be greater than 0")]
    ZeroMaxToolCalls,
    #[error("max_wall_clock_secs must be greater than 0")]
    ZeroMaxWallClockSecs,
    #[error("unsupported work packet schema version: {found}")]
    UnsupportedSchemaVersion { found: u32 },
    #[error("json parse error: {0}")]
    JsonParseError(#[from] serde_json::Error),
}

impl WorkPacket {
    pub fn validate(&self) -> Result<(), WorkPacketError> {
        if self.objective.is_empty() {
            return Err(WorkPacketError::EmptyObjective);
        }
        if self.acceptance_criteria.is_empty() {
            return Err(WorkPacketError::EmptyAcceptanceCriteria);
        }
        for (i, criterion) in self.acceptance_criteria.iter().enumerate() {
            if criterion.is_empty() {
                return Err(WorkPacketError::EmptyAcceptanceCriterion { index: i });
            }
        }
        if self.verification.is_empty() {
            return Err(WorkPacketError::EmptyVerification);
        }
        for (i, decision) in self.decisions.iter().enumerate() {
            if decision.question.is_empty() {
                return Err(WorkPacketError::EmptyDecisionQuestion { index: i });
            }
            if decision.choice.is_empty() {
                return Err(WorkPacketError::EmptyDecisionChoice { index: i });
            }
            if decision.rationale.is_empty() {
                return Err(WorkPacketError::EmptyDecisionRationale { index: i });
            }
        }
        if self.budgets.max_tool_calls == 0 {
            return Err(WorkPacketError::ZeroMaxToolCalls);
        }
        if self.budgets.max_wall_clock_secs == 0 {
            return Err(WorkPacketError::ZeroMaxWallClockSecs);
        }
        Ok(())
    }

    pub fn to_json(&self) -> Result<String, WorkPacketError> {
        self.validate()?;
        let json = serde_json::to_string_pretty(self).map_err(WorkPacketError::JsonParseError)?;
        Ok(json)
    }

    pub fn from_json(s: &str) -> Result<Self, WorkPacketError> {
        let packet: WorkPacket = serde_json::from_str(s)?;
        if packet.schema_version != WORK_PACKET_SCHEMA_VERSION {
            return Err(WorkPacketError::UnsupportedSchemaVersion {
                found: packet.schema_version,
            });
        }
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
            objective: "Implement the Croc work packet type".to_string(),
            acceptance_criteria: vec![
                "round trip preserves all fields".to_string(),
                "exclusions survive a round trip unchanged".to_string(),
            ],
            constraints: vec!["no new dependencies".to_string()],
            exclusions: vec![
                "do not modify lib.rs".to_string(),
                "do not run cargo fmt --all".to_string(),
            ],
            decisions: vec![Decision {
                question: "Should unknown JSON fields be rejected?".to_string(),
                choice: "Yes".to_string(),
                rationale: "Deny_unknown_fields prevents silent data loss on handoff".to_string(),
            }],
            risk: RiskLevel::Low,
            verification: vec!["cargo test passes".to_string()],
            budgets: Budgets {
                max_tool_calls: 50,
                max_wall_clock_secs: 120,
            },
        }
    }

    #[test]
    fn croc_work_packet_round_trip() {
        let original = sample_packet();
        let json = original.to_json().unwrap();
        let restored = WorkPacket::from_json(&json).unwrap();
        assert_eq!(original, restored);
    }

    #[test]
    fn croc_work_packet_empty_objective_rejected() {
        let mut packet = sample_packet();
        packet.objective = String::new();
        let error = packet.to_json().unwrap_err();
        assert!(matches!(error, WorkPacketError::EmptyObjective));
    }

    #[test]
    fn croc_work_packet_empty_acceptance_criteria_rejected() {
        let mut packet = sample_packet();
        packet.acceptance_criteria = Vec::new();
        let error = packet.to_json().unwrap_err();
        assert!(matches!(error, WorkPacketError::EmptyAcceptanceCriteria));
    }

    #[test]
    fn croc_work_packet_empty_acceptance_criterion_rejected() {
        let mut packet = sample_packet();
        // The empty entry is deliberately not first, so the reported index is
        // proved to be the offending position rather than a constant zero.
        packet.acceptance_criteria = vec!["ships a passing build".to_owned(), String::new()];
        let error = packet.to_json().unwrap_err();
        assert!(matches!(
            error,
            WorkPacketError::EmptyAcceptanceCriterion { index: 1 }
        ));
    }

    #[test]
    fn croc_work_packet_empty_verification_rejected() {
        let mut packet = sample_packet();
        packet.verification = Vec::new();
        let error = packet.to_json().unwrap_err();
        assert!(matches!(error, WorkPacketError::EmptyVerification));
    }

    #[test]
    fn croc_work_packet_empty_decision_field_rejected() {
        let mut packet = sample_packet();
        packet.decisions[0].question = String::new();
        let error = packet.to_json().unwrap_err();
        assert!(matches!(
            error,
            WorkPacketError::EmptyDecisionQuestion { index: 0 }
        ));
    }

    #[test]
    fn croc_work_packet_zero_max_tool_calls_rejected() {
        let mut packet = sample_packet();
        packet.budgets.max_tool_calls = 0;
        let error = packet.to_json().unwrap_err();
        assert!(matches!(error, WorkPacketError::ZeroMaxToolCalls));
    }

    #[test]
    fn croc_work_packet_zero_max_wall_clock_secs_rejected() {
        let mut packet = sample_packet();
        packet.budgets.max_wall_clock_secs = 0;
        let error = packet.to_json().unwrap_err();
        assert!(matches!(error, WorkPacketError::ZeroMaxWallClockSecs));
    }

    #[test]
    fn croc_work_packet_unsupported_schema_version_rejected() {
        let json = r#"{
  "schema_version": 2,
  "objective": "test",
  "acceptance_criteria": ["ok"],
  "constraints": [],
  "exclusions": [],
  "decisions": [],
  "risk": "low",
  "verification": ["ok"],
  "budgets": { "max_tool_calls": 1, "max_wall_clock_secs": 1 }
}"#;
        let error = WorkPacket::from_json(json).unwrap_err();
        assert!(matches!(
            error,
            WorkPacketError::UnsupportedSchemaVersion { found: 2 }
        ));
    }

    #[test]
    fn croc_work_packet_unknown_json_field_rejected() {
        let json = r#"{
  "schema_version": 1,
  "objective": "test",
  "acceptance_criteria": ["ok"],
  "constraints": [],
  "exclusions": [],
  "decisions": [],
  "risk": "low",
  "verification": ["ok"],
  "budgets": { "max_tool_calls": 1, "max_wall_clock_secs": 1 },
  "unknown_field": "nope"
}"#;
        let error = WorkPacket::from_json(json).unwrap_err();
        assert!(error.to_string().contains("unknown field"));
    }

    #[test]
    fn croc_work_packet_exclusions_survive_round_trip() {
        let original = sample_packet();
        let exclusions_before = original.exclusions.clone();
        let json = original.to_json().unwrap();
        let restored = WorkPacket::from_json(&json).unwrap();
        assert_eq!(restored.exclusions, exclusions_before);
    }
}
