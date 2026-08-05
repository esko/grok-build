---
id: ADR-0014
title: "Postpone Morph and semantic memory"
status: postponed
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "postponed optimization dependencies"
validation_due: "only after a measured native-path gap justifies reopening the decision"
---

# ADR-0014: Postpone Morph and semantic memory


## Context

Native hashline, exploration agents, artifacts, and compaction may already solve the immediate problems.

## Decision

Measure native paths first. Consider direct Morph WarpGrep only after A/B evidence; postpone Fast Apply, Compact, vector memory, and RAG.

## Consequences

Lower complexity and cost; some potential optimization remains intentionally unrealized.

## Revisit when

New measured evidence invalidates the assumptions above, upstream adds an equivalent capability, or the decision creates material operational burden. Reversal requires a new ADR rather than editing history.
