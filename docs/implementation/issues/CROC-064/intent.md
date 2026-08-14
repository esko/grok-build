# CROC-064 intent — Expose program unit operations

Status: implemented (pure domain layer over the CROC-054 program queue);
the coordinator-tool/CLI binding (`croc job units ...`) and the durable
store binding for the operation log are later slices.

Intent version: 1

Updated: 2026-08-07

## Objective

Add the coordinator-facing operations over the CROC-054 unit frontier:
unit listing and inspection, priority changes, retry, skip, invalidation,
integration, and partial delivery. Every mutation appends exactly one
event to an append-only operation log and never overwrites or deletes a
unit's attempt ledger. A premise change invalidates every downstream unit
carrying the stale hash without deleting its evidence, and partial
delivery ships a unit only when the job's deliverable has been amended and
the unit has passed the normal gates (it is `Completed`).

Builds on CROC-054 (program queue: `Unit`, `UnitStatus`, `UnitAttempt`,
`ProgramQueue`) and CROC-063 (supervisor: the pipeline that drives jobs
through evaluation → repair → approval → delivery; the unit operations
attach to that loop in a later wiring slice). The CROC-030 `WorkPacket`
is the deliverable that partial delivery amends.

## Acceptance criteria (from the issue)

- Operations are event-sourced and preserve attempts.
- Premise changes invalidate downstream units without deleting evidence.
- Partial delivery requires an amended deliverable and normal gates.

## Acceptance criteria (behavior, pinned by `unit_operations_tests.rs`)

- `list` returns units filtered by status, job, and limit; no filter is the
  whole frontier; ordering is the queue's insertion order (priority-then-FIFO
  materializes at `dequeue`).
- `inspect` returns the unit with its attempt ledger; unknown ids return
  `None` and the `Inspect` op fails with detail.
- `SetPriority` changes the unit's priority and appends a `PrioritySet`
  event; the next `dequeue` reorders (priority ascending, FIFO within equal
  priority). Setting the same value is a success no-op with no event.
- `Retry` resets a `Failed` unit to `Queued` (attempts preserved) and
  appends a `Retried` event; it refuses `Completed` (would re-run delivered
  evidence), `Running`, `Queued`, and terminal marks.
- `Skip` marks `Queued`/`Running`/`Failed` units `Skipped` with the reason,
  appends a `Skipped` event, and preserves attempts; it refuses `Completed`
  units and is idempotent for already-skipped units (no duplicate event).
  An empty reason is rejected.
- `Invalidate` marks every unit whose `premise_hash` matches as
  `Invalidated` (evidence kept) and appends an `Invalidated` event carrying
  the affected ids; an unknown hash fails; a re-run of an already-applied
  invalidation is a success no-op with no duplicate event.
- `Integrate` merges a list of `Completed` units: it succeeds only when
  every named unit exists and is `Completed`, and appends an `Integrated`
  event. A missing or not-completed unit fails the op with no event.
- `PartialDelivery` ships one `Completed` unit under an amended deliverable:
  it succeeds only when the unit is `Completed` (normal gates passed), the
  amended `WorkPacket` is for the unit's job and differs from the deliverable
  on record, and it appends a `PartialDelivered` event carrying the amended
  packet and the omitted units of the same job. Unit attempts are preserved
  and the amended packet becomes the deliverable on record.

## Constraints

- Mutable scope is `crates/codegen/xai-grok-shell/src/job_lifecycle/unit_operations.rs`,
  `tests/unit_operations_tests.rs`, the three mod wiring lines
  (`job_lifecycle/mod.rs` twice, `job_lifecycle/tests/mod.rs` once), and
  this doc. Do not touch the store, `program_queue.rs`, `supervisor.rs`,
  or any other job_lifecycle module.
- Pure domain logic: no I/O, no randomness, no sleeps, no clock reads.
  Timestamps come from callers, as in CROC-054.
- No new dependencies; `std` plus existing crate types
  (`xai_grok_config::croc_job_store::JobId`,
  `xai_grok_config::croc_work_packet::WorkPacket`,
  `super::program_queue::{ProgramQueue, Unit, UnitStatus}`).
- The `UnitOperations` struct keeps the issue-contract field
  (`queue: ProgramQueue`); anything else the implementation needs is
  private.

## Scout finding (Phase 1 divergence)

The scouting list named `job_lifecycle/program_queue.rs` (Unit,
ProgramQueue), `job_lifecycle/supervisor.rs` (Supervisor, SupervisorMode),
`job_lifecycle/service.rs` (JobLifecycleService), and
`job_lifecycle/coordinator_tools.rs` (tool registry). In this worktree
none of these sources existed as committed files: CROC-054 and CROC-063
live as untracked files in the integration working tree (the committed
`croc/integration` HEAD `e749046` declares them in `mod.rs` but has not
committed the sources). Following the established convention (CROC-054's
intent records the same divergence), this worktree snapshots the whole
`job_lifecycle` directory from the integration working tree so the crate
builds; the snapshot is copied read-only and unchanged. The unit
operations use `ProgramQueue`/`Unit`/`UnitStatus` (CROC-054), the CROC-022
`JobId`, and the CROC-030 `WorkPacket`; they do not call the service,
supervisor, or store.

## Explicit exclusions

- No coordinator-tool registry or CLI binding (`croc job units ...`):
  `coordinator_tools.rs` and `cli_commands.rs` gain the surface in a later
  slice that can hand real `JobId`s to the store.
- No durable persistence of the operation log: the log is append-only and
  serializable, but the store binding (persist + replay) is a later slice,
  mirroring CROC-054's `resume_after_restart` pattern.
- No transitive or downstream invalidation: `Invalidate` is flat, by exact
  premise hash match (the CROC-054 queue is flat; dependency-graph
  invalidation is a later slice).
- No retry policy (attempt caps, backoff, escalation): `Retry` resets
  `Failed → Queued` and records; the policy that reads `attempts.len()`
  is a later slice.
- No gate evaluation or approval checks here: `Completed` status is the
  gate-passed proxy, and the supervisor (CROC-063) owns the actual gate
  and approval stages. Partial delivery does not bypass them.
- No dependency graph: `Integrate` checks `Completed`, not prerequisite
  closure; integration state lives in the operation log, not in a new
  `UnitStatus` variant (CROC-054's status set is pinned).
- No changes to `program_queue.rs`, `supervisor.rs`, `service.rs`, or the
  store.

## Decisions

- **Mutations append one event each; reads do not.** `execute` on a
  mutation (SetPriority, Retry, Skip, Invalidate, Integrate,
  PartialDelivery) appends exactly one `UnitOpEvent` when the op changes
  state, and none when it does not (idempotent re-execution). `List` and
  `Inspect` are reads: they never append events. The log is the
  event-sourced record; the queue is its projection.
- **Idempotent transitions.** A state transition that already holds (unit
  already skipped, priority already equal, invalidation already applied)
  succeeds with `success: true` and no duplicate event, so retried
  coordinator calls cannot duplicate evidence. Ops that cannot apply
  (retry of a completed unit, skip of a completed unit, unknown unit,
  unknown premise hash) fail with `success: false` and a reason in
  `detail` — fail toward review, never silent acceptance.
- **Fail-closed partial delivery.** `PartialDelivery` refuses unless (1)
  the unit exists and is `Completed` — its gate passed and its work
  landed, (2) the amended packet targets the unit's job, and (3) the
  packet differs from the deliverable on record — an amended deliverable
  is required, and with no deliverable on record there is nothing to
  amend. On success the amended packet becomes the deliverable on record
  and the event records every other unit of the same job as omitted.
- **Retry never fabricates attempts.** `Retry` flips `Failed → Queued` by
  resetting the status; it does not append a `Cancelled` attempt, which
  would pollute the ledger with an event that did not happen. Evidence is
  preserved, not rewritten.
- **Rebuild through the pinned CROC-054 API.** The queue's unit set,
  statuses, and priorities are mutated by rebuilding a `ProgramQueue` from
  `units()` + `enqueue()` (which preserves status for units with attempt
  history) and re-attaching `leases()`, keeping `max_concurrent_units`
  unchanged. `program_queue.rs` is not modified; the frontier invariants
  (dequeue ordering, running-count frontier) hold on the rebuilt queue.
- **Ordering stays the queue's.** `list` returns queue insertion order;
  priority reordering is observable at `dequeue` (CROC-054 ordering:
  priority ascending, FIFO within equal priority).
- **`Completed` is the partial-delivery gate.** A `Completed` unit's last
  attempt succeeded — the unit landed and passed the pipeline's normal
  gates. Partial delivery adds no new gate vocabulary in this layer.

## Open product questions

- Should a `Skipped` unit be retryable (un-skip)? This slice treats
  `Skipped` as terminal and `Retry` refuses it; a policy that lets the
  coordinator restore skipped work is a later slice.
- Should `PartialDelivery` deliver a multi-unit subset in one op? This
  slice ships one unit per op and records the rest of the job as omitted;
  the amended packet's scope may drive multi-unit subsets later.
- Should `Integrate` record a delivery pointer (CROC-060
  `DeliveryReceipt.commit_sha`)? This slice records the event only;
  delivery-layer integration state is a later slice.

## Risk

- **Level:** Low — additive pure module plus three wiring lines; nothing
  runtime consumes it.
- **Rationale:** No I/O, no schema change, no behavior change to any
  existing path; every invariant is asserted by deterministic tests.
- **Blast radius:** `xai-grok-shell` (`job_lifecycle/unit_operations.rs`,
  `mod.rs`, `tests/mod.rs`, `tests/unit_operations_tests.rs`).
- **Rollback/disable path:** deletion of the module file and the three
  wiring lines restores the previous state; nothing else references it.

## Verification

- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` — includes the
  new `unit_operations_tests` plus the existing suite.
- `rustfmt --check` and `git diff --check` clean.

## Execution Hints

- partitionability: high, sequential_dependency: none, evaluator_strength: strong, suggested_roles: [worker]

## Budgets

- max_cost_usd: 3, max_agents: 1, max_wall_seconds: 1800

## Telemetry

- The operation log is the telemetry primitive: the coordinator reports
  per-unit retry/skip/invalidate/integrate/partial-delivery counts per
  tick, and the `Invalidated` id list is the "needs review" signal for
  premise drift. `PartialDelivered.omitted` is the "not yet delivered"
  signal for the partial-delivery review trail.
