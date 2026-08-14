# CROC-033 Intent — Execution Primitives

Status: implemented on `croc/integration`
Intent version: 1
Updated: 2026-08-06

## Objective

Add the typed execution primitives that bridge the CROC-034 domain types (`GateResult`, `Finding`) and the CROC-035 repair loop to actually running commands: `run_evaluator` runs one evaluator command in a job's cwd and produces a validated `GateResult` (exit 0 → `pass`, nonzero → `fail` with the CROC-037 infrastructure classification applied); `run_repair` runs a repair command, detects the changed paths via a deterministic before/after content-hash snapshot of the working tree (no git dependency), and enforces the findings' `permitted_repair_scope` convention with the shared scope checker. Both primitives run with a bounded timeout, fail closed on expiry, and never invoke a shell implicitly (exact argv vectors, matching the registry's `CommandArgv` convention).

## Acceptance criteria

- `run_evaluator(job_id, cwd, command, gate_name, evaluator_version)` returns an `EvaluationRun` carrying exit code, stdout, stderr, duration, and a validated `GateResult`: exit 0 → `GateOutcome::Pass` with no findings; any nonzero exit → `GateOutcome::Fail(reason)` (stderr when non-empty, else the exit code) carrying the CROC-034 fail-outcome blocker finding.
- A nonzero evaluator exit whose reason classifies as infrastructure (e.g. ENOSPC) is annotated with the infrastructure blocker (`GateResult::annotate_infrastructure_failure`): `is_infrastructure_failure()` is true and the finding has `category = other("infrastructure")`, `action = no_op` — never auto-fixed, per CROC-037.
- `run_repair(job_id, cwd, command, permitted_scope)` runs the command, reports the changed repo-relative paths (created/modified/deleted, sorted), and rejects any out-of-scope change with a typed `ExecutorError::ScopeViolation` before anything is recorded. An empty (or whitespace-only) permitted scope is rejected before the command runs (fail-closed, no side effects).
- Timeout handling: a command that does not exit within the bounded timeout is killed and the call fails closed with `ExecutorError::Timeout`; the default limits are observable constants, and an internal seam allows tests (and the coordinator) to inject a shorter bound.
- `JobLifecycleService` gains `run_evaluator` and `run_repair` methods: gated on `croc.jobs_core`, job-existence checked, running in the service's cwd — one implementation behind the future CLI/tool surface (CROC-022 rule).
- Deterministic tests: exit 0 → pass, exit 1 → fail, ENOSPC → infrastructure classification, scope enforcement (in-scope allowed, out-of-scope rejected, empty scope rejected), timeout, missing program (spawn error), and the service gate/job wiring.

## Constraints

- Mutable scope: `crates/codegen/xai-grok-shell/src/job_lifecycle/{executor.rs (new), repair_loop.rs, service.rs, types.rs, mod.rs, tests/executor_tests.rs (new), tests/mod.rs}` and `docs/implementation/issues/CROC-033/`.
- No new dependencies; reuse `std::process`, `thiserror`, `serde` already in the crate.
- Match existing conventions: `deny_unknown_fields`, `Debug`/`Clone`/`PartialEq`(+`Eq`) on new structs, snake_case serde, typed `thiserror` variants, `now_ms()` timestamps.
- Reuse the CROC-037 classifier and `GateResult::annotate_infrastructure_failure` from `findings.rs`; do not reimplement classification.
- Reuse the CROC-035 scope checker: `repair_loop::check_repair_scope` is refactored to delegate to a shared `pub(crate) check_paths_in_scope(scope, changed_paths)`; the executor uses it. One scope implementation, never two.
- Reuse the service's stable FNV-1a primitive: `service::fnv1a_hex` is generalized to take bytes (`&[u8]`) and made `pub(crate)`; its call sites pass `as_bytes()` so the idempotency-key output is byte-identical.
- Keep the module below the persistence seam: the executor produces `GateResult`s but never writes artifacts; `record_gate_result` (observability) stays the caller's call.
- Bounded, observable retries: the only retry loop in this slice is the poll loop, which is bounded by the timeout constant.

## Explicit exclusions

- No gate engine, no repair-loop driving: `run_repair_loop`'s caller-provided closure is not rewired to use the new primitives (coordinator wiring is a later step).
- No worktree targeting (CROC-031) or registry lookups: the primitives run in the caller-provided cwd.
- No artifact persistence, no new `ArtifactKind`, no telemetry events, no CLI/tool parameter surface changes.
- No git-diff-based change detection: the snapshot approach is deterministic in plain directories (tests need no repo); git-based diffing is a later optimization if evidence shows the snapshot walk is too slow for large trees.
- No Windows support for the `sh`-based test fixtures (they are `#[cfg(unix)]`, matching existing registry tests).

## Decisions

| ID | Text | Source | Rationale |
|---|---|---|---|
| DEC-1 | `EvaluationRun`/`RepairRun` deny unknown fields and derive Debug/Clone/PartialEq/Eq + serde | coordinator | Matches CROC-030/034 handoff convention; the run is a first-class typed record |
| DEC-2 | Nonzero evaluator exit is a `Fail(reason)` `GateResult`, not an `ExecutorError` | coordinator | The coordinator persists gate outcomes; only the *inability to run* (spawn/timeout/io) is an executor error |
| DEC-3 | A `fail` result carries the generic blocker finding (`severity = high`, `action = no_op`, `category = other("evaluator_exit")`) before the infrastructure annotation runs | coordinator | CROC-034 requires a fail outcome to carry a blocker; the executor cannot decide repair scope, so `no_op` is the only honest action; the annotation adds the `infrastructure` finding exactly when classified |
| DEC-4 | Scope enforcement happens after the command runs, over detected changes, never by trusting the command | coordinator | A command cannot be trusted to report its own changes; the before/after snapshot is deterministic and repo-free |
| DEC-5 | Empty permitted scope rejects before the command runs | coordinator | Fail-closed: running a repair with no declared scope could change anything (CROC-035 scope rule) |
| DEC-6 | Timeout defaults: 600s evaluator, 600s repair; `run_evaluator_with_timeout`/`run_repair_with_timeout` are the `pub(crate)` injectable seams | coordinator | Bounded and observable like `PR_COMMAND_TIMEOUT`; tests inject milliseconds |
| DEC-7 | stdout/stderr are drained concurrently on reader threads | coordinator | `Command::output()`-style; a pipe that fills while the poll loop waits would deadlock a long-output command before the timeout could kill it |
| DEC-8 | The working-tree snapshot hashes file contents (FNV-1a over bytes) and records type + symlink target; `.git` is excluded | coordinator | mtime-based detection is not deterministic; `.git` churns on every git operation and is not working-tree scope |
| DEC-9 | `JobLifecycleService::run_evaluator`/`run_repair` delegate to the free functions with the service cwd | coordinator | CROC-022: CLI and coordinator tools share one implementation behind the service seam |

## Open product questions

- Whether evaluator stdout should later carry a machine-readable findings block (e.g. JSON) that replaces the generic blocker finding with typed findings — deferred to the gate-engine step.
- Whether repair change detection should move to git diff once the coordinator drives repairs in worktrees (CROC-031), if the snapshot walk proves too slow.

## Risk

- **Level:** Low — additive module plus small refactors (scope check extraction, FNV helper byte-parameterization) with existing tests covering both.
- **Rationale:** No store/registry/artifact changes; the new service methods are additive; the only behavior change to existing code is the delegation in `check_repair_scope`, which the existing repair-loop tests exercise.
- **Blast radius:** `xai-grok-shell` (`job_lifecycle/executor.rs`, `repair_loop.rs`, `service.rs`, `types.rs`, tests).

## Verification

- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` — includes the new `executor_tests` (pass/fail/infrastructure/timeout/scope/spawn) plus the existing repair-loop and service suites proving the refactors are behavior-neutral.
- `cargo build -p xai-grok-shell`.
- `rustfmt --check` and `git diff --check` clean.

## Execution Hints

- partitionability: high, sequential_dependency: low, evaluator_strength: strong, suggested_roles: [worker, reviewer]

## Budgets

- max_cost_usd: 5, max_agents: 4, max_wall_seconds: 3600

## Telemetry

- `tracing::debug` on evaluator completion (job, gate, exit code, duration) and repair completion (job, changed path count); no new telemetry events.

## Rollback / Disable

- Revert `job_lifecycle/executor.rs`, its test file, the two service methods, the `Executor` error variant, and the two refactors; the gate engine simply has no runner until a later slice. No persisted state depends on the executor, so a revert is a pure code revert.
