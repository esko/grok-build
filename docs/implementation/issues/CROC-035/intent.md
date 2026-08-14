# CROC-035 intent — Read-only review and repair loop

Status: implemented on `croc/integration`
Intent version: 1
Updated: 2026-08-06

## Objective

Separate judging from writing and rerun originating gates: when a gate evaluation produces `auto_fix` findings, a repair loop orchestrates bounded, observable repair iterations — a separate repair worker (out of scope here) fixes only what the findings' `permitted_repair_scope` allows, the originating gate reruns after each repair, and the loop terminates on a pass, on escalation (a human decision is pending), or when the repair budget is exhausted. Repair can never bypass the gate: the loop only ever consumes the rerun's own `GateResult`, and out-of-scope changes are rejected.

## Acceptance criteria

- **Loop entry:** a persisted `GateResult` with outcome `Pass` or `NoOp` enters no repair loop (`NotNeeded`); `AskUser` or `Fail` escalates before any repair runs; `AutoFix(findings)` enters the loop.
- **Bounded:** `RepairLoopConfig::max_attempts` (default 3) caps repair iterations; a rerun that still yields `auto_fix` findings at the last attempt terminates `Exhausted`, and no further repair runs.
- **Observable:** every iteration is recorded as a `RepairAttempt` (attempt number, gate name, the auto-fix findings it was given, the changed paths, and the rerun classification) and returned in the loop result; each rerun `GateResult` is persisted as the canonical `gate_result.json` artifact, so a crash mid-loop leaves the latest evaluation durable and a rerun of the loop continues from it.
- **Scope enforcement:** `check_repair_scope` rejects any changed path outside the union of the auto-fix findings' `permitted_repair_scope` (`RepairError::ScopeViolation`) before the attempt is recorded; a scope entry matches the path itself or a directory prefix.
- **Gate rerun:** after each repair the gate reruns and the loop classifies the *rerun's own* result — pass → `Fixed`, more auto-fix findings → next attempt, `ask_user`/`fail` → `Escalated`. Rerun results are validated with `GateResult::validate` before classification (an invalid rerun fails closed).
- **Escalation:** any `ask_user` finding or blocker finding (severity `high`/`critical`) seen in the initial result or any rerun makes the terminal outcome `Escalated`; an initial `Fail` never triggers repair (CROC-037: classified infrastructure failures in particular must never dispatch repair); when `require_approval_between_attempts` (default true, CROC-036) and no `approval.json` artifact exists before a subsequent attempt, the loop escalates.
- **Fail-closed preconditions:** gate must be enabled (`croc.jobs_core`), the job must exist, the job must have a `gate_result.json` artifact, the config must validate (`max_attempts >= 1`), and an `AutoFix` outcome must carry at least one finding.

## Constraints

- Pure domain logic in `job_lifecycle/repair_loop.rs`: no provider calls, no worktree/git operations, no event-store writes. The service method (`JobLifecycleService::run_repair_loop`) supplies I/O: reading/writing `gate_result.json`, reading `approval.json`, and invoking the caller-provided repair+rerun closure.
- Reuse the existing CROC-034 `Finding`, `FindingAction`, `GateOutcome`, `GateResult` types and their `validate()` rules; reuse the CROC-036 `Approval` artifact for between-attempt approval. No new schemas for findings or gates.
- Match existing conventions: `#[serde(deny_unknown_fields)]` on public types, typed `thiserror` variants, `Debug`/`Clone`/`PartialEq`, module re-export through `job_lifecycle`.
- Keep one writer per artifact: the loop writes rerun `GateResult`s to the canonical `gate_result.json` (the coordinator wrote the initial result; loop and coordinator never write concurrently).

## Explicit exclusions

- **No repair worker implementation**: the loop orchestrates; the actual repair-and-rerun is a caller-provided closure (the coordinator wires the executor in a later slice). No Morph Fast Apply, no editing protocols.
- No new `ArtifactKind` for repair attempts: the attempt log is returned in the loop result and the rerun `GateResult`s are durable; persisting attempt history is deferred until the repair worker exists.
- No startup reconciliation (CROC-023), no observer event stream (CROC-025), no coordinator tool in this slice (the gate engine that calls the loop is a later step).
- No changes to the CROC-021 store, the CROC-020 registry/gate, `Finding`/`GateResult` schemas, or the CROC-036 policy.

## Decisions

- **Where the loop lives:** `repair_loop.rs` holds the pure engine (config, classification, scope enforcement, attempt schema); `JobLifecycleService::run_repair_loop` in the same module (delivery.rs pattern) supplies the I/O and drives the iterations. Matches the CROC-036 split (pure `evaluate` + service wiring in `complete`).
- **Repair budget:** `max_attempts` default 3. A rerun that still returns `auto_fix` after the last attempt terminates `Exhausted` — the coordinator surfaces it for human review rather than looping forever (every retry loop bounded).
- **Terminal outcome vocabulary:** `RepairOutcome::{Fixed, Retry, Exhausted, Escalated}`; `Retry` is an attempt-level classification (more auto-fix findings), never a terminal outcome. `RepairLoopResult::{NotNeeded, Escalated{reasons}, Repaired{outcome, attempts}}` distinguishes "no loop entered" from "escalated before repair" from "loop ran".
- **Escalation timing:** the loop escalates on `ask_user`/blocker findings in the *initial* result only after the first repair iteration has run (a gate may record auto-fix and ask-user findings together; both are handled — repair bounded by scope, the pending human decision surfaced as the terminal `Escalated`). Any `ask_user`/`fail` rerun escalates immediately.
- **Scope matching:** a `permitted_repair_scope` entry covers the exact path and every path under it as a directory prefix (`crates/api` covers `crates/api/src/lib.rs`); `"."` covers the whole repo; paths are repo-relative, matching the scope convention. Out-of-scope changes are a hard `ScopeViolation` error, not a silent trim (fail toward human review).
- **No-op rerun:** a rerun returning `NoOp` classifies as `Fixed` (per the quality-gates doc, a no-op observation "does not block the objective"); only `auto_fix` reruns continue the loop.
- **Between-attempt approval:** `require_approval_between_attempts` (default true) requires an `approval.json` artifact before attempt ≥ 2, mirroring CROC-036's "high-risk ambiguity cannot silently complete" — unattended repair cycles are capped at one repair unless a human approves continuing.
- **Infrastructure failures:** an initial or rerun `Fail` outcome never triggers repair; the loop classifies it `Escalated` and the CROC-037 `classify_gate_failure` observability (logging) applies in the service wiring.

## Open product questions

- Whether repair attempt history should become an append-only artifact once the repair worker exists (C1 returns the log in memory; reruns are durable via `gate_result.json`).
- Whether `require_approval_between_attempts` should consult the CROC-036 policy engine per attempt (risk-adjusted) instead of the `approval.json` presence check.
- Whether the loop should also drive the *first* gate evaluation (today the coordinator persists the initial result and calls the loop).

## Verification

- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` — includes `repair_loop_tests`: one auto-fix → rerun passes → `Fixed` with one attempt and a durable pass `gate_result.json`; max attempts exhausted → `Exhausted`; out-of-scope change → `ScopeViolation` rejected; non-auto-fix initial → `Escalated` with no repair; `Pass` initial → `NotNeeded` with no repair; mixed auto-fix + ask_user → auto-fix handled and terminal `Escalated`; missing between-attempt approval → `Escalated`; initial `Fail` → `Escalated`, never repair.
- `cargo build -p xai-grok-shell`.
