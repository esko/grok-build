---
id: ADR-0010
title: "Scale populations by marginal verified yield"
status: experimental
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "population control"
validation_due: "after two calibrated fixture cycles and before promotion to preview"
---

# ADR-0010: Scale populations by marginal verified yield


## Context

Cheap high-concurrency models make large populations affordable, but optimal width depends on task structure and evaluator strength.

## Decision

Start with pilot waves and widen or stop from unique accepted yield, score improvement, contention, budgets, and reducer capacity.

## Consequences

No fixed default swarm size; controller decisions require telemetry and deterministic policy tests.

## Revisit when

New measured evidence invalidates the assumptions above, upstream adds an equivalent capability, or the decision creates material operational burden. Reversal requires a new ADR rather than editing history.
