---
id: ADR-0019
title: "Provide a Stable Headless Interface"
status: proposed
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "headless interface"
validation_due: "before implementation is enabled by default"
---

# ADR-0019: Provide a Stable Headless Interface


## Context

TUI-only operation blocks CI and reliable integrations.

## Decision

Expose JSON/JSONL, exit codes, request documents, event following, and idempotency over the local job model.

## Alternatives considered

A remote service is unnecessary initially; human text cannot be parsed safely.

## Consequences

The implementation, recovery tests, user documentation, and telemetry must make this behavior observable and reversible where possible.
