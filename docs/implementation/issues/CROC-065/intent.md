# CROC-065 intent — Evaluator registry and results

Status: implemented on `croc/integration`
Intent version: 1
Updated: 2026-08-06

## Objective

Introduce the typed evaluator registry: versioned evaluator definitions (name, version, description, the gate each evaluates, and the exact argv to run) through which the coordinator discovers which gates exist and dispatches evaluations. The registry is the CROC-065 seam between the CROC-034 gate schema (`GateResult`, `evaluator_version`) and the future gate engine: an evaluator's `version` is written to `GateResult::evaluator_version`, and its `gate_name` is what the coordinator queries to find the evaluators for a gate.

## Acceptance criteria

- `EvaluatorSpec` is a typed definition with `name`, `version`, `description`, `gate_name`, and `command` (exact argv, no implicit shell), deriving `Debug`/`Clone`/`PartialEq` and serde with `deny_unknown_fields`, matching the CROC-034 type conventions.
- `EvaluatorRegistry` holds ordered evaluator definitions and supports `register`, `list` (all evaluators), and `find(gate_name)` (zero or more evaluators per gate; an unknown gate is an empty list, not an error).
- `EvaluatorRegistry::default_registry()` ships the built-in evaluators `tests`, `build`, and `lint`, all versioned `croc-gate-0.1.0` (the version vocabulary `GateResult::evaluator_version` documents), with deterministic cargo argv.
- `EvaluatorSpec::validate()` rejects empty name/version/description/gate_name and an empty or NUL-carrying command, matching the project registry's `CommandArgv` semantics; validation is available to callers before registration or persistence.
- The registry is wired into `JobLifecycleService` as a field (constructed with `default_registry()`), and the service exposes `list_evaluators()` and `find_evaluator(gate_name)` gated on `croc.jobs_core` like every other entry point.
- Multiple evaluators per gate are supported: `find` returns every evaluator registered for the gate, in registration order.

## Constraints

- Mutable scope: `crates/codegen/xai-grok-shell/src/job_lifecycle/{evaluator_registry.rs (new), mod.rs, service.rs, tests/evaluator_registry_tests.rs (new), tests/mod.rs}` and `docs/implementation/issues/CROC-065/`.
- Match existing conventions: `deny_unknown_fields`, `Debug`/`Clone`/`PartialEq`, typed `thiserror` variants, module doc comments, tests in the `tests/` directory behind `TestEnv` where a service is needed.
- No new dependencies; no changes to the CROC-021 store, CROC-034 schemas, or the ship report.
- The registry is in-memory for this slice; `EvaluatorSpec` carries the serialization surface a future persisted user/project registry needs.

## Explicit exclusions

- No gate engine, no evaluator execution, no process spawning, no repair-worker dispatch (the CROC-034/035 seams consume results; execution is a later step).
- No typed result/evidence/trust/environment-fingerprint schema beyond the existing `GateResult` (CROC-034); the backlog's "results record candidate digest, resources, raw samples" is future work.
- No project/user definition merging (`.croc/project.toml` commands already exist in `xai-grok-config`; resolving them into evaluator definitions is a later step).
- No calibration, anti-gaming, or selection protocols (CROC-066).
- No changes to `ArtifactKind`, `GateResult`, `Finding`, or the repair loop.

## Decisions

- `EvaluatorSpec::command` is a plain `Vec<String>` (no implicit shell), validating to the same rules as `xai_grok_config::croc_project_registry::CommandArgv`: non-empty, first element non-empty, no NUL bytes. The registry reuses that semantic rather than duplicating a new argv type in this crate.
- `EvaluatorRegistry::default()` is the empty registry; `default_registry()` returns the built-in set. The service field is constructed with `default_registry()`.
- Built-in gate names equal the evaluator names (`tests`, `build`, `lint`) and match the `GateResult::gate_name` vocabulary documented in CROC-034; the default version is `croc-gate-0.1.0` (the CROC-034 doc example).
- `find` is an exact, case-sensitive `gate_name` match preserving registration order; duplicate registration appends (no silent overwrite) and `validate()` is the fail-closed check callers apply before registering.
- Service discovery methods `list_evaluators`/`find_evaluator` gate on `croc.jobs_core` (CROC-020) and return `JobLifecycleError`, matching every other service entry point; an unknown gate is reported as an empty list, not an error (the registry defines the gate set, so there is nothing to fail closed on).
- `EvaluatorSpec` derives serde round-trip (`deny_unknown_fields`); the registry container itself is not serialized in this slice (persistence is a later step, and the spec surface is what any wire format carries).

## Open product questions

- Whether default evaluator argv should resolve through `RegisteredProject.commands`/`.croc/project.toml` when present (deterministic project/user resolution) — deferred to a later CROC-065 step.
- How `list_evaluators`/`find_evaluator` surface on the coordinator tool layer and the CLI once the gate engine lands.
- Whether registered evaluator state should become a durable artifact when the engine can persist custom definitions.
