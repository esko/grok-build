# Evaluator Framework

## Purpose

Elastic populations are useful only when the system can distinguish progress from activity. Tests, benchmarks, protocol oracles, comparative reviews, visual evidence, and human choices must therefore be versioned first-class evaluators rather than commands hidden in prompts.

## Types

- **Validity:** pass, fail, or indeterminate.
- **Scalar:** numeric objective with units and direction.
- **Multi-objective:** hard constraints plus several metrics, possibly a Pareto frontier.
- **Comparative:** pairwise or list-wise judgment under one rubric.
- **Human:** approval, annotation, preference, or product decision stored as evidence.

## Required definition

Every evaluator declares a stable ID and version, accepted artifact types, runner, resource and sandbox requirements, timeout and retry policy, deterministic/stochastic classification, output schema, metric semantics, validity constraints, calibration fixtures, trust level, retention, and known blind spots.

## Calibration

Before significant automatic widening, the evaluator must distinguish a known-good baseline from known-bad or degraded candidates. Calibration covers repeated runs for noisy metrics, minimum meaningful difference, timeout, corrupted output, and accidental score leakage from candidate identity or path.

If calibration cannot discriminate reliably, widening remains manual or is refused.

## Noise and gaming

Stochastic evaluation records raw samples, warm-up, aggregation, environment fingerprint, variance, and confidence. Surviving candidates may receive additional measurements through successive halving. Development evaluators, held-out evaluators, and final delivery gates remain separate. Improvement on a visible score with held-out regression is rejected as evaluator overfitting.

## Selection

Protocols include first valid, best score above a threshold, successive halving, tournament comparison, Pareto frontier, evaluator consensus, or satisfy-all constraints then optimize. The protocol is recorded before candidate results are observed.

## Failure semantics

Evaluator timeout, dependency failure, browser crash, flaky runner, and parse error are evaluator failures, not candidate score zero. Persistent evaluator failure pauses widening.

## First implementation

Ship command evaluators, native build/test/lint adapters, scalar parsing, comparative model review, calibration, replayable result artifacts, and successive halving. Learned reward models and distributed benchmarks remain later extensions.
