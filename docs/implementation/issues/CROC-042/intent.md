# CROC-042 Intent — Hierarchical Reduction

## Objective
Reduce large result sets with bounded fan-in and evidence preservation so the
coordinator never receives unbounded raw worker reports. When population
workers and evaluators produce findings, each report's findings are reduced
before they reach the coordinator: duplicates are removed through the CROC-043
`DedupTracker`, and the surviving findings are capped to a bounded output set,
selected by severity. The reduction is hierarchical — inputs are consumed in
groups of at most `max_fan_in`, and every intermediate stage forwards at most
`max_output_findings` — so no single reduction pass ever holds unbounded state
and every stage output is already bounded. Reduction is a pure engine over the
CROC-034 typed `Finding` schema; it performs no I/O, reads no clock, and never
modifies a retained finding (evidence is preserved verbatim). No runtime path
consumes the engine yet; it is the deterministic core a later coordinator
wiring step routes worker reports through.

## Acceptance Criteria
- `ReductionConfig` carries `max_fan_in` (max inputs per reducer, default 10),
  `max_output_findings` (max findings after reduction, default 50), and
  `preserve_evidence` (always `true` per spec; `Default` is
  `{ max_fan_in: 10, max_output_findings: 50, preserve_evidence: true }`).
- `reduce_findings(&[Finding], &ReductionConfig, &mut DedupTracker) -> ReductionResult`
  records every input through the shared `DedupTracker` exactly once, drops
  duplicates, and caps the surviving findings to `max_output_findings` by
  severity (highest first, input order preserved within equal severity).
- Fan-in is hierarchical: inputs are consumed in contiguous groups of at most
  `max_fan_in`; each group's survivors are capped to `max_output_findings`
  before merging, and the merged survivors are capped once more. A single
  `reduce_findings` call never examines more than `max_fan_in` inputs per
  stage, and no stage forwards more than `max_output_findings`.
- `ReductionResult` reports `reduced_findings` (retained findings, verbatim
  clones — evidence never truncated when `preserve_evidence` is true),
  `dropped_count` (duplicates removed plus findings dropped by the caps;
  invariant `dropped_count + reduced_findings.len() == total_input`),
  `evidence_summary` (deterministic human-readable one-liner naming input
  count, duplicates, contradictions, retained count, cap, and fan-in groups),
  and `dedup_stats`.
- `DedupStats` reports `total_input` (all findings passed in),
  `duplicates_removed`, `contradictions_found`, and `unique_output`
  (post-dedup unique count; invariant
  `total_input == duplicates_removed + unique_output`).
- `reduce_batched(&[Vec<Finding>], &ReductionConfig) -> Vec<ReductionResult>`
  reduces each batch through one shared `DedupTracker` (cross-batch
  deduplication) and returns one result per batch in batch order.
- Deterministic tests: single batch within limits preserves all findings;
  batch over the cap returns the top-N by severity; duplicates are removed
  within a batch; fan-in groups are reported and the hierarchy keeps all
  invariants (with `max_fan_in >= input length` the result is identical to a
  single-pass reduction); evidence is preserved verbatim; empty input yields
  empty output with zeroed stats; batched reduction produces per-batch
  results.

## Constraints
- Pure in-process Rust in `xai-grok-shell`; no new dependencies, no provider
  calls, no I/O, no randomness, no wall-clock input.
- Uses the CROC-034 typed `Finding` from `job_lifecycle/findings.rs` and the
  CROC-043 `DedupTracker`/`FindingRelation` from `job_lifecycle/dedup.rs`;
  does not modify either module.
- Retained findings are verbatim clones; reduction never edits a finding
  (evidence preservation is the point of the module).
- Deterministic: identical input slices and configs always produce identical
  results and identical `evidence_summary` strings.
- Do not modify `service.rs`, `repair_loop.rs`, or the artifact schemas; the
  engine is a standalone module wired only through `mod.rs` (module
  declaration + re-export) plus `tests/mod.rs` (test module registration).
- Follow repo conventions: typed docs, unit tests in
  `job_lifecycle/tests/reduction_tests.rs`, `cargo test -p xai-grok-shell
  --lib job_lifecycle -j1` green, `rustfmt --check` and `git diff --check`
  clean.

## Explicit Exclusions
- No wiring into the coordinator, repair loop, supervisor, observer, gate
  engine, or any population loop; no coordinator tools surface; no event
  emission.
- No persistence of reduction results; in-memory per call.
- No fuzzy/semantic similarity for dedup — duplicates are whatever the
  CROC-043 tracker classifies as `Duplicate` (exact-prefix based, deliberate).
- No summarization or synthesis of findings: reduction selects, never rewrites
  descriptions or merges claims. A finding's evidence is preserved or the
  finding is dropped entirely.
- No modification of CROC-034 `findings.rs`, CROC-043 `dedup.rs`, or CROC-021
  job store.

## Decisions
| ID | Text | Source | Rationale |
|---|---|---|---|
| DEC-1 | Fan-in is hierarchical: inputs are consumed in contiguous groups of at most `max_fan_in`; each group's unique survivors are capped to `max_output_findings`, merged, and capped once more at the root | coordinator | Bounded fan-in means no reducer stage ever holds more than `max_fan_in` raw inputs and no stage ever forwards more than `max_output_findings`; the coordinator sees at most one bounded set per reduction |
| DEC-2 | `dropped_count` counts everything removed by reduction — duplicates and cap drops — and satisfies `dropped_count + reduced_findings.len() == total_input` | coordinator | One number tells the coordinator how much was bounded away; the invariant makes the accounting checkable in tests |
| DEC-3 | `DedupStats.unique_output` is the post-dedup unique count, not the final retained count; `total_input == duplicates_removed + unique_output` | coordinator | Keeps dedup stats meaningful when the cap binds: 60 unique inputs capped to 50 report 60 unique, 10 dropped, never 50; matches CROC-043 unique-yield semantics (every non-duplicate is unique, DEC-7) |
| DEC-4 | Contradictions are counted in `contradictions_found`, named in `evidence_summary`, and retained in the tracker's `contradiction_pairs` for human review, but are not exempted from the output cap | coordinator | Boundedness must hold even in the worst case; a conflict is never silently accepted because the count and the retained pairs surface it — fail toward human review via the review surface, not via unbounded output |
| DEC-5 | `preserve_evidence` defaults to `true` and is always true in the spec's production shape; the `false` branch (future use only) truncates evidence deterministically at a documented 512-char prefix | coordinator | The field exists so the boundedness story can later trade evidence fidelity for size; today the module's guarantee is verbatim evidence in every retained finding |
| DEC-6 | Top-N selection orders by severity descending (derived `Ord`: Critical first) with a stable sort, so input order is preserved within equal severity | coordinator | Deterministic, no tie-breaking invented; identical input order yields identical output |
| DEC-7 | Reduction never modifies a retained finding: survivors are verbatim clones; drop and retain are the only two outcomes | coordinator | A reducer that rewrites evidence would break the audit trail — CROC-034 evidence is the reproduction record |
| DEC-8 | `reduce_batched` shares one `DedupTracker` across batches, so a claim repeated in a later batch is a duplicate, not new material; per-batch stats reflect the cumulative tracker state at that batch | coordinator | Cross-batch dedup is the coordinator's real need (many workers report the same thing); per-batch results keep the fan-in tree structure observable |
| DEC-9 | Empty input yields empty output, zeroed stats, and a summary stating no inputs | coordinator | A reducer over zero reports must not fabricate content or divide by zero |

## Open Product Questions
- Whether reduction results (the final bounded set and its `evidence_summary`)
  should become a durable per-gate or per-job artifact once a coordinator
  consumes the engine (would need an idempotent append and replay story).
- Whether contradictions found during reduction should eventually surface as
  a distinct artifact for human review beyond the tracker's in-memory pairs.

## Risk
- **Level:** Low — additive pure module plus two `mod.rs` lines and one test
  registration; nothing runtime consumes it.
- **Rationale:** No I/O, no schema change, no behavior change to any existing
  path; every invariant is asserted by deterministic tests.
- **Blast radius:** `xai-grok-shell` (`job_lifecycle/reduction.rs`, `mod.rs`,
  `tests/mod.rs`, `tests/reduction_tests.rs`).

## Verification
- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` — includes new
  `reduction_tests` plus the existing suite.
- `rustfmt --check` and `git diff --check` clean.

## Execution Hints
- partitionability: high, sequential_dependency: none, evaluator_strength: strong, suggested_roles: [worker]

## Budgets
- max_cost_usd: 3, max_agents: 1, max_wall_seconds: 1800

## Telemetry
- `ReductionResult.dropped_count` and `evidence_summary` are the telemetry
  primitives: the coordinator reports how much worker output was bounded away
  per reduction; `DedupStats.contradictions_found` is the "needs human
  review" signal; `unique_output / total_input` is the reduction's dedup yield
  (the CROC-040 `unique_yield` metric's source).
