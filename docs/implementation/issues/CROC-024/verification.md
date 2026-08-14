# CROC-024 verification record

Status: implemented on `croc/integration` (main checkout, `/Users/esko/github/grok-build`); working tree also carries an unrelated pre-existing CROC-031 targeting candidate that was not touched.

## Host

- Rust 1.94.0 (pinned toolchain with rustfmt and clippy) on Darwin arm64 (aarch64-apple-darwin)
- No MUSL workarounds; `-j1` used for the test run to avoid the known `aws-lc-sys` parallel out-dir race

## Exact commands

```sh
cargo check -p xai-grok-shell --lib
cargo test -p xai-grok-shell --lib job_lifecycle -j1
cargo build -p xai-grok-shell
rustfmt --edition 2024 --check crates/codegen/xai-grok-shell/src/job_lifecycle/{service.rs,types.rs,coordinator_tools.rs}
rustfmt --edition 2024 --check crates/codegen/xai-grok-shell/src/job_lifecycle/tests/{ship_report_tests.rs,coordinator_tools_tests.rs}
rustfmt --edition 2024 --check crates/codegen/xai-grok-shell/src/session/acp_session_tests/tool_layer_images_bridge_tests.rs
git diff --check
```

## Results

- `cargo check -p xai-grok-shell --lib`: clean.
- `cargo test -p xai-grok-shell --lib job_lifecycle -j1`: **67 passed, 0 failed** (63 pre-existing + 4 new CROC-024 tests in `ship_report_tests`; the coordinator-tools registry test was extended for the two new tools).
- `cargo build -p xai-grok-shell`: clean.
- All touched `.rs` files pass `rustfmt --edition 2024 --check`.
- `git diff --check`: exit 0, no whitespace errors.
- No provider or network calls. `cargo` fetched locked crates.io dependencies while building.

## Deterministic tests added (CROC-024)

- `ship_report_tests::completed_job_always_has_ship_report_artifact` — `service.complete` leaves the job `Succeeded` with the canonical `ship_report.md` artifact listed, `LifecycleView.ship_report_present` true, rendered content carrying the 7 sections and schema version 1, and the report durable across a process-equivalent reopen.
- `ship_report_tests::completion_rejects_empty_fields_without_state_change` — each of the 7 seam fields blanked individually makes `complete` fail with `JobLifecycleError::Serialize`; the job stays `Running`, event count unchanged, no report artifact.
- `ship_report_tests::completing_twice_is_idempotent_and_completed_reports_are_immutable` — a second completion with the same report returns the existing state with exactly one `JobSucceeded` event; a retry after reopen dedups (content-derived key stable across restarts); a *different* report after success errors with the store's `InvalidTransition` and the original report is untouched.
- `ship_report_tests::ship_report_is_present_in_job_show_and_readback_tools` — through `CoordinatorTools`: `job_show` reports absence before completion (with null content), `job_complete` returns `succeeded` with the report confirmation, `job_show` carries the report content after completion, retrying `job_complete` is safe, `job_ship_report` reads the versioned report back, and a whitespace `outcome` fails closed at the tool.
- `coordinator_tools_tests::tool_registry_lists_all_tools_with_required_params` — extended: 11 tools now, `job_complete` requires `job_id` plus the 7 seam fields, `job_ship_report` requires `job_id`.

## Evidence per acceptance criterion

- Completed jobs always have a versioned report: `completed_job_always_has_ship_report_artifact` checks state `Succeeded`, one `ship_report.md` artifact, `ship_report_present`, version-1 markdown, and durability across reopen.
- 7 seam fields, versioned: `ShipReport::validate` rejects empty fields and wrong schema versions before any durable write (`completion_rejects_empty_fields_without_state_change`); the persisted markdown carries all 7 sections and the version line.
- Non-goal respected: the report is the rendered 7-field summary; no transcript dump is produced or stored.
- Idempotency: `completing_twice_is_idempotent_and_completed_reports_are_immutable` covers same-report retry, reopen retry, and different-report rejection with report immutability.
- Readback: `job_show` (presence + content) and `job_ship_report` (presence + content) verified in `ship_report_is_present_in_job_show_and_readback_tools`.

## What was NOT verified here

- The full `xai-grok-shell` test suite beyond the filtered `job_lifecycle` lib tests was not run on this host (only the filtered suite plus `cargo build`).
- The pager `croc job ...` clap surface (CROC-020 owns `cli.rs`) was not rebuilt; this issue's scope is the domain/tool layer only.
- The pre-existing uncommitted CROC-031 targeting candidate in the same working tree (`croc/targeting.rs`, `croc/mod.rs`, `session/workflow/host_service.rs`, `xai-workflow/src/host.rs`) was left untouched and is not part of this verification.

## Environment classification

All 67 lifecycle tests are executable and were re-run after formatting; no test is reported as passing when it did not. Host is Darwin aarch64-apple-darwin with the 1.94.0 toolchain; no MUSL workarounds applied.
