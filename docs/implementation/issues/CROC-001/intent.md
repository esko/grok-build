# CROC-001 intent — Inventory upstream capabilities

Status: completed

Intent version: 2

Updated: 2026-08-05

## Objective

Establish a source-linked, reproducible inventory of the pinned upstream Grok Build fork point so later Croc work extends proven seams rather than duplicating existing primitives.

## Acceptance criteria

- Record the exact upstream commit, workspace topology, composition root, and build prerequisites.
- Link every claimed capability or gap to a source path, deterministic probe, or focused upstream test.
- Inventory the built-in orchestrator, workflow limits, agent spawning, worktree isolation, UUID/job identifiers, JSONL/locking and atomic writes, cancellation/pause, providers, compaction, telemetry, and hashline/toolset behavior relevant to C1.
- Record the tool/workflow manifest in machine-readable form.
- Preserve an upstream-compatible baseline and identify rollback as removal of documentation and fixtures only.

## Constraints

- The fork point remains `ed6d543643628663873c5de28298e022ed634238`.
- `upstream` is the only remote; no external mutation is allowed.
- Evidence must come from this pinned checkout, not future-state documentation.
- No runtime behavior, provider transplant, dependency, or orchestration feature is added in this issue.

## Explicit exclusions

- No Croc runtime implementation.
- No Open Grok donor code.
- No provider login or paid/live model call.
- No claim that future user documentation is currently implemented.

## Decisions

- Use the existing composition-root package and shell/workflow crates as the primary seams unless the inventory disproves their suitability.
- Treat a failed Bubblewrap namespace probe as an environment capability limitation, not a product-code defect.
- Distinguish static fan-out validation (1,024 items) from live host concurrency (16 agents), and treat `max_output_tokens` as a deprecated ignored compatibility field.

## Open product questions

None. Discovered architectural expansion requires an ADR and is outside this issue.

## Verification

- Validate the pinned commit and remote set.
- Build or check the smallest relevant upstream composition-root target.
- Run focused existing tests for workflow, worktree, hashline/tools, cancellation, and other inventory claims where locally deterministic.
- Validate that every manifest source path exists and that the machine-readable inventory parses.
