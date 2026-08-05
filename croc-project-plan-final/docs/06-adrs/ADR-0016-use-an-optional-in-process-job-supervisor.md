---
id: ADR-0016
title: "Use an Optional In-Process Job Supervisor"
status: proposed
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "process ownership"
validation_due: "before implementation is enabled by default"
---

# ADR-0016: Use an Optional In-Process Job Supervisor


## Context

Persistence did not define continuation or ownership.

## Decision

The same binary supports foreground and optional detached modes using leases, epochs, heartbeats, and reconciliation.

## Alternatives considered

Always-stop is too limiting; mandatory daemon conflicts with the lean goal; multiple schedulers are unsafe.

## Consequences

The implementation, recovery tests, user documentation, and telemetry must make this behavior observable and reversible where possible.
