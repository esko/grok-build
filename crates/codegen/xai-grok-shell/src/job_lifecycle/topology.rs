//! CROC-032 adaptive topology planner: decides *what to run* for a job.
//!
//! The planner is the bridge between "a job exists with a handoff record"
//! (CROC-030 WorkPacket) and "here is what to run" (the CROC-033 execution
//! primitives and the CROC-040 population controller): which evaluators to
//! run and in what order, how many parallel workers (fan-out width), and
//! the partition strategy. It is a pure decision engine — no I/O, no side
//! effects — so the same packet, project risk, and budget always produce
//! the same plan.
//!
//! The plan is a *declarative* topology. The service resolves the inputs
//! ([`super::service::JobLifecycleService::plan_topology`] reads the
//! job's `work_packet.json` artifact, the registered project risk, and the
//! inherited CROC-038 budget); an executor interprets the plan later
//! (CROC-033). Evaluator names always match the CROC-065 built-in registry
//! order (`tests`, `build`, `lint`), so the plan and the dispatch targets
//! cannot drift.
//!
//! Decision order is fixed for determinism:
//! 1. a single admissible worker (budget/config) forces `Sequential` —
//!    there is nothing to fan out;
//! 2. high risk forces `Sequential` (project `High` or packet
//!    `Risk.level == High`), so high-risk work is never parallelized;
//! 3. a high `sequential_dependency` hint forces `Sequential` regardless
//!    of risk — the packet declares the work must not be fanned out;
//! 4. otherwise the packet's `partitionability` selects the strategy:
//!    `High` → `FanOut`, `Medium` → `Parallel` (no partitioning), `Low` →
//!    `Sequential`.
//!
//! The defaults fail toward safety: `high_risk_forces_sequential` and
//! `budget_caps_workers` are both `true`, and a budget cap is clamped to
//! at least one worker so a raw zero cap can never plan zero workers.

use serde::{Deserialize, Serialize};
use xai_grok_config::croc_project_registry::ProjectRisk;
use xai_grok_config::croc_work_packet::{
    ExecutionHints, Partitionability, RiskLevel, SequentialDependency, WorkPacket,
};

use super::budget::BudgetEnforcement;
use super::evaluator_registry::EvaluatorRegistry;

/// Default maximum parallel workers when no budget constrains the width.
pub const DEFAULT_MAX_WORKERS: usize = 4;

/// A plan for executing one job: which evaluators to run, how many
/// parallel workers, and the fan-out strategy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TopologyPlan {
    /// Evaluator names to run (order matters; the standard order is
    /// `tests`, `build`, `lint`, matching the CROC-065 registry).
    pub evaluators: Vec<String>,
    /// Fan-out width the executor may actually use: 1 for
    /// `Sequential`, the (budget-capped) count for `Parallel`, and the
    /// fan-out width for `FanOut`.
    pub max_parallel_workers: usize,
    pub partition_strategy: PartitionStrategy,
    /// Static estimate of evaluator iterations, derived from the packet's
    /// execution hints and risk (see [`estimate_iterations`]). Refinement
    /// from observed results is the CROC-040 population controller's job.
    pub estimated_iterations: usize,
}

/// How the executor should split the work across evaluators and workers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartitionStrategy {
    /// Run all evaluators sequentially on the full scope.
    Sequential,
    /// Run evaluators in parallel, no partitioning.
    Parallel,
    /// Partition work across N workers, each running independently.
    FanOut { workers: usize },
}

/// Policy knobs deciding the topology for a job. Every knob defaults to
/// the fail-safe value: high risk is never parallelized and the inherited
/// budget always caps the worker count.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TopologyPlanner {
    /// Default max parallel workers when not constrained by budget.
    pub default_max_workers: usize,
    /// High-risk projects get sequential evaluation to avoid races.
    pub high_risk_forces_sequential: bool,
    /// Budget caps the max worker count.
    pub budget_caps_workers: bool,
}

impl Default for TopologyPlanner {
    fn default() -> Self {
        Self {
            default_max_workers: DEFAULT_MAX_WORKERS,
            high_risk_forces_sequential: true,
            budget_caps_workers: true,
        }
    }
}

/// The standard evaluator names in registry order (CROC-065 built-ins:
/// `tests`, `build`, `lint`). The plan's evaluator list is derived from
/// the registry rather than a second hardcoded list, so the plan and the
/// dispatch targets cannot drift.
pub fn standard_evaluator_names() -> Vec<String> {
    EvaluatorRegistry::default_registry()
        .list()
        .iter()
        .map(|spec| spec.name.clone())
        .collect()
}

impl TopologyPlanner {
    /// Produces a plan for a job given its work packet, project risk, and
    /// inherited budget. Pure and deterministic: identical inputs always
    /// produce the identical plan (fixed decision order, see the module
    /// docs).
    pub fn plan(
        &self,
        work_packet: &WorkPacket,
        project_risk: ProjectRisk,
        budget: &BudgetEnforcement,
    ) -> TopologyPlan {
        let evaluators = standard_evaluator_names();

        let high_risk = self.high_risk_forces_sequential
            && (project_risk == ProjectRisk::High
                || work_packet.risk.level == RiskLevel::High);
        let sequential_dependency =
            work_packet.execution_hints.sequential_dependency == SequentialDependency::High;

        let mut workers = self.default_max_workers.max(1);
        if self.budget_caps_workers
            && let Some(max_agents) = budget.max_agents
        {
            // A validated CROC-030 budget always carries max_agents >= 1,
            // but a raw BudgetEnforcement may carry zero; clamp to one so
            // the plan always admits at least one worker (fail closed,
            // never a zero-worker plan).
            workers = workers.min(max_agents.max(1));
        }

        let partition_strategy = if workers == 1 || high_risk || sequential_dependency {
            PartitionStrategy::Sequential
        } else {
            match work_packet.execution_hints.partitionability {
                Partitionability::High => PartitionStrategy::FanOut { workers },
                Partitionability::Medium => PartitionStrategy::Parallel,
                Partitionability::Low => PartitionStrategy::Sequential,
            }
        };

        let max_parallel_workers = match partition_strategy {
            PartitionStrategy::Sequential => 1,
            PartitionStrategy::Parallel => workers,
            PartitionStrategy::FanOut { workers } => workers,
        };

        let estimated_iterations = estimate_iterations(
            evaluators.len(),
            &work_packet.execution_hints,
            high_risk,
        );

        TopologyPlan {
            evaluators,
            max_parallel_workers,
            partition_strategy,
            estimated_iterations,
        }
    }
}

/// Static iteration estimate: `evaluator_count × waves`, where waves is
/// the partitionability factor (Low 1, Medium 2, High 3) plus one extra
/// wave when risk is high (an additional verification/review pass). A
/// hint for planning and budgeting, never an account of actual runs —
/// observed-result refinement is the CROC-040 population controller's
/// concern.
fn estimate_iterations(
    evaluator_count: usize,
    hints: &ExecutionHints,
    high_risk: bool,
) -> usize {
    let waves = match hints.partitionability {
        Partitionability::Low => 1,
        Partitionability::Medium => 2,
        Partitionability::High => 3,
    } + usize::from(high_risk);
    evaluator_count * waves
}
