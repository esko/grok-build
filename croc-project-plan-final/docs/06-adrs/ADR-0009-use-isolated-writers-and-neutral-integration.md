---
id: ADR-0009
title: "Use isolated writers and neutral integration"
status: accepted
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "workspace ownership"
validation_due: "on upstream equivalence, material maintenance burden, or contrary measured evidence"
---

# ADR-0009: Use isolated writers and neutral integration


## Context

Workers resolving unfamiliar collisions produce overwrites, abandonment, and context pollution.

## Decision

One writer owns each mutable workspace. A neutral integration worker resolves cross-unit conflicts with intent and verification context.

## Consequences

More integration infrastructure; much lower collision ambiguity.

## Revisit when

New measured evidence invalidates the assumptions above, upstream adds an equivalent capability, or the decision creates material operational burden. Reversal requires a new ADR rather than editing history.
