---
id: ADR-0001
title: "Use current xAI Grok Build as permanent upstream"
status: accepted
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "upstream and donor governance"
validation_due: "on upstream equivalence, material maintenance burden, or contrary measured evidence"
---

# ADR-0001: Use current xAI Grok Build as permanent upstream


## Context

The fork needs current upstream fixes and primitives while Open Grok contains useful Codex work on an older, divergent snapshot.

## Decision

Track `xai-org/grok-build` as upstream. Treat Open Grok as a one-time read-only donor and transplant only narrowly scoped capabilities.

## Consequences

Upstream rebases remain understandable; donor provenance must be maintained; wholesale donor merging is prohibited.

## Revisit when

New measured evidence invalidates the assumptions above, upstream adds an equivalent capability, or the decision creates material operational burden. Reversal requires a new ADR rather than editing history.
