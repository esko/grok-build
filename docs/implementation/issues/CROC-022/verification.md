# CROC-022 verification record

Status: implemented on `fm/croc022-reasonix-core` (worktree
`/home/esko/.treehouse/croc-build-f0b428/2/croc-build`); awaiting neutral review and
no-mistakes validation before integration.

## Host limitation, and how the code was verified anyway

The full `xai-grok-shell` dependency graph cannot build on this Alpine/musl host. Two
attempts at `cargo check -p xai-grok-shell --lib` failed in upstream C dependencies
before any Croc Rust code compiled: the first on `aws-lc-sys 0.39.1` assembly (the
identical `cc` invocation succeeds when run manually, so that failure was transient
resource exhaustion), the second on `sqlite-vec`'s `sqlite-vec.c` — the same
limitation CROC-020's verification record documents verbatim ("broad pager build
reaches the unchanged upstream sqlite-vec/musl C-build failure before Croc Rust
compilation").

Verification therefore uses the same focused strategy CROC-020/021 established:

- The `job_lifecycle` module is self-contained (all cross-module references use
  `super::`), so it was compiled and tested in a scratch harness at `/tmp/jl-check`
  that depends only on `xai-grok-config` (path dependency) and includes the module via
  `#[path]`, with a one-module shim mirroring the shell crate's `croc::job_lifecycle`
  path. The harness has no C dependencies beyond what the leaf config crate already
  needs, and the config crate builds and tests cleanly on this host.

## Exact commands

```sh
# Module compile + full unit suite through the harness (63 tests):
cd /tmp/jl-check && cargo test

# Formatting and whitespace on the touched files only (not `cargo fmt --all`,
# which drives this host's load above safe levels per CROC-021's record):
rustfmt --edition 2024 --check crates/codegen/xai-grok-shell/src/job_lifecycle/{artifacts,types,events,service,ship_report,coordinator_tools,cli_commands}.rs
rustfmt --edition 2024 --check --config skip_children=true crates/codegen/xai-grok-shell/src/job_lifecycle/mod.rs crates/codegen/xai-grok-shell/src/croc/mod.rs
for f in crates/codegen/xai-grok-shell/src/job_lifecycle/tests/*.rs; do rustfmt --edition 2024 --check "$f"; done
git diff --check
```

## Results

- Harness `cargo test`: **63 passed, 0 failed** (types 4, events 8, service 13,
  artifacts 10, ship report 5, coordinator tools 10, cli commands 8; totals as listed
  by the harness).
- All touched `.rs` files pass `rustfmt --edition 2024 --check`.
- `git diff --check`: exit 0, no output.

## Evidence per acceptance criterion

- CLI and coordinator tools share one implementation: both
  `cli_commands::handle_cli_subcommand_with` and `coordinator_tools::execute` call the
  same `JobLifecycleService` operations and produce the same JSON shapes; the service
  tests (`full_lifecycle_start_pause_resume_cancel`, `succeed_and_fail_are_durable_transitions`)
  exercise the shared path directly.
- Durable acceptance precedes success:
  `service_tests::durable_acceptance_precedes_success` reopens a fresh service over the
  same directories and observes the committed state; the store fsyncs each append before
  returning.
- Commands read the same materialized state:
  `show_reads_the_same_materialized_state_as_the_store`,
  `cli_commands_read_the_same_materialized_state_as_the_store`,
  `coordinator_tools_tests::show_reports_the_same_state_as_the_store`.
- Gate compatibility: `gate_disabled_rejects_every_operation` (service),
  `cli_commands_are_gated`, `gate_disabled_rejects_tools`; the gate is the CROC-020
  `JobsCoreGate` reading `croc.jobs_core`, no second gate introduced.
- Store seams held: the transition view is asserted against the store's real behavior
  for all 6 × 7 (state, transition) pairs (`types_tests::transition_view_agrees_with_store`);
  idempotency (`duplicate_idempotency_key_is_already_applied`) and fencing
  (`stale_owner_epoch_is_rejected_then_acquire_bumps_it`) propagate from the store.
- Artifacts: atomic last-wins writes (`artifact_store_overwrite_is_last_wins_and_leaves_no_tmp_files`),
  symlink rejection (`artifact_store_rejects_symlinked_directory`), canonical names
  (`artifact_kind_parse_accepts_names_and_file_names`), forward-reader behavior
  (`artifact_store_list_lists_known_kinds_and_ignores_unknown`).
- Steers: durable, monotonic, bounded-lock (`steer_log_appends_sequences_and_reads_back`,
  `approve_and_steer_are_durable_across_reopen`).
- Ship report renderer: all 7 seam fields + version in markdown
  (`render_markdown_includes_all_seven_sections_and_version`), validation
  (`missing_field_is_rejected`, `unsupported_schema_version_is_rejected`).
- Paths containing spaces work end to end (`paths_with_spaces_work_end_to_end`).
- No test or code path makes a provider call or an application network request. `cargo`
  fetched locked crates.io dependencies while building the harness.

## What was NOT verified here

- The full `xai-grok-shell` lib build (`cargo check -p xai-grok-shell --lib`) could not
  complete on this host (upstream `aws-lc-sys` C/assembly step). The module compiles
  and tests against the leaf config crate; the one remaining integration risk is the
  `croc/mod.rs` re-export line, which is two `pub use` lines identical in shape to the
  existing `project_registry` re-export that already builds.
- The pager `croc job ...` command surface is explicitly out of scope (CROC-020 owns
  those files); nothing in this issue compiles against the pager.

## Environment classification

This issue records the same infrastructure limitation class as CROC-020 (broad
shell/pager builds blocked by upstream C dependencies on Alpine/musl). No product test
is reported as passing when it did not; the harness result above is the executable
verification.

## Integration note

The module is reachable as `xai_grok_shell::croc::job_lifecycle`, and the store types
are re-exported as `xai_grok_shell::croc::job_store` (the line CROC-021 deferred).
