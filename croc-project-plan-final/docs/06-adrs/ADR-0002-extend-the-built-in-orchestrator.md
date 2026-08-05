---
id: ADR-0002
title: "Extend the built-in orchestrator"
status: accepted
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "coordinator architecture"
validation_due: "on upstream equivalence, material maintenance burden, or contrary measured evidence"
---

# ADR-0002: Extend the built-in orchestrator


## Context

Upstream already includes an orchestrator profile, subagents, tools, and workflow execution.

## Decision

Add coordinator tools, persistence, and policy around the existing orchestrator rather than building a separate coordinator runtime.

## Consequences

Less duplication and prompt divergence; upstream changes may require careful rebases.

## Revisit when

New measured evidence invalidates the assumptions above, upstream adds an equivalent capability, or the decision creates material operational burden. Reversal requires a new ADR rather than editing history.
