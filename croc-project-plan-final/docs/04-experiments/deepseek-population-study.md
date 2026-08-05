# Experiment: DeepSeek V4 Flash Population Scaling

## Question

Where does additional DeepSeek V4 Flash inference produce verified marginal value, and where does it saturate or degrade?

## Task classes

- partitioned repository audit;
- test-gap generation;
- root-cause hypotheses;
- isolated migration units;
- code candidate search with tests;
- review lenses;
- UI exploration and chaos testing.

## Population schedule

Do not assume a magic number. Test progressive widths such as 1, 2, 4, 8, 16, 32, 64, and larger only when the provider and evaluator remain healthy. Use rolling concurrency so later waves can incorporate lessons from earlier waves.

## Variables

- identical versus diversified briefs;
- shared versus sliced context;
- thinking and non-thinking modes;
- flat reduction versus hierarchical reduction;
- same-model versus cross-model final judge;
- deterministic versus model-based evaluator;
- cached stable prefix versus unstable prompts.

## Metrics

- unique accepted result yield;
- duplicate ratio;
- evaluator pass rate;
- score improvement;
- cost and latency;
- reducer and integration cost;
- tool/protocol error rate;
- cache-hit tokens;
- failures discovered only by later waves.

## Expected result

Optimal width should vary by natural unit count, evaluator strength, diversity, write contention, and task coupling. The deliverable is a policy model and telemetry schema, not a single recommended agent number.
