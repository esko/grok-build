---
id: ADR-0005
title: "Keep core orchestration in-process Rust"
status: accepted
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "runtime boundary"
validation_due: "on upstream equivalence, material maintenance burden, or contrary measured evidence"
---

# ADR-0005: Keep core orchestration in-process Rust


## Context

External daemons and gateways add deployment, reliability, and state-authority problems.

## Decision

Project registry, job store, routing, population control, gates, and telemetry live in the Croc process. Optional providers and CLI adapters may use direct HTTP or subprocesses.

## Consequences

Simpler operation; Rust implementation cost is accepted for durable core behavior.

## Revisit when

New measured evidence invalidates the assumptions above, upstream adds an equivalent capability, or the decision creates material operational burden. Reversal requires a new ADR rather than editing history.
