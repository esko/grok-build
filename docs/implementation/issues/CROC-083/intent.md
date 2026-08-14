# CROC-083 Intent — Storage Lifecycle and Auditable Deletion

Status: implemented in worktree `agent-af618408da4c0c389` (domain layer)
Intent version: 1
Updated: 2026-08-08

## Objective

Own the storage lifecycle of Croc-owned job state: report what a data directory holds, plan and execute pruning with an exact dry-run, export a job as a complete self-contained copy, and enforce retention semantics such that **delivered Git objects are never mistaken for disposable Croc artifacts**. A job that has been delivered carries a `refs/croc/<job-id>/commit` ref in the user's project repository (CROC-060 DEC-2); that ref and its commit are delivered Git objects. They live outside the Croc data directory, and the storage lifecycle must (a) never delete them, (b) never prune the job whose receipt proves them, and (c) report them so an operator can see exactly what is not disposable and why.

## Acceptance Criteria

- `job_lifecycle/storage_lifecycle.rs` defines `StorageReport`, `JobStorageInfo`, `PrunePlan`, `PruneResult`, `StorageError`, and the functions `storage_report(paths)`, `plan_prune(paths, older_than_days, dry_run)`, `execute_prune(paths, plan)`, `export_job(paths, job_id, output_dir)` with the exact signatures in the task spec.
- `storage_report` returns per-job state (`JobId`, `JobState` from the store's own replay), `artifact_bytes` (recursive regular-file sum of the job's `artifacts/` tree), `event_log_bytes` (the authoritative `events.jsonl` size), `has_delivery` (presence of the durable `git_receipt.json` artifact, which CROC-060 writes only after the ref transfer is durable), and `age_days` (floor of `(now - created_at_ms) / 1 day` from the replayed materialization).
- `storage_report.delivery_refs` lists every `refs/croc/<job-id>/commit` implied by a present `DeliveryReceipt` — never disposable, never prunable, never considered in `disposable_bytes`. Refs are derived from receipts, not read from the user's repo (no git runtime in the storage lifecycle).
- `storage_report.total_bytes` is the recursive regular-file sum of the whole data directory (jobs, delivery worktrees, backups, marker, locks) — the true Croc footprint. Symlinks anywhere in the scanned tree are a hard error (fail closed), mirroring the store's posture.
- `storage_report.disposable_bytes` and `retention_violations` use the documented default horizon `DEFAULT_RETENTION_DAYS = 90`: `disposable_bytes` sums the full job-dir bytes of jobs that `plan_prune` at that horizon would prune; `retention_violations` names jobs past the horizon that can never be pruned (delivered, or still active) and jobs whose event log does not replay (unclassified state fails toward human review, never silent acceptance).
- `plan_prune(paths, older_than_days, dry_run)` selects exactly the jobs that are terminal (`Succeeded`/`Failed`/`Cancelled`), at least `older_than_days` days old, and without a delivery receipt. `dry_run` **never changes the plan** — a dry-run plan is byte-identical to the real plan, and `execute_prune` on a dry-run plan is a verified no-op. `bytes_to_free` is the exact recursive byte sum of the selected job directories.
- `execute_prune` re-verifies each job through the store's own replay immediately before deleting (state still terminal, receipt still absent, directory still present); any job whose preconditions changed between plan and execution is skipped and recorded in `errors` — fail toward review, never delete what the plan did not select. `bytes_freed` equals `bytes_to_free` when the plan is executed unchanged. No outer lock is held across the removal: prune selects only terminal jobs, and the store's transition table makes every append to a terminal log fail loudly, so no concurrent append can interleave a successful write with the deletion (the store's replay itself already takes the job's own lock for its read).
- `export_job` copies the entire job directory (event log, materialized projection, `artifacts/`, `steers.jsonl`, `locks/`) into `output_dir/<job-id>/`, each file fsynced (the CROC-082 `copy_fsync` pattern), fail-closed on any symlink in the source tree, and refuses to overwrite an existing export target. Export is a pure read of Croc state: no store mutation, no lock, no deletion.
- Deterministic tests (in `tests/storage_lifecycle_tests.rs`): dry-run plan equals real plan and dry-run execution deletes nothing; `execute_prune` frees exactly `bytes_to_free`; delivered jobs are never pruned and appear in `delivery_refs` + `retention_violations`; non-terminal jobs are never pruned; retention horizon boundary (`age_days >= older_than_days` prunes, younger is kept); export is a byte-identical complete copy; export refuses an existing target; symlinked job/artifact entries fail closed; non-replayable job logs are reported, never pruned.

## Constraints

- Mutable scope: `crates/codegen/xai-grok-shell/src/job_lifecycle/{storage_lifecycle.rs (new), mod.rs, tests/storage_lifecycle_tests.rs (new), tests/mod.rs}` and `docs/implementation/issues/CROC-083/`.
- Pure Rust `std::fs` only, like CROC-082: no `walkdir`, no `rsync`, no filesystem-recursion crates. Directory walks are explicit recursive helper functions in this module.
- Do not modify the CROC-021 store crate (`xai-grok-config`) or `JobStore`; the store's `list`, `replay`, and lock semantics are reused as-is. Job state always comes from the store's own replay, never from a side reading of `job.json`.
- Do not modify CROC-060 delivery or CROC-082 migration modules. Delivery worktrees under `<data_dir>/worktrees/` and migration backups under `<data_dir>/backups/` are out of scope for prune (CROC-023 reconciler owns worktrees; CROC-082 owns backups); `total_bytes` accounts for them, prune never touches them.
- No new dependencies (`fs2`, `serde`, `tempfile` are already available).
- Every retry bounded and observable (the store's bounded lock policy is reused); every durable state transition idempotent (prune re-verifies before each deletion; a crash mid-prune leaves remaining jobs intact and re-runnable).
- Unknown or unclassified state fails toward human review: a job whose log does not replay is reported and never pruned.
- One writer per mutable artifact: the store's per-job lock serializes appends and replay reads (prune re-verifies through the store's own replay); export writes only to the caller-provided output directory, never into the data directory.

## Explicit Exclusions

- No CLI command wiring: this slice delivers the domain layer (`storage_report`/`plan_prune`/`execute_prune`/`export_job`) behind the same `croc job ...` stub pattern CROC-082 used for `croc migrate ...`; the pager's clap surface is CROC-020-owned. A `croc storage ...` / `croc jobs prune` command surface is a follow-up slice.
- No git operations anywhere in the storage lifecycle: `refs/croc/*` are enumerated from durable receipts, never by invoking git against the user's repos, and never deleted.
- No pruning of `worktrees/` (CROC-023 reconciliation), `backups/` (CROC-082 rollback), `schema_version.json`, or `locks/` at the data-dir level.
- No changes to the event schema, `job.json` schema, `JobLifecycleService` signatures, delivery, or migration behavior.
- No retention of job *contents* beyond pruning whole job directories: this slice deletes nothing inside a job (no per-artifact deletion, no partial exports).

## Decisions

- **Prunable = terminal ∧ old enough ∧ not delivered.** Terminal states are `Succeeded`, `Failed`, `Cancelled`. Active jobs (`Created`/`Running`/`Paused`) are never prunable regardless of age, and a job with a `git_receipt.json` (CROC-060's durable "commit reachable in the user's repo" marker) is never prunable regardless of age — deleting it would orphan the delivery linkage even though the Git objects themselves live outside the data dir. Age is measured from the replayed `created_at_ms`; `age_days = (now_ms - created_at_ms) / 86_400_000` (floor), prunable when `age_days >= older_than_days`.
- **Dry-run is exact.** `plan_prune` computes the identical plan whether `dry_run` is true or false; the flag only marks the plan so `execute_prune` can be a documented no-op. `bytes_to_free` is the exact recursive byte sum of the selected job directories, and `execute_prune`'s `bytes_freed` equals it when executed unchanged. Byte accounting throughout uses file `len()` sums — the same measure the report and tests compare.
- **has_delivery is receipt presence, not ref reading.** CROC-060 writes `git_receipt.json` only after `refs/croc/<job-id>/commit` is durable in the user's repo, so receipt presence implies the ref. A ref without a receipt is already a refused, human-review state in delivery (CROC-060 `RefExists`); the storage lifecycle does not re-derive it.
- **`total_bytes` is the full data-dir footprint; per-job fields are the breakdown.** `JobStorageInfo` carries `artifact_bytes` and `event_log_bytes` (the two large per-job components); the job's other files (`job.json`, `steers.jsonl`, `locks/`) are counted in `total_bytes` and in prune/export byte sums, and the delta is intentional — the struct surface is the task-specified API.
- **Retention default is a constant.** `storage_report` has no policy parameter (fixed signature), so `disposable_bytes` and `retention_violations` are computed against `DEFAULT_RETENTION_DAYS = 90`, documented in the module and asserted equal to `plan_prune(paths, DEFAULT_RETENTION_DAYS, true)` in tests. `plan_prune` remains the explicit-policy entry point.
- **Export = whole-job-dir copy, refuse to overwrite.** The export is `output_dir/<job-id>/` mirroring the job dir byte-for-byte (each file fsynced, `copy_fsync` pattern from CROC-082), fail-closed on symlinks, and a pre-existing export target is a typed error so an operator can never silently mix two exports. Export takes no locks and mutates nothing in the data dir.
- **Execute re-verifies through the store's replay, then deletes.** Between `plan_prune` and `execute_prune` the world may change (delivery completes, job is deleted); each deletion re-checks existence, terminal state, and absent receipt through the store's own `replay` (which takes and releases the job's own lock), then `remove_dir_all`. No outer lock is held across the removal: prunable jobs are terminal, and the store rejects every append to a terminal log loudly, so a concurrent append can never interleave a successful write with the deletion. Changed preconditions → skip + `errors` entry, never delete.

## Open Product Questions

- Whether `croc storage` CLI commands should expose `--json` output of `StorageReport` for automation.
- Whether retention should gain a per-job or per-project override (e.g. a job flagged "retain forever") beyond the delivered-forever rule.
- Whether export should produce a manifest (`export.json` with schema version and byte totals) for provenance when CROC-082's backup vocabulary grows.
- Whether `backups/` should age out (bounded by CROC-082's budget) and whether that aging belongs here or in CROC-082.
