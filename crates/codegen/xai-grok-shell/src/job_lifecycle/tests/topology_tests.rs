//! Tests for CROC-032 adaptive topology planning: the pure planner
//! decisions (risk, sequential dependency, partitionability, budget caps,
//! evaluator order, JSON round trip) and the service seam
//! (`plan_topology` resolving the job's work packet artifact).
//!
//! Everything is deterministic: the planner is a pure function and the
//! service tests write the artifact through the same `ArtifactStore` the
//! coordinator would.

use crate::croc::job_lifecycle::artifacts::{ArtifactKind, ArtifactStore};
use crate::croc::job_lifecycle::budget::BudgetEnforcement;
use crate::croc::job_lifecycle::topology::{
    DEFAULT_MAX_WORKERS, PartitionStrategy, TopologyPlan, TopologyPlanner, standard_evaluator_names,
};
use crate::croc::job_lifecycle::types::JobLifecycleError;
use xai_grok_config::croc_project_registry::ProjectRisk;
use xai_grok_config::croc_work_packet::{
    Budgets, Decision, DecisionSource, EvaluatorStrength, ExecutionHints, Partitionability, Risk,
    RiskLevel, SequentialDependency, VerificationKind, VerificationStep, WorkPacket,
    WORK_PACKET_SCHEMA_VERSION,
};

use super::TestEnv;

/// A minimal valid work packet with the standard fixture hints: low risk,
/// high partitionability, low sequential dependency, generous budgets.
fn packet() -> WorkPacket {
    WorkPacket {
        schema_version: WORK_PACKET_SCHEMA_VERSION,
        job_id: "01JTEST00000000000000000000".to_string(),
        objective: "Implement the adaptive topology planner".to_string(),
        acceptance_criteria: vec!["plan is deterministic".to_string()],
        constraints: vec![],
        explicit_exclusions: vec!["no execution".to_string()],
        decisions: vec![Decision {
            id: "DEC-1".to_string(),
            text: "Fixed decision order".to_string(),
            source: DecisionSource::Policy,
        }],
        open_product_questions: vec![],
        projects: vec![],
        risk: Risk {
            level: RiskLevel::Low,
            rationale: "Isolated planner, fully reversible".to_string(),
            blast_radius: vec!["xai-grok-shell".to_string()],
        },
        verification: vec![VerificationStep {
            kind: VerificationKind::Command,
            value: "cargo test -p xai-grok-shell".to_string(),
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

/// An enforcement with no limits: nothing constrains the worker count.
fn unconstrained_budget() -> BudgetEnforcement {
    BudgetEnforcement {
        max_tokens: None,
        max_cost_usd: None,
        max_wall_seconds: None,
        max_agents: None,
    }
}

/// The fail-safe planner defaults: 4 workers, high risk forces sequential,
/// budget caps workers.
fn default_planner() -> TopologyPlanner {
    TopologyPlanner::default()
}

#[test]
fn default_evaluators_are_tests_build_lint_in_order() {
    let names = standard_evaluator_names();
    assert_eq!(
        names,
        vec!["tests".to_string(), "build".to_string(), "lint".to_string()]
    );
}

#[test]
fn low_risk_highly_partitionable_plan_fans_out() {
    let plan = default_planner().plan(&packet(), ProjectRisk::Low, &unconstrained_budget());
    assert_eq!(
        plan.partition_strategy,
        PartitionStrategy::FanOut {
            workers: DEFAULT_MAX_WORKERS,
        }
    );
    assert_eq!(plan.max_parallel_workers, DEFAULT_MAX_WORKERS);
    // 3 evaluators x 3 waves (high partitionability), no extra risk wave.
    assert_eq!(plan.estimated_iterations, 9);
    assert_eq!(plan.evaluators.len(), 3);
}

#[test]
fn high_risk_project_forces_sequential_even_when_partitionable() {
    let mut planner = default_planner();
    planner.high_risk_forces_sequential = true;
    let plan = planner.plan(&packet(), ProjectRisk::High, &unconstrained_budget());
    assert_eq!(plan.partition_strategy, PartitionStrategy::Sequential);
    assert_eq!(plan.max_parallel_workers, 1);
    // High risk adds one verification wave: 3 evaluators x 4 waves.
    assert_eq!(plan.estimated_iterations, 12);
}

#[test]
fn high_risk_packet_forces_sequential_even_for_low_risk_project() {
    let mut packet = packet();
    packet.risk.level = RiskLevel::High;
    let plan = default_planner().plan(&packet, ProjectRisk::Low, &unconstrained_budget());
    assert_eq!(plan.partition_strategy, PartitionStrategy::Sequential);
    assert_eq!(plan.max_parallel_workers, 1);
}

#[test]
fn high_risk_policy_knob_off_allows_fan_out_for_high_risk_project() {
    let mut planner = default_planner();
    planner.high_risk_forces_sequential = false;
    let plan = planner.plan(&packet(), ProjectRisk::High, &unconstrained_budget());
    assert_eq!(
        plan.partition_strategy,
        PartitionStrategy::FanOut {
            workers: DEFAULT_MAX_WORKERS,
        }
    );
}

#[test]
fn sequential_dependency_forces_sequential_regardless_of_risk() {
    let mut packet = packet();
    packet.execution_hints.sequential_dependency = SequentialDependency::High;
    // Low project risk: dependency alone must force sequential.
    let plan = default_planner().plan(&packet, ProjectRisk::Low, &unconstrained_budget());
    assert_eq!(plan.partition_strategy, PartitionStrategy::Sequential);
    assert_eq!(plan.max_parallel_workers, 1);
}

#[test]
fn medium_partitionability_plans_parallel_without_partitioning() {
    let mut packet = packet();
    packet.execution_hints.partitionability = Partitionability::Medium;
    let plan = default_planner().plan(&packet, ProjectRisk::Low, &unconstrained_budget());
    assert_eq!(plan.partition_strategy, PartitionStrategy::Parallel);
    assert_eq!(plan.max_parallel_workers, DEFAULT_MAX_WORKERS);
    assert_eq!(plan.estimated_iterations, 6);
}

#[test]
fn low_partitionability_plans_sequential() {
    let mut packet = packet();
    packet.execution_hints.partitionability = Partitionability::Low;
    let plan = default_planner().plan(&packet, ProjectRisk::Low, &unconstrained_budget());
    assert_eq!(plan.partition_strategy, PartitionStrategy::Sequential);
    assert_eq!(plan.max_parallel_workers, 1);
    assert_eq!(plan.estimated_iterations, 3);
}

#[test]
fn budget_max_agents_caps_worker_count() {
    let budget = BudgetEnforcement {
        max_agents: Some(2),
        ..unconstrained_budget()
    };
    let plan = default_planner().plan(&packet(), ProjectRisk::Low, &budget);
    assert_eq!(plan.partition_strategy, PartitionStrategy::FanOut { workers: 2 });
    assert_eq!(plan.max_parallel_workers, 2);
}

#[test]
fn budget_max_agents_one_forces_sequential() {
    let budget = BudgetEnforcement {
        max_agents: Some(1),
        ..unconstrained_budget()
    };
    let plan = default_planner().plan(&packet(), ProjectRisk::Low, &budget);
    assert_eq!(plan.partition_strategy, PartitionStrategy::Sequential);
    assert_eq!(plan.max_parallel_workers, 1);
}

#[test]
fn budget_caps_workers_knob_off_ignores_budget() {
    let mut planner = default_planner();
    planner.budget_caps_workers = false;
    let budget = BudgetEnforcement {
        max_agents: Some(1),
        ..unconstrained_budget()
    };
    let plan = planner.plan(&packet(), ProjectRisk::Low, &budget);
    assert_eq!(
        plan.partition_strategy,
        PartitionStrategy::FanOut {
            workers: DEFAULT_MAX_WORKERS,
        }
    );
}

#[test]
fn zero_max_agents_cap_never_plans_zero_workers() {
    let budget = BudgetEnforcement {
        max_agents: Some(0),
        ..unconstrained_budget()
    };
    let plan = default_planner().plan(&packet(), ProjectRisk::Low, &budget);
    // Clamped to one worker: fail closed, never a zero-worker plan.
    assert_eq!(plan.partition_strategy, PartitionStrategy::Sequential);
    assert_eq!(plan.max_parallel_workers, 1);
}

#[test]
fn empty_work_packet_plans_defaults() {
    // An "empty" packet: no criteria, no hints worth honoring, no risk
    // signal. The planner must fall back to the safe defaults: standard
    // evaluators, sequential, one worker.
    let packet = WorkPacket {
        schema_version: WORK_PACKET_SCHEMA_VERSION,
        job_id: "01JTEST00000000000000000000".to_string(),
        objective: "minimal".to_string(),
        acceptance_criteria: vec![],
        constraints: vec![],
        explicit_exclusions: vec![],
        decisions: vec![],
        open_product_questions: vec![],
        projects: vec![],
        risk: Risk {
            level: RiskLevel::Low,
            rationale: "none".to_string(),
            blast_radius: vec![],
        },
        verification: vec![],
        execution_hints: ExecutionHints {
            partitionability: Partitionability::Low,
            sequential_dependency: SequentialDependency::Low,
            evaluator_strength: EvaluatorStrength::Medium,
            suggested_roles: vec![],
        },
        budgets: Budgets {
            max_cost_usd: 1.0,
            max_agents: 1,
            max_wall_seconds: 60,
        },
    };
    let plan = default_planner().plan(&packet, ProjectRisk::Medium, &unconstrained_budget());
    assert_eq!(
        plan.evaluators,
        vec!["tests".to_string(), "build".to_string(), "lint".to_string()]
    );
    assert_eq!(plan.partition_strategy, PartitionStrategy::Sequential);
    assert_eq!(plan.max_parallel_workers, 1);
    assert_eq!(plan.estimated_iterations, 3);
}

#[test]
fn plan_round_trips_through_json() {
    let plan = default_planner().plan(&packet(), ProjectRisk::Low, &unconstrained_budget());
    let json = serde_json::to_string(&plan).unwrap();
    let restored: TopologyPlan = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, plan);

    // The fan-out payload survives the round trip verbatim.
    let fan_out = PartitionStrategy::FanOut { workers: 2 };
    let json = serde_json::to_string(&fan_out).unwrap();
    assert_eq!(json, r#"{"fan_out":{"workers":2}}"#);
    let restored: PartitionStrategy = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, fan_out);

    // Unknown JSON fields are rejected on the plan, matching the sibling
    // artifact conventions.
    let mut json = serde_json::to_string(&plan).unwrap();
    json.insert(json.len() - 1, ',');
    json.insert_str(json.len() - 1, r#""surprise":"field""#);
    assert!(serde_json::from_str::<TopologyPlan>(&json).is_err());
}

// ---------------------------------------------------------------------------
// Service seam: plan_topology resolves the job's work packet artifact
// ---------------------------------------------------------------------------

#[test]
fn service_plan_topology_plans_from_work_packet_artifact() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("topology");

    ArtifactStore::new(env.job_dir(&job_id))
        .write_json(ArtifactKind::WorkPacket, &packet())
        .unwrap();

    let plan = env.service.plan_topology(&job_id).unwrap();
    assert_eq!(
        plan.evaluators,
        vec!["tests".to_string(), "build".to_string(), "lint".to_string()]
    );
    assert_eq!(
        plan.partition_strategy,
        PartitionStrategy::FanOut {
            workers: DEFAULT_MAX_WORKERS,
        }
    );
    assert_eq!(plan.max_parallel_workers, DEFAULT_MAX_WORKERS);
}

#[test]
fn service_plan_topology_missing_packet_fails_closed() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("no-packet");

    let error = env.service.plan_topology(&job_id).unwrap_err();
    assert!(matches!(error, JobLifecycleError::MissingWorkPacket { .. }));
}

#[test]
fn service_plan_topology_unknown_job_rejected() {
    let env = TestEnv::enabled();
    let unknown: xai_grok_config::croc_job_store::JobId =
        "00000000-0000-7000-8000-000000000001".parse().unwrap();
    let error = env.service.plan_topology(&unknown).unwrap_err();
    assert!(matches!(error, JobLifecycleError::JobStore(_)));
}

#[test]
fn service_plan_topology_gated_on_jobs_core() {
    // The gate is checked before any store lookup, so a fake job id is
    // enough to prove the gate rejects the operation (no job can be
    // created while the gate is disabled).
    let env = TestEnv::disabled();
    let job_id: xai_grok_config::croc_job_store::JobId =
        "00000000-0000-7000-8000-000000000001".parse().unwrap();
    let error = env.service.plan_topology(&job_id).unwrap_err();
    assert!(matches!(error, JobLifecycleError::JobsCoreDisabled));
}
