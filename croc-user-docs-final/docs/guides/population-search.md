# Performance and Population Search

Population search is useful when many candidates can be generated independently and an evaluator can score them cheaply and reliably.

## Good targets

- algorithm and data-structure choices;
- GPU or CPU kernels;
- SQL queries and indexes;
- parsers and serializers;
- build and scheduling policies;
- compression and caching strategies;
- prompts and tool descriptions;
- fuzzing inputs and test minimization.

## Request

> Optimize this parser for throughput without changing behavior. Use the benchmark and full compatibility suite as the evaluator. Explore diverse approaches, keep the Pareto frontier for speed and code complexity, and stop after three generations without meaningful improvement.

## Search loop

```text
generate diverse candidates
  → execute and score
  → reject invalid candidates
  → select diverse survivors
  → mutate, combine, or deepen
  → stop on plateau or budget
```

## Important constraint

Do not use population search when quality cannot be evaluated more reliably than the candidates can argue for themselves. In that case, small design exploration plus strong human or model judgment is safer.
## Before increasing width

Calibrate the evaluator, run a small pilot, inspect valid unique yield, and confirm evaluator, reducer, and integration capacity. See [Evaluator authoring](evaluator-authoring.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
