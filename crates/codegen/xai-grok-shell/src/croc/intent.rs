//! CROC-030 coordinator grounding: Intent → WorkPacket → UnitBrief.
//!
//! Grounding is intentionally lightweight: validate inputs, preserve
//! exclusions, and derive the handoff artifacts. No provider calls,
//! no new dependencies. Every durable transition is idempotent.

use xai_grok_config::croc_work_packet::{
    Amendment, Budgets, Decision, ExecutionHints, Intent, ProjectRef, Risk, UnitBrief,
    VerificationStep, WorkPacket, WorkPacketError, WORK_PACKET_SCHEMA_VERSION,
};

/// Ground a raw intent request into a validated [`Intent`].
pub fn ground_intent(
    job_id: impl Into<String>,
    objective: impl Into<String>,
    acceptance_criteria: Vec<String>,
    constraints: Vec<String>,
    explicit_exclusions: Vec<String>,
    decisions: Vec<Decision>,
    open_product_questions: Vec<String>,
    risk: Risk,
    verification: Vec<VerificationStep>,
    budgets: Budgets,
) -> Result<Intent, WorkPacketError> {
    let intent = Intent {
        schema_version: WORK_PACKET_SCHEMA_VERSION,
        job_id: job_id.into(),
        objective: objective.into(),
        acceptance_criteria,
        constraints,
        explicit_exclusions,
        decisions,
        open_product_questions,
        risk,
        verification,
        budgets,
    };
    intent.validate()?;
    Ok(intent)
}

/// Derive a [`WorkPacket`] from a validated intent.
pub fn derive_work_packet(
    intent: Intent,
    projects: Vec<ProjectRef>,
    execution_hints: ExecutionHints,
) -> Result<WorkPacket, WorkPacketError> {
    let packet = intent.into_work_packet(projects, execution_hints);
    packet.validate()?;
    Ok(packet)
}

/// Derive a [`UnitBrief`] for a single unit.
pub fn derive_unit_brief(
    packet: &WorkPacket,
    unit_id: impl Into<String>,
) -> Result<UnitBrief, WorkPacketError> {
    let brief = UnitBrief::from_work_packet(packet, unit_id);
    brief.validate()?;
    Ok(brief)
}

/// Apply an amendment to both intent and packet, returning invalidated units.
pub fn apply_amendment(
    amendment: &Amendment,
    intent: &mut Intent,
    packet: &mut WorkPacket,
) -> Result<Vec<String>, WorkPacketError> {
    amendment.apply_to_intent(intent)?;
    amendment.apply_to_work_packet(packet)?;
    Ok(amendment.invalidated_units.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use xai_grok_config::croc_work_packet::{
        DecisionSource, EvaluatorStrength, Partitionability, RiskLevel, SequentialDependency,
        VerificationKind,
    };

    fn sample_risk() -> Risk {
        Risk {
            level: RiskLevel::Low,
            rationale: "isolated".into(),
            blast_radius: vec!["xai-grok-config".into()],
        }
    }

    fn sample_budgets() -> Budgets {
        Budgets {
            max_cost_usd: 5.0,
            max_agents: 4,
            max_wall_seconds: 3600,
        }
    }

    #[test]
    fn ground_and_derive_preserves_exclusions() {
        let intent = ground_intent(
            "01JTEST00000000000000000000",
            "do the thing",
            vec!["criterion".into()],
            vec![],
            vec!["do not modify lib.rs".into()],
            vec![Decision {
                id: "DEC-1".into(),
                text: "use deny_unknown_fields".into(),
                source: DecisionSource::User,
            }],
            vec![],
            sample_risk(),
            vec![VerificationStep {
                kind: VerificationKind::Command,
                value: "cargo test".into(),
            }],
            sample_budgets(),
        )
        .unwrap();
        let packet = derive_work_packet(
            intent,
            vec![ProjectRef {
                id: "api".into(),
                revision: "abc123".into(),
                scope: vec![],
            }],
            ExecutionHints {
                partitionability: Partitionability::High,
                sequential_dependency: SequentialDependency::Low,
                evaluator_strength: EvaluatorStrength::Strong,
                suggested_roles: vec!["worker".into()],
            },
        )
        .unwrap();
        assert!(packet
            .explicit_exclusions
            .contains(&"do not modify lib.rs".into()));
        let brief = derive_unit_brief(&packet, "unit-1").unwrap();
        assert!(brief
            .explicit_exclusions
            .contains(&"do not modify lib.rs".into()));
    }

    #[test]
    fn amendment_invalidates_explicitly() {
        let mut intent = ground_intent(
            "01JTEST00000000000000000000",
            "do the thing",
            vec!["criterion".into()],
            vec![],
            vec!["do not modify lib.rs".into()],
            vec![Decision {
                id: "DEC-1".into(),
                text: "orig".into(),
                source: DecisionSource::User,
            }],
            vec![],
            sample_risk(),
            vec![VerificationStep {
                kind: VerificationKind::Command,
                value: "cargo test".into(),
            }],
            sample_budgets(),
        )
        .unwrap();
        let mut packet = derive_work_packet(
            intent.clone(),
            vec![ProjectRef {
                id: "api".into(),
                revision: "abc123".into(),
                scope: vec![],
            }],
            ExecutionHints {
                partitionability: Partitionability::Low,
                sequential_dependency: SequentialDependency::Low,
                evaluator_strength: EvaluatorStrength::Weak,
                suggested_roles: vec![],
            },
        )
        .unwrap();
        let amendment = Amendment {
            schema_version: WORK_PACKET_SCHEMA_VERSION,
            job_id: "01JTEST00000000000000000000".into(),
            new_decisions: vec![Decision {
                id: "DEC-2".into(),
                text: "new".into(),
                source: DecisionSource::Coordinator,
            }],
            invalidated_units: vec!["unit-2".into()],
            rationale: "scope change".into(),
        };
        let invalidated = apply_amendment(&amendment, &mut intent, &mut packet).unwrap();
        assert_eq!(invalidated, vec!["unit-2"]);
        assert!(packet.decisions.iter().any(|d| d.id == "DEC-2"));
    }
}
