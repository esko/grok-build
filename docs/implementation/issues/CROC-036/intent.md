# CROC-036 intent — Approval Policy

Status: implemented on `croc/integration`
Intent version: 1
Updated: 2026-08-06

## Objective

Map risk and finding actions to auto-complete or user decision. The approval policy gates the `complete()` path: before a ship report is published, the policy checks whether the job's findings, project risk level, and gate outcomes allow auto-completion or require human approval. High-risk ambiguity cannot silently complete.

## Acceptance criteria

- The policy maps every combination of inputs to exactly one decision: `AutoComplete` or `RequiresApproval { reasons }`; a `RequiresApproval` decision always names why.
- High-risk ambiguity cannot silently complete: a registered project with `risk = "high"` always yields `RequiresApproval` regardless of findings or gate outcomes.
- Auto-fix findings without blockers can auto-complete: `auto_fix` findings (severity below `high`) never force approval under the default policy, and an empty inputs + `Pass` gate + non-high risk combination yields `AutoComplete`.
- `ask_user` findings always require approval, at any severity, with a reason naming the finding.
- Blocker findings (severity `high` or `critical`) require approval, with a reason naming the finding.
- `GateOutcome::Fail` requires approval, with a reason naming the gate and the failure.
- The policy is per-project: the decision input `project_risk` is the registered project's risk level (`ProjectRisk` from the CROC-020 registry), not a global constant.
- The policy gates `complete()` before any durable write: a `RequiresApproval` decision with no `approval.json` artifact fails closed with `JobLifecycleError::ApprovalRequired`, leaving the job Running with no ship report published; an existing `Approval` artifact satisfies the decision and completion proceeds unchanged.
- Policy round-trip: `approve()` (CROC-022) records the artifact; `complete()` honors it, so a previously rejected completion succeeds after approval without any other change.

## Constraints

- Mutable scope: `crates/codegen/xai-grok-shell/src/job_lifecycle/{approval_policy.rs (new), service.rs, types.rs, mod.rs, tests/approval_policy_tests.rs (new), tests/mod.rs}` and `docs/implementation/issues/CROC-036/`.
- No UI approval flow: the policy is a pure decision engine; the only approval surface is the existing `job_approve` tool and `service.approve()` (CROC-022).
- Uses the existing `Finding`, `GateResult`, `GateOutcome`, `FindingSeverity`, `FindingAction`, `ProjectRisk`, and `Approval` types; no new artifact kinds and no CROC-021 store schema changes.
- Integrates with the existing `complete()` flow (CROC-024): one implementation behind the `job_complete` tool, gate checked on `croc.jobs_core` (CROC-020) as today.
- `evaluate()` is pure: no I/O, no validation dependency, no provider calls; it only inspects its inputs.
- New types carry `#[serde(deny_unknown_fields)]`, thiserror (for the new error variant), `Debug`, `Clone`, `PartialEq`.
- Keep one writer per artifact and every durable transition idempotent, as today; the policy check adds no writes.

## Explicit exclusions

- No UI approval flow, no interactive prompt, no multi-party approval.
- No per-project policy *knobs* in the registry: the `ApprovalPolicy` flags are shared defaults; the per-project dimension is the registered `risk` level. Extending `InitialProjectPolicy` with approval flags is a later step if a project needs stricter-than-default rules.
- No repair-worker dispatch or gate engine (later CROC-034/CROC-037 steps): the policy reads the recorded `gate_result.json`/`finding.json` artifacts, it does not run gates.
- No changes to `job_approve`, the coordinator tool registry, the ship report schema, or the store.
- No telemetry changes.

## Decisions

- DEC-1: `ApprovalPolicy` defaults are fail-safe — `high_risk_requires_approval`, `blocker_requires_approval`, `ask_user_requires_approval`, `gate_fail_requires_approval` are all `true`; `auto_fix_allows_completion` is `true`. Under the defaults, only "auto-fix findings and nothing else ambiguous" may complete unattended; everything consequential goes to a human.
- DEC-2: `ask_user` findings require approval at any severity, independently of the blocker rule; the two rules can both fire on one finding and both reasons are reported.
- DEC-3: The per-project input is `ProjectRisk` resolved from the registered project owning the service cwd (`ProjectRegistry::resolve_registered_cwd`). An unresolvable project (cwd outside a registered repository) falls back to the registry default `Medium`, which with the default policy does not by itself require approval; findings and gate outcomes still gate. Fail-closed enforcement for high risk remains for every *registered* project, which is the population the coordinator runs.
- DEC-4: Presence of the `approval.json` artifact satisfies a `RequiresApproval` decision; the free-form `decision` string is informational. The artifact is the durable record that a human decided (CROC-022 `job_approve`); rejecting-with-approval-artifact is not expressible in this slice and is an open question, not silent acceptance.
- DEC-5: Enforcement sits inside `complete()` after the state checks and before `publish_ship_report`, so a rejection is observable and durable-safe: no report artifact, no `JobSucceeded` event, job stays Running. The already-succeeded idempotent retry path is not re-gated.
- DEC-6: A `RequiresApproval` decision surfaces as `JobLifecycleError::ApprovalRequired { job_id, reasons }` with reasons joined for the tool surface; unreadable `gate_result.json`/`finding.json` fail closed through the existing `Artifact` error channel.

## Open product questions

- Whether a rejection decision (`decision = "rejected"` on `job_approve`) should block `complete()` durably, which would require the approval artifact to become a store-visible consent record (CROC-025 observer events).
- Whether per-project policy knobs (e.g. `require_approval_on_blockers = false` for internal-only projects) should be added to `InitialProjectPolicy` when a project needs rules different from the defaults.

## Risk

- **Level:** Low — additive policy engine plus one error variant; `complete()` behavior changes only for jobs with recorded blockers, `ask_user` findings, failed gates, or high-risk projects, which previously completed silently and now fail closed toward human review.
- **Rationale:** No new dependencies, no store changes, no provider calls; the existing CROC-024 test suite exercises the unaffected auto-complete path (plain cwd falls back to `Medium` risk with no findings, which auto-completes).
- **Blast radius:** `xai-grok-shell` (`job_lifecycle/approval_policy.rs`, `service.rs`, `types.rs`, tests); `complete()` callers see a new typed error only in the require-approval case.

## Verification

- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` — includes the new `approval_policy_tests` (all acceptance criteria: low-risk auto-fix auto-completes, high-risk requires approval, blockers require approval, ask_user requires approval, fail gate requires approval, approval-artifact round-trip through `complete()`, empty inputs auto-complete) plus the untouched CROC-024/CROC-034 suites.
- `cargo build -p xai-grok-shell`.
- `rustfmt --check` and `git diff --check` clean.

## Execution Hints

- partitionability: high, sequential_dependency: low, evaluator_strength: strong, suggested_roles: [worker, reviewer]

## Budgets

- max_cost_usd: 5, max_agents: 1, max_wall_seconds: 3600

## Telemetry

- No new telemetry in this slice; future: counts of `RequiresApproval` decisions by reason category per project risk.

## Rollback / Disable

- Revert `approval_policy.rs`, the `ApprovalRequired` error variant, and the `complete()` policy check; `complete()` returns to CROC-024 behavior. The policy is enforced in-process only and stores nothing new, so a revert is a code-only change with no persisted state to migrate.
