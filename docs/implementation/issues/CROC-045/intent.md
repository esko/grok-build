# CROC-045 Intent — Hotspot and Architecture-Health Controls

Status: implemented on `worktree-agent-abd8f938d765c51cf` (pending merge to `croc/integration`)
Intent version: 1
Updated: 2026-08-07

## Objective

Detect contested files, megafiles, proliferation, and churn from file-level metrics so policy can pause new writes and request refactoring/integration. This issue delivers the pure in-process `evaluate_hotspots` decision engine over a per-file metrics slice, the typed `HotspotClass`/`HotspotAction` vocabulary, and the `JobLifecycleService` seam that gates it on `croc.jobs_core`. It extends the CROC-043 dedup tracker and CROC-032 topology planner line of pure decision engines: no I/O, no provider calls, identical inputs always produce the identical health report.

## Acceptance criteria

- `evaluate_hotspots(file_metrics, thresholds)` returns an `ArchitectureHealth` for any input, with no I/O and no side effects.
- A megafile (`line_count > megafile_lines`, default 1000) is classified `Megafile` and drives `policy_action = PauseNewWrites`.
- A contested file (`writer_count >= contested_min_writers`, default 2) is classified `Contested` and drives `policy_action = Warn`.
- A high-churn file (`change_count >= high_churn_min_changes`, default 5) is classified `HighChurn` and drives `policy_action = RequestRefactoring`.
- Proliferation (the run touches more than `proliferation_new_files` files, default 10) is classified `Proliferating` and drives `policy_action = Warn`.
- A file matching no class, and a run touching no file, yields `Allow` with an empty hotspot list.
- Per-file classification is deterministic with a fixed precedence (Megafile > HighChurn > Contested), so a file matching several classes yields exactly one hotspot entry carrying the strongest class.
- `policy_action` is the strongest action across all hotspots: `PauseNewWrites > RequestRefactoring > Warn > Allow`.
- `HotspotThresholds::default()` carries the four defaults; custom thresholds change classification exactly where the custom value cuts.
- `JobLifecycleService::evaluate_architecture_health(file_metrics, thresholds)` is gated on `croc.jobs_core` (CROC-020) like every other service operation and returns the health report; a disabled gate fails closed with `JobLifecycleError::JobsCoreDisabled`.
- `ArchitectureHealth`, `HotspotClass`, `HotspotAction`, `FileMetrics`, and `HotspotThresholds` round-trip through JSON unchanged (`deny_unknown_fields`).
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## Constraints

- Mutable scope: `crates/codegen/xai-grok-shell/src/job_lifecycle/{hotspot.rs, mod.rs, service.rs, tests/hotspot_tests.rs, tests/mod.rs}` and `docs/implementation/issues/CROC-045/`.
- Use existing types only: `JobLifecycleError` and the `croc.jobs_core` gate (CROC-020/022); no new types outside `hotspot.rs`.
- Gate on the existing `croc.jobs_core`; no second gate.
- No new dependencies; `deny_unknown_fields` + `Debug`/`Clone`/`Copy`/`PartialEq`/`Eq` + serde conventions match the sibling modules (`topology.rs`, `project_policy.rs`, `findings.rs`).
- Pure and deterministic: no randomness, no wall-clock input, no I/O in `evaluate_hotspots`.
- Keep one writer per mutable artifact: the health report is a pure query; nothing is persisted in this slice.
- Per AGENTS.md, consequential conditions fail toward human review: `RequestRefactoring` and `PauseNewWrites` are *reports* the caller (coordinator) enforces — this slice never silently accepts or silently rejects a write on its own.

## Explicit exclusions

- No write-path enforcement: `HotspotAction` is the decision vocabulary; gating actual file writes on it lands with the population/executor controller (CROC-040/033).
- No file-metrics collection: this slice consumes `FileMetrics`; scanning the working tree, git history, or agent write ledger for churn/writer counts is a later slice (the service seam takes metrics as input, exactly like `assert_within_budget` takes the tracker).
- No persistence of health reports or hotspot history; no durable artifact.
- No changes to the CROC-034 `Finding` schema, the CROC-021 store, the CROC-020 gate, or the CROC-030 `WorkPacket` schema.
- No scoring/ranking of files beyond the four classes; no thresholds tuning or calibration.
- No modification of `dedup.rs`, `topology.rs`, `findings.rs`, or `project_policy.rs` — they are read-only dependencies (the CROC-043 `FindingFingerprint` and CROC-034 `Finding` schemas stay untouched).

## Decisions

| ID | Text | Source | Rationale |
|---|---|---|---|
| DEC-1 | `FileMetrics` is the per-file input record: `path`, `line_count`, `change_count` (recent writes/churn), `writer_count` (distinct agents), `finding_count` (findings referencing the file) | coordinator | Matches the CROC-045 issue's stated metric set exactly; `finding_count` is carried as data for callers, not a classifier input |
| DEC-2 | Thresholds default: `megafile_lines = 1000`, `contested_min_writers = 2`, `high_churn_min_changes = 5`, `proliferation_new_files = 10`; `HotspotThresholds::default()` carries them | coordinator | The issue's stated defaults; `serde(default)` keeps a future persisted policy document backward compatible |
| DEC-3 | Class criteria: `Megafile` = `line_count > megafile_lines`; `Contested` = `writer_count >= contested_min_writers`; `HighChurn` = `change_count >= high_churn_min_changes`; `Proliferating` = the run's file count (`file_metrics.len()`) `> proliferation_new_files` | coordinator | "min_writers"/"min_changes" read as minimums (`>=`); megafile/proliferation thresholds are sizes/growth counts that must be *exceeded* (`>`) — matching the acceptance tests (">1000 lines", ">10 new files") |
| DEC-4 | Per-file precedence is fixed: `Megafile` > `HighChurn` > `Contested`; one hotspot entry per file, carrying the strongest class | coordinator | The strongest class drives the strongest action (`PauseNewWrites` > `RequestRefactoring` > `Warn`); first-match order makes identical inputs produce identical reports without ordering ambiguity |
| DEC-5 | `policy_action` is the strongest action across all hotspot entries, including the set-level proliferation entry | coordinator | Policy must reflect the worst condition present, never the average; a megafile among clean files still pauses new writes |
| DEC-6 | Proliferation is a set-level property (the run's file count), reported as one hotspot entry with the documented marker path `<file-set>` and a summary `FileMetrics` (sums of lines/changes/findings, max writer count) | coordinator | `FileMetrics` has no per-file "is new" field; the metrics slice is the run's touched-file ledger, so its length is the deterministic growth proxy; the marker keeps the `(String, HotspotClass, FileMetrics)` tuple shape uniform |
| DEC-7 | File hotspot entries are sorted by `path` (lexicographic, stable); the proliferation entry, when present, is appended after them | coordinator | The report is independent of caller input order while remaining fully deterministic |
| DEC-8 | The service seam is `evaluate_architecture_health(&self, file_metrics, thresholds) -> Result<ArchitectureHealth, JobLifecycleError>`: gated on `croc.jobs_core`, otherwise pure | coordinator | Matches the established seam pattern (planner/budget/policy seams take their inputs as parameters); no new service field, no constructor churn, and a disabled gate fails closed like every other operation |
| DEC-9 | `HotspotAction` is a report, not a side effect: `PauseNewWrites`/`RequestRefactoring`/`Warn` name what the *caller* should enforce, matching the `PolicyEvaluation` fail-closed convention (CROC-070) | coordinator | This slice must never silently accept or silently block; enforcement wiring lands with the executor/population controller |

## Open product questions

- Whether `finding_count` should influence classification (e.g., a finding-rich file being a churn predictor) once the write-ledger collector exists.
- Whether `PauseNewWrites` should carry the offending path(s) in a typed payload (like `GateOutcome::Fail(String)`) once the executor consumes it, or stay a bare enum.
- Whether the health report should be persisted as a durable artifact (one writer per artifact) once the population loop consumes it.
- Whether churn should be measured as write count or distinct-write-bursts once the collector defines "recent".
