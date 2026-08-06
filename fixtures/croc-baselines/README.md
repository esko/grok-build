# CROC-004 baselines harness (offline)

Deterministic, auditable harness for repeated stock Grok Build direct-agent and built-in orchestrator baselines.

## Corpus

- `medium/` — dependency-free cross-module Rust fixture (Cart/inventory/pricing). Worker-visible `tests/visible.rs`, evaluator-owned `evaluator/held_out.rs`.
- `interruption/scenario.json` — stock session continuity contract: start in fresh worktree, observe tool boundary, interrupt, resume exact recorded session, evaluate final candidate only.
- `fixture-set.json` — closed manifest for medium fixture.
- `matrix.json` — predeclared 12-trial live matrix (direct×small×3, direct×medium×3, orchestrator×medium×3, interruption×3). Live execution deferred; requires explicit model/spend/time + provider-call authorization.
- `synthetic/traces/` — synthetic run records covering schemas, redaction, usage mapping, incomplete costs, failure classification, interruption, containment, digests.
- `scripts/verify.sh` — offline verifier (no network/provider).

## Live harness invariants (not exercised in synthetic verification)

- Each trial uses a fresh isolated candidate worktree; protected primary checkout verified unchanged.
- Stock direct selects `grok-build` with subagents disabled; orchestrator selects `grok-build-orchestrator`. Both use explicit cwd/model, streaming JSON, disabled memory/web-search/auto-update/leader behavior, fixed turn/time ceilings.
- Binary recorded as `released-stock-unpinned` with version + SHA-256.
- Native cache buckets preserved; `prompt = uncached + cache_read + cache_creation`, `cached_prompt = cache_read`, `total = prompt + completion`.
- Cost ticks only when positive+complete, else `not_reported`.
- Secrets redacted before persistence; auth kind recorded, never tokens.
- Isolated trial `GROK_HOME` or explicit authority to mutate host auth/session.
- Run records include: fixture/prompt/evaluator/config digests, repetition/phase, requested/resolved model, provider/auth kind, binary version/SHA/source label, fork rev, host fingerprint, redacted trace/stderr, wall duration/first-tool latency, exit/signal, held-out outcome, usage/cost, tool failures, attempts/retries, topology.
- Provider/auth/catalog/build/namespace/timeout/malformed-trace classified as harness/infra, not candidate failure.
