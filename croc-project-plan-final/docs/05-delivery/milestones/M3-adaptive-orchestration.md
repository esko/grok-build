# Milestone 3 — Adaptive Orchestration and Gates


## Goal

Replace manual orchestration recipes with task-specific execution generated from small primitives.

## Deliverables

- `WorkPacket` and intent amendments;
- workflow agent project/`cwd` targeting;
- adaptive versus program-mode selector;
- partition/sample/reduce/verify/repair/pause primitives;
- typed findings and gate outcomes;
- read-only reviewer and separate bounded repair worker;
- risk-based approval policy.

## Exit criteria

Small tasks avoid unnecessary phases, while an ambiguous cross-module fixture adds grounding/planning/review only where justified. Failed tests and accepted review findings repair within bounds or produce a focused user decision.
