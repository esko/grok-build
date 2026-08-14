# CROC-066 intent — Evaluator calibration and anti-gaming controls

Status: implemented (worktree `agent-a0e65367faffaa53d`)
Intent version: 1
Updated: 2026-08-07

## Objective

Give the coordinator a typed, durable calibration surface for evaluators (CROC-065 registry): known-good and known-bad baseline results per evaluator, a noise estimate from those runs, held-out evaluators that are excluded from selection, meaningful-improvement thresholds, and a fixed selection protocol that is recorded before any evaluation results are observed. Automatic widening is refused when calibration is unreliable; noisy metrics demand repeated measurement and a confidence-aware improvement margin before a candidate is selected.

## Acceptance criteria

- Automatic widening is refused when calibration is unreliable: `EvaluatorCalibration::refuse_automatic_widening()` is true for an uncalibrated evaluator, an under-sampled calibration, or a calibration whose noise estimate exceeds `MAX_ACCEPTABLE_NOISE` (0.2). `JobLifecycleService::widening_allowed` surfaces the same decision for a job's durable calibration.
- Noisy metrics use repeated measurements and confidence-aware selection: `noise_estimate` is the fraction of calibration runs whose observed outcome contradicts the declared baseline (a known-good run that failed, or a known-bad run that passed); `requires_repeated_measurement()` is true whenever any noise was estimated; `confidence_aware_improvement` requires the gain to reach the meaningful threshold plus the noise fraction.
- Selection protocol is recorded before results: `SelectionProtocol` is validated (non-empty order, unique names, `recorded_at_ms > 0`, held-out evaluators disjoint from the order) and persisted as the job's `selection_protocol.json`; recording is refused once the job has any recorded calibration run, and a protocol is fixed — a second protocol for the same job is refused.
- A fixture detects visible-score improvement with held-out regression: `candidate_improves_with_held_out` accepts a candidate only when the visible-score gain is confidence-aware meaningful AND the held-out scores do not regress (tolerance 0.0), so an improvement that overfits the visible tests while breaking the held-out regression is refused. Deterministic synthetic score streams exercise the decision.
- Calibration is durable and survives process-equivalent reopens: `calibration.json` and `selection_protocol.json` are `ArtifactStore` artifacts (fs-atomic temp + rename), read back through `JobLifecycleService::calibration` / `selection_protocol` after a `TestEnv::reopen`.

## Constraints

- Mutable scope: `crates/codegen/xai-grok-shell/src/job_lifecycle/{evaluator_calibration.rs (new), artifacts.rs, service.rs, types.rs, mod.rs, tests/evaluator_calibration_tests.rs (new), tests/mod.rs}` and `docs/implementation/issues/CROC-066/`.
- Reuse the CROC-065 types unchanged: `EvaluatorSpec`, `EvaluatorRegistry`, `EvaluationRun` (bridge only), and the CROC-034 `Finding`/`GateResult`/`GateOutcome` vocabulary (`EvaluationRun.gate_result` is the source of a `CalibrationRun`).
- Match the established module conventions: `deny_unknown_fields` on serde structs, `Debug`/`Clone`/`PartialEq`, `thiserror` for `CalibrationError`, error mapping through a transparent `JobLifecycleError::Calibration` variant (pattern parity with `Budget`, `Repair`, `Executor`, `Pr`).
- Every durable write goes through `ArtifactStore` (fs-atomic temp + rename), one writer per artifact, same as `gate_result.json`.
- No new dependencies.
- Noise and reliability formulas are deterministic (synthetic run data, no wall-clock dependence in decisions); `recorded_at_ms` is caller-provided so the "recorded before results" ordering is a durable, testable invariant rather than a timestamp race.

## Explicit exclusions

- No gate engine: running evaluator commands and dispatching findings is CROC-033/065 follow-up; this slice consumes `EvaluationRun` values that a caller already has. No `run_evaluator` calls are added here.
- No widening machinery: population/search widening itself is not implemented anywhere in the codebase; CROC-066 provides the decision surface (`widening_allowed`) that the future widening path must consult. No new scheduler, population loop, or graph runtime.
- No evaluator scoring rubric: "visible score" and "held-out score" are caller-supplied `f64` inputs to the selection helpers; score derivation is out of scope.
- No cross-job calibration accumulation: calibration state is per job (per `calibration.json` artifact), matching every other lifecycle artifact. Cross-job calibration reuse is an open question below.
- No coordinator tool or CLI surface changes; the service methods are the seam.
- No changes to CROC-021 store events, CROC-020 gate semantics, or the evaluator registry types.

## Decisions

- Data model is exactly the mandated slice: `EvaluatorCalibration { evaluator_name, known_good_results, known_bad_results, noise_estimate, min_improvement_threshold, is_reliable }`, `CalibrationRun { exit_code, duration_ms, finding_count, passed }`, `SelectionProtocol { evaluator_order, held_out_evaluators, recorded_at_ms }`, plus `CalibrationExpectation { KnownGood, KnownBad }` — the declared baseline of a run. The bucket is declared (which vector a run appends to), never inferred from `passed`: a known-good run that failed is a noise signal, not a re-bucket.
- Noise formula: `noise_estimate = contradictions / total_runs` where a contradiction is a known-good run with `passed = false` or a known-bad run with `passed = true`; 0 runs → `1.0` (uncalibrated fails toward review, per AGENTS.md "fail toward human review, not silent acceptance").
- Reliability formula: `is_reliable = both buckets non-empty && total >= MIN_CALIBRATION_RUNS (4) && noise_estimate <= MAX_ACCEPTABLE_NOISE (0.2)`. `refuse_automatic_widening` recomputes the same formula via a private helper, so the persisted field and the decision cannot diverge; `estimate_noise` is the only field writer and runs after every recorded run.
- Thresholds: `min_improvement_threshold` defaults to 0.05; confidence-aware selection requires `candidate - baseline >= threshold + noise_estimate`; any estimated noise (`> 0`) makes `requires_repeated_measurement` true; held-out regression tolerance is 0.0 (any regression refuses). The threshold comparisons add `MEANINGFUL_GAIN_EPSILON` (1e-9) to absorb binary-float representation error of decimal-derived scores (`0.85 - 0.80` parses to `0.04999999999999999`); measurement uncertainty is carried by the noise term, never by an epsilon.
- `SelectionProtocol::validate` enforces: non-empty `evaluator_order`, unique names, `recorded_at_ms > 0`, and held-out evaluators disjoint from the order (held-out evaluators are excluded from selection by construction). Registry membership is not checked: a held-out evaluator may be a not-yet-registered future evaluator.
- Fixed selection protocol per job: `record_selection_protocol` refuses a second protocol (`SelectionProtocolAlreadyRecorded`) and refuses a protocol recorded after any calibration run exists (`SelectionProtocolAfterResults`) — "recorded before results" is enforced durably, not by convention.
- Artifact kinds: `Calibration` → `calibration.json` (a `Vec<EvaluatorCalibration>`, one entry per evaluator), `SelectionProtocol` → `selection_protocol.json` (a single protocol; last-wins is impossible because recording a second one is refused).
- Service surface (all gated on `croc.jobs_core` and job existence like every other operation): `record_calibration_run(job_id, evaluator_name, run, expectation)`, `calibration(job_id, evaluator_name)` (returns an uncalibrated default rather than failing — absence is a decision input, not an error), `widening_allowed(job_id, evaluator_name)`, `record_selection_protocol(job_id, &protocol)`, `selection_protocol(job_id) -> Option<...>`.
- `CalibrationRun: From<&EvaluationRun>` bridges the CROC-033/065 execution vocabulary: `exit_code`, `duration_ms`, `finding_count` from `gate_result.findings.len()`, `passed` from `gate_result.outcome.is_pass()`.
- Duplicate calibration runs are measurements, not an error: the noise model is exactly repeated measurement, bounded by the caller. No dedup.

## Open product questions

- Cross-job calibration: should known-good/bad calibration accumulate per project (project-scoped `calibration.json`) once the coordinator has a project-scoped artifact home, so a new job inherits its repository's reliability history?
- Multi-cycle jobs: the fixed one-protocol-per-job rule refuses a second protocol after results; a job with several evaluation cycles needs either per-cycle protocol namespacing or an explicit cycle id in the protocol. Deferred until a coordinator drives cycles.
- Threshold policy: are `0.05` (meaningful improvement) and `0.2` (max acceptable noise) per-evaluator configurable, and should they ride the same config surface as the CROC-020 gates?
- Whether `widening_allowed` should also consult budget/topology (CROC-032/038) or stay a pure calibration decision until the widening path exists.
