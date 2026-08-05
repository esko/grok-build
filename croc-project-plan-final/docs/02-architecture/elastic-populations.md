# Elastic Agent Populations

## Definition

An elastic population is a set of independent or hierarchically reduced trajectories whose width is chosen from the task and adjusted using observed value. It is not a fixed-size team and does not imply agent-to-agent chat.

## Supported population shapes

### Partitioned coverage

One worker per genuinely independent unit: crate, endpoint, migration slice, dependency, user flow, platform, or test domain.

### Population search

Many candidates compete against an executable evaluator. Survivors are selected, mutated, combined, or deepened.

### Hypothesis and falsification

One wave proposes distinct causal hypotheses with predictions. Later workers attempt to disprove the strongest candidates.

### Verification ensemble

Independent narrow reviewers inspect an artifact through different lenses, contexts, or model families.

### UI exploration

Independent workers explore product concepts, responsive layouts, accessibility treatments, personas, or alternative interaction structures. Results are compared against a shared brief and observable tasks.

### GUI chaos exploration

Workers operate a running application under varied action policies and user personas. They seek surprising states, dead ends, ambiguous feedback, destructive-action hazards, accessibility failures, and broken invariants.

## Population is not coordination group size

A job may use 1,024 workers while keeping each decision group small. Leaves should report to shard reducers; reducers report contradictions and accepted evidence to a lead. The coordinator receives a compact synthesis.

## Progressive widening

Start with a pilot wave. Widen when:

- the decomposition produced distinct useful outputs;
- verification can distinguish candidates;
- unique verified yield remains high;
- integration contention remains below threshold;
- cost and time budgets permit another wave.

Stop when:

- coverage is complete;
- the score plateaus;
- new findings are duplicates;
- most candidates fail validation for the same reason;
- the evaluator or reducer becomes the bottleneck;
- remaining uncertainty requires a stronger judgment rather than more sampling.

## Failure containment

- one writer per isolated workspace;
- no all-to-all communication;
- immutable briefs within a wave;
- bounded output schemas;
- per-unit leases and idempotent completion;
- neutral integration and conflict resolution;
- architecture hotspot detection;
- hard global and per-provider budgets.
## Use-case selection

See the [population use-case catalog](../04-experiments/population-use-case-catalog.md) for repository mapping, migrations, falsification, test generation, candidate search, review, security, UI exploration, GUI chaos, compatibility matrices, and harness self-improvement.

