# Execution and Population Primitives

These primitives are building blocks for generated workflows. They are not user-visible mandatory workflows.

## `partition`

Maps independent units to isolated workers. Requires a unit key, scope, output schema, and verification policy.

## `sample`

Generates independent candidates or hypotheses. Variation may come from model family, seed, context slice, persona, constraints, or strategy prompt.

## `score`

Runs an executable or model-based evaluator and produces normalized metrics plus evidence.

## `select`

Chooses survivors using threshold, top-k, Pareto frontier, diversity-aware selection, or successive halving.

## `reduce`

Deduplicates and summarizes bounded groups. Reduction is hierarchical when result count exceeds the configured fan-in.

## `falsify`

Turns hypotheses into predicted observations and independent experiments. A hypothesis survives only when falsification attempts fail for evidential reasons, not because workers agree with it.

## `verify`

Runs one or more narrow gates against an artifact and preserved intent.

## `repair`

Delegates accepted fixable findings to an isolated writer, then reruns the originating gate. Repair attempts are bounded.

## `pause_for_decision`

Creates a focused user decision containing alternatives, consequences, evidence, and the default safe action.
