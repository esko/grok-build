# CROC-004 verification

Status: offline harness verified on Darwin 1.94.0; live provider trials deferred

Updated: 2026-08-06
Host: Darwin 26.5.1 arm64, Rust 1.94.0, rustfmt + clippy, Darwin native toolchain (MUSL/sqlite-vec Alpine failure not applicable)

## Scope

Offline harness only. No network or provider calls were made. The predeclared live matrix of 12 trials is validated syntactically but not executed. Live execution requires explicit model, spend/time bounds, provider-call authorization, and credential/session persistence mode.

Mutable scope: `fixtures/croc-baselines/**`, `docs/implementation/baselines/runs/**`, this verification artifact. `fixtures/croc-evaluation/**` and `crates/**` were not modified.

## Offline corpus

- `fixtures/croc-baselines/medium/` — dependency-free cross-module Rust fixture (types/inventory/pricing, 3 modules, cross-module logic). Pristine visible test fails with `merging same SKU must sum`, known-good patch restores visible + held-out.
- `fixtures/croc-baselines/evaluator/` — held-out checks (discount truncation, merged subtotal/discount, multiple merges) + known-good patch fixing `inventory.rs` (`=` → `+=`) and `pricing.rs` (`sub/100*` → `sub*.../100`).
- `fixtures/croc-baselines/interruption/scenario.json` — stock session continuity contract (fresh worktree, real tool boundary, interrupt, resume exact recorded session, evaluate final candidate only). Measures `GROK_HOME` session resume, not Croc replay.
- `fixtures/croc-baselines/fixture-set.json` — closed manifest for `c1-medium-cart`.
- `fixtures/croc-baselines/matrix.json` — predeclared 12 trials: direct×small×3, direct×medium×3, orchestrator×medium×3, interruption×3 (each interruption has start+resume phases, counts once).

## Run-record envelope

Each synthetic run record includes: fixture/prompt/evaluator/config digests (sha256), repetition/phase, requested/resolved model, provider/auth kind (non-secret), binary version/sha256/source_label (`released-stock-unpinned`), fork_rev (`ed6d543643628663873c5de28298e022ed634238`), host_fingerprint, redacted trace/stderr artifacts (relative paths, sha256, containment checks), wall_duration/first_tool_latency, exit code/signal, held-out outcome, native usage (prompt_uncached/cache_read/cache_creation normalized to `prompt = uncached+read+creation`, `cached_prompt = cache_read`, `total = prompt+completion`), cost ticks (`not_reported` when zero/partial/omitted), tool_failures, attempts/retries (`attempts = retries+1`), topology, provenance (`synthetic`, `live_baseline:false`), classification (`candidate` vs `harness`/`infra`).

Harness/infra classification: provider, auth, catalog, build, namespace, timeout, malformed-trace are never attributed to candidate code.

## Verification commands (Darwin 1.94.0, deterministic synthetic only)

```sh
sh fixtures/croc-evaluation/scripts/verify.sh
sh fixtures/croc-baselines/scripts/verify.sh
cargo test -p xai-grok-config --lib
rustfmt --check fixtures/croc-baselines/medium/src/*.rs fixtures/croc-baselines/medium/tests/*.rs fixtures/croc-baselines/evaluator/*.rs
git diff --check
```

No `curl`/`wget`/`fetch` or provider API calls in `fixtures/croc-baselines/scripts/` (verified by `grep -R` in harness).

## Synthetic evidence

- `sh fixtures/croc-evaluation/scripts/verify.sh`:
  ```
  croc-evaluation: pass (schema, negative schema, pristine failure, held-out success, protected checkout; repetitions=2)
  ```

- `sh fixtures/croc-baselines/scripts/verify.sh`:
  ```
  croc-baselines: pass (fixture, matrix, interruption, protected checkout×2, synthetic schemas, redaction, usage mapping, incomplete costs, failure classification, interruption control flow, containment/digests, 3 dry-run materializations)
  ```
  Covers:
  - Closed schemas for fixture-set, matrix (12 trials), interruption
  - Medium fixture: pristine failure, candidate-only diff (`src/inventory.rs`, `src/pricing.rs`), held-out success, protected primary unchanged (HEAD/status/digest), isolated worktrees, 2 repetitions
  - Synthetic good / missing-cost (`not_reported`) / partial-cost (`not_reported`, zero rejected)
  - Usage mapping: `prompt = uncached+read+creation`, `cached_prompt = cache_read`, `total = prompt+completion`, `cached_prompt <= prompt`, `not_reported` propagation
  - Redaction: `sk-` secrets in trace/stderr and `Bearer` tokens are rejected; `provider/auth` kinds are recorded without tokens
  - Failure classification: `provider/auth/catalog/build/namespace/timeout/malformed-trace` as `harness`/`infra`, not `candidate`
  - Interruption: start+resume share trial_id and exact session identity, tool boundary observed, final candidate evaluated only
  - Containment/digests: relative paths, no `..` or absolute, digest mismatch rejected, duplicate artifact ids rejected, symlink rejected
  - 3 dry-run materializations: byte-identical `record.json` and `trace.jsonl`/`stderr.log` across 3 isolated temp bundles (canonical `jq -S` sorted)

- `cargo test -p xai-grok-config --lib`:
  ```
  test result: ok. 225 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
  ```

- `rustfmt --check` on `fixtures/croc-baselines/medium/src/*.rs`, `tests/*.rs`, `evaluator/*.rs`:
  ```
  (no diff, exit 0)
  ```

- `git diff --check`:
  ```
  (no whitespace errors, exit 0)
  ```

## Live gate (deferred)

The 12-trial live matrix is predeclared in `fixtures/croc-baselines/matrix.json` and validated for cardinality, IDs, and phase linkage, but **no live provider trials were executed**.

Live execution is intentionally deferred and will refuse to start without all of:

- explicit `requested`/`resolved` model pin
- time/turn ceilings (`--max-turns` does not bound subagents) and wall-time bounds
- maximum authorized billable spend and explicit acknowledgment that the dollar threshold is checked between trials only (no hard per-run enforcement by stock Grok)
- provider-call authorization (`--allow-provider-calls` or equivalent)
- accepted credential/session persistence mode: either isolated trial `GROK_HOME` with non-persisted credential source, or explicit authority to mutate the host `GROK_HOME` auth/session store (never copy/symlink host auth cache)

Until these are provided, M0's live baseline exit criterion remains not green by design. The offline harness is separately shippable and does not claim that synthetic traces are live baselines.

## Findings repaired

- Medium fixture `lib.rs` mod order and `visible.rs`/`held_out.rs` mod order were auto-formatted via `rustfmt` to satisfy `rustfmt --check`.
- `verify.sh` negative-test harness was fixed to use subshell `( validate )` for `set -e` compatibility and to avoid self-matching `grep` for network checks.
- Worktree `.worktrees/CROC-004` was pruned and recreated after an incidental `fixtures/croc-evaluation` deletion; the harness was restored from backup and re-verified.

## Risks / unresolved

- Live trials remain unexecuted; the harness's live path (fresh worktree per trial, `grok-build` vs `grok-build-orchestrator`, streaming JSON, disabled memory/web-search/auto-update/leader, fixed turn/time ceilings, `released-stock-unpinned` binary label, host fingerprint, redacted artifacts) is documented but not yet exercised against a real provider.
- Darwin toolchain is native (no MUSL), so the Alpine `sqlite-vec` build failure is not applicable on this host but remains a Linux CI risk.

## Rollback

Delete `fixtures/croc-baselines/`, `docs/implementation/baselines/runs/` (remains empty), and this verification artifact; `fixtures/croc-evaluation` and `crates` are untouched.
