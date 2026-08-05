---
id: ADR-0007
title: "Use upstream hashline as preferred editing path"
status: accepted
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "editing tools"
validation_due: "on upstream equivalence, material maintenance burden, or contrary measured evidence"
---

# ADR-0007: Use upstream hashline as preferred editing path


## Context

Upstream already implements atomic hash-anchored read/edit/grep operations in Rust.

## Decision

Enable and benchmark hashline before adding another edit mechanism. Allow provider-specific alternatives only when measured compatibility requires them.

## Consequences

Avoids redundant Fast Apply or custom patch protocols; model-specific behavior remains configurable.

## Revisit when

New measured evidence invalidates the assumptions above, upstream adds an equivalent capability, or the decision creates material operational burden. Reversal requires a new ADR rather than editing history.
