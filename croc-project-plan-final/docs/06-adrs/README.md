# Architecture Decision Records

ADR front matter is normative. Accepted records define invariants; proposed records must be resolved before default enablement; experimental records require calibration; postponed records are not implementation commitments.

## Accepted invariants

- [ADR-0001: Use current xAI Grok Build as permanent upstream](ADR-0001-use-current-xai-grok-build-as-permanent-upstream.md)
- [ADR-0002: Extend the built-in orchestrator](ADR-0002-extend-the-built-in-orchestrator.md)
- [ADR-0003: Use adaptive jobs and program jobs](ADR-0003-use-adaptive-jobs-and-program-jobs.md)
- [ADR-0004: Use execution primitives instead of pstack workflow ports](ADR-0004-use-execution-primitives-instead-of-pstack-workflow-ports.md)
- [ADR-0005: Keep core orchestration in-process Rust](ADR-0005-keep-core-orchestration-in-process-rust.md)
- [ADR-0006: Preserve provider-native behavior](ADR-0006-preserve-provider-native-behavior.md)
- [ADR-0007: Use upstream hashline as preferred editing path](ADR-0007-use-upstream-hashline-as-preferred-editing-path.md)
- [ADR-0009: Use isolated writers and neutral integration](ADR-0009-use-isolated-writers-and-neutral-integration.md)
- [ADR-0011: Separate reviewers from repair writers](ADR-0011-separate-reviewers-from-repair-writers.md)
- [ADR-0012: Use Herdr only as a visibility surface](ADR-0012-use-herdr-only-as-a-visibility-surface.md)
- [ADR-0023: Use Croc as the Product Identity](ADR-0023-use-croc-product-identity.md)
- [ADR-0024: Decouple Core Delivery from Provider Expansion](ADR-0024-decouple-core-delivery-from-provider-expansion.md)

## Proposed implementation choices

- [ADR-0008: Persist jobs with append-only local events](ADR-0008-persist-jobs-with-append-only-local-events.md)
- [ADR-0015: Specify Git, PR, CI, and Merge Delivery](ADR-0015-specify-git-pr-ci-and-merge-delivery.md)
- [ADR-0016: Use an Optional In-Process Job Supervisor](ADR-0016-use-an-optional-in-process-job-supervisor.md)
- [ADR-0019: Provide a Stable Headless Interface](ADR-0019-provide-a-stable-headless-interface.md)
- [ADR-0020: Enforce Project Provider and Tool Policy Before Routing](ADR-0020-enforce-project-provider-and-tool-policy-before-routing.md)
- [ADR-0022: Model Program Units as First-Class Operational Objects](ADR-0022-model-program-units-as-first-class-operational-objects.md)

## Experimental decisions

- [ADR-0010: Scale populations by marginal verified yield](ADR-0010-scale-populations-by-marginal-verified-yield.md)
- [ADR-0013: Add UI exploration and GUI chaos as optional capabilities](ADR-0013-add-ui-exploration-and-gui-chaos-as-optional-capabilities.md)
- [ADR-0017: Make Evaluators First-Class Versioned Artifacts](ADR-0017-make-evaluators-first-class-versioned-artifacts.md)
- [ADR-0018: Schedule Real Resources, Not Agent Counts](ADR-0018-schedule-real-resources-not-agent-counts.md)
- [ADR-0021: Add a Local UI Artifact Gallery](ADR-0021-add-a-local-ui-artifact-gallery.md)

## Postponed decisions

- [ADR-0014: Postpone Morph and semantic memory](ADR-0014-postpone-morph-and-semantic-memory.md)
