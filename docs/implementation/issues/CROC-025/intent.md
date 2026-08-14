# CROC-025 intent — Emit observer lifecycle events

Status: implemented on `croc/integration`
Intent version: 1
Updated: 2026-08-06

## Objective

Provide a stable, typed lifecycle event stream for Herdr and other read-only consumers: every job lifecycle transition (started, paused, resumed, cancelled, gate evaluated, repair attempted, delivery progress, succeeded, failed) is emitted to registered observers as a fire-and-forget notification. The job store remains the durable record; observer events are transient. Observer absence — or observer failure, including a panicking observer — never affects job correctness.

## Acceptance criteria

- Every lifecycle transition emits a typed, versioned event through the observer channel: `JobStarted`, `JobPaused`, `JobResumed`, `JobCancelled`, `GateEvaluated`, `RepairAttempted`, `DeliveryProgress`, `JobSucceeded`, `JobFailed`.
- Events are emitted only when the transition was actually applied: an idempotent retry (store `AlreadyApplied`) does not re-emit.
- `LifecycleEvent` is a typed, serde-tagged, `deny_unknown_fields` schema that round-trips through JSON; field vocabulary is stable for consumers.
- Observer absence never affects correctness: with zero observers registered, jobs run exactly as before, with no event construction or dispatch overhead (zero allocation on the notify path).
- Observer failure never affects correctness: a panicking observer is caught per observer (`std::panic::catch_unwind`), logged, and skipped; other observers still receive the event and the job transition proceeds.
- All observers registered on a service receive every event.
- Events are not persisted: the CROC-021 event log and the artifact store remain the only durable records; observer events are transient notifications.
- Rollback: reverting `observer.rs` and the `observers` field leaves the service functionally identical (no event is load-bearing).

## Constraints

- Mutable scope: `crates/codegen/xai-grok-shell/src/job_lifecycle/{observer.rs (new), service.rs, repair_loop.rs, delivery.rs, mod.rs, tests/observer_tests.rs (new), tests/mod.rs}` and `docs/implementation/issues/CROC-025/`.
- No new dependencies; `Arc<dyn LifecycleObserver>` + `std::panic::catch_unwind` only.
- No persistence of observer events; no changes to the CROC-021 store or the `JobEvent` schema.
- Match existing conventions: `#[serde(deny_unknown_fields)]`, `Debug`/`Clone`/`PartialEq`, module re-export through `job_lifecycle`.
- Keep `notify_observers` infallible: it never returns an error and never propagates an observer panic.

## Explicit exclusions

- No Herdr implementation, no WebSocket/HTTP transport — the seam is the in-process `LifecycleObserver` trait.
- No persistence/replay of observer events (CROC-069 defines resumable event followers on the durable store record).
- No coordinator tool: observers are internal infrastructure registered at service construction; the coordinator never addresses them.
- No observer events for `steer`/`approve`/`acquire_ownership` (not lifecycle transitions of the job) and no new `JobEventType` in the store.

## Decisions

- **Registration:** `JobLifecycleService::register_observer(&mut self, Arc<dyn LifecycleObserver>)` — registration happens at construction before the service is shared (`&self` transition methods only read the observer list). `new()` initializes an empty list, so every existing construction site is unchanged.
- **Dispatch:** `notify_observers(build: impl FnOnce() -> LifecycleEvent)` — a closure so that when zero observers are registered the event is never constructed (zero allocation overhead, per the constraint). Each observer is called inside `AssertUnwindSafe(catch_unwind)`: a panic is logged (`tracing::warn`) and skipped; the remaining observers and the transition proceed.
- **Emit-on-applied:** the private `transition()` helper now returns `AppendOutcome` instead of collapsing it, so `pause`/`resume`/`cancel`/`succeed`/`fail` emit only on `Appended` — an idempotent retry (`AlreadyApplied`) never re-emits, keeping the transient stream aligned with the durable log.
- **Gate-evaluation seam:** the service gains `record_gate_result(job_id, result)`: validate → persist the canonical `gate_result.json` → emit `GateEvaluated`. The coordinator persists gate results through this method (the future gate engine evaluates before calling it); `run_repair_loop` persists reruns through it too, so every persisted evaluation is observable. `outcome` is the stable wire name (`pass`/`auto_fix`/`ask_user`/`no_op`/`fail`).
- **Delivery progress:** `DeliveryProgress { job_id, stage, commit_sha }` is emitted from the delivery progress recorder, so the five boundaries (worktree_created, branch_created, staged, committed, failed) notify observers exactly as they become durable-observable.
- **Repair attempts:** `RepairAttempted { job_id, attempt, outcome }` is emitted after each repair-loop attempt is recorded; `outcome` is the `RepairOutcome` wire name (`fixed`/`retry`/`exhausted`/`escalated`).
- **Failure events:** `JobFailed { job_id, error }` carries the failure message; `JobSucceeded { job_id }` carries no payload beyond identity. The error message is the same one recorded in the store payload (no secrets are introduced that the store payload does not already carry).

## Open product questions

- Whether `GateEvaluated` should also carry the outcome findings once the gate engine exists (C1 carries the outcome name only, matching the lead's schema sketch).
- Whether observer delivery should be channel-based (bounded queue) rather than synchronous trait calls when Herdr lands (C1 is synchronous; a slow observer currently blocks the transition, though it cannot break it).
- Whether `JobStarted` should carry `parameters` (C1 carries name and intent per the schema sketch; parameters are available in the store metadata).

## Verification

- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` — includes `observer_tests`: JobStarted on start; JobSucceeded on complete; JobFailed on fail; pause/resume/cancel emit and an idempotent retry does not re-emit; DeliveryProgress stages during a real delivery; GateEvaluated via `record_gate_result` and via repair-loop reruns; RepairAttempted; a panicking observer does not crash the service and other observers still receive events; zero observers → unchanged behavior; multiple observers all receive the same event; every event variant round-trips through JSON and unknown fields are denied.
- `cargo build -p xai-grok-shell`.
