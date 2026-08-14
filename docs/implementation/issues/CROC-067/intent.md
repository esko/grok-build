# CROC-067 intent — Local resource and sandbox scheduler

Status: implemented (pure scheduler). Consumers that turn `LeaseResult` into
actual launches (sandboxes, browsers, app instances) are later slices; this
module only arbitrates admission.

Intent version: 1

Updated: 2026-08-07

## Objective

Schedule finite local resources — CPU, memory, disk, worktrees, ports,
browsers, app instances, account pools, network, and sandboxes — with hard
leases that are atomic and recoverable. A `ResourceScheduler` grants a
`ResourceLease` only when every requested pool can satisfy its amount
(all-or-nothing acquisition); requests that do not fit are queued by
priority and promoted as capacity frees up. Resource exhaustion queues work
and never triggers source repair. Leases expire (hard lease: enforced, not
advisory), and a restart reconciles leaked leases from a persisted snapshot.

## Acceptance criteria (from the issue)

- Schedule CPU, memory, disk, worktrees, ports, browsers, app instances,
  account pools, network, and sandboxes.
- Hard leases are atomic and recoverable.
- Resource exhaustion queues work instead of triggering source repair.
- Tests: acquire within limits -> Granted, exceed -> Queued, release ->
  frees, expiry -> auto-release, restart -> reconcile leaked, priority
  ordering.

## Acceptance criteria (behavior, pinned by `resource_scheduler_tests.rs`)

- `acquire` of a request every pool can satisfy returns
  `LeaseResult::Granted(ResourceLease)` with a unique id, `granted_at_ms`
  set, `expires_at_ms = granted_at + timeout`, and `released == false`; each
  pool's used amount increases by the granted amount.
- `acquire` of a request any pool cannot satisfy returns
  `LeaseResult::Queued { position, reason }` with a 1-based position, and no
  pool is partially granted (atomicity across pools).
- A request with no pools, a zero amount, duplicate pool kinds, a pool kind
  the scheduler does not manage, or an amount larger than the pool's total
  capacity returns `LeaseResult::Rejected` (never queued: it can never run).
- `release` of a live lease returns `true`, frees its pool amounts, and
  promotes the queue while capacity allows; `release` of an unknown,
  already-released, or expired id returns `false` (double release is a
  no-op).
- An expired lease (`now >= expires_at_ms`) is auto-released: it no longer
  counts toward `used`/`active_lease_count` and its capacity is free on the
  next `acquire`/`release`.
- The queue is priority-ordered (high before normal before low, FIFO within
  a priority); when capacity frees, the head of the line is promoted first
  and is never leapfrogged. A queued request that expires leaves the line.
- `snapshot` emits a self-consistent `ResourceSchedulerState`; `restore`
  rebuilds a scheduler that drops released and already-expired leases and
  recomputes pool usage from the surviving leases (restart reconciles
  leaked leases instead of trusting last-used counters).

## Constraints

- Mutable scope is
  `crates/codegen/xai-grok-shell/src/job_lifecycle/resource_scheduler.rs`,
  `tests/resource_scheduler_tests.rs`, the three mod wiring lines
  (`job_lifecycle/mod.rs` twice, `job_lifecycle/tests/mod.rs` once), and
  this doc. Do not touch the store, registry/gate, pager surface, or other
  job_lifecycle modules.
- Pure domain logic: no I/O, no randomness, no sleeps. All clock reads go
  through the injected `now_ms` parameter of `acquire_at` and `restore_at`
  (the `types.rs::now_ms` convention, matching CROC-038/CROC-041).
- Depends on existing primitives only: `super::types::now_ms` and serde.
  No new dependencies.
- Same fixed evaluation order as CROC-041 so results are deterministic.

## Decisions

- One scheduler with one pool per `ResourceKind`; a request spans pools, and
  the grant is atomic across them (a partially satisfiable request is
  queued whole, never partially granted).
- Expiry is deadline-exclusive (`now >= expires_at_ms` is expired), exactly
  like the CROC-041 dispatcher, and reaped at the start of every mutating
  operation and excluded from live reads.
- Queued requests are priority-ordered; the head of the line is never
  leapfrogged (same policy as the CROC-041 rolling dispatcher). Within a
  priority the queue is FIFO via an insertion sequence.
- `snapshot`/`restore` is the recovery primitive: restore drops released and
  already-expired leases and recomputes `used` from surviving leases, so a
  crash that leaked a lease is reconciled at restart instead of pinning
  capacity forever.
- Over-capacity requests (amount > pool capacity) are rejected outright:
  queuing them would hold the line forever with no chance of running.

## Open product questions

- Whether sandbox/browser/app-instance launches should count against the
  lease at grant time or at first-use time (mirrors the CROC-041
  reservation-vs-spawn split); the lease model supports either.
- Per-pool defaults for the lease timeout are constructor input; a fleet
  default constant (`DEFAULT_LEASE_TIMEOUT_MS`, 5 minutes) matches the
  dispatcher.

## Verification

- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` passes, including
  the `resource_scheduler_tests` module.
- Deterministic: expiry and restart tests use injected clocks, no sleeps.
