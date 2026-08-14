# CROC-043 Intent — Duplicate and Contradiction Detection

## Objective
Track semantically duplicate findings and conflicting claims so population runs can report a useful unique yield. When evaluators and population workers produce findings, the job needs to know: is this finding new information (unique), a repeat of something already seen (duplicate), or a conflicting claim about the same place (contradiction)? This issue delivers the pure in-process `DedupTracker` over the CROC-034 typed `Finding` schema, plus the `unique_yield` ratio that population telemetry will report. No runtime path consumes the tracker yet; it is the deterministic core the population loop (a later step) records every finding through.

## Acceptance Criteria
- `FindingFingerprint` fingerprints a finding's semantic content: `category_hash`, `description_prefix_hash` (normalized, first 80 chars), `location_hash`; `from_finding(&Finding)` derives it deterministically with no external hasher dependency.
- `FindingRelation` classifies a recorded finding as `Duplicate` (same fingerprint as a seen finding), `Contradiction` (same category and location, opposite claims), `Related` (same category and location, different description), or `Distinct`.
- `DedupTracker::record(&Finding) -> FindingRelation` is the single recording entry point; every finding is counted once in `total_findings`, every non-duplicate increments `unique_findings`, and contradiction pairs are retained for human review.
- `unique_yield() -> f64` is `unique / total` (1.0 when empty or fully unique; 0.5 for 50% duplicates).
- `contradiction_pairs() -> &[(Finding, Finding)]` exposes each conflicting pair (prior finding, contradicting finding).
- A contradiction takes precedence over duplication: two identical descriptions at one location with opposite severities are a `Contradiction`, not a `Duplicate`; identical descriptions with equal severity are a `Duplicate`.
- Deterministic tests: identical findings → Duplicate; same file + opposite severity claims → Contradiction; same location + opposite-polarity descriptions → Contradiction; different category → Distinct; unique yield 1.0 and 0.5; related (same category+location, different description) → Related.

## Constraints
- Pure in-process Rust in `xai-grok-shell`; no new dependencies, no provider calls, no I/O.
- Uses the CROC-034 typed `Finding` from `job_lifecycle/findings.rs` (`affected_location`, `FindingSeverity`, `FindingCategory`); does not modify `findings.rs`.
- Deterministic and reproducible: FNV-1a hashing with fixed constants, fixed normalization rules, no randomness, no wall-clock input.
- Do not modify `service.rs`, `repair_loop.rs`, or the artifact schemas; the tracker is a standalone module wired only through `mod.rs` (module declaration + re-export).
- Follow repo conventions: typed docs, `#[derive(Default)]`, unit tests in `job_lifecycle/tests/dedup_tests.rs`.

## Explicit Exclusions
- No wiring into the repair loop, supervisor, observer, gate engine, or any population loop; no coordinator tools surface.
- No persistence of tracker state (in-memory per job run; durability of the tracker's conclusions is a later step).
- No fuzzy/semantic-embedding similarity; duplication is exact-prefix based and deliberately conservative.
- No modification of CROC-034 `findings.rs` or CROC-021 job store.

## Decisions
| ID | Text | Source | Rationale |
|---|---|---|---|
| DEC-1 | Fingerprint = (category, normalized description prefix, affected_location); severity deliberately excluded | coordinator | Identical claims with different severities must fall through to contradiction, not duplicate; severity is a claim, not identity |
| DEC-2 | A fingerprint-equal claim is a duplicate — except when it carries an opposite severity, which is a contradiction; genuinely new claims are then scanned for contradiction before Related/Distinct | coordinator | Re-recordings (retries, repeated evaluator reports) must dedup idempotently without duplicating contradiction pairs, while an identical claim with a conflicting severity is still surfaced as a conflict, never silently accepted |
| DEC-3 | Contradiction requires the same category and the same `Some(affected_location)` | coordinator | Conflicting claims must be about the same thing at the same place; Security-vs-Style at one file is not a contradiction |
| DEC-4 | "Opposite claims" = opposite severity claims (blocker High/Critical vs minor Info/Low) or opposite claim polarity (deterministic keyword heuristic on the normalized description) | coordinator | Severity opposition is exact; polarity is a conservative heuristic that only fires on clear markers, failing toward Related/Distinct rather than false contradictions |
| DEC-5 | FNV-1a 64-bit with fixed constants instead of `DefaultHasher` | coordinator | No dependency, deterministic across runs and releases; `DefaultHasher`'s algorithm is unspecified over releases |
| DEC-6 | Description normalization: trim, lowercase, collapse whitespace, first 80 chars | coordinator | Captures the claim (first sentence) while ignoring trailing detail; cheap and exact for the duplicate test |
| DEC-7 | `unique_yield` counts every non-duplicate as unique (Contradiction and Related included) | coordinator | Contradictory and related findings are new information for population telemetry; only true repeats are non-unique |
| DEC-8 | Empty tracker yields 1.0 | coordinator | No findings ⇒ no duplicates ⇒ the trivially full-yield reading; avoids a 0/0 division in telemetry |

## Open Product Questions
- Whether the tracker state should become a durable per-job artifact once the population loop records findings continuously (would need an idempotent append and replay story).

## Risk
- **Level:** Low — additive pure module plus two `mod.rs` lines; nothing runtime consumes it.
- **Rationale:** No I/O, no schema change, no behavior change to any existing path.
- **Blast radius:** `xai-grok-shell` (`job_lifecycle/dedup.rs`, `mod.rs`, `tests/dedup_tests.rs`).

## Verification
- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` — includes new `dedup_tests` plus the existing suite.
- `rustfmt --check` and `git diff --check` clean.

## Execution Hints
- partitionability: high, sequential_dependency: none, evaluator_strength: strong, suggested_roles: [worker]

## Budgets
- max_cost_usd: 3, max_agents: 1, max_wall_seconds: 1800

## Telemetry
- `unique_yield()` is the telemetry primitive: population runs divide recorded findings into unique vs duplicate and report the ratio; contradiction count is the "needs human review" signal.

## Rollback / Disable
- Delete `job_lifecycle/dedup.rs` and `tests/dedup_tests.rs`, and remove the two `mod.rs` lines. Nothing else in the codebase references the module.
