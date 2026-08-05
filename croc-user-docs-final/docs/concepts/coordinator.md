# The Coordinator

The coordinator is the only agent you normally talk to. It is optimized for responsiveness, grounding, delegation, decisions, and synthesis rather than doing every implementation step itself.

## Responsibilities

- capture objective, constraints, exclusions, and approvals;
- inspect enough repository context to form a grounded work packet;
- decide whether planning should remain local or be delegated;
- select projects, models, tools, budgets, and initial population shape;
- monitor evidence, contradictions, retries, and cost;
- ask focused questions only when human judgment is genuinely required;
- produce the final report.

## What it delegates

Deep code exploration, file changes, builds, tests, UI interaction, broad research, independent review, and repair normally go to workers with role-specific tools and compact context.

## Why a fast model works

Most coordinator turns are routing and state-management decisions. Expensive models are called at the few points where additional intelligence changes architecture or resolves ambiguous evidence. This keeps the conversation quick while preserving access to stronger judgment.

## Talking to it

Describe outcomes and constraints rather than agent roles:

> Migrate the API and web client to the new pagination contract. Preserve backward compatibility for one release, do not touch the mobile client, and show me the rollout plan before merging.

You do not need to say “spawn five agents,” “use the architecture workflow,” or “run a reviewer.” You may set budgets or request explicit experiments when those are part of your goal.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
