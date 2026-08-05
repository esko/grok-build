# Elastic Populations

Elastic populations let Croc use cheap inference horizontally without requiring you to choose a swarm size.

## The count is an output

The useful population might be 1, 6, 24, 96, or 1,024. It depends on:

- number of independent units;
- uncertainty and diversity of the search space;
- strength and cost of the evaluator;
- write contention and sequential dependencies;
- provider concurrency and budget;
- marginal novelty from additional workers.

## Population shapes

- **Partitioned coverage:** one worker per independent unit.
- **Population search:** many candidates compete against a score.
- **Hypothesis/falsification:** generate distinct causes, then try to disprove them.
- **Verification ensemble:** narrow independent review lenses.
- **UI exploration:** alternative concepts, personas, and responsive structures.
- **GUI chaos:** varied interaction policies seek surprising states and defects.

## Progressive widening

Croc usually starts with a pilot wave. It widens only while accepted new results, score improvement, or coverage justify the cost. It stops on completion, duplication, score plateau, conflict pressure, evaluator saturation, or budget.

## Bounded fan-in

Large populations are reduced in a tree. The coordinator sees accepted evidence, contradictions, and gaps—not hundreds of raw transcripts.

## Control

```console
croc job start --max-agents 64 --max-concurrency 16 --max-cost 3.00 "..."
croc job show <job> --population
croc job steer <job> "Stop widening after the current wave."
```
## Prerequisites for widening

Automatic widening requires a calibrated evaluator, resource capacity, bounded fan-in, and a stopping rule. Provider concurrency alone is not a reason to create workers. See [Evaluator authoring](../guides/evaluator-authoring.md) and [Resource scheduling](../operations/resource-scheduling.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
