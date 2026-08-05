# Population Policy Specification

## Data model

```rust
struct PopulationPolicy {
    max_agents: u32,
    max_concurrency: u32,
    max_cost_usd: Option<f64>,
    max_tokens: Option<u64>,
    max_wall_time_ms: u64,
    initial_width: InitialWidth,
    widening: WideningPolicy,
    reduction_fan_in: u16,
    stop: Vec<StopCriterion>,
}
```

## Initial width

The initial wave should be large enough to test the decomposition and diversity assumptions, usually 2–8 for unproven search and up to the natural unit count for deterministic partitions with strong isolation.

## Widening inputs

- independent units remaining;
- accepted unique result ratio;
- evaluator pass rate and score variance;
- duplicate rate;
- conflict and integration rate;
- marginal cost and latency;
- provider queue/rate-limit behavior;
- reducer backlog;
- remaining uncertainty.

## Stop criteria

- complete coverage;
- score plateau over N accepted generations;
- useful yield below threshold;
- duplicate ratio above threshold;
- evaluator saturation;
- integration contention above threshold;
- budget/time limit;
- coordinator or gate determines stronger judgment is needed.

## Determinism and audit

The controller records every widening and stopping decision with input metrics and selected policy branch. Tests feed synthetic trajectories to prove expected decisions without invoking models.
