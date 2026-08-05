# Adaptive Orchestration

## Why not six workflow families

Named workflows such as `architect`, `interrogate`, `figure-out`, or `verify-product` contain valuable prompts and principles, but making them first-class execution families creates classification pressure. The coordinator begins fitting requests to procedures rather than constructing the smallest useful procedure from the task.

The fork therefore exposes **operations**, not compulsory recipes.

## Stable lifecycle

Every job preserves four logical responsibilities:

1. Understand enough to act safely.
2. Act on owned artifacts.
3. Verify against preserved intent.
4. Finish, repair, escalate, or widen.

These responsibilities may collapse into one worker for a trivial task. They do not imply four phases or four model calls.

## Execution modes

### Adaptive job

Used by default. The coordinator can add or remove planning, exploration, implementation, review, UI testing, and repair nodes as evidence warrants.

### Program job

Used when the work requires a durable unit frontier, rolling workers, multiple repositories, restart recovery, or many independently landable units. It uses the same primitives but adds a durable queue and integration discipline.

## Dynamic topology examples

```text
Small fix:
  worker → test → report

Ambiguous subsystem change:
  parallel explorers → planner → worker → test + reviewer → report

Large migration:
  planner → partition → rolling isolated workers → shard integration
          → deterministic verification → repair → final review

Performance search:
  generate population → benchmark → select → mutate/deepen → stop on plateau

UI exploration:
  shared product brief → independent concept/persona branches
                       → visual/interaction evaluators → synthesis → prototype
```

## Coordinator discretion

The coordinator may plan directly when the change is local, reversible, patterned, and low risk. It delegates planning when boundaries are cross-cutting, the decision is durable, multiple whole-shape designs are plausible, or the system's shared state/concurrency model is involved.

## Guardrail placement

Place guardrails at boundaries where they remain useful across tasks:

- mutable ownership;
- event and artifact schemas;
- cost and time budgets;
- approval policy;
- verifier contracts;
- retry bounds;
- persisted-state compatibility;
- provider protocol requirements.

Do not encode every best practice as mandatory prompt text.
## Delegation boundary

The generated topology must obey the [prompt, toolset, and delegation policy](prompt-tool-and-delegation-policy.md): shallow inherited delegation, one owner per shared design boundary, role-specific tools, and compact artifact handoffs.

