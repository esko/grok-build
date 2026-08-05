# Debugging Difficult Failures

For intermittent or unclear failures, ask for hypotheses with falsifiable predictions rather than many agents proposing fixes immediately.

## Example

> Diagnose the wake-from-suspend crash. Generate distinct hypotheses across driver state, power sequencing, stale handles, and timing. For each hypothesis, state a predicted observation and run the cheapest falsification experiment. Do not patch until one cause has evidence.

## Typical topology

```text
parallel hypothesis wave
  → deduplicate and rank distinct predictions
  → falsification workers
  → root-cause judgment
  → focused patch
  → regression reproduction and test
```

## Evidence

Useful artifacts include logs, traces, minimized reproductions, state snapshots, bisect results, and negative experiments. Agreement without independent evidence is weak.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
