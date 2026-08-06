# CROC-032 intent — Adaptive Topology Planner

Status: implemented on `worktree-agent-a873bee9f6acbe535` (pending merge to `croc/integration`)
Intent version: 1
Updated: 2026-08-06

## Objective

Generate the minimum execution topology for a job from its WorkPacket, the registered project risk, and the inherited budget: which evaluators to run (in order), how many parallel workers (fan-out width), and the partition strategy. This is the bridge between "a job exists with a handoff record" (CROC-030) and "here is what to run" for the CROC-033 execution primitives and the CROC-040 population controller.

## Acceptance criteria

- `TopologyPlanner::plan(work_packet, project_risk, budget)` returns a deterministic `TopologyPlan` — evaluator names, max parallel workers, partition strategy, estimated iterations — for any input, with no I/O and no side effects.
- High-risk work is never parallelized: a high project risk (`ProjectRisk::High`) or a high packet risk (`Risk.level == High`) yields the `Sequential` strategy regardless of partitionability.
- A high `sequential_dependency` hint yields `Sequential` regardless of risk (the packet declares the work must not be fanned out).
- Low-risk, highly partitionable work fans out: `Partitionability::High` yields `FanOut { workers }`.
- The inherited budget caps the worker count: with `BudgetEnforcement.max_agents = Some(2)` the fan-out width is 2, never the default.
- A budget or configuration that admits only one worker yields `Sequential` (no needless planner fan-out for a single worker).
- The default evaluator set runs in the standard order `tests`, `build`, `lint`, matching the CROC-065 built-in registry order.
- An empty/minimal work packet (no hints, no criteria) yields defaults: standard evaluators, `Sequential`, 1 worker.
- `TopologyPlan` and `PartitionStrategy` round-trip through JSON unchanged.
- `JobLifecycleService::plan_topology(job_id)` reads the job's `work_packet.json` artifact (CROC-030/034 artifact store), resolves project risk and the inherited budget, and returns the plan; a missing packet fails closed with a typed error.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## Constraints

- Mutable scope: `crates/codegen/xai-grok-shell/src/job_lifecycle/{topology.rs, mod.rs, service.rs, types.rs, tests/topology_tests.rs, tests/mod.rs}` and `docs/implementation/issues/CROC-032/`.
- Use existing types only: `WorkPacket`/`ExecutionHints`/`Partitionability`/`SequentialDependency`/`RiskLevel` (CROC-030), `BudgetEnforcement` (CROC-038), `ProjectRisk` (registry), `EvaluatorRegistry` built-ins (CROC-065).
- Gate on the existing `croc.jobs_core` (CROC-020); no second gate.
- No new dependencies; `deny_unknown_fields` + `Debug`/`Clone`/`PartialEq` + `thiserror` conventions match the sibling modules.
- Every retry bounded and observable; the planner is a pure function (no I/O), so it cannot produce a partial plan.
- Keep one writer per mutable artifact: the service holds one planner instance; no other module changes topology policy.

## Explicit exclusions

- No execution: the planner decides topology only; running evaluators/workers lands in CROC-033.
- No population widening/stopping logic (CROC-040) — the planner estimates iterations as a static hint; it does not observe results.
- No evaluator selection from `suggested_roles` or `evaluator_strength` calibration; the standard `tests`/`build`/`lint` set is used for every job in this slice (CROC-030 intent lists strength calibration as future work).
- No scheduler, queue, or graph runtime; the `PartitionStrategy` vocabulary is a declarative plan an executor will interpret.
- No changes to the CROC-030 `WorkPacket` schema, the CROC-021 store, or the CROC-020 gate.

## Decisions

- `TopologyPlan { evaluators: Vec<String>, max_parallel_workers: usize, partition_strategy, estimated_iterations: usize }` and `PartitionStrategy { Sequential, Parallel, FanOut { workers } }` as a serde round-trippable, `deny_unknown_fields` vocabulary.
- Decision order is fixed for determinism: (1) single-worker admission (workers == 1 → Sequential), (2) high risk forces sequential, (3) high sequential dependency forces sequential, (4) otherwise partitionability selects `FanOut` (High), `Parallel` (Medium), or `Sequential` (Low). Identical inputs always produce identical plans.
- Worker count: default `default_max_workers` (default 4), capped by `budget.max_agents` when `budget_caps_workers` is set; the cap is clamped to at least 1 so a `max_agents = 0` raw value can never plan zero workers (fail closed, never degenerate).
- `max_parallel_workers` reports the width the executor may actually use: 1 for `Sequential`, the capped count for `Parallel`, and the fan-out width for `FanOut`.
- `estimated_iterations` is a static hint: `evaluator_count × waves`, where waves = partitionability factor (Low 1, Medium 2, High 3) + 1 when risk is high (extra verification/review wave). Documented in code; refinement with observed results is CROC-040.
- Evaluator names come from `EvaluatorRegistry::default_registry()` order (`tests`, `build`, `lint`), so the plan always matches the CROC-065 dispatch targets; no duplicate hardcoded list.
- `JobLifecycleService` gains a `planner: TopologyPlanner` field (constructed with defaults in `with_pr_runner`) and a gated, job-existence-checked `plan_topology(&self, job_id)` that resolves `WorkPacket` from the `work_packet.json` artifact, project risk via the existing `resolve_project_risk`, and the inherited budget via `BudgetEnforcement::from_budgets` (CROC-038 full inheritance).
- A missing `work_packet.json` fails closed with a new typed `JobLifecycleError::MissingWorkPacket { job_id }` variant (matching the `MissingShipReport`/`MissingStartMetadata` convention), never a silent default plan.
- The planner defaults fail toward safety: `high_risk_forces_sequential = true` and `budget_caps_workers = true`, so the conservative behavior is the configured default.

## Open product questions

- Whether evaluator selection should consult `execution_hints.suggested_roles` or `evaluator_strength` once CROC-040 defines calibration (excluded here).
- Whether `max_parallel_workers` should cap *agent spawns* (CROC-038 `max_agents`) or a separate concurrency limit when the executor defines per-evaluator concurrency.
- Whether the plan should be persisted as a durable artifact (one writer per artifact) once the CROC-033 executor consumes it, or stay a pure query.
