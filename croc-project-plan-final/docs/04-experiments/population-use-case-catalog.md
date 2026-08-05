# Elastic Population Use-Case Catalog

The useful population size is an output of the task. These use cases describe shapes with different scaling signals; they are not fixed workflows and do not imply a default worker count.

## Repository intelligence

Partition by package, subsystem, entry point, public API, platform branch, test area, or dependency. Explorers return typed maps with evidence pointers. Measure relevant-file recall, unnecessary reads, contradictions, coordinator tokens, and downstream usefulness.

Best when the repository has natural boundaries. Stop when new explorers repeat known structure or the unresolved question requires architectural judgment rather than more search.

## Migration factory

A strong planner defines one transformation, invariants, forbidden changes, examples, and verification commands. Cheap workers apply it to isolated call-site groups, packages, services, or platform targets. Deterministic checks filter units before neutral integration.

Measure verified units per cost, duplicate edits, integration failures, escalation rate, and cross-scope changes. This is a high-value use because planning cost is amortized across many mechanical units.

## Hypothesis generation and falsification

Generate diverse root-cause hypotheses with predicted observations and experiments. Cluster duplicates, select hypotheses with distinct predictions, and assign later workers to falsify them. A judge accepts only explanations supported by reproducible evidence.

Useful for intermittent bugs, races, memory leaks, CI-only failures, performance regressions, protocol inconsistencies, and security investigations.

## Test-gap and adversarial-case generation

Partition by module, state transition, input boundary, error path, platform, trust boundary, or serialization format. Workers return executable tests, fuzz seeds, properties, or reproduction scripts rather than prose-only suggestions. Deterministic execution decides which survive.

Track mutation or property coverage where available, unique defects found, invalid-test rate, runtime cost, and overlap—not line coverage alone.

## Candidate and evolutionary search

Generate diverse algorithms, kernels, query plans, prompts, tool descriptions, schedulers, compression policies, or isolated implementations. Execute each candidate against an objective evaluator, retain survivors, mutate or recombine promising families, and stop on score plateau or exhausted diversity.

Scale aggressively only when checking is cheaper and more reliable than discovering. Use stronger models sparingly for mutation proposals or final tradeoff interpretation.

## Review ensemble

Assign narrow lenses such as correctness, concurrency, security, resource lifecycle, compatibility, test sufficiency, performance, documentation/intent consistency, and user-impact risk. Decorrelate model family and context. Require evidence and deduplicate before repair.

Scale with risk and disagreement, not diff size alone. A small authentication change may justify more independent review than a large generated file.

## Security surface sweep

Partition by endpoint, trust boundary, input source, privilege transition, dependency, file format, unsafe operation, or secret flow. Every finding must include a concrete path, violated invariant, evidence, and reproduction attempt. Unsupported concerns remain hypotheses.

Use sandboxed adversarial testing and never let the review population share production credentials.

## Performance profiling and optimization

Partition by benchmark, hot path, workload, target architecture, or candidate optimization family. Workers produce measurements and patches in isolated branches. A machine score selects survivors and catches regressions.

Keep benchmark noise, warm-up, hardware identity, and confidence intervals in the evaluator artifact. Do not accept model-estimated speedups.

## UI design exploration

Give independent concept workers the same product brief but different structural theses: information architecture, density, navigation, responsive behavior, accessibility, expert/novice balance, offline/error behavior, or internationalization. Each candidate lives in its own prototype or worktree and returns screenshots, rationale, rejected alternatives, and task traces.

A judge compares concrete user tasks and constraints. Synthesis must preserve one coherent interaction model rather than mechanically grafting incompatible ideas.

## GUI chaos and exploratory testing

Use computer-use workers with varied personas, goals, devices, viewport sizes, network conditions, and action policies. Separate navigation from anomaly verification. Abstract functional UI state to reduce repeated exploration and preserve exact traces for reproducibility.

Measure unique reproducible failure signatures, invariant violations, state-transition coverage, and human-confirmed UX gaps. Pure random clicking is a baseline, not the target design.

## Cross-project compatibility matrix

Partition by producer/consumer version, service combination, feature flag, schema revision, browser, operating system, or deployment topology. Each worker exercises one matrix cell and returns a compatibility result with logs and environment identity.

Useful for APIs, protocols, migrations, SDKs, storage formats, and staged rollouts. Population width is bounded by natural cells and environment capacity.

## Backlog triage and reproducibility

Assign workers to independently reproduce issues or inspect coherent backlog slices. They classify duplicate, obsolete, reproducible, blocked, safe-mechanical, architecture-dependent, or product-decision-required work. A reducer produces an executable frontier rather than immediately implementing every issue.

## Tool and harness self-improvement

Generate variants of tool descriptions, role prompts, compaction summaries, routing policies, repair instructions, or UI-test strategies. Evaluate variants on a fixed held-out suite. Keep only improvements that generalize and do not increase failure surface.

This is where pstack-derived prompt material should be tested: as small, attributable fragments with measured effects, not imported wholesale.

## Synthetic evaluation generation

Workers create adversarial issue descriptions, repository fixtures, tool-use edge cases, failure-injection scenarios, cache/compaction regressions, and handoff challenges. Other agents attempt them; deterministic checks or independent judges select useful cases for the permanent eval suite.

## Documentation and API consistency

Partition by public symbol, command, configuration section, event schema, or example. Workers compare implementation, generated help, docs, tests, and migration notes. Findings are accepted only with concrete mismatch evidence.

## Population selection questions

Before widening, the coordinator asks:

1. Is there a natural partition or genuinely diverse search direction?
2. Can outputs be isolated?
3. Is there a reliable evaluator or evidence contract?
4. Is the remaining work parallel rather than sequential?
5. Can reducers consume the expected result volume?
6. Is marginal accepted yield still positive?
7. Is integration conflict below policy thresholds?
8. Would a stronger single decision resolve the uncertainty more cheaply?

The population may be 1, 6, 24, 96, 1,024, or another number. Provider and runtime ceilings are safety limits, not targets.
