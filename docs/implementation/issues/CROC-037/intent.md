# CROC-037 intent — Classify Infrastructure Failures Before Repair

Status: implemented on `croc/integration`
Intent version: 1
Updated: 2026-08-06

## Objective

Wire the CROC-034 infrastructure-failure classifier into the gate-failure path so that a transient infrastructure failure never triggers code repair. A `GateOutcome::Fail` whose reason classifies as an infrastructure failure (anything but `Unknown` via the existing `classify_infrastructure_failure()`) is enriched with an infrastructure-classified blocker finding (`action = no_op`, never auto-fixed) instead of being treated as a code defect, and the coordinator can ask the job lifecycle service whether any gate failure of a job is infrastructure-classified before dispatching a repair worker.

## Acceptance criteria

- `GateResult` gains an `is_infrastructure_failure()` predicate: true exactly when the `fail` outcome's reason classifies as anything but `Unknown` (delegating to the existing `classify_infrastructure_failure()`); non-fail outcomes are never infrastructure failures.
- `annotate_infrastructure_failure()` enriches a fail result with an infrastructure-classified blocker finding: `category = other("infrastructure")`, `action = no_op`, severity `high` (satisfying the fail-outcome blocker rule). The annotated result still passes `GateResult::validate()`.
- The infrastructure finding is never auto-fixed: `action = no_op` with an empty `permitted_repair_scope` is the enforcement, so no repair worker is dispatched for an infrastructure failure.
- `JobLifecycleService::classify_gate_failure(job_id)` returns the classification of the job's persisted `gate_result.json` artifact (`Unknown` when the artifact is absent); `JobLifecycleService::has_infrastructure_failure(job_id)` returns true exactly when that classification is not `Unknown`. Both gate on `croc.jobs_core` and fail closed on a missing/invalid job like every other service entry point.
- The coordinator can distinguish: the pure `findings::classify_gate_failure(&GateResult)` (task-specified signature) and the service-level `classify_gate_failure(job_id)` (task-specified behavior: reads gate results from the store) together give the gate engine both surfaces.
- Existing `classify_infrastructure_failure()` behavior, `GateResult::validate()`, and all prior findings tests are unchanged and still pass.

## Constraints

- Mutable scope: `crates/codegen/xai-grok-shell/src/job_lifecycle/{findings.rs, service.rs, tests/findings_tests.rs}` and `docs/implementation/issues/CROC-037/`.
- Reuse the existing `classify_infrastructure_failure()` (CROC-034); no new classification keywords, heuristics, or duplicate classifier.
- Pure wiring: no new finding/gate types (all new surface is predicates and enrichment on existing types), so no new serde/thiserror surface is introduced.
- Match existing patterns: every service entry point checks the `croc.jobs_core` gate (CROC-020) and loads the job before reading artifacts; classification results are logged via `tracing` (as in `delivery.rs`); artifact reads reuse `ArtifactStore` (fs-atomic temp + rename).
- The CROC-034 artifact store keeps one canonical `gate_result.json` per job (one writer per artifact), so "all gate results for a job" today is that single artifact; the pure classifier composes over any future set of results.
- No changes to the gate engine (none exists yet), the CROC-021 store, coordinator tool schemas, or the ship report.

## Explicit exclusions

- No new classification heuristics or keyword list changes to `classify_infrastructure_failure()`.
- No retry logic, auto-remediation, or re-run of gates (the gate engine that would consume the classification is a later step).
- No coordinator tool surface change (`job_show` does not yet expose the classification; the service predicate is the seam the future gate engine calls in-process).
- No changes to `GateOutcome`/`GateResult` wire shape (`deny_unknown_fields` and existing validation rules are untouched; the enrichment is a finder-level append, not a schema change).

## Decisions

- D1 — Wiring lives in `findings.rs` (not a new `infra_classification.rs` module): the classifier, `GateResult`, and `Finding` already share one module, and the helpers are pure functions/methods on those types; a separate module would split one cohesive concern. Module registration in `mod.rs` is unchanged.
- D2 — `annotate_infrastructure_failure()` is idempotent: it appends the blocker finding only when no `other("infrastructure")`/`no_op` finding already exists, and returns whether it appended. Repeated enrichment before persistence can never duplicate the blocker (AGENTS.md: every durable state transition must be idempotent).
- D3 — The infrastructure finding uses severity `high`, action `no_op`, empty `permitted_repair_scope`, and `category = other("infrastructure")`: `high` satisfies the fail-outcome blocker rule (CROC-034 DEC-3), `no_op` + empty scope is the enforcement that infrastructure failures are never auto-fixed (CROC-034 DEC-4 action/outcome consistency), and `other("infrastructure")` keeps the category vocabulary open per CROC-034 DEC-2.
- D4 — `is_infrastructure_failure()` is outcome-based (classifies the `fail` reason) rather than finding-based: the reason is the deterministic source of truth; findings are evidence, not classification.
- D5 — Service surface: `classify_gate_failure(&self, job_id) -> Result<InfrastructureFailure>` reads the job's persisted gate result artifact and delegates to the pure classifier; `has_infrastructure_failure(&self, job_id) -> Result<bool>` derives from it. The task's `classify_gate_failure(gate_result: &GateResult)` signature is provided by the pure function in `findings.rs`; the service method takes `job_id` because it reads the store, matching the task's described behavior ("reads all GateResult artifacts from the store and classifies each Fail outcome").
- D6 — A missing gate result artifact is `Unknown`/`false`, not an error: a job that never ran a gate has no failure to classify, mirroring how `read_ship_report_markdown` treats a missing report as absent.

## Open product questions

- Whether `job_show` should surface the classification (e.g. `has_infrastructure_failure`) once the gate engine lands, so an interactive coordinator can see it without a service call.
- Whether multiple gate results per job will require a `Vec<GateResult>` artifact or per-gate files when the gate engine runs several gates per job.

## Risk

- **Level:** Low — additive predicates and one enrichment method; no wire-format change, no new types, no store change, no provider calls.
- **Rationale:** The classifier and gate schema already exist (CROC-034) and are exercised by tests; this issue only connects them. The only behavioral surface is the new `annotate_infrastructure_failure()` append, which is idempotent and validated.
- **Blast radius:** `xai-grok-shell` (`job_lifecycle/findings.rs`, `job_lifecycle/service.rs`, `tests/findings_tests.rs`).
- **Residual risk:** a future gate engine that writes a `Fail` reason without calling `annotate_infrastructure_failure()` would produce an un-enriched gate result; the `is_infrastructure_failure()` predicate remains the authoritative check, so the coordinator can still distinguish without the annotation. Fail toward human review, never silent repair.

## Verification

- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` — includes new findings tests: classification of fail vs code-defect vs non-fail outcomes, `is_infrastructure_failure` predicate, annotation (NoOp blocker, idempotency, code defects untouched), multiple gate results classified independently, and service-level `classify_gate_failure`/`has_infrastructure_failure` against the real store (ENOSPC true, assertion-failed false, missing artifact false, gate-disabled rejected).
- `cargo build -p xai-grok-shell`.
- `rustfmt` and `git diff --check` clean.

## Rollback / Disable

- Revert `job_lifecycle/{findings.rs, service.rs, tests/findings_tests.rs}` and delete `docs/implementation/issues/CROC-037/`. The predicates and enrichment are additive and unused by any runtime path until the gate engine lands, so nothing else depends on them.
