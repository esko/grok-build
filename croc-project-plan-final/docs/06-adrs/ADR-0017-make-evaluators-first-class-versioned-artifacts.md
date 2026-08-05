---
id: ADR-0017
title: "Make Evaluators First-Class Versioned Artifacts"
status: experimental
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "evaluation and selection"
validation_due: "after two calibrated fixture cycles and before promotion to preview"
---

# ADR-0017: Make Evaluators First-Class Versioned Artifacts


## Context

Populations need reliable selection and failure semantics.

## Decision

Evaluators have schemas, versions, calibration, trust, resources, raw evidence, and fixed selection protocols.

## Alternatives considered

Improvised commands are irreproducible; deterministic-only is too narrow; one model judge is correlated.

## Consequences

The implementation, recovery tests, user documentation, and telemetry must make this behavior observable and reversible where possible.
