---
id: ADR-0024
title: "Decouple Core Delivery from Provider Expansion"
status: accepted
date: 2026-08-04
owners:
  - Croc maintainers
decision_scope: "delivery sequencing"
validation_due: "on upstream equivalence, material maintenance burden, or contrary measured evidence"
---

# ADR-0024: Decouple Core Delivery from Provider Expansion

## Context

The durable job, project, artifact, verification, and Git delivery foundations can be proven with an already-working upstream provider. Making the complete Codex transplant and DeepSeek adapter prerequisites would delay validation of the core product and couple two independent risk areas.

## Decision

Run a core delivery track and a provider track in parallel after the baseline milestone. The first Croc vertical slice uses any supported provider that can complete the fixture. Provider expansion may land independently behind capability contracts and must not block core job ownership, recovery, gates, or commit delivery.

## Consequences

Core architecture is tested earlier and provider work receives a stable harness. Release gates can require selected provider support without making every provider feature part of the core critical path.

## Revisit when

If upstream removes every provider usable for the core fixture, or a provider capability proves inseparable from durable execution semantics.
