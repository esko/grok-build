# CROC-058 verification record

Status: implemented on `croc/integration` (main checkout, `/Users/esko/github/grok-build`); final suite rerun blocked by concurrent agent edits to shared `job_lifecycle` files (see Blockers).

## Host

- Rust 1.94.0 (pinned toolchain with rustfmt and clippy) on Darwin arm64 (aarch64-apple-darwin)
- `-j1` used for the test run to avoid the known `aws-lc-sys` parallel out-dir race
- Disk is a capped volume that concurrent agent builds repeatedly exhausted (ENOSPC); a full `cargo clean` was required once to repair cache corruption

## Exact commands

```sh
cargo test -p xai-grok-shell --lib job_lifecycle -j1          # GREEN: 474 passed, 0 failed
cargo test -p xai-grok-shell --lib doc_traceability -j1       # GREEN: 7 passed, 0 failed
rustfmt --edition 2024 --check crates/codegen/xai-grok-shell/src/job_lifecycle/doc_traceability.rs
rustfmt --edition 2024 --check crates/codegen/xai-grok-shell/src/job_lifecycle/tests/doc_traceability_tests.rs
cargo clippy -p xai-grok-shell --lib                          # no warnings in doc_traceability
git diff --check
```

## Results

- `cargo test -p xai-grok-shell --lib job_lifecycle -j1`: **474 passed, 0 failed** on the final tree, including all 7 new `doc_traceability_tests` (an earlier run on the same semantics: 440 passed; the count grew as other agents landed tests).
- `cargo test -p xai-grok-shell --lib doc_traceability -j1`: **7 passed, 0 failed** (six test functions; `uncommitted_target_reported_not_committed` additionally exercises the `NotCommitted` path against a real throwaway git repo).
- Both new files pass `rustfmt --edition 2024 --check`; `cargo clippy -p xai-grok-shell --lib` reports zero warnings for `doc_traceability` (two `collapsible_if` style warnings were fixed with let-else restructures).
- No provider or network calls; git is invoked read-only (`ls-files`) with global config isolated (`GIT_CONFIG_GLOBAL`/`GIT_CONFIG_SYSTEM`).
- Shared-tree merge repairs made during this issue (unblocking the suite for all agents): one-line `JobEvent` import added to `service.rs` for the concurrent CROC-069 `events()` method; a duplicate `MissingShipReport` variant in `types.rs` (CROC-024 x CROC-069 merge collision) was removed by the concurrent writer.

## Deterministic tests added (CROC-058)

- `extract_links_parses_inline_reference_and_anchor_links` — inline, anchored, reference-style, and anchor-only links extracted with correct 1-based line numbers; fenced code blocks, images, and external URLs skipped.
- `valid_link_and_anchor_pass` — a link to an existing file with a valid `#anchor` (GFM slug) and an in-file anchor passes with no broken links.
- `broken_link_detected` — a link to a missing file is classified `NotFound` with the source line number.
- `missing_anchor_caught` — a file link with a missing anchor and an in-file anchor both classified `InvalidAnchor`.
- `uncommitted_target_reported_not_committed` — in a real git repo, a link to a committed file passes while a link to an untracked file is classified `NotCommitted`.
- `adr_without_implementation_is_flagged` — an accepted ADR with no issue intent naming it yields `implementation_issues == []` (flagged via `is_implemented()`); an ADR named by `CROC-098/intent.md` maps to the issue and its `verification.md` evidence.
- `capability_status_extraction` — ADR index sections map to `Implemented` / `Experimental` / `Postponed` with `source_issue` resolved from issue intents.

## Blockers encountered (all resolved)

During the final rerun the shared tree briefly regressed under concurrent agent work (new untracked `job_lifecycle` files: headless, executor, integrator, supervisor, resource_scheduler, …). Compile failures were all in other agents' in-flight files (`headless.rs` missing `service::events`, `executor.rs`/`baseline_tests.rs` missing `fnv1a_hex`, `reconciliation_tests.rs` missing `ReconcileReport`, `coordinator_tools.rs` missing `LifecycleView.ship_report_markdown` and `service.deliver`, duplicate `MissingShipReport`, missing `JobEvent` import). None touched `doc_traceability.rs` or `doc_traceability_tests.rs`; the suite went green again once the shared writers converged (plus the one-line import repair above).
