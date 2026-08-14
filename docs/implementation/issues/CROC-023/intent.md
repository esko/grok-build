# CROC-023 intent — Startup Reconciliation

Status: implemented on `croc/integration`
Intent version: 1
Updated: 2026-08-06

## Objective

Recover interrupted jobs and worktrees idempotently on startup. When the
process crashes mid-delivery (CROC-060), the delivery worktree created under
the Croc data root is abandoned: the event log records the `worktree_created`
boundary but no `committed` boundary and no receipt, and no cleanup ever runs
(because the process died). On the next start, `JobLifecycleService`
construction discovers these abandoned worktrees and the delivery worktrees
directory's orphans, and removes them via the shared `remove_worktree`
primitive — without touching the user's checkout, any delivered commit, or
any job state.

## Acceptance criteria

- Kill-and-restart fixture: a delivery interrupted between worktree creation
  and commit leaves an abandoned worktree on disk plus a durable
  `DeliveryProgress(worktree_created)` event; a fresh `JobLifecycleService`
  over the same directories removes the worktree at construction.
- No duplicate side effects: re-running the interrupted delivery after
  reconciliation succeeds — the ref was never transferred (the crash
  predated it), so no `RefExists` refusal, and exactly one commit boundary is
  recorded, never two.
- Abandoned deliveries: a job whose `DeliveryProgress` events name a
  worktree path but never reached `committed` (and carries no receipt) has
  that worktree removed. Covers every pre-commit stage
  (`worktree_created`/`branch_created`/`staged`) and the `failed` escape.
- Delivered worktrees are left alone: a job with a `committed` stage or a
  `DeliveryReceipt` artifact keeps its worktree (CROC-060 C1 explicitly
  leaves committed worktrees in place; never destroy delivered work).
- Orphaned worktree directories: a `deliver-*` directory under the delivery
  worktrees dir that no job's progress events or receipt reference is
  removed, even when no job directory exists for it.
- Best-effort: a failure to clean up any single item (or to read a job's
  log) is recorded and logged, never fatal — startup always proceeds.
- Gate: reconciliation runs only when `croc.jobs_core` (CROC-020) is
  enabled; a disabled gate skips it silently.

## Constraints

- Mutable scope: `crates/codegen/xai-grok-shell/src/job_lifecycle/service.rs`
  (reconcile method, report types, `new()` hook),
  `crates/codegen/xai-grok-shell/src/job_lifecycle/delivery.rs` (make the
  worktrees dir/prefix constants `pub(crate)` only),
  `crates/codegen/xai-grok-shell/src/job_lifecycle/tests/{mod.rs,
  reconciliation_tests.rs}` (new test module; `delivery_tests.rs` helpers
  become `pub(crate)` for reuse), and `docs/implementation/issues/CROC-023/`.
- No new dependencies; reuse `xai_fast_worktree::remove_worktree` (the same
  cleanup primitive the delivery crate already depends on).
- Reuse the existing CROC-021 store primitives (`list`, `replay`) and the
  existing `DeliveryProgress` payload vocabulary (`stage`,
  `worktree_path`); no new event types, no schema changes.
- Reconciliation runs at `JobLifecycleService` construction (`new()`,
  reached by `from_env()` and every embedder), is idempotent (a second run
  finds nothing), and is strictly best-effort.
- Every new public type gets `#[serde(deny_unknown_fields)]`, `Debug`,
  `Clone`, and `Serialize`/`Deserialize`; no new error type — reuse
  `JobLifecycleError`.
- Observability via `tracing::warn!` for every removed worktree and every
  failure, plus a summary line.

## Explicit exclusions

- No remote reconciliation, no cross-machine state, no host-level scanning:
  only the local Croc data root and the local job store are examined.
- No ref cleanup: the delivery receipt is written only after the ref
  transfer succeeds, so an abandoned delivery (no receipt) implies no ref
  was transferred — there is nothing to clean. An existing
  `refs/croc/<job>/commit` without a receipt is CROC-060's inconsistent
  state that already fails toward human review at delivery time; the
  reconciler does not touch refs at all.
- No cleanup of committed delivery worktrees (CROC-060 C1 exclusion) and no
  retention policy for them (CROC-060 open question).
- No changes to the CROC-021 store, the CROC-020 registry/gate, the CROC-024
  completion path, or the CLI surface (no new command; reconciliation is
  automatic at construction).
- No use of `git worktree` bookkeeping: delivery worktrees are standalone
  (CROC-031), so removal is a filesystem operation plus optional worktree-DB
  unregistration, both inside `remove_worktree`.

## Decisions

- Where it runs: `JobLifecycleService::new()` calls `reconcile()` once at
  construction and logs the outcome; `new()` stays infallible. The store is
  constructed first, so reconciliation observes exactly the state the
  service will operate on. A gate-disabled result logs at `debug` (a real
  machine without `croc.jobs_core` configured must not warn on every
  start); every other failure logs at `warn` and startup continues.
- How "abandoned" is detected: a job's `DeliveryProgress` events are the
  durable-observable trace (CROC-060 records every side-effect boundary).
  A job is `delivered` iff any of its `DeliveryProgress` events reached
  stage `committed` or a `DeliveryReceipt` artifact exists; otherwise every
  worktree path its events name is abandoned. The receipt check is a
  fail-safe: a receipt is written only after the ref transfer, so it always
  implies delivered. A corrupt/unreadable receipt fails closed (the job is
  treated as delivered — the worktree is left alone rather than destroyed).
- How orphans are detected: only directories under
  `<data>/worktrees/` whose names start with the delivery prefix
  (`deliver-`, shared with `delivery::create_worktree`) are candidates, so
  CROC-031 targeting worktrees (named `<project-id>-<uuid>`) sharing the
  same base directory are never touched. A candidate is an orphan iff no
  job's progress events or receipt reference its exact path.
- Fail-closed paths: a job whose event log cannot be replayed (corrupt) is
  recorded in the report and its worktrees are left alone — unknown state
  goes to human review, never to silent deletion (AGENTS.md).
- Removal: `remove_worktree` (rm -rf + worktree-DB unregistration for
  standalone worktrees) — the shared primitive, not a new cleanup path.
  Paths already gone are skipped quietly so a re-run is a no-op (idempotent).
- Report shape: `ReconcileReport { cleaned_deliveries, removed_orphans,
  removed_worktrees, cleanup_failures, unreadable_jobs }` — what was found,
  what was removed, what failed; observable from `reconcile()` and in logs.
- Only entries that exist on disk are listed as cleaned; a path that
  disappeared before the scan is nothing to do, not an event.

## Open product questions

- Whether committed delivery worktrees should eventually be reclaimed (and
  on what retention policy) — CROC-060's open cleanup-retention question,
  inherited, not decided here.
- Whether `refs/croc/<job>/commit` dangling refs (job deleted, ref left
  behind) need their own reconciliation pass in a later issue.

## Risk

- Level: Low — additive, best-effort cleanup on a Croc-owned directory using
  an existing battle-tested primitive; every delete path is guarded by
  existence of a durable trace (events or receipt) or the delivery naming
  prefix.
- Rationale: the only destructive operation removes paths that either (a)
  the job's own fsynced event log proves were created but never committed,
  or (b) match the delivery prefix and are referenced by no job at all.
- Blast radius: `xai-grok-shell` (`job_lifecycle/service.rs`), delivery
  constants visibility in `job_lifecycle/delivery.rs`, new test module.

## Verification

- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` — includes the new
  `reconciliation_tests`: abandoned worktree cleaned; delivered worktree left
  alone; orphaned directory removed; failed-stage delivery cleaned; gate
  disables reconciliation; kill-and-restart produces exactly one commit and
  no duplicate side effects.
- Reconciliation runs at every `TestEnv` construction in the existing suite,
  so the full `job_lifecycle` suite doubles as a regression harness for the
  `new()` hook.

## Telemetry

- New: per-removal and per-failure `tracing::warn!` lines (job id or path,
  error), plus one summary `tracing::warn!` per non-empty reconcile
  (cleaned, orphans, removed, failures counts). No counters or metrics
  added.

## Rollback / Disable

- Revert the `new()` hook only: `reconcile()` stays available but no longer
  runs automatically (delivery itself is unchanged, so nothing else is
  affected).
- Gate: `JobsCoreDisabled` skips reconciliation entirely; an operator that
  disables `croc.jobs_core` also disables cleanup.
