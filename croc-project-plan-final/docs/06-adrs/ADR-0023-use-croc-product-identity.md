---
id: ADR-0023
title: "Use Croc as the Product Identity"
status: accepted
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "product identity"
validation_due: "on upstream equivalence, material maintenance burden, or contrary measured evidence"
---

# ADR-0023: Use Croc as the Product Identity

## Context

The product must be distinguishable from xAI's upstream Grok Build tool and Grok model family. Reusing the upstream name makes documentation, commands, state paths, support reports, and compatibility discussions ambiguous.

## Decision

Name the product **Croc**. Use `croc` as the executable, `.croc` and XDG `croc` paths for Croc-owned configuration and durable state, `croc/...` for generated branches, and `Croc-*` for delivery metadata. Retain the exact names **Grok Build**, **Grok**, **xai**, and **Open Grok** only when referring to upstream source, model/provider identity, or donor provenance.

Croc preserves compatible upstream `.grok` agents and content where required, but new Croc-specific policy and job configuration use `.croc`.

## Consequences

Documentation and diagnostics can state whether a behavior belongs to Croc or upstream. Packaging must ensure the Rust binary, help text, state migration, shell completions, release assets, and examples all use the same name. Compatibility tests must verify that renaming does not break supported upstream project content.

## Revisit when

Only if the name becomes legally or operationally unusable. A change requires a migration ADR covering commands, paths, job stores, branches, metadata, and documentation.
