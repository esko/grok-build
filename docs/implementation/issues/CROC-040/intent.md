# CROC-040 intent — Population policy engine

Status: implemented (pure policy engine); coordinator loop that consumes decisions is a
later issue.

Intent version: 1

Updated: 2026-08-07

## Objective

Select the initial population width, widening decisions, and stopping criteria from
observable metrics. The engine is pure: `evaluate(&PopulationMetrics, current_width)`
returns exactly one `PopulationDecision` (Widen / Narrow / Maintain / Stop)
deterministically, so the same code drives both synthetic metric streams (tests) and
real per-worker metrics (later coordinator wiring) with no behavior divergence.

## Acceptance criteria (from the issue)

- Initial width selection, widening, and stopping are derived from observable metrics
  by a deterministic pure function.
- Decisions are reproducible from synthetic metric vectors (property: identical inputs
  yield identical decisions).
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## Evidence claims

- The six scenario tests in `population_policy_tests.rs` pin the required behaviors:
  high saturation + high yield → Stop; low saturation + budget remaining → Widen;
  high contention → Narrow; low unique yield → Stop; budget exhausted → Stop;
  normal metrics → Maintain.
- Determinism: `evaluate` performs no I/O, no clock reads, and no randomness; the
  decision follows a fixed check order.
- Edge behavior is pinned by tests: widen never exceeds `max_width`, narrow never goes
  below 1, contention at width 1 maintains instead of widening, exhausted wall-clock
  stops, non-finite metrics maintain (no stop/resize on a metric glitch), zero width
  stops.

## Constraints

- Mutable scope is `crates/codegen/xai-grok-shell/src/job_lifecycle/population_policy.rs`,
  the `tests/population_policy_tests.rs` file, and the two `mod` wiring lines
  (`job_lifecycle/mod.rs`, `job_lifecycle/tests/mod.rs`). Do not touch the store,
  registry/gate, pager surface, or other job_lifecycle modules.
- No new dependencies; pure std plus the crate's existing conventions.
- The policy consumes precomputed 0–1 fractions (`budget_remaining`,
  `elapsed_fraction`). Budget derivation belongs to the caller; the upstream primitive
  for that derivation is CROC-030's `Budgets` (`xai_grok_config::croc_work_packet`,
  `max_tool_calls` / `max_wall_clock_secs`), not a new budget type.
- Do not add a second policy surface: `PopulationPolicy` stays a value type with public
  tunables; defaults are the contract defaults from the issue (3 / 0.9 / 0.7 / 0.1).

## Scout finding (Phase 1 divergence)

The scouting list named `job_lifecycle/budget.rs` (BudgetEnforcement),
`job_lifecycle/topology.rs` (TopologyPlan/PartitionStrategy), and
`job_lifecycle/dedup.rs` (DedupTracker/unique_yield) as the sources of the metrics.
None of these modules exists in this tree yet; the only budget primitive present is
`Budgets` in `xai_grok_config::croc_work_packet.rs`. `PopulationMetrics` therefore
carries the fractions (`unique_yield`, `saturation`, `contention`, `budget_remaining`,
`elapsed_fraction`) as inputs, and the engine defines their semantics in doc comments
so the later DedupTracker/BudgetEnforcement issues can feed them without changing the
policy surface.

## Explicit exclusions

- No coordinator loop, scheduler, or spawner consuming `PopulationDecision` (later
  issue; the engine is deliberately inert).
- No metric computation from real streams — no DedupTracker/TopologyPlan/BudgetEnforcement
  implementation here (they do not exist yet; tracked by their own issues).
- No persistence of decisions; no telemetry events for decisions (add when a consumer
  exists and the event shape is known).
- No changes to `xai_grok_config::croc_work_packet::Budgets`.

## Decisions

- Fixed check order, in code and in tests: (1) hard stops — saturation above
  `saturation_threshold`, unique yield below `min_unique_yield`, tool budget exhausted
  (`budget_remaining <= 0`), wall clock exhausted (`elapsed_fraction >= 1.0`);
  (2) contention narrow; (3) widen; (4) maintain. Fixed order makes decisions
  deterministic and independent of caller history.
- Stop dominates: high saturation stops even with high yield (saturation is the
  diminishing-returns signal; yield is only a floor).
- Narrow halves the width (`current_width / 2`, min 1) when contention exceeds
  `contention_threshold` and width > 1. Contention at width 1 returns Maintain — never
  widen while a hotspot is reported.
- Widen only when all of: room under `max_width`, saturation below a widen ceiling
  (module constant `WIDEN_SATURATION_CEILING = 0.5`), tool budget still above
  `WIDEN_MIN_BUDGET_REMAINING = 0.5`, and wall clock below `WIDEN_MAX_ELAPSED_FRACTION
  = 0.5`. Extra workers are only worth their cost early in both budgets while new
  material is still flowing. Constants are documented module-level, not tunable fields,
  because the issue contract fixes the struct's field list.
- New width on widen is `min(max_width, current_width * 2)` (saturating); doubling is
  the exploration-friendly default the coordinator can reproduce.
- Non-finite metrics fail toward no change (Maintain), never stop or resize on a
  metric glitch. `max_width < initial_width` is caller error; the engine never
  corrects caller-supplied policy values.
- `initial_width` is the value a caller starts the population at; `evaluate` never
  derives it (a fresh population has no metrics yet). Default `max_width = 9`
  (3 × initial) is a pure-engine fallback; a caller caps it from its `Budgets`.

## Open product questions

- Whether the widen ceiling / budget floors (0.5) should become tunable fields once a
  real coordinator measures widening payoff; the engine keeps them as documented
  constants until then.
- Whether Narrow should remember the pre-narrow width so the coordinator can restore
  it when contention clears, or whether re-widening through the normal Widen path is
  sufficient (current design: re-widening via the normal path).
- Whether `initial_width` should later be derived from `Budgets` (e.g., tool-call
  budget per worker) rather than fixed.

## Verification

- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` (all job_lifecycle tests,
  including the new `population_policy_tests`), plus rustfmt and `git diff --check` on
  the touched files. See `verification.md` for the exact record.

## Rollback / disable path

- Rollback is deletion of `population_policy.rs`, its test file, the two `mod` wiring
  lines, and this doc. Nothing else consumes the module, and the policy is inert
  without a caller, so rollback requires no migration and no gate. There is no
  telemetry or durable state to revert.
- Do NOT roll back the two pre-existing repairs recorded in `verification.md`
  (the `#[path]` attribute on `croc/mod.rs::job_lifecycle` and the
  `use base64::Engine;` import in `tool_layer_images_bridge_tests.rs`): they mirror
  the main repo's authoritative fixes and are needed for the crate to build.
