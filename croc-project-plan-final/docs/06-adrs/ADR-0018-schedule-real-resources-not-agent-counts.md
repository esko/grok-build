---
id: ADR-0018
title: "Schedule Real Resources, Not Agent Counts"
status: experimental
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "resource scheduling"
validation_due: "after two calibrated fixture cycles and before promotion to preview"
---

# ADR-0018: Schedule Real Resources, Not Agent Counts


## Context

Provider concurrency can exceed local execution capacity.

## Decision

Use typed resource leases, pools, backpressure, and cleanup reconciliation.

## Alternatives considered

A fixed concurrency number cannot distinguish reads, builds, and browsers; relying on OS failure is not scheduling.

## Consequences

The implementation, recovery tests, user documentation, and telemetry must make this behavior observable and reversible where possible.
