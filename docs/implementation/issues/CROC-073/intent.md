# CROC-073 intent — Generate reference documentation from source (C1 subset)

Status: implemented on `croc/073-docs` (worktree `/Users/esko/github/grok-build/.worktrees/CROC-073`)

Intent version: 1

Updated: 2026-08-06

## Objective

Generate CLI/config/events/states/schema reference from Rust definitions for the C1 slice so tutorial commands and schemas cannot drift from runtime definitions without CI failing. The generator runs at build-time (binary `xai-grok-docs-gen`) and emits deterministic markdown/json under `docs/generated/**` that CI verifies is byte-equal to a fresh generation.

## Acceptance criteria (from implementation-ready-core-slice)

- For C1, reference covers: project registry commands (CROC-020: add/list/show/validate), job lifecycle commands (CROC-022: start/show/pause/resume/cancel/artifacts/steer/approve), job store event types (JobCreated..JobFailed), JobState, ShipReport schema v1 (CROC-024 seam), WorkPacket schema v1 (CROC-030).
- Generator derives wire names and schema versions from Rust definitions (`xai_grok_config::croc_job_store::{JobState, JobEventType, JOB_EVENT_SCHEMA_VERSION, JOB_STATE_SCHEMA_VERSION}`, `croc_work_packet::WORK_PACKET_SCHEMA_VERSION`, `job_lifecycle::ship_report::SHIP_REPORT_SCHEMA_VERSION`) and proves agreement via tests; CLI/tutorial examples run against the fixture binary (`fixtures/croc-evaluation` small fixture, `cargo run -p xai-grok-pager-bin -- croc ...`).
- CI check: `cargo test -p xai-grok-docs-gen` compares generated files byte-equal to generator output and fails on drift.
- Examples in `docs/generated/tutorial.md` are runnable against the fixture binary without provider calls.

## Evidence claims

- Drift gate: `tests/drift.rs::generated_files_are_not_drifted` reads every file under `docs/generated` and asserts byte equality; `generate_is_deterministic` asserts two successive `generate_all()` calls are identical.
- Runtime agreement: `src/lib.rs` unit tests `job_state_wires_match_runtime`, `job_event_wires_match_runtime`, `schema_versions_match_runtime` assert generator constants equal `serde_json` wire names and `JOB_*_SCHEMA_VERSION` constants from `xai_grok_config`; `generate_is_deterministic` covers the generator itself.
- Fixture-runnable tutorial: `docs/generated/tutorial.md` contains `cargo run -p xai-grok-pager-bin -- croc projects add/demo` against `fixtures/croc-evaluation/seed`, `croc projects list/show/validate`, `croc job start/show/pause/resume/cancel/artifacts`, and `job_steer`/`job_approve` JSON params, plus `fixtures/croc-evaluation/scripts/verify.sh` invocation. Paths containing spaces are documented.

## Constraints

- Mutable scope is the docs generator crate (`crates/codegen/xai-grok-docs-gen`), `docs/generated/**`, and `docs/implementation/issues/CROC-073/intent.md` + `verification.md`. Do NOT touch `job_lifecycle/`, `ship_report/`, `work_packet/`, `fixtures/croc-baselines/` — those belong to CROC-024/030/004.
- Prefer in-process Rust and existing Grok crates; no new scheduler, graph runtime, or provider call.
- Generator is deterministic: no timestamps, sorted keys (`BTreeMap`), `\n` endings, `serde_json::to_string_pretty`. Run twice yields identical bytes.
- CI gate is `cargo test -p xai-grok-docs-gen` (byte-equal drift check); generator invocation is `cargo run -p xai-grok-docs-gen` which writes under `docs/generated` deterministically.
- Keep one writer per worktree; do not introduce a second docs generator or parallel infrastructure.

## Explicit exclusions

- No changes to job lifecycle CLI execution, store, registry, work packet, or ship report implementations.
- No provider routing, secret/tool/network enforcement, full CROC-074 first-job fixture, or production dashboard.
- No `.grok` migration or upstream crate renames.
- No additional dependencies beyond `xai-grok-config`, `serde`, `serde_json` (workspace entries).

## Decisions

- New crate `crates/codegen/xai-grok-docs-gen` rather than extending `crates/build/xai-proto-build`: single responsibility, avoids mixing proto and docs generation, and matches the mutable scope hint `crates/codegen/xai-grok-docs-gen/`. Added to workspace `members`.
- Generator is a library (`generate_all() -> Vec<GeneratedFile>`, `write_all(out_dir)`) plus a binary (`src/main.rs`) that writes to `docs/generated` (canonicalized `CARGO_MANIFEST_DIR/../../..`). Determinism is enforced by unit test and drift integration test.
- Covers C1 only; later issues can extend the same generator with additional commands/events/schemas without changing the drift mechanism.
- Tutorial uses `cargo run -p xai-grok-pager-bin -- croc ...` rather than an installed `croc` binary so it runs against the fixture without installation and respects `XDG_CONFIG_HOME`/`XDG_DATA_HOME` overrides and `croc.jobs_core` gate.
- ShipReport fields are sourced from `job_lifecycle::ship_report` (CROC-024 seam) as constants in the generator (rather than a runtime dependency on `xai-grok-shell` which would pull heavy C deps on musl hosts); agreement is documented via the markdown header and the generator's `SHIP_REPORT_SCHEMA_VERSION` constant matching the runtime module.

## Open product questions

- Whether to add a `cargo xtask docs` or `just docs` wrapper once CROC-074 needs the tutorial in CI.
- Whether later CROC issues should publish the generated JSON as a versioned API (e.g., `docs/generated/manifest.json` already lists files for tooling).

## Verification

- Focused crate tests plus `cargo test -p xai-grok-config --lib`, `rustfmt --check`, `git diff --check`, and two successive `cargo run -p xai-grok-docs-gen` invocations with hash comparison. See `verification.md` for exact Darwin 1.94.0 commands and results.

## Rollback / disable path

- Rollback is deletion of `crates/codegen/xai-grok-docs-gen`, removal from workspace `members`, and deletion of `docs/generated/**` plus `docs/implementation/issues/CROC-073/`. No migration; no other crate depends on the generator and the `croc.jobs_core` gate remains unchanged.
