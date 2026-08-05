# Observability and Cost Control

## Job status

```console
croc job show <job>
croc job show <job> --events
croc job show <job> --population
croc job show <job> --frontier
```

The status view separates outcome, execution, gates, population, budget, and harness health.

## Important metrics

- accepted criteria and held-out test results;
- cost and tokens by model and role;
- cache usage where providers report it;
- useful unique yield per wave;
- duplicate result rate;
- conflicts and integration rejection;
- tool and provider errors;
- repair attempts;
- architecture hotspots.

## Set limits

```console
croc job start --max-cost 5 --max-duration 2h --max-agents 128 --max-concurrency 24 "..."
```

Limits are hard ceilings. The coordinator may use less. Agent budget counts total calls, while concurrency limits simultaneous work.

## Why commits are not progress

A high commit rate can indicate productive partitioning or catastrophic churn. Croc reports conflicts, duplicate work, file hotspots, code growth, and verification so you can tell the difference.

## Provider pricing

Provider prices and limits are discovered or configured as live metadata. Do not rely on documentation examples as permanent prices. Use `croc models list --pricing` and provider dashboards for current values.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](troubleshooting.md)
