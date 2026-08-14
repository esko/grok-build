# CROC-082 Intent — State Migrations and Rollback Markers

## Objective
Add the operator surface for evolving Croc's durable state schemas safely: `croc migrate inspect|apply` backed by a versioned schema marker, per-migration backups with rollback markers (manifests), a deterministic integrity checker, and downgrade documentation. Today the job store (CROC-021) stamps every event and projection with `schema_version: 1` and hard-rejects any other version; there is no way to move existing on-disk state to a newer schema and no way to verify or roll back a schema change. This issue delivers the migration *machinery* — the first real migration (a schema bump, when one is needed) is a later slice that adds an entry to the migration registry.

## Acceptance Criteria
- `job_lifecycle/migration.rs` defines `Migration`, `MigrationPlan`, `MigrationResult`, `MigrationError`, and `IntegrityReport`, plus the pure functions `inspect_migrations(data, registry)`, `apply_migrations(data, registry)`, `apply_migrations_with(data, registry, settings)` (deterministic budget/lock policy), `verify_integrity(data)`, and `validate_migration_registry(registry)`.
- A data-dir-level schema marker (`<data_dir>/schema_version.json`, `SchemaMarker { schema_version, updated_at_ms }`, `deny_unknown_fields`) is the authoritative current schema version. A missing marker is treated as the initial version 1, matching `JOB_EVENT_SCHEMA_VERSION`; a marker version above the newest supported version fails closed (`UnsupportedMarkerVersion`): data written by a newer croc must not be touched.
- `inspect_migrations` returns a `MigrationPlan`: current/target version, pending migrations (from → to, name, summary), whether a backup is required, and a full integrity report.
- `apply_migrations` applies pending migrations sequentially under an exclusive data-dir migration lock (`<data_dir>/locks/migrate.lock`, fs2, bounded retry like the store's lock policy). Per migration, in order: (1) flat backup of the schema marker plus each job's `events.jsonl` and `job.json` — every file fsynced, cumulative byte budget enforced (fail closed), the job's own `locks/job.lock` held while its files are copied; (2) `migration.apply(ctx)`; (3) fsynced marker write (temp + rename); (4) rollback marker `migration.json` updated to `applied: true`. A crash at any point leaves the marker at the last completed version and the manifest at `applied: false`, so a re-run re-applies from a fresh backup — every durable state transition is idempotent.
- `MigrationResult` reports `from_version`, `to_version`, each applied migration with its backup directory and rollback record, and a post-apply integrity report; integrity issues after an apply fail closed (`IntegrityIssues`) toward human review.
- `verify_integrity(data)` replays every job's event log through the store's own `replay` (inheriting sequence-gap, transition, schema-version, and symlink checks), compares the on-disk `job.json` byte-for-byte with the replayed materialization, checks the marker, and reports non-job entries under `jobs/` — unknown state fails toward human review, never silent acceptance.
- CLI domain surface: `CrocMigrateSubcommand { Inspect, Apply }` in `cli_commands.rs` with `handle_migrate_subcommand_with(data, cmd)`, mirroring the `croc job ...` stub pattern (the pager's clap wiring stays CROC-020-owned; on this branch there is no command registry module yet).
- Deterministic tests (10+): registry validation, inspect on fresh/behind data dirs, apply end-to-end with backup + marker + verification, idempotent re-apply, apply failure leaves state consistent and retryable, tiny-budget fail-closed, integrity detection of corrupt log / stale projection / future marker / non-job entries, lock-contention timeout.
- Downgrade procedure documented in this intent (below) and carried durably in every rollback manifest's `downgrade` field.

## Constraints
- Mutable scope: `crates/codegen/xai-grok-shell/src/job_lifecycle/{migration.rs (new), cli_commands.rs, mod.rs, tests/migration_tests.rs (new), tests/mod.rs}`, `crates/codegen/xai-grok-shell/src/job_lifecycle/tests/cli_commands_tests.rs` (extend) and `docs/implementation/issues/CROC-082/`.
- Pure Rust, std `fs` only: no rsync, no `walkdir`, no filesystem recursion. Backups enumerate explicitly named files (marker + `events.jsonl` + `job.json` per job); `artifacts/` trees are excluded by design.
- Do not modify the CROC-021 store crate (`xai-grok-config`) or `JobStore`: replay, lock policy, and the store's own recovery semantics are reused as-is; torn-tail recovery during verification is the store's defined behavior, not a migration-side write.
- No new dependencies (`fs2`, `serde`, `tempfile` are already available).
- The built-in registry `MIGRATIONS: &[Migration]` is empty at this slice (schema is at v1); all machinery is exercised through synthetic migrations in tests via the explicit-registry functions.
- Every retry bounded and observable; every durable transition idempotent; unknown state fails toward human review.
- One writer per mutable artifact: the migrate lock serializes migrations; per-job locks serialize job appends; the marker is the single authoritative schema version.

## Explicit Exclusions
- No real v1→v2 migration: the registry gains its first entry only when a schema change lands (later slice).
- No automatic migration on startup or job access: migration is an explicit operator command.
- No backup of `artifacts/`, `worktrees/`, or any directory tree (no filesystem recursion by design).
- No changes to the job store, event schema, `job.json` schema, `JobLifecycleService` signatures, or the pager's clap surface (CROC-020 owns clap wiring; this slice provides the domain commands the pager will wire).
- No `croc.jobs_core` gate: migrations are an operator maintenance surface like `croc setup`/`croc doctor` (CROC-080), not a job operation; documented below.
- No telemetry changes.
- No deletion of stale partial backup directories (a failed attempt's backup remains as forensic evidence; each re-run copies into the same deterministic directory, overwriting the same named files).

## Decisions
| ID | Text | Source | Rationale |
|---|---|---|---|
| DEC-1 | Schema marker file at `<data_dir>/schema_version.json` is the authoritative current version; missing marker = initial version 1 | coordinator | The store hard-rejects `schema_version != 1` already; a marker makes "how far have we migrated" a single durable, checkable fact instead of an inference from jobs |
| DEC-2 | Marker write is temp + rename with fsync; marker is the authority, the rollback manifest is advisory documentation | coordinator | A torn marker would be catastrophic (wrong version claims); fsync-before-success mirrors the store's asymmetric durability rule; the manifest's `applied` flag marks the crash window between apply and marker |
| DEC-3 | Migrations apply sequentially, `version == previous + 1`, registry validated before any inspection or apply | coordinator | Sequential one-step-at-a-time migration is the only rollback-safe scheme; a gap means the operator must run the missing migration first |
| DEC-4 | Backups are flat, explicitly enumerated files (marker, per-job `events.jsonl`/`job.json`), fsynced, budget-bounded (default 256 MiB cumulative, fail closed) | coordinator | The event log is the authoritative, rebuildable source; `job.json` is a cache. Copying whole job trees would require recursion (excluded) and would make the budget unbounded |
| DEC-5 | Per-job backup holds the job's own `locks/job.lock` while copying | coordinator | A consistent per-job snapshot: an append in flight must never produce a backup with a torn log that is then *trusted* as a rollback source |
| DEC-6 | Migration application is gated by the migrate lock, not by `croc.jobs_core` | coordinator | Migrations must run even when the gate is disabled (that is exactly when operators upgrade a machine); matches the setup/diagnostics precedent of no gate |
| DEC-7 | `verify_integrity` replays through `JobStore::replay` and compares `job.json` textually to `serde_json::to_string_pretty(&materialized)` | coordinator | Replay inherits every store check (sequence, transitions, versions, symlinks); struct fields serialize in declaration order, so the rendered text is deterministic and byte-comparable, catching unknown/extra fields that a typed comparison would miss |
| DEC-8 | A marker version above the newest supported version is a hard error everywhere (inspect, apply, verify) | coordinator | Unknown or unclassified state fails toward human review; a newer croc's data must never be silently assumed compatible |
| DEC-9 | Built-in registry starts empty; all functions take the registry as an explicit argument so tests drive synthetic migrations deterministically | coordinator | Mirrors `run_diagnostics_with(DiagnosticsInputs)` precedent; production entries are thin wrappers over the built-in `MIGRATIONS` table |
| DEC-10 | Downgrade instructions are generic and recorded in every rollback manifest: stop croc, restore the listed backup files over the same relative paths, restore the backed-up marker, then run `croc migrate inspect` | coordinator | A per-migration downgrade text would go stale; the manifest's file list makes the generic procedure exact for every migration |

## Open Product Questions
- Whether `croc migrate apply` should be permitted on a live machine with running jobs (the migrate lock does not coordinate with per-job writers; per-job locks make backups consistent, but a future schema-bump migration must itself respect store semantics). Likely answer: document "stop croc before applying" for real migrations; revisit when the first migration lands.
- Whether the marker should also be stamped into `docs/implementation/status` or a version endpoint when croc gets a version surface.

## Risk
- **Level:** Low — additive module plus two domain commands; the built-in migration registry is empty, so no existing state is ever rewritten by this slice.
- **Rationale:** All mutation paths are exercised only with explicit test registries; production `apply` on a v1 data dir is a no-op that still verifies integrity.
- **Blast radius:** `xai-grok-shell` (`job_lifecycle/migration.rs`, `cli_commands.rs`, `setup_diagnostics.rs`, tests); docs.

## Verification
- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` — includes the new `migration_tests` and extended `cli_commands_tests`.
- `cargo check -p xai-grok-shell --lib`.
- `rustfmt --edition 2024 --check` on all touched files; `git diff --check` clean.
- No provider or network calls; `tempfile` temp dirs only.

## Execution Hints
- partitionability: high, sequential_dependency: low, evaluator_strength: strong, suggested_roles: [worker, reviewer]

## Budgets
- max_cost_usd: 5, max_agents: 4, max_wall_seconds: 3600

## Telemetry
- No new telemetry. Future: migration-apply counts and integrity-issue rates per data dir when the telemetry seam lands.

## Rollback / Disable
- This slice is additive: revert `migration.rs`, the `CrocMigrateSubcommand` handler, and the registry/feature entries; no runtime path invokes migrations, so reverting is a pure removal. A real migration (future) reverts per DEC-10: restore the backup listed in its rollback manifest and the backed-up marker.

## Downgrade procedure (CROC-082)
Applies when a croc upgrade applied state migrations and a downgrade is required (or a migration failed):

1. Stop all croc processes (the migrate lock is advisory for the tooling; job writers hold per-job locks).
2. Locate the rollback marker for the newest applied migration: `<data_dir>/backups/<version>-<name>/migration.json`. It lists every backed-up file (relative paths) and the pre-migration marker version (`from_version`).
3. Restore each listed file from the backup directory over the same relative path in the data directory (the marker `schema_version.json` is always among them). The manifest's `downgrade` field carries these exact instructions.
4. Run `croc migrate inspect`. The data directory must report the old version with an empty pending list and a clean integrity report; a future marker version or integrity issues mean the restore is incomplete — do not proceed, and do not let any newer croc touch the data directory.
5. Only then install the older croc binary. Re-running `apply` afterwards is safe: it is idempotent and re-takes fresh backups.
