---
id: ADR-0012
title: "Use Herdr only as a visibility surface"
status: accepted
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "Herdr integration"
validation_due: "on upstream equivalence, material maintenance burden, or contrary measured evidence"
---

# ADR-0012: Use Herdr only as a visibility surface


## Context

The user requires Herdr for terminal organization but does not want another orchestrator or source of truth.

## Decision

Emit lifecycle events and status for Herdr. Job correctness and scheduling remain entirely in Croc.

## Consequences

Herdr can evolve independently and be absent without affecting work.

## Revisit when

New measured evidence invalidates the assumptions above, upstream adds an equivalent capability, or the decision creates material operational burden. Reversal requires a new ADR rather than editing history.
