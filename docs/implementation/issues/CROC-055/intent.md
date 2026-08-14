# CROC-055 intent — Integrate Herdr status surface

Status: in progress (implementation in `job_lifecycle/status_surface.rs`)
Intent version: 1
Updated: 2026-08-07

## Objective

Give Herdr (the read-only consumer surface, CROC-025) a single, typed,
deterministic view of coordinator, job, population, gate, and approval
state: `StatusSurface`, rendered by `render_status(&JobLifecycleService,
DetailLevel)`. The surface reads only durable state — the CROC-021 store and
the per-job artifact store — exactly like the CLI and the coordinator tools,
so the Herdr pane can never diverge from the durable record. Leaf-worker
noise is hidden by default (`DetailLevel::Summary`) with drill-down
available (`DetailLevel::Full`).

## Acceptance criteria

- `render_status(service, detail_level)` returns a `StatusSurface` with
  `coordinator`, `jobs`, `population`, `gates`, and `approvals` populated
  from durable state (store + artifacts), matching the API sketch in the
  issue.
- Summary mode hides worker-level detail: leaf-worker jobs (and their gate
  and approval entries) are absent; Full mode shows all jobs.
- `CoordinatorStatus` aggregates correctly: active = non-terminal jobs,
  completed = succeeded, failed = failed, plus an uptime estimate.
- `PopulationStatus` includes worker counts plus `unique_yield` and
  `saturation` computed from the workers' durable findings (CROC-043
  `DedupTracker`).
- `GateStatus` entries surface from the canonical `gate_result.json`
  artifacts with the stable wire outcome names (`pass` / `auto_fix` /
  `ask_user` / `no_op` / `fail`).
- `ApprovalStatus` entries surface from the `approval.json` artifacts.
- All structs are serde round-trippable (`deny_unknown_fields`, stable
  field vocabulary), matching job_lifecycle conventions.
- Deterministic unit tests cover the behaviors above; the `job_lifecycle`
  test suite stays green.

## Evidence claims

- Unit tests in `tests/status_surface_tests.rs`: Summary hides worker jobs
  while Full shows all; coordinator aggregation over mixed terminal states;
  population yield/saturation from two worker gate results with a known
  duplicate; gate status from a persisted `gate_result.json`; approval
  status from a persisted `approval.json`; gate-disabled service renders an
  empty surface; health classification from job state and gate outcome.
- Verification command: `cargo test -p xai-grok-shell --lib job_lifecycle -j1`.

## Constraints

- Mutable scope:
  `crates/codegen/xai-grok-shell/src/job_lifecycle/status_surface.rs` (new),
  `job_lifecycle/mod.rs` (module wiring),
  `job_lifecycle/tests/status_surface_tests.rs` (new),
  `job_lifecycle/tests/mod.rs` (wiring), `docs/implementation/issues/CROC-055/`.
- The surface is read-only: it performs no durable writes and registers no
  observers. Observer events (CROC-025) remain transient; the surface reads
  the durable record, not the observer stream.
- No new dependencies; no changes to the store, `JobEvent` schema, or other
  job_lifecycle modules.
- Match existing conventions: `#[serde(deny_unknown_fields)]`,
  `Debug`/`Clone`/`PartialEq`/`Serialize`/`Deserialize`, module re-export
  through `job_lifecycle`.

## Decisions

- **Leaf-worker predicate (DEC-1):** a job is a leaf-worker job iff its
  `JobStarted` event was recorded by an `ActorKind::Worker` actor. This is
  the durable, schema-native signal (the store records every event's actor;
  coordinator/supervisor/headless/user-started jobs carry other kinds) and
  needs no new state. Summary mode filters those jobs out of `jobs`, `gates`,
  and `approvals`; Full mode includes them.
- **Population source (DEC-2):** CROC-040's population controller loop is a
  later issue and records no durable metrics, so the surface derives
  `PopulationStatus` from the leaf-worker jobs themselves: `total_workers` =
  leaf-worker jobs, `active_workers` = those in `Running`. `unique_yield` is
  the CROC-043 `DedupTracker::unique_yield` over every finding in the
  workers' canonical `gate_result.json` artifacts (worker order = job
  creation order); `saturation` is the duplicate rate `1 - unique_yield`,
  the operationalization of CROC-040's definition ("1 = every additional
  worker re-finds what is already known") on the only durable metric. No
  leaf-worker jobs → `population` is `None`.
- **Summary still shows the population aggregate (DEC-3):** the population
  block is the drill-up of worker state, not worker noise; it is present in
  both modes. What Summary hides is the per-worker job/artifact detail.
- **Coordinator uptime (DEC-4):** no durable coordinator-process record
  exists, so `uptime_seconds` is the observable proxy "seconds since the
  oldest known job was created" (`min(created_at_ms)` across jobs, `0` with
  no jobs). Documented as an estimate.
- **Job unit count (DEC-5):** `unit_count` is the job's topology fan-out
  width — `TopologyPlan::max_parallel_workers` from `plan_topology` (CROC-032,
  deterministic from the CROC-030 work packet, project risk, and budget) —
  and `0` for jobs without a `work_packet.json` artifact (nothing planned).
- **Health classification (DEC-6):** `JobHealth` is `Failing` when the
  job is `Failed`/`Cancelled` or its canonical gate result is a `fail`;
  `ReviewNeeded` when the gate outcome is `ask_user` or `auto_fix`; else
  `Healthy`. Deterministic from state + artifacts only.
- **Name collision (DEC-9):** the sketch's `HealthStatus` type name is
  already owned by `setup_diagnostics.rs` (CROC-056, `Healthy`/`Degraded`/
  `Broken` environment semantics), so both glob re-exports collided. The
  job-health type is named `JobHealth` (field stays `health` per the
  sketch); the CROC-056 type keeps `HealthStatus`. Reusing the CROC-056
  type would have mislabeled job state with environment semantics.
- **Infallible render (DEC-7):** `render_status` follows the issue's
  signature (`-> StatusSurface`). When the CROC-020 gate is disabled or a
  store/artifact read fails, it returns an empty surface — a status pane
  reflects nothing observable rather than erroring; the failure is logged
  (`tracing::warn`). Callers that need the distinction can call the
  underlying operations themselves; the surface never blocks a pane.
- **Ordering (DEC-8):** jobs, gates, and approvals are ordered by job
  creation time (ties by job id) so the surface is deterministic for
  consumers and tests.

## Explicit exclusions

- No Herdr UI/transport work (CROC-025 exclusion stands): this is the
  in-process typed surface, not a WebSocket/HTTP endpoint.
- No persistence of the surface; no new store events or artifact kinds.
- No population-controller wiring (CROC-040 later issue): the surface
  derives population state from durable worker artifacts; it does not drive
  widening/narrowing decisions.
- No per-worker drill-down beyond the job rows Full mode exposes; unit-level
  event streams remain CROC-069/CROC-025 territory.

## Open product questions

- Whether Full mode should eventually include per-unit rows (from a future
  durable unit registry) or stay at job granularity.
- Whether `uptime_seconds` should switch to a coordinator process record
  once the supervisor (CROC-063) gains a durable start marker.

## Verification

- Deterministic unit tests (Phase 4 of the issue) covering: Summary hides
  worker detail / Full shows all jobs; coordinator aggregation; population
  yield + saturation; gate status from `gate_result` artifacts; approval
  status from `approval` artifacts.
- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` stays green.
