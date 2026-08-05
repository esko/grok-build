---
id: ADR-0006
title: "Preserve provider-native behavior"
status: accepted
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "provider integration"
validation_due: "on upstream equivalence, material maintenance burden, or contrary measured evidence"
---

# ADR-0006: Preserve provider-native behavior


## Context

Least-common-denominator gateways often lose cache, reasoning, compaction, session, and usage semantics.

## Decision

Implement direct provider adapters and expose capabilities to orchestration. Do not require LiteLLM.

## Consequences

More adapter-specific tests; better reliability and economics.

## Revisit when

New measured evidence invalidates the assumptions above, upstream adds an equivalent capability, or the decision creates material operational burden. Reversal requires a new ADR rather than editing history.
