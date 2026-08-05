---
id: ADR-0004
title: "Use execution primitives instead of pstack workflow ports"
status: accepted
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "workflow and prompt strategy"
validation_due: "on upstream equivalence, material maintenance burden, or contrary measured evidence"
---

# ADR-0004: Use execution primitives instead of pstack workflow ports


## Context

Pstack contains strong prompts and principles, but its named workflows do not align cleanly with a lean native coordinator.

## Decision

Adapt selected prompts, rubrics, and principles. Implement partition, sample, reduce, verify, repair, falsify, and pause primitives instead of importing workflow families.

## Consequences

Less prompt ceremony; useful pstack ideas remain available as optional prompt material.

## Revisit when

New measured evidence invalidates the assumptions above, upstream adds an equivalent capability, or the decision creates material operational burden. Reversal requires a new ADR rather than editing history.
