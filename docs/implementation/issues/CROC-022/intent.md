# CROC-022 intent — Add job lifecycle commands and tools

Status: implemented (domain layer); pager command surface wired by a later issue.

Intent version: 1

Updated: 2026-08-06

## Objective

Expose Croc's job lifecycle as one shared domain layer that both the `croc job ...`
CLI and the coordinator tools call: start, status/show, steer, pause, resume, cancel,
approve, and artifacts. Durable job truth stays in the CROC-021 event-sourced job
store (`xai_grok_config::croc_job_store`); this layer never reimplements the event
log, replay, idempotency, or owner-epoch logic.

## Acceptance criteria (from the issue)

- CLI and coordinator tools share one implementation and schemas.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## Evidence claims

- Durable acceptance precedes asynchronous success: every lifecycle transition is
  fsynced by the store before the CLI/tool reports success (`durable_acceptance_precedes_success`).
- Commands read the same materialized state:
  `show_reads_the_same_materialized_state_as_the_store`,
  `cli_commands_read_the_same_materialized_state_as_the_store`,
  `show_reports_the_same_state_as_the_store`.
- The transition view agrees with the store's authority for every (state, transition)
  pair: `transition_view_agrees_with_store`.
- Idempotency and fencing propagate from the store:
  `duplicate_idempotency_key_is_already_applied`,
  `stale_owner_epoch_is_rejected_then_acquire_bumps_it`.
- Gate: every operation fails closed when `croc.jobs_core` is disabled
  (`gate_disabled_rejects_every_operation`, `cli_commands_are_gated`,
  `gate_disabled_rejects_tools`).

## Constraints

- Mutable scope is `crates/codegen/xai-grok-shell/src/job_lifecycle/` plus the
  `croc/mod.rs` re-export lines CROC-021 deferred to this consumer. Do not touch the
  CROC-020-owned pager command surface (`xai-grok-pager/src/app/cli.rs`,
  `xai-grok-pager-bin/`, pager shell modules).
- Gate on the existing `croc.jobs_core` runtime setting (CROC-020); do not introduce a
  second gate.
- Reuse `xai_grok_config::fs_atomic::write_atomically` for artifacts, the workspace
  `fs2` advisory lock for the steer log, and `uuid::Uuid` for tool keys. No new
  dependencies.
- Artifacts live under `<job-dir>/artifacts/` with canonical file names; the CROC-021
  event log stays the only source of truth for job state. Symlinked artifact paths fail
  closed. Unknown artifact files are preserved but not listed (forward-reader rule).
- Steers have no store event type; they are persisted durably in a per-job
  `steers.jsonl` log (fsync before success, bounded lock, monotonic sequence).
  Approvals are a last-wins `approval.json` artifact.
- The WorkPacket schema is CROC-030's (`xai_grok_config::croc_work_packet`), not a
  duplicate. The ship report is CROC-024's seam; this issue provides the versioned
  schema and markdown renderer.

## Explicit exclusions

- No pager/clap command surface (`croc job ...` wiring) — CROC-020 owns those files;
  this issue provides the domain stubs the pager will call.
- No detached supervisor, no execution engine, no workflow spawn (non-goal of CROC-022).
- No startup reconciliation (CROC-023), no observer event stream (CROC-025), no typed
  findings/gate outcomes (CROC-034), no delivery state machine (CROC-060).
- No changes to the CROC-021 store or the CROC-020 registry/gate implementation.

## Decisions

- One shared service (`JobLifecycleService`) behind both `handle_cli_subcommand` and
  `CoordinatorTools::execute`; the acceptance criterion "one implementation" is enforced
  structurally, not by convention.
- `start` = `create` + append `JobStarted` (carrying name/intent/parameters) in one
  durable sequence. A retry after a crash may mint a fresh job because the store's
  `create` has no cross-job idempotency; documented, not papered over.
- The state machine lives in the store; `types.rs` exposes a *view*
  (`transition_accepted`) that the test suite proves agrees with the store.
- Idempotency keys are deterministic per request (`cli:pause:<job>:<reason>`,
  `tool:job_pause:<job>:<reason>`), so retries are no-ops with the store's dedup.
- Tool responses and CLI results carry the same `serde_json::Value` shapes so a pager
  can render either without a second schema.

## Open product questions

- Whether `steers.jsonl` should later become store events when CROC-025 defines the
  observer event stream.
- Whether approvals should be append-only rather than last-wins; revisit when CROC-060
  defines the approval policy.

## Verification

- Focused test suite under `job_lifecycle/tests/` (63 tests) plus rustfmt and
  `git diff --check` on the touched files. See `verification.md` for the host-specific
  harness used because the full `xai-grok-shell` dependency graph cannot build on this
  Alpine/musl host (upstream `aws-lc-sys` assembly failure, same class as the recorded
  `sqlite-vec`/musl limitation).

## Rollback / disable path

- Rollback is deletion of the `job_lifecycle` module, its `croc/mod.rs` re-export
  lines, and the docs. Nothing else consumes it yet, and the `croc.jobs_core` gate
  remains disabled by default, so rollback requires no migration.
