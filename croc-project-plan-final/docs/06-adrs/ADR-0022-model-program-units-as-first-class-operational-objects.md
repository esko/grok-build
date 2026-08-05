---
id: ADR-0022
title: "Model Program Units as First-Class Operational Objects"
status: proposed
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "program operations"
validation_due: "before implementation is enabled by default"
---

# ADR-0022: Model Program Units as First-Class Operational Objects


## Context

Long programs need unit-level control and recovery.

## Decision

Units are durable records with dependencies, leases, attempts, evidence, integration, and operations.

## Alternatives considered

Ephemeral calls are unsteerable; exposing raw workflow internals is too low-level.

## Consequences

The implementation, recovery tests, user documentation, and telemetry must make this behavior observable and reversible where possible.
