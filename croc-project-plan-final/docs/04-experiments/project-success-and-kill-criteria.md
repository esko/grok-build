# Project-Level Success and Kill Criteria

Croc must evaluate its own architecture, not only the artifacts produced by jobs.

## Baselines

Compare every major capability against:

- stock upstream direct mode;
- the built-in upstream orchestrator;
- the smallest Croc topology capable of attempting the fixture.

Use repeated runs, pinned model/provider metadata, and held-out verification.

## Product success metrics

- verified task completion rate;
- effective cost including retries, reducers, repair, and failed attempts;
- time to durable acceptance and time to verified delivery;
- unnecessary-agent ratio and duplicate-output ratio;
- recovery correctness after interruption;
- accepted independent-review findings per cost;
- repair success versus regression rate;
- human interventions per completed low-risk job;
- upstream compatibility pass rate and fork-maintenance cost;
- first-user tutorial completion without maintainer assistance.

## Feature promotion criteria

A feature advances from experimental only when it improves a defined fixture class without unacceptable regressions in correctness, cost, latency, privacy, or maintenance. Results must include negative cases and confidence intervals or repeated-run dispersion where appropriate.

## Kill or redesign triggers

Pause, remove, or redesign a capability when:

- additional agents produce mostly duplicate or rejected output;
- a cheaper topology matches its verified outcome;
- review or repair causes more regressions than accepted fixes;
- evaluator gaming invalidates selection;
- resource contention dominates inference benefits;
- users cannot predict or understand side effects;
- maintenance repeatedly breaks upstream compatibility;
- the implementation requires a permanent second orchestration runtime;
- the feature cannot provide a safe disable or rollback path.

## Architecture falsification questions

At each release review, ask:

1. Does adaptive orchestration outperform stock behavior on the fixture classes it claims to help?
2. Are durable jobs valuable enough to justify their state and recovery machinery?
3. Does model diversity add verified value beyond deterministic checks and one strong reviewer?
4. Do populations improve search or coverage after including reduction and integration cost?
5. Is Croc still understandable as one product, or has it become a collection of subsystems?
6. Which local code should be deleted because upstream or simpler mechanisms now suffice?
