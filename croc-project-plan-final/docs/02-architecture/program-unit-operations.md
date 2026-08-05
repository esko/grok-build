# Program Job Unit Operations

Program jobs expose a durable frontier of independently inspectable units rather than hiding a large workflow behind one status line.

## Unit record

A unit has ID, project, objective, criteria, constraints, exclusions, dependencies, priority, criticality, capabilities, resource request, writable scope, lease/epoch, attempts, state, candidate, verification, integration, retry, escalation, and approval policy.

## States

```text
blocked → queued → leased → running → verifying → completed
completed → integration_queued → integrated → delivered
```

`awaiting_user`, `failed`, `skipped`, and `invalidated` are side states. Completed does not imply integrated.

## Operations

Users can list/filter units, inspect dependency evidence, change priority, pause a unit/subtree, retry with escalation, skip with rationale, invalidate downstream work after an intent change, request integration or partial delivery, and ask the coordinator to split/combine units. Every operation appends an event and preserves prior attempts.

## Scheduling and partial delivery

The scheduler prioritizes ready critical-path work while reserving evaluator, reducer, and integration capacity. A coherent subset may ship only when it is an explicit deliverable, dependencies close, gates pass, omitted units are recorded, and policy/user authorizes partial delivery.

## Replanning and stuck detection

A new premise creates a new frontier version; historical briefs are not edited in place. The supervisor detects starvation, dependency cycles, provider failure, integration growth, hotspots, repeated nonconvergent repair, evaluator failure, and resource saturation, then applies deterministic remediation, bounded escalation, or a focused user question.
