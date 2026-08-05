# System Overview

## Architecture

```text
┌─────────────────────────────────────────────────────────────────────┐
│ User / TUI                                                         │
│ conversation · job list · approvals · steering · artifacts         │
└──────────────────────────────┬──────────────────────────────────────┘
                               │
┌──────────────────────────────▼──────────────────────────────────────┐
│ Fast coordinator                                                   │
│ intent capture · grounding · WorkPacket · topology choice          │
│ user decisions · synthesis                                         │
└───────┬──────────────────────┬───────────────────────┬──────────────┘
        │                      │                       │
┌───────▼────────┐   ┌─────────▼─────────┐   ┌────────▼──────────────┐
│ Project registry│   │ Durable job store │   │ Provider/model policy │
│ paths · commands│   │ events · artifacts│   │ native adapters       │
└───────┬────────┘   └─────────┬─────────┘   └────────┬──────────────┘
        │                      │                       │
        └──────────────────────▼───────────────────────┘
                               │
┌──────────────────────────────▼──────────────────────────────────────┐
│ Existing Grok workflow runtime                                     │
│ parallel agents · budgets · worktrees · journal · pause/cancel     │
└────┬───────────────┬────────────────┬─────────────────┬─────────────┘
     │               │                │                 │
  explorers       planners         workers          verifiers
     │               │                │                 │
     └───────────────┴───────┬────────┴─────────────────┘
                             │
┌────────────────────────────▼────────────────────────────────────────┐
│ Integration and gates                                               │
│ deterministic checks · findings · repair · human escalation        │
└────────────────────────────┬────────────────────────────────────────┘
                             │
┌────────────────────────────▼────────────────────────────────────────┐
│ Ship report + lifecycle events                                      │
│ Herdr visibility · concise user result · durable evidence           │
└─────────────────────────────────────────────────────────────────────┘
```

## Component boundaries

### Coordinator

The coordinator interprets the user's objective, grounds itself, creates the `WorkPacket`, selects an initial topology and population policy, handles human decisions, and synthesizes the result. It should remain fast and relatively context-clean.

### Project registry

The registry maps stable project names to paths, default branches, test commands, risk policy, and optional UI launch definitions. Jobs reference project IDs rather than relying on the shell's current directory.

### Job service

The job service owns durable state. It records append-only events, materialized job status, artifact metadata, budget usage, and recovery information. Workflow execution is one activity within a job, not the job itself.

### Workflow adapter

This layer compiles a task-specific execution plan into the existing Rhai workflow API. It should extend, not bypass, workflow budgets, isolation, journal replay, output schemas, and cancellation.

### Provider adapters

Provider adapters preserve native semantics. The scheduler asks for capabilities and cost metadata but does not force every provider through the least-common-denominator behavior.

### Gate engine

The gate engine normalizes deterministic and model-based findings into explicit actions: pass, auto-fix, ask user, no-op, or fail. Repair is performed by a separate writer and the same gate is rerun.

### Population controller

The controller chooses initial width, rolling concurrency, widening, and stopping from task structure and observed yield. It never interprets raw agent prose when a typed metric or evaluator result is available.
## Related normative documents

- [Prompt, toolset, and delegation policy](prompt-tool-and-delegation-policy.md)
- [Failure modes and control responses](failure-modes.md)
- [Architecture and delivery traceability](../05-delivery/traceability.md)

