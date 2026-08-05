# Population Policy Reference

## Ceilings

```toml
[population]
max_agents = 1024
max_concurrency = 96
max_cost_usd = 20
max_wall_time = "6h"
```

`max_agents` limits total agent calls over a job or workflow. `max_concurrency` limits simultaneous work. A job may stop far below either ceiling.

## Initial width

Search-like tasks generally begin with a small diverse pilot. Natural deterministic partitions can begin wider when units are truly independent and verification is cheap.

## Widening signals

- remaining independent units;
- unique accepted output ratio;
- score variance and improvement;
- duplicate ratio;
- conflict and integration rejection;
- provider queue behavior;
- reducer backlog;
- remaining budget and time.

## Stop signals

- complete coverage;
- score plateau;
- too many duplicates;
- repeated common failure;
- weak evaluator discrimination;
- conflict pressure;
- exhausted budget;
- remaining decision requires stronger judgment.

## Per-job override

```console
croc job start --max-agents 48 --max-concurrency 12 --max-cost 2.50 "..."
```

You can also steer a running job to stop widening, prioritize coverage, or preserve a specific candidate family.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](cli.md) · [Troubleshooting](../operations/troubleshooting.md)
