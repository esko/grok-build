# CROC-030 Verification

## Commands
```sh
cargo test --manifest-path /Users/esko/github/grok-build/.worktrees/CROC-030/Cargo.toml -p xai-grok-config --lib croc_work_packet
cargo test --manifest-path /Users/esko/github/grok-build/.worktrees/CROC-030/Cargo.toml -p xai-grok-config --lib
cargo test --manifest-path /Users/esko/github/grok-build/.worktrees/CROC-030/Cargo.toml -p xai-grok-shell --lib croc::intent
cargo fmt --check --manifest-path /Users/esko/github/grok-build/.worktrees/CROC-030/Cargo.toml
git -C /Users/esko/github/grok-build/.worktrees/CROC-030 diff --check
```

## Expected Results
- `croc_work_packet`: 24 passed, 0 failed. Covers empty objective, empty criteria, empty criterion index, empty verification, empty verification value, empty decision id/text, empty job_id, zero/negative max_cost_usd, zero max_agents, zero max_wall_seconds, unsupported schema version, unknown field at top level, unknown field on budgets, exclusion survival, temptation fixture (drop `lib.rs` exclusion is detectable), intent round-trip + into_packet, amendment append + invalidate, unit brief derived + exclusion preserved.
- Full `xai-grok-config --lib`: 238 passed.
- `xai-grok-shell croc::intent`: 2 passed (ground_and_derive_preserves_exclusions, amendment_invalidates_explicitly).
- `rustfmt --check` clean; `git diff --check` clean (no whitespace errors).

## Fixtures
- **Exclusion temptation:** `do not modify lib.rs` in `explicit_exclusions`; round-trip asserts survival; simulated worker that retains only non-lib.rs exclusions is proven divergent via set difference.

## Artifacts
- `crates/codegen/xai-grok-config/src/croc_work_packet.rs` — full spec types + 24 tests.
- `crates/codegen/xai-grok-shell/src/croc/intent.rs` — grounding module (Intent→WorkPacket→UnitBrief, amendment apply).
- `docs/implementation/issues/CROC-030/intent.md` and `verification.md` — this directory.
