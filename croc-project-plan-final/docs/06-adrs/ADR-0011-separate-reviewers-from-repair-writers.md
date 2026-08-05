---
id: ADR-0011
title: "Separate reviewers from repair writers"
status: accepted
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "review and repair"
validation_due: "on upstream equivalence, material maintenance burden, or contrary measured evidence"
---

# ADR-0011: Separate reviewers from repair writers


## Context

Reviewers that edit while judging obscure findings and can bypass the original gate.

## Decision

Review is read-only. Accepted auto-fix findings go to a separate bounded repair worker and the same gate reruns.

## Consequences

Clear audit trail and reduced self-approval; additional model call for repairs.

## Revisit when

New measured evidence invalidates the assumptions above, upstream adds an equivalent capability, or the decision creates material operational burden. Reversal requires a new ADR rather than editing history.
