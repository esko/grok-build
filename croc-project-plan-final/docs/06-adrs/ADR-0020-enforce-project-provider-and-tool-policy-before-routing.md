---
id: ADR-0020
title: "Enforce Project Provider and Tool Policy Before Routing"
status: proposed
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "project security policy"
validation_due: "before implementation is enabled by default"
---

# ADR-0020: Enforce Project Provider and Tool Policy Before Routing


## Context

The cheapest model may be forbidden from seeing project data.

## Decision

Filter provider, auth, tool, network, secret, and external-CLI capability before optimization.

## Alternatives considered

Per-prompt memory is unreliable; provider-only policy misses shell, browser, and secret exposure.

## Consequences

The implementation, recovery tests, user documentation, and telemetry must make this behavior observable and reversible where possible.
