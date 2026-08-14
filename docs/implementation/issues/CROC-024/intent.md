# CROC-024 intent — Ship Report wiring

Status: implemented on `croc/integration`
Intent version: 1
Updated: 2026-08-06

## Objective

Make the ship report (CROC-024 seam: the 7-field, versioned completion report) the mandatory completion evidence for every job: completing a job publishes the report and transitions it to `Succeeded` in one idempotent step, and the report is always readable back from the job state.

## Acceptance criteria

- Completed jobs always have a versioned report: the `job_complete` coordinator tool requires all 7 seam fields (outcome, behavior_change, verification, risk, findings, unresolved_items, delivery_pointer), validates them (non-empty, `schema_version == 1`) before any durable write, persists the report, then transitions the job to `Succeeded`.
- The report is produced with the 7 seam fields at schema version 1 (`ShipReport::render_markdown`, persisted as the canonical `ship_report.md` artifact).
- `job_show` reports the report presence and the rendered content when present.
- `job_ship_report` reads back an existing report; a missing report is reported as absent, not an error.
- Completion is idempotent: retrying the same completion (even after a process-equivalent reopen) returns the existing state and appends no second `JobSucceeded` event.
- A completed job's report is immutable: completing with a *different* report after success fails closed and leaves the original report untouched.
- Non-goal: raw transcript dump. The report is the concise 7-field summary, not a transcript.

## Constraints

- Mutable scope: `crates/codegen/xai-grok-shell/src/job_lifecycle/{service.rs, coordinator_tools.rs, types.rs, tests/ship_report_tests.rs, tests/coordinator_tools_tests.rs}`, `crates/codegen/xai-grok-shell/src/session/acp_session_tests/tool_layer_images_bridge_tests.rs` (one-line Darwin test-build import fix only), and `docs/implementation/issues/CROC-024/`.
- Do not modify the `ShipReport` type or its renderer (already correct per the schema).
- Do not change the existing `succeed`/`fail` service signatures or the CROC-021 store; enforcement is at the `job_complete` path.
- Gate on the existing `croc.jobs_core` (CROC-020); no second gate.
- No new dependencies; artifact writes reuse `ArtifactStore` (fs-atomic temp + rename).
- Every durable state transition idempotent via the store's idempotency key; every retry bounded and observable.
- Keep one writer per artifact; concurrent completes of one job are not supported (single coordinator).

## Explicit exclusions

- No supervisor, workflow spawn, or execution engine (non-goal of CROC-024).
- No `job_fail` report wiring; CROC-024 here covers completion via `job_complete` only. The worktree candidate at `.worktrees/CROC-024` explores a `succeed`/`fail`-takes-`&ShipReport` design; this branch keeps the service signatures stable and bundles report + transition in one tool.
- No startup reconciliation (CROC-023) or observer event stream (CROC-025).
- No changes to CROC-021 store, CROC-020 registry/gate, or the pager clap surface.
- No raw transcript dump.

## Decisions

- `JobLifecycleService::complete(job_id, actor, report)`: one implementation behind the `job_complete` tool (and a future CLI stub), calling the existing `publish_ship_report` and `succeed` service methods; the tool never hand-builds events or state.
- Ordering: validate → publish report → `JobSucceeded` transition. A crash between the writes leaves a Running job with a report artifact, never a completed job without one.
- Idempotency: the idempotency key is derived from the report content via a stable FNV-1a hash (`complete:{job_id}:{hash}`, 62 chars, under the store's 256-char key limit). `DefaultHasher` was rejected because its output is not stable across Rust releases, which would break retry dedup after a process restart. Retries of the same report dedup to the existing state; a different report on a succeeded job hits the store's terminal-state check and fails closed.
- Already-succeeded idempotent path: `complete` on a `Succeeded` job with the same report returns the existing state and republishes nothing; a missing artifact in that path fails closed (`MissingShipReport`) rather than claiming success.
- Non-Running, non-terminal states (Created/Paused/Cancelled/Failed) reject `complete` before any write via the existing `transition_accepted` view (`InvalidCompletionState`).
- `LifecycleView` gains `ship_report_markdown: Option<String>` (additive field); `show` reads the artifact once for both presence and content. `job_show` returns it; `job_ship_report` returns `{job_id, present, ship_report_markdown}`.
- Validation failures surface as `JobLifecycleError::Serialize` (matching `publish_ship_report`'s existing mapping of `RenderError`).
- Pre-existing Darwin test-build blocker fixed minimally: `tool_layer_images_bridge_tests.rs` now imports `base64::Engine` (one line), required for `cargo test` on this host.

## Open product questions

- Whether ship report promotion to store events (vs artifacts) should happen when CROC-025 defines observer events.
- Whether reports should become append-only versioned artifacts when CROC-060 defines commit metadata.
- Whether `job_fail` should carry a report as well when a failure completion path is defined.
