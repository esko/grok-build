# CROC-041 intent — Rolling dispatcher and reservations

Status: implemented (pure dispatcher); the coordinator loop that consumes
`DispatchResult` is a later slice.

Intent version: 1

Updated: 2026-08-07

## Objective

Reserve agent and provider capacity without launching blindly. A
`Dispatcher` grants bounded, expiring reservations (agent count, provider,
model) against a global capacity ceiling; grants that would exceed capacity
are queued FIFO (rolling dispatch), and cancellation or expiry releases the
reserved capacity. Reservation grants consult the CROC-038
`BudgetTracker` fail-closed, so no reservation is granted on an exhausted
budget and no reservation can push the delegation past its inherited agent
limit.

## Acceptance criteria (from the issue)

- Reserve agent and provider capacity without launching blindly.
- Cancellation releases reservations and no budget is overspent.
- Relevant tests, telemetry, documentation, and rollback/disable path are
  included.

## Acceptance criteria (behavior, pinned by `dispatcher_tests.rs`)

- `reserve` within budget and within capacity returns
  `DispatchResult::Reserved(Reservation)` with the profile's provider and
  model id, `reserved_at_ms` set, and `expires_at_ms = reserved_at +
  reservation_timeout_ms`.
- `reserve` beyond `max_agents` capacity returns `Queued { position, reason }`
  with a 1-based FIFO position; the queued request holds no capacity.
- `release` of a live reservation returns `true`, frees its agent count, and
  promotes queued reservations FIFO while capacity allows; `release` of an
  unknown id, an already-released id, or a cancelled queued request returns
  `false`.
- An expired reservation (`now >= expires_at_ms`) is auto-released: it no
  longer counts toward `active_count` and no longer consumes capacity on the
  next `reserve`/`release`.
- `reserve` on a budget whose `can_continue_at(now)` is not `WithinBudget`
  returns `Rejected`; a reservation that would push the tracker's inherited
  `max_agents` limit past its ceiling (`agents_spawned + count > limit`)
  also returns `Rejected` (no budget overspent).
- `active_count`/`pending_count` never include released or expired
  reservations; a `Reserved` reservation reports `released == false`.

## Constraints

- Mutable scope is `crates/codegen/xai-grok-shell/src/job_lifecycle/dispatcher.rs`,
  `tests/dispatcher_tests.rs`, the three mod wiring lines
  (`job_lifecycle/mod.rs` twice, `job_lifecycle/tests/mod.rs` once), and this
  doc. Do not touch the store, registry/gate, pager surface, or other
  job_lifecycle modules.
- Pure domain logic: no I/O, no randomness, no sleeps. All clock reads go
  through the injected `now_ms` parameter of `reserve_at` (the
  `types.rs::now_ms` convention, matching CROC-038's `can_continue_at`).
- Depends on existing primitives only: `BudgetTracker`/`BudgetEnforcement`
  (CROC-038 `job_lifecycle/budget.rs`), `CapabilityProfile`
  (CROC-016 `job_lifecycle/capability_profile.rs`), `now_ms`
  (CROC-022 `job_lifecycle/types.rs`). The CROC-040 `PopulationDecision`
  stays the coordinator's width selector; the dispatcher gates admission.
- No new dependencies; `std` plus the crate's existing conventions
  (`thiserror`-free: `DispatchResult` is a plain enum, not an error).
- The public `Dispatcher` struct keeps exactly the fields from the issue
  contract (`reservations`, `active_agents`, `max_agents`,
  `reservation_timeout_ms`); the FIFO queue and id counter are additional
  private fields required for rolling dispatch.

## Scout finding (Phase 1 divergence)

The scouting list named `job_lifecycle/budget.rs` (BudgetEnforcement,
BudgetTracker), `job_lifecycle/population_policy.rs` (PopulationDecision),
`job_lifecycle/capability_profile.rs` (CapabilityProfile), and
`xai_grok_config::croc_work_packet::Budgets`. In this worktree none of the
three shell modules existed: they are CROC-038/016/040 outputs that live as
untracked files in the integration working tree (the committed `croc/integration`
HEAD `e749046` declares them in `mod.rs` but has not committed the sources).
Following the established convention (CROC-040's intent records the same
divergence), this worktree snapshots the three dependency modules and the
CROC-030-upgraded `Budgets` schema (`max_cost_usd`, `max_agents`,
`max_wall_seconds`) from the integration working tree so the crate builds;
they are copied read-only and unchanged. The dispatcher consumes
`BudgetTracker` read-only (`can_continue_at`, `agents_spawned`, `limits`);
the CROC-040 `PopulationPolicy::evaluate` is not called by the dispatcher —
the coordinator loop that turns `PopulationDecision` into `reserve` calls is
a later slice.

## Explicit exclusions

- No coordinator loop or spawner consuming `DispatchResult` (later slice;
  the dispatcher is deliberately inert, like the CROC-040 engine).
- No launch-side enforcement: the CROC-038 service gate
  (`JobLifecycleService::assert_within_budget`) remains the fail-closed check
  at actual spawn time; the dispatcher's budget checks are the
  reservation-time gate.
- No per-role concurrency enforcement: `CapabilityProfile::max_concurrency`
  is read for provider/model metadata only. CROC-016 defers dispatch
  enforcement to CROC-070 routing/policy and CROC-075 provider capability
  matrix; this slice does not preempt that boundary.
- No persistence of reservations or queued requests; no telemetry events
  (add when a consumer exists and the event shape is known).
- No preemption of granted reservations; no priority levels; no budget
  reallocation.
- No changes to `budget.rs`, `capability_profile.rs`, `population_policy.rs`,
  or `xai_grok_config::croc_work_packet::Budgets`.

## Decisions

- **Reservations are the only way to hold capacity.** A granted reservation
  adds its `agent_count` to `active_agents`; queued requests hold none.
  Capacity is released only by `release` (cancellation) or expiry.
- **Rolling dispatch = FIFO queue with promotion.** `reserve` beyond capacity
  appends a queued reservation and returns `Queued { position, ... }` with a
  1-based position. `release` promotes queued reservations in FIFO order
  while capacity allows, so freed capacity rolls forward instead of being
  claimed by the next blind launch. Queued requests carry the same expiry as
  granted ones, so a stale queued request cannot hold the line forever
  (bounded and observable).
- **Expiry is deadline-exclusive and lazy.** A reservation is valid while
  `now < expires_at_ms`; at `now >= expires_at_ms` it is expired.
  Expired reservations are reaped at the start of every mutating operation
  (`reserve_at`, `release`), and the read accessors (`active_count`,
  `pending_count`) exclude expired entries without mutating. Auto-release is
  observable through both paths.
- **Budget gate order is fixed.** `reserve_at` checks, in order:
  (1) reap expired; (2) `count == 0` → Rejected (a no-op reservation is a
  caller bug); (3) `budget.can_continue_at(now)` not `WithinBudget` →
  Rejected with the status in the reason; (4) inherited agent-limit
  anticipation — `limits().max_agents` present and
  `agents_spawned + count > limit` → Rejected (this is the "no budget
  overspent" guarantee at reservation time); (5) capacity — granted when
  `active_agents + count <= max_agents`, else queued. Fixed order keeps
  results deterministic.
- **Budget tracker is read-only for the dispatcher.** The tracker records
  actual usage at the delegation boundary (CROC-038); the dispatcher only
  consults it. Usage recorded after a grant cannot be unwound here — the
  delegation loop's `assert_within_budget` gate is the spawn-time backstop.
- **`max_agents` is the population ceiling.** The coordinator derives it from
  the CROC-040 policy (e.g. `PopulationPolicy::max_width`); the dispatcher
  does not interpret policy values.
- **Clock seam.** `reserve_at(now_ms, ...)` is the deterministic entry point
  (tests inject clocks); `reserve(...)` delegates with the live
  `types::now_ms()`. `release`, `active_count`, `pending_count` are
  clock-independent or live-clock reads.
- **Reservation ids are scoped to the dispatcher.** `rsv-<now_ms>-<seq>`
  with a per-instance counter; unique within an instance, never parsed.
- **`Reservation::released` is a state flag, not a tombstone.** A granted
  reservation starts `released: false`; `release` marks it released and
  removes it from the dispatcher, returning `true` (unknown or already
  released ids return `false`, making double-release a no-op failure). The
  flag is part of the issue's public contract and lets callers holding a
  `Reservation` value observe its state.

## Open product questions

- Whether granted reservations should record who holds them (job id / unit)
  so a failed unit can release on behalf of a caller, or whether `release`
  by id is sufficient for the first coordinator loop.
- Whether queued requests should be persisted across restart (CROC-021
  store) once the coordinator loop exists; this slice is in-process only.
- Whether per-provider capacity ceilings (beyond the global `max_agents`)
  belong here or in CROC-070 routing/policy.

## Verification

- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` (all job_lifecycle
  tests, including the new `dispatcher_tests`), plus rustfmt and
  `git diff --check` on the touched files.
- The six scenario tests in `dispatcher_tests.rs` pin the acceptance
  criteria: within-budget reserve → Reserved; beyond capacity → Queued with
  position; release frees capacity (and promotes the queue); cancellation
  releases the reservation; expired reservation auto-released; budget
  exhausted → Rejected. Determinism: all expiry/capacity tests inject the
  clock via `reserve_at`.

## Rollback / disable path

- Rollback is deletion of `dispatcher.rs`, its test file, the three mod
  wiring lines, and this doc. Nothing else consumes the module, and the
  dispatcher is inert without a caller, so rollback requires no migration
  and no gate. There is no telemetry or durable state to revert.
- Do NOT roll back the snapshot copies of `budget.rs`,
  `capability_profile.rs`, `population_policy.rs`, `croc/targeting.rs`, the
  main-repo `mod.rs`/`tests/mod.rs` wiring, or the other mirrored
  job_lifecycle files: they mirror the integration working tree's
  authoritative state and are needed for the crate to build; the
  coordinator already holds them in the integration working tree.
