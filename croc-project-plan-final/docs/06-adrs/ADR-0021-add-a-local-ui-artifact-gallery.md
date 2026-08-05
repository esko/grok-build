---
id: ADR-0021
title: "Add a Local UI Artifact Gallery"
status: experimental
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "visual artifact review"
validation_due: "after two calibrated fixture cycles and before promotion to preview"
---

# ADR-0021: Add a Local UI Artifact Gallery


## Context

Terminal text cannot compare visual candidates well.

## Decision

Provide a secure localhost gallery for published evidence and structured decisions while keeping TUI primary.

## Alternatives considered

Paths alone are poor UX; a full web IDE is excessive.

## Consequences

The implementation, recovery tests, user documentation, and telemetry must make this behavior observable and reversible where possible.
