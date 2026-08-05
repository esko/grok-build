# Observability and Economics

## What to measure

### Outcome

- acceptance criteria passed;
- deterministic tests and held-out evaluations;
- human acceptance or correction;
- unresolved risk.

### Efficiency

- latency to first useful result;
- wall-clock completion;
- tokens and cost by role/model/provider;
- cache hit/miss where reported;
- agent attempts and repair loops;
- reducer overhead;
- useful yield per worker.

### Coordination health

- duplicate findings and duplicate work;
- conflict count and hotspot concentration;
- package/file proliferation;
- abandoned units;
- integration rejection;
- contradictory design decisions;
- fan-in size at each reduction layer.

### Harness health

- tool-call error classes by tool and model;
- unknown errors;
- provider protocol failures;
- resume/replay errors;
- artifact schema failures;
- stale or invalid worktree state.

## Do not optimize vanity metrics

Commits, lines of code, raw agent count, total tokens, and number of findings are activity metrics. They may diagnose a run but never define success.

## Useful-yield examples

```text
coverage_yield = newly verified units / marginal worker cost
finding_yield  = new accepted nonduplicate findings / marginal verifier cost
search_yield   = score improvement / marginal candidate cost
```

Widening policies should use these measures after a pilot wave.
