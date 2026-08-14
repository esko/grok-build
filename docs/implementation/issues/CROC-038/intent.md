# CROC-038 intent — Enforce Bounded Delegation and Inherited Budgets

Status: implemented on `croc/integration`
Intent version: 1
Updated: 2026-08-06

## Objective

Enforce that delegated work stays within inherited budgets — token, cost, wall-clock, and agent-count limits. A worker that exceeds its budget must fail closed (the operation is rejected with a typed error), never silently continue.

## Acceptance criteria

- `BudgetTracker::can_continue` returns `WithinBudget` while usage is below every limit, and also when the enforcement carries no limits at all.
- Recording tokens past `max_tokens` makes `can_continue` return `TokenBudgetExhausted { used, limit }`.
- Recording cost past `max_cost_usd` makes `can_continue` return `CostBudgetExhausted { used, limit }`.
- Elapsing past `max_wall_seconds` makes `can_continue` return `WallClockExhausted { elapsed_secs, limit }` (deadline-inclusive; the clock is injected so checks are deterministic).
- Spawning an agent past `max_agents` is refused: `record_agent_spawned` returns `Err(BudgetError::AgentLimitReached)` without recording the spawn, and `can_continue` reports `AgentLimitReached` at the limit.
- `BudgetEnforcement::from_budgets(&Budgets)` inherits the WorkPacket's `max_cost_usd`, `max_wall_seconds`, and `max_agents` unchanged (full inheritance).
- `JobLifecycleService::assert_within_budget` fails closed with `JobLifecycleError::Budget` when the tracker reports any exhausted status, and returns `Ok` otherwise; like every service operation it gates on `croc.jobs_core` (CROC-020).
- `BudgetEnforcement` with all limits `None` serializes/deserializes with `deny_unknown_fields` and is always `WithinBudget` (no limits — no constraint).

## Constraints

- Pure domain logic in `crates/codegen/xai-grok-shell/src/job_lifecycle/budget.rs`; no provider-specific budget tracking and no telemetry coupling.
- Use the existing `Budgets` type from `xai-grok-config::croc_work_packet` (CROC-030); the CROC-030 schema is not modified.
- Match existing patterns: `deny_unknown_fields`, `thiserror`, `Debug`/`Clone`/`PartialEq`, and the `now_ms` clock convention from `job_lifecycle/types.rs`.
- No new dependencies; tests are deterministic (synthetic usage records and an injected clock; no sleeps, no network).
- Retry loops bounded and observable: the tracker is pure, and the service gate maps exhausted statuses to the typed `JobLifecycleError::Budget`.

## Explicit exclusions

- No real-time budget preemption: nothing kills or reclaims already-spawned agents mid-flight.
- No dynamic budget reallocation between units or jobs.
- No durable per-job usage ledger: the tracker is in-process state; nothing is persisted to the CROC-021 store or the event log in this slice.
- No changes to the `xai-workflow` host, `xai-grok-agent`, provider adapters, or the CROC-021 store.
- No change to the CROC-030 `Budgets` schema (adding a `max_tokens` field is out of scope; the tracker supports tokens for direct construction).

## Decisions

- **Inheritance model: full inheritance.** A worker inherits the parent WorkPacket's `Budgets` unchanged (`BudgetEnforcement::from_budgets`). Proportional split and fixed per-unit allocation were rejected: the CROC-030 schema carries no per-unit allocation fields, and split/reallocation machinery is explicitly excluded.
- **Check-before-proceed, not preemption.** The delegation loop calls `can_continue` (through the shared service gate `assert_within_budget`) before each step; an exhausted status fails closed with `JobLifecycleError::Budget`. There is no kill/reclaim of running agents (excluded).
- **Status priority.** `can_continue` evaluates limits in fixed order token → cost → wall-clock → agents, so the reported status is deterministic.
- **Boundary semantics.** Token and cost budgets are strict (`used > limit` is exhausted; `used == limit` is within budget). Wall-clock is deadline-inclusive (`elapsed >= limit` is exhausted — at the deadline no time remains). Agent count is inclusive (`spawned >= limit` refuses further spawns and reports `AgentLimitReached`).
- **Deterministic clock.** `can_continue_at(now_ms)` takes the clock; `can_continue()` delegates to the live `now_ms()` (the `types.rs` convention). Wall-clock tests use the injected clock.
- **Token budget.** The CROC-030 `Budgets` schema has no token field, so packet-derived enforcement inherits `max_tokens = None`; `BudgetEnforcement` accepts `max_tokens` for direct construction so the tracker is ready when the schema grows a token field.
- **Service wiring.** `JobLifecycleService::assert_within_budget(&self, tracker)` is the single shared fail-closed gate (CROC-022 rule: CLI and coordinator tools share one implementation), and `JobLifecycleError` gains a transparent `Budget(BudgetError)` variant. The delegation loop (spawning agents, recording usage from `AgentResult.tokens_used` / provider usage reporting) is a later slice; this issue wires the gate and the error channel.

## Open product questions

- Whether a durable per-job usage ledger belongs in CROC-025 observer events or the CROC-021 event log, and how restart recovery re-inherits in-flight budgets.
- Whether the CROC-030 `Budgets` schema should gain `max_tokens` (requires a schema version bump and migration).
- Whether cost accounting should come from provider usage-reporting fields, and which token buckets count toward the cost budget.
