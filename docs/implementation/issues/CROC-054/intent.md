# CROC-054 intent — Complete program job frontier

Status: implemented (pure unit queue); the coordinator loop that turns
`dequeue`/`record_attempt` calls into CROC-041 reservations and CROC-042
reductions, and the durable store binding for `resume_after_restart`, are
later slices.

Intent version: 1

Updated: 2026-08-07

## Objective

Add the durable unit queue that lets a large migration job resume after
restart and land units continuously. A `ProgramQueue` holds ordered
`Unit`s (job decomposition steps), enforces a max-concurrency frontier
(only `max_concurrent_units` units run at once), records every attempt
(so a unit that fails can be retried and a unit that succeeded is never
re-run), and invalidates downstream units when their input premise hash
changes — without deleting the evidence of what was attempted.

Builds on CROC-041 (dispatcher reservations) and CROC-042 (reduction): the
queue's `leases` field is `ResourceLease` (CROC-067), units carry the
CROC-022 `JobId`, and a completed unit's `delivery_sha` hooks the CROC-060
delivery receipt shape. This slice is deliberately inert, like the
CROC-041 dispatcher: no I/O, no sleeps; restart recovery is expressed as
the deterministic `resume_after_restart` entry point taking persisted
state.

## Acceptance criteria (from the issue)

- Large migration resumes and lands units continuously.
- Relevant tests, telemetry, documentation, and rollback/disable path are
  included.

## Acceptance criteria (behavior, pinned by `program_queue_tests.rs`)

- `enqueue` appends units; `dequeue(count)` returns the `count`
  highest-priority queued units (priority ascending, FIFO within equal
  priority) and marks them `Running`, and never returns more than
  `max_concurrent_units` running units total.
- `record_attempt` with `AttemptOutcome::Succeeded` moves the unit to
  `Completed` (recording `delivery_sha` when present) and frees its
  frontier slot so the next queued unit can be dequeued;
  `AttemptOutcome::Failed` moves it to `Failed` (with the error string)
  and frees the slot. `Cancelled` frees the slot and returns the unit to
  `Queued` — the contract's `UnitStatus` has no `Cancelled` variant, and
  a cancelled attempt landed nothing and did not fail, so the unit is
  eligible to be dequeued again (the coordinator decides whether to
  actually retry or to invalidate it). All attempts are appended to
  `attempts` — evidence is never overwritten.
- `invalidate(premise_hash)` marks every unit whose `premise_hash`
  matches as `Invalidated` and returns their unit ids; invalidation is
  idempotent (a second call with the same hash returns the same ids and
  does not duplicate state changes). Running units with a matching
  premise hash are also invalidated.
- `resume_after_restart(persisted_state)` restores the queue to exactly
  the persisted unit set: `Running` units are treated as interrupted —
  the frontier is recomputed so `max_concurrent_units` is respected, and
  units whose last attempt had no terminal outcome remain eligible for
  re-dequeue (their attempt history is preserved).
- `dequeue` never returns more than `max_concurrent_units` units
  regardless of `count`; a unit cannot be `Running` twice.
- Skipped/Invalidated/Failed units do not occupy the frontier and are not
  returned by `dequeue`.

## Constraints

- Mutable scope is `crates/codegen/xai-grok-shell/src/job_lifecycle/program_queue.rs`,
  `tests/program_queue_tests.rs`, the three mod wiring lines
  (`job_lifecycle/mod.rs` twice, `job_lifecycle/tests/mod.rs` once), and
  this doc. Do not touch the store, dispatcher, reduction, delivery,
  resource scheduler, or other job_lifecycle modules.
- Pure domain logic: no I/O, no randomness, no sleeps. Timestamps come
  from callers (`started_at_ms` on `UnitAttempt`) and `now_ms` when
  needed; the queue itself never reads the clock.
- No new dependencies; `std` plus the crate's existing types
  (`xai_grok_config::croc_job_store::JobId`,
  `super::resource_scheduler::ResourceLease`).
- The public `ProgramQueue` struct keeps the fields from the issue
  contract (`units`, `leases`, `max_concurrent_units`); anything else the
  implementation needs is private.

## Scout finding (Phase 1 divergence)

The scouting list named `job_lifecycle/dispatcher.rs` (Reservation,
Dispatcher), `job_lifecycle/reduction.rs` (ReductionResult),
`job_lifecycle/delivery.rs` (DeliveryReceipt), `job_lifecycle/resource_scheduler.rs`
(ResourceLease), and `job_lifecycle/service.rs` (JobLifecycleService).
In this worktree none of these existed as committed sources: they are
CROC-041/042/067/060 outputs that live as untracked files in the
integration working tree (the committed `croc/integration` HEAD `e749046`
declares them in `mod.rs` but has not committed the sources). Following
the established convention (CROC-041's and CROC-040's intents record the
same divergence), this worktree snapshots the whole `job_lifecycle`
directory from the integration working tree so the crate builds; the
snapshot is copied read-only and unchanged. The program queue uses
`ResourceLease` (CROC-067) for its `leases` field, `JobId` (CROC-022)
for `unit.job_id`, and the CROC-060 `DeliveryReceipt.commit_sha` shape as
the `delivery_sha` convention on successful attempts; it does not call the
dispatcher, reduction, or service.

## Explicit exclusions

- No coordinator loop or spawner consuming `dequeue`/`record_attempt`
  (later slice; the queue is deliberately inert, like the CROC-041
  dispatcher).
- No durable persistence of the queue: `resume_after_restart` takes
  persisted state as an argument; the store binding (event-sourced unit
  log) is the CROC-063 slice ("Operations are event-sourced and preserve
  attempts").
- No retry policy (attempt caps, backoff): attempts are recorded; the
  policy that reads `attempts.len()` is a later slice.
- No lease expiry enforcement: `leases` is a plain vector mirroring the
  issue contract; CROC-067's scheduler owns expiry/reap semantics.
- No telemetry events; no changes to dispatcher, reduction, delivery,
  resource_scheduler, or service.
- No premise dependency graph: `invalidate` is flat (by exact premise
  hash match), not transitive. Transitive invalidation is a later slice.

## Decisions

- **Ordering is priority-then-FIFO.** `dequeue` returns queued units by
  ascending `priority` (lower number first) and, within equal priority,
  by insertion order. This matches the CROC-067 queue convention
  (priority first, FIFO within a priority).
- **The frontier is running count, not a separate field.** The number of
  `Running` units is derived from the unit set; `dequeue` grants at most
  `max_concurrent_units - running_count` units. This keeps
  `resume_after_restart` correct: a persisted `Running` unit that died
  with the process is counted as occupying its slot until its attempt is
  recorded, at which point the slot frees and rolling integration
  resumes — matching "resumes and lands units continuously".
- **`record_attempt` only frees a slot if the unit was `Running`.** A
  spurious attempt on a non-running unit is recorded but cannot double
  free the frontier (the frontier is derived from the `Running` count,
  so a non-running unit's status transition changes nothing).
- **`dequeue` stably partitions storage.** To hand out `&mut` to a
  contiguous grant, `dequeue` sorts the internal `units` vec by a stable
  key (queued units first, by priority, FIFO within equal priority; the
  rest after in insertion order). Queued units always keep insertion
  order among themselves, so FIFO is preserved across calls; `units()`
  documents this ordering. The grant is additionally capped by the
  current queued count.
- **Invalidation marks, never deletes.** An `Invalidated` unit keeps its
  id, job, attempts, and premise hash; `invalidate` returns the ids so
  the caller can record the invalidation event. This matches CROC-063's
  "premise changes invalidate downstream units without deleting evidence".
- **Status is derived from attempts on resume.** `resume_after_restart`
  recomputes each unit's status from `attempts` (last attempt outcome —
  `Succeeded` → `Completed`, `Failed` → `Failed`, `Cancelled` → `Queued`)
  rather than trusting a persisted status field, so a half-written
  snapshot cannot strand a unit in `Running` forever; a `Running` unit
  with no recorded outcome returns to `Queued`.
- **`delivery_sha` is the CROC-060 contract.** A `Succeeded` attempt
  carries `delivery_sha: Option<String>`; the coordinator fills it from
  `DeliveryReceipt.commit_sha` at delivery time. `None` means the unit
  produced output that was not delivered as a commit.

## Open product questions

- Should an `Invalidated` unit that later gets a fresh premise hash be
  re-enqueuable, or is invalidation terminal? This slice treats
  invalidation as terminal; re-enqueue is a later slice.
- Does a `Failed` unit automatically retry? This slice records; CROC-063
  owns the retry policy.

## Risk

- **Level:** Low — additive pure module plus three wiring lines; nothing
  runtime consumes it.
- **Rationale:** No I/O, no schema change, no behavior change to any
  existing path; every invariant is asserted by deterministic tests.
- **Blast radius:** `xai-grok-shell` (`job_lifecycle/program_queue.rs`,
  `mod.rs`, `tests/mod.rs`, `tests/program_queue_tests.rs`).
- **Rollback/disable path:** deletion of the module file and the three
  wiring lines restores the previous state; nothing else references it.

## Verification

- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` — includes the
  new `program_queue_tests` plus the existing suite.
- `rustfmt --check` and `git diff --check` clean.

## Execution Hints

- partitionability: high, sequential_dependency: none, evaluator_strength: strong, suggested_roles: [worker]

## Budgets

- max_cost_usd: 3, max_agents: 1, max_wall_seconds: 1800

## Telemetry

- `dequeue` grant counts and `record_attempt` outcomes are the telemetry
  primitives: the coordinator reports how many units are running per
  tick (frontier occupancy), how many land per cycle (`Succeeded`
  attempts), and how many are invalidated per premise change. The
  `Invalidated` id list is the "needs review" signal for premise drift.
