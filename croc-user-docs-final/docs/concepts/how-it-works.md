# How Croc Works

A Croc request passes through a series of logical responsibilities, but the coordinator does not turn each responsibility into a mandatory phase.

## 1. Intent capture

The coordinator records the observable objective, acceptance criteria, constraints, explicit exclusions, risk boundaries, and approval policy. This becomes a versioned intent artifact. A later steering instruction amends it rather than silently rewriting history.

## 2. Grounding

The coordinator reads enough repository and project state to know which codebases, interfaces, tests, commands, and trust boundaries matter. Deep repository mapping is delegated to explorers. Their full searches remain as artifacts; the coordinator receives compact subsystem maps with source pointers.

## 3. Work packet

Grounding produces a work packet containing pinned project revisions, verification methods, risk, execution hints, and budgets. The runtime derives smaller unit briefs from it so a worker does not carry unrelated project context.

## 4. Topology choice

The coordinator selects the smallest initial topology:

- one worker for a local, reversible change;
- explorers plus a planner when the architecture is unclear;
- partitioned workers for independent units;
- candidate search when an evaluator can score alternatives;
- hypothesis/falsification when the cause is uncertain;
- narrow review lenses when risk is high;
- UI or GUI exploration when the product surface itself needs evidence.

## 5. Isolated execution

Writable workers receive distinct worktrees or artifact directories. Read-only workers can share repository state. Each attempt records provider, model, prompt digest, tools, duration, usage, output schema, and artifact references.

## 6. Reduction and integration

Large populations report through bounded reducers. Integration is performed by a neutral worker with the original intent, relevant decisions, conflicting changes, and verification commands. Ordinary leaf workers are not expected to absorb unrelated context and resolve collisions.

## 7. Gates and repair

Deterministic checks and read-only reviewers produce typed findings. Objective findings within policy go to a separate repair worker. The same gate reruns. Product ambiguity or high-risk uncertainty becomes a focused approval request.

## 8. Completion

The coordinator produces one ship report describing behavior changes, verification, cost, risk, automatic repairs, unresolved uncertainty, and recommended next action. All underlying evidence remains inspectable as artifacts.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
