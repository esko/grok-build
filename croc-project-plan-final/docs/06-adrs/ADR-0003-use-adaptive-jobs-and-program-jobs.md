---
id: ADR-0003
title: "Use adaptive jobs and program jobs"
status: accepted
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "execution modes"
validation_due: "on upstream equivalence, material maintenance burden, or contrary measured evidence"
---

# ADR-0003: Use adaptive jobs and program jobs


## Context

A catalog of fixed workflow families can force tasks into unnecessary procedures, while long-running work still needs durable queue semantics.

## Decision

Expose two execution modes: adaptive by default and program for durable multi-unit work. Other behaviors are composable operations.

## Consequences

The coordinator has discretion; topology decisions must be observable and testable.

## Revisit when

New measured evidence invalidates the assumptions above, upstream adds an equivalent capability, or the decision creates material operational burden. Reversal requires a new ADR rather than editing history.
