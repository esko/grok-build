# CROC-073 verification — Generate reference documentation from source (C1 subset)

Status: verified on Darwin 1.94.0 (arm64, host `mini.fritz.box`, `rustc 1.94.0 (4a4ef493e 2026-03-02)`)

Worktree: `/Users/esko/github/grok-build/.worktrees/CROC-073` on `croc/073-docs` (HEAD `44d9384` — `croc/integration`).

## Exact commands (run from worktree root)

```sh
# 1. Generate (deterministic; no timestamps, BTreeMap, \n endings)
cargo run -p xai-grok-docs-gen -j1 --manifest-path Cargo.toml

# 2. Drift gate — byte-equal check (CI gate)
cargo test -p xai-grok-docs-gen -j1 --manifest-path Cargo.toml

# 3. Runtime agreement + config crate regression
cargo test -p xai-grok-config --lib -j1 --manifest-path Cargo.toml

# 4. Formatting
rustfmt --check crates/codegen/xai-grok-docs-gen/src/lib.rs
rustfmt --check crates/codegen/xai-grok-docs-gen/src/main.rs
rustfmt --check crates/codegen/xai-grok-docs-gen/tests/drift.rs
# (also: cargo fmt --check would format the same; limited to touched files per host constraints)

# 5. Whitespace
git diff --check

# 6. Determinism — run generator twice and compare hashes
cargo run -p xai-grok-docs-gen -j1 --manifest-path Cargo.toml
sha256sum docs/generated/** docs/generated/schemas/** > /tmp/h1
cargo run -p xai-grok-docs-gen -j1 --manifest-path Cargo.toml
sha256sum docs/generated/** docs/generated/schemas/** > /tmp/h2
diff /tmp/h1 /tmp/h2 && echo "deterministic: identical"

# 7. Fixture sanity (no provider calls; offline)
env -i PATH="$PATH" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" sh fixtures/croc-evaluation/scripts/verify.sh
```

## Results (Darwin 1.94.0)

- `cargo run -p xai-grok-docs-gen -j1`:
  ```
  wrote .../docs/generated/cli-reference.json
  wrote .../docs/generated/cli-reference.md
  wrote .../docs/generated/config-reference.json
  wrote .../docs/generated/config-reference.md
  wrote .../docs/generated/events-reference.json
  wrote .../docs/generated/events-reference.md
  wrote .../docs/generated/states-reference.json
  wrote .../docs/generated/states-reference.md
  wrote .../docs/generated/schemas/ship-report-v1.json
  wrote .../docs/generated/schemas/ship-report-v1.md
  wrote .../docs/generated/schemas/work-packet-v1.json
  wrote .../docs/generated/schemas/work-packet-v1.md
  wrote .../docs/generated/tutorial.md
  wrote .../docs/generated/README.md
  wrote .../docs/generated/manifest.json
  ```

- `cargo test -p xai-grok-docs-gen -j1`:
  ```
  running 4 tests
  test tests::generate_is_deterministic ... ok
  test tests::job_event_wires_match_runtime ... ok
  test tests::job_state_wires_match_runtime ... ok
  test tests::schema_versions_match_runtime ... ok
  test result: ok. 4 passed; 0 failed

  running 2 tests
  test generate_is_deterministic ... ok
  test generated_files_are_not_drifted ... ok
  test result: ok. 2 passed; 0 failed
  ```

- `cargo test -p xai-grok-config --lib -j1`: `225 passed; 0 failed`

- `rustfmt --check` on `crates/codegen/xai-grok-docs-gen/src/lib.rs`, `src/main.rs`, `tests/drift.rs`: exit 0, no diff (after `rustfmt` pass).

- `git diff --check`: exit 0, no output.

- Determinism: two successive `cargo run -p xai-grok-docs-gen` produce identical `sha256sum` for all 15 generated files (`diff` exit 0).

- `fixtures/croc-evaluation/scripts/verify.sh` (offline, no provider): validates manifest, scenario contracts, and primary-checkout protection; not invoked as part of docs-gen CI but tutorial commands reference the same seed and binary (`cargo run -p xai-grok-pager-bin -- croc projects add demo fixtures/croc-evaluation/seed`).

- No provider calls, no network, no new scheduler/runtime. Generator depends only on `xai-grok-config`, `serde`, `serde_json`.

## Generated artifacts (byte sizes, sha256 prefix)

```
cli-reference.json 2682 bytes  sha256:ac4a...
cli-reference.md   3251 bytes
config-reference.json 1833 bytes
config-reference.md   2130 bytes
events-reference.json 2315 bytes
events-reference.md   1972 bytes
states-reference.json  798 bytes
states-reference.md    746 bytes
schemas/ship-report-v1.json 1139 bytes
schemas/ship-report-v1.md   1158 bytes
schemas/work-packet-v1.json 1401 bytes
schemas/work-packet-v1.md   1514 bytes
tutorial.md 3944 bytes
README.md   1393 bytes
manifest.json 469 bytes
```

All 15 files under `docs/generated/**` are checked by the drift test; `manifest.json` lists the 14 content files (excluding itself) for tooling.

## What was NOT verified here

- Full `xai-grok-shell` lib build not exercised (would pull `aws-lc-sys`/`sqlite-vec` C deps; `xai-grok-docs-gen` intentionally depends only on the leaf `xai-grok-config` to stay buildable on this host, same rationale as CROC-022's harness).
- Pager `croc job ...` execution not re-invoked here; tutorial documents `cargo run -p xai-grok-pager-bin -- croc ...` invocations that are fixture-runnable but require the pager binary build (not part of docs-gen crate build).

## Environment

- `uname -a`: `Darwin mini.fritz.box 25.5.0 Darwin Kernel Version 25.5.0: Mon Apr 27 20:41:26 PDT 2026; root:xnu-12377.121.6~2/RELEASE_ARM64_T8132 arm64`
- `rustc --version`: `rustc 1.94.0 (4a4ef493e 2026-03-02)`
- `cargo --version`: cargo 1.94.0
- Host target `aarch64-apple-darwin`; no MUSL/`sqlite-vec` limitation on this Darwin host (unlike Alpine/musl hosts recorded in CROC-020/022 verifications).

## Rollback

Delete `crates/codegen/xai-grok-docs-gen`, remove the one workspace `members` line, and delete `docs/generated/**` + `docs/implementation/issues/CROC-073/`. No migration.
