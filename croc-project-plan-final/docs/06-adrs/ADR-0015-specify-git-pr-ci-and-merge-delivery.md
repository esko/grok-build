---
id: ADR-0015
title: "Specify Git, PR, CI, and Merge Delivery"
status: proposed
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "Git and delivery lifecycle"
validation_due: "before implementation is enabled by default"
---

# ADR-0015: Specify Git, PR, CI, and Merge Delivery


## Context

A diff is not delivered software.

## Decision

Delivery is a durable phase with isolated worktrees, provenance, idempotent remote actions, classified CI, neutral integration, and project merge policy.

## Alternatives considered

Prompt-only delivery is unrecoverable; mandatory PRs are too rigid; custom VCS is premature.

## Consequences

The implementation, recovery tests, user documentation, and telemetry must make this behavior observable and reversible where possible.
