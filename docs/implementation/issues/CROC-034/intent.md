# CROC-034 Intent — Typed Findings and Gate Outcomes

## Objective
Implement the typed finding and gate-outcome domain on Darwin: `Finding`, `GateOutcome`, `GateResult`, and infrastructure-failure classification, as the schema layer the deterministic gate engine (a later CROC-034 step) evaluates against. The finding vocabulary matches the FINDING.md template (`croc-project-plan-final/templates/FINDING.md`) and the quality-gates docs (`croc-user-docs-final/docs/concepts/quality-gates.md`). Finding/gate types existed only in documentation; this issue introduces the Rust types.

## Acceptance Criteria
- `Finding` is a typed struct (replacing the CROC-022 string-fields stub in `job_lifecycle/artifacts.rs`) with: id, severity (info|low|medium|high|critical), action (auto_fix|ask_user|no_op), category (correctness|security|performance|style|test_coverage|documentation|architecture|other(String)), description, evidence, affected_location (optional file:line), violated_criterion (optional), permitted_repair_scope (Vec<String>), status (open|accepted|rejected|fixed|verified|deferred).
- `GateOutcome` is `pass | auto_fix(Vec<Finding>) | ask_user(Vec<Finding>) | no_op(Vec<Finding>) | fail(String)`.
- `GateResult` is the durable per-gate record: gate_name, outcome, findings, evaluator_version, evaluated_at_ms; persisted as the `gate_result.json` artifact (`ArtifactKind::GateResult`).
- Validation is callable before persistence: required fields non-empty; `auto-fix` findings declare a non-empty `permitted_repair_scope`; `fail` outcome carries a non-empty reason and at least one blocker finding (severity high|critical); `auto_fix`/`ask_user`/`no_op` outcomes carry only findings whose action matches the outcome.
- Unknown JSON fields are rejected (`deny_unknown_fields`) at every struct boundary.
- `InfrastructureFailure` classifies gate failures: cancelled_ci, flaky_infrastructure, provider_outage, environment_exhaustion, unknown; `classify_infrastructure_failure(&str)` is deterministic and case-insensitive. Infrastructure failures are distinguished from code defects (per CROC-037) so transient infrastructure failures never trigger code repair.
- Deterministic fixtures: pass, deterministic code failure (auto-fix), transient infrastructure failure (flaky/enospc) — exercised via unit tests; JSON round-trips for `Finding` and `GateResult`.

## Constraints
- No provider calls, no new dependencies.
- Pure type work: no dependency on CROC-031 worktree isolation; do not modify `service.rs` beyond what registering the new artifact kind requires (nothing required).
- Match existing conventions: serde `rename_all = "snake_case"`, `deny_unknown_fields`, typed `thiserror` variants (WorkPacketError/ArtifactError style), `validate()`/`to_json()`/`from_json()` per type.
- Keep the module focused on types and classification; the gate engine (coordinator integration) is a later step.

## Explicit Exclusions
- No gate engine, no evaluator execution, no repair-worker dispatch, no coordinator wiring.
- Do not modify the job store (`xai-grok-config` CROC-021) or the ship report schema (CROC-024).
- No telemetry changes, no CLI/tool parameter surface changes.
- No migration of persisted old-shape `finding.json` files (none exist in production paths; the schema change is intentional).

## Decisions
| ID | Text | Source | Rationale |
|---|---|---|---|
| DEC-1 | Finding/GateResult deny unknown fields | coordinator | Matches CROC-030 handoff convention; a forward or foreign writer cannot silently drop first-class fields |
| DEC-2 | `FindingCategory::Other(String)` is an explicit newtype variant | coordinator | A rubric can introduce a category without a schema change; empty `Other` is rejected by validation |
| DEC-3 | `fail` carries a reason string plus requires a blocker finding in `GateResult::findings` | coordinator | The reason names the failure; the blocker finding documents it; severity high|critical is the blocker rule |
| DEC-4 | Outcome-carrying variants are consistent with finding actions (auto_fix↔auto_fix, ask_user↔ask_user, no_op↔no_op) | coordinator | Uniform invariant keeps wire-format mistakes detectable; matches the quality-gates outcome/action vocabulary |
| DEC-5 | `InfrastructureFailure::Unknown` doubles as the serde `#[serde(other)]` catch-all | coordinator | Same pattern as `DecisionSource` (CROC-030); unknown failure classes fail toward human review, never toward code repair |
| DEC-6 | `auto-fix` findings must declare a non-empty `permitted_repair_scope` | coordinator | A repair worker must know exactly what it may change; empty scope on an auto-fix is a schema error |

## Open Product Questions
- None for this slice. Future: how `fail`-reason infrastructure classifications map to job transitions (CROC-037 gate-engine step).

## Risk
- **Level:** Low — additive types plus one artifact kind; no checkout writes, no provider calls.
- **Rationale:** Replaces an unused string-fields stub; the only pre-existing consumer is a unit test.
- **Blast radius:** `xai-grok-shell` (`job_lifecycle/findings.rs`, `artifacts.rs`, tests).

## Verification
- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` — includes new `findings_tests` (validation, outcome consistency, fail-blocker rule, classification, round-trips) and updated artifacts tests.
- `cargo build -p xai-grok-shell`.
- `rustfmt --check` and `git diff --check` clean.

## Execution Hints
- partitionability: high, sequential_dependency: low, evaluator_strength: strong, suggested_roles: [worker, reviewer]

## Budgets
- max_cost_usd: 5, max_agents: 4, max_wall_seconds: 3600

## Telemetry
- No new telemetry in this slice; future: gate outcome counts and infrastructure-failure classification ratios per job.

## Rollback / Disable
- Revert `job_lifecycle/findings.rs` and the `ArtifactKind::GateResult`/`JobArtifact::GateResult` additions; `Finding` falls back to the CROC-022 string-fields stub shape. Types are additive and unused by any runtime path until the gate engine lands.
