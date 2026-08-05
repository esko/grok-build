---
id: ADR-0008
title: "Persist jobs with append-only local events"
status: proposed
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "durable storage"
validation_due: "before implementation is enabled by default"
---

# ADR-0008: Persist jobs with append-only local events


## Context

Workflow journals alone do not provide complete durable job identity, steering, artifacts, and restart recovery.

## Decision

Store append-only job events plus rebuildable materialized state and typed artifacts under a local job directory.

## Consequences

Auditable and dependency-free; migration and corruption handling become product responsibilities.

## Revisit when

New measured evidence invalidates the assumptions above, upstream adds an equivalent capability, or the decision creates material operational burden. Reversal requires a new ADR rather than editing history.
