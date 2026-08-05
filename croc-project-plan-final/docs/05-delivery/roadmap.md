# Roadmap and Critical Path

Croc has one core critical path and two parallel tracks. Provider breadth and experimental populations must not delay proof that one durable job can safely deliver verified code.

## Track map

| Track | Stage | Outcome | Depends on |
|---|---|---|---|
| Foundation | M0 | Reproducible upstream baseline, fixtures, telemetry, source-generated vocabulary | none |
| Core | C1 | One-project vertical slice: registry, WorkPacket, isolated writer, events/artifacts, deterministic gate, commit delivery | M0 |
| Core | C2 | Recovery, foreground/detached ownership, adaptive topology, typed findings, bounded repair | C1 |
| Core | C3 | Multi-project work, PR/CI delivery, program operations, headless interface, policy enforcement | C2 |
| Provider | P1 | Permanent upstream/donor structure, narrow Codex transplant, DeepSeek adapter, capability profiles | M0; runs parallel with C1–C2 |
| Experimental | E1 | Evaluator framework, resource scheduler, elastic populations, reduction and economics telemetry | C2 plus at least one eligible worker provider |
| Experimental | E2 | UI exploration, visual gallery, GUI chaos pools and evidence workflow | C2 plus evaluator/resource foundations as needed |
| Release | R1 | Generated references, installer/migrations, compatibility CI, first-job tutorial, release hardening | C3 plus selected P1 contracts; E1/E2 optional |

## First usable vertical slice

```text
install development build
  → register one repository
  → start one adaptive job with an already-working provider
  → preserve intent in a WorkPacket
  → isolated writer worktree
  → deterministic verification and typed gate
  → inspect diff and evidence
  → approve a commit
  → restart and inspect the durable result
```

The vertical slice is complete only when a clean fixture repository can demonstrate the whole journey. A partial provider transplant is not a substitute for it.

## Provider independence

Codex and DeepSeek are important product capabilities, but they are capability adapters, not the foundation of job correctness. Provider work lands behind contract tests and resolved profiles. Core fixtures may initially use the upstream provider that already works.

## Experimental critical path

```text
calibrated evaluator → resource admission → pilot wave
  → measured widening/stopping → reduction/selection
  → isolated integration → delivery evidence
```

Fan-out alone does not satisfy the experimental milestone.

## Release boundary

The first stable release requires C3, the selected provider contracts from P1, generated references, compatibility CI, migrations, and a clean-environment tutorial. Large populations, UI exploration, and GUI chaos remain experimental until their evaluators, isolation, economics, and stopping behavior are measured.
