---
id: ADR-0013
title: "Add UI exploration and GUI chaos as optional capabilities"
status: experimental
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "UI and GUI experimentation"
validation_due: "after two calibrated fixture cycles and before promotion to preview"
---

# ADR-0013: Add UI exploration and GUI chaos as optional capabilities


## Context

Design alternatives and exploratory interaction testing are naturally parallel, but they need isolated artifacts, state abstraction, independent verification, and sandbox safety.

## Decision

Provide optional population shapes for UI concepts and GUI chaos testing. Do not force them into ordinary coding jobs.

## Consequences

Broadens product verification; requires computer-use environment definitions and media artifacts.

## Revisit when

New measured evidence invalidates the assumptions above, upstream adds an equivalent capability, or the decision creates material operational burden. Reversal requires a new ADR rather than editing history.
