# Fork design and capability donor map

## Purpose

The Croc plan is based on current `xai-org/grok-build`. Open Grok is the only
approved code donor for the bounded Codex transplant. The other Grok forks
listed here are read-only design references unless a later issue records a
specific source revision, source and destination paths, tests, deliberate
deviations, security review, and deletion condition.

This map preserves the earlier fork review without turning Croc into a union of
the forks or making any external gateway, daemon, or alternate runtime a
requirement.

## Reviewed forks

| Repository | Snapshot reviewed | Downstream issue(s) | Reusable idea | Explicit exclusion |
|---|---|---|---|---|
| [mweinbach/open-grok](https://github.com/mweinbach/open-grok) | selected donor revision recorded by CROC-011 | CROC-011–014 | Codex OAuth, live model catalog, Responses continuity, Code Mode, compaction, hosted search, and usage/quota | branding, updater/state layout, unrelated providers, second orchestrator |
| [DeveshParagiri/forge](https://github.com/DeveshParagiri/forge) | `b3601a5670573598c4a90ebd4945c0f567b34edf` | CROC-072 (optional adapter reference) | provider-neutral external-harness boundary, CLI invocation, stream/event normalization, session IDs, usage, cancellation, additive fork modules | duplicate native Codex path, broad UI rewrite, adaptive memory as a prerequisite |
| [jasonkneen/agent-tui](https://github.com/jasonkneen/agent-tui) | `15b8e705eb40b75cfd6c53225d80cd043b6c437f` | CROC-072 (optional runtime reference) | optional long-lived runtime/app-server shape and warm-pool measurements | replacing the Grok runtime or adopting its product skin |
| [Shawn5cents/grok-build-legion-edition](https://github.com/Shawn5cents/grok-build-legion-edition) | `41c47311a3c9974e7a6ebe19568ecde38911f6d7` | CROC-015–017 (measured ideas only) | bounded repair/recheck, heterogeneous role profiles, provider discovery and fallback observations | fixed global DAG, gateway-first control plane, Python orchestration suite, unbounded widening |
| [DaviRain-Su/hyper-grok-build](https://github.com/DaviRain-Su/hyper-grok-build) | `74b427aafb470ed3365967fe11299ca7eb482217` | CROC-012–015; CROC-080/081/084/085 (comparisons only) | provider implementation comparisons, ACP/headless compatibility, release and packaging checks | wide directory reorganization, desktop product surface, broad default provider set |
| [Dwsy/grok-pi](https://github.com/Dwsy/grok-pi) | `8b22ee992c4c3cde2cbe138870e852e9f9bbd5eb` | CROC-072 (projection reference) | evidence that the native TUI can project another runtime's events | replacing Grok's agent core or importing Pi/OMP runtime architecture |

## Product decisions retained from the review

- Keep Codex native through the Open Grok transplant by default. Add a Codex
  CLI/app-server runtime only if a recorded behavior cannot be reproduced by
  the native provider.
- Define external adapters around lifecycle, readiness, invocation, stream
  translation, session identity, usage, cancellation, and authentication
  contracts. Claude Code and Antigravity are later candidates; adapters remain
  optional subprocesses, never orchestration daemons.
- Keep all job ownership, routing, gates, repair, budgets, and telemetry in
  Croc's in-process Rust runtime. External observers may consume lifecycle
  events but cannot become a source of truth.
- Use Legion's bounded-repair and role-capability ideas only after they are
  expressed as Croc-owned typed policies and deterministic tests. Do not copy a
  fixed specialist graph or gateway dependency.
- Keep provider and harness expansion on the provider track so it cannot block
  the C1 durable-job slice.

## Backlog traceability

- CROC-010 records this map and keeps all non-Open-Grok repositories read-only.
- CROC-011 records only accepted Open Grok code transplants.
- CROC-016 and CROC-017 own capability profiles and measured prompt fragments;
  Legion observations are inputs, not product guarantees.
- CROC-025 and ADR-0012 keep external observers read-only.
- CROC-072 defines the optional CLI-adapter extension surface.

No feature is considered implemented merely because a reviewed fork contains
it. Runtime behavior enters Croc only through an issue with executable
acceptance tests and a reversible disable path.
