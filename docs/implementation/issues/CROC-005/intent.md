# CROC-005 intent — Baseline hashline and role toolsets

Status: accepted locally

Intent version: 1

Updated: 2026-08-05

## Objective

Measure upstream standard exact-match editing against upstream hashline editing with deterministic
fixed traces, and freeze Croc's minimal versioned role-tool policy before C1 execution. Reuse the
upstream editing implementations and add no alternate editor or runtime.

## Acceptance criteria

- A deterministic offline corpus compares standard SearchReplace semantics with the upstream
  hashline chunk scheme at its current defaults (`hash_len = 3`, `chunk_size = 8`).
- Both modes cover fresh unique success, same-chunk intervening mutation, insertion above a target,
  duplicate nearby candidates, and malformed or out-of-range targets without unintended mutation.
- Results classify typed outcomes including stale, ambiguous, missing, invalid-input, and successful
  bounded recovery; record reads, retries, tool calls, source digests, ordered-tool digest, and
  serialized schema/request/response byte counts.
- Provider token usage is `not_reported` for offline traces. Any existing deterministic estimator is
  explicitly labeled as an estimate and byte counts are never presented as provider usage.
- A versioned data-only role profile defines ordered allow/deny policy for coordinator, explorer,
  planner, implementer, reviewer, repair, and UI navigator/verifier roles.
- Structural tests prove read-only roles cannot acquire edit/write slots through a hashline override,
  mutating tools stay within assigned writer scopes, and each role emits deterministic ordered tool
  IDs, tool-schema digest, prompt-prefix digest, and output-budget state. Allowed states are
  `not_configured`, `configured_not_enforced`, and `enforced`; any numeric upstream
  `max_output_tokens` value must be `configured_not_enforced` because the current runtime ignores it.
- The evidence records current upstream preset mappings separately and does not imply all seven Croc
  roles are already runtime-enforced.

## Constraints

- Mutable writer scope is `fixtures/croc-evaluation/hashline/**`,
  `docs/implementation/toolsets/**`, this issue's verification artifact, and only the smallest
  existing Rust test module necessary to exercise upstream editing primitives or expose deterministic
  metadata. Do not change production behavior.
- Execute actual upstream SearchReplace and hashline primitives in tests or a test-only harness; do
  not reimplement either algorithm in shell, Python, or a parallel editing library.
- Use the upstream hashline positional replacement behavior and its bounded recovery/error types.
- Use canonical JSON and deterministic operation counts/digests for assertions. Wall-clock latency is
  observational `not_compared`, never a golden threshold.
- Add no dependency and make no provider or network call.
- Keep coordinator policy read-only despite current upstream orchestrator tool-list discrepancies;
  do not silently inherit Bash as a mutating coordinator capability.

## Explicit exclusions

- No Morph Fast Apply, OpenCode write adoption, semantic memory, alternate patch protocol, or new
  editing runtime.
- No production role router, scheduler, workflow runtime, prompt implementation, provider adapter,
  or public CLI change.
- No live cost/cache/token comparison; CROC-004 owns actual provider baseline observations.
- No changes to CROC-002 fixture semantics, CROC-003 telemetry schema, or CROC-004 run artifacts.
- No runtime claim that the seven policy roles map one-to-one to existing upstream presets. C1
  execution issues own enforcement and mapping.

## Decisions

- The upstream hashline path remains preferred under ADR-0007; this issue measures its native
  behavior before any alternative can be considered under ADR-0014.
- The role profile is a versioned policy manifest with structural validation, not a production
  preset implementation.
- A hashline override may replace an existing mutable file-tool slot only. It must never introduce a
  mutable slot into a read-only role.
- Serialized byte counts and clearly labeled deterministic estimates are useful offline measures;
  provider-reported usage is intentionally unavailable.
- Rollback is deletion of the corpus, role manifest, tests, and documentation with no runtime state
  migration.

## Open product questions

None. Runtime mapping of Croc roles belongs to the C1 execution work and must be decided in those
issue intents.

## Outcome

Accepted locally on 2026-08-05 as commit `26cb7d4`. The deterministic native trace binds complete
finalized tool definitions, compares identical pairwise source/mutation/edit intent, and records
honest divergent retry behavior. The versioned role manifest remains policy-only and adds no
runtime enforcement or dependency.

## Verification

- Run the new hashline comparison twice and require byte-identical canonical results.
- Prove all expected success, stale, ambiguous, missing, invalid, recovery, and no-mutation cases.
- Validate the role profile and both positive and negative allow/deny/override cases.
- Run focused upstream hashline and agent-config tests, subject to the recorded unchanged
  `sqlite-vec`/musl infrastructure limitation.
- Run the unchanged CROC-002 and CROC-003 verifiers and `git diff --check`.
