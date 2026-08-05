# Croc — Project and Implementation Starter

This package is a complete implementation starter for building **Croc**, a maintained fork of upstream **xAI Grok Build**, as a native, TUI-first, multi-project coding coordinator with durable jobs, adaptive orchestration, elastic agent populations, independent verification, and bounded autonomous repair.

It is intentionally not a collection of rigid workflow recipes. The project uses **fixed invariants and dynamically generated procedures**: the coordinator chooses the smallest useful topology for the current task and widens only when parallel work continues to produce verified value.

## North star

A user should be able to talk to one fast coordinator, point it at one or more projects, and delegate outcomes rather than micromanage agents. The coordinator should ground itself in the repositories, decide how much planning and parallelism are warranted, dispatch isolated workers, collect compact evidence, run deterministic and model-based gates, repair bounded failures, and return a concise result. Human attention is reserved for consequential ambiguity, irreversible actions, policy decisions, and unresolved high-risk findings.

## Start here

1. Read [NORTH_STAR.md](NORTH_STAR.md).
2. Read [docs/01-product/principles.md](docs/01-product/principles.md) and [docs/01-product/scope.md](docs/01-product/scope.md).
3. Review the [system architecture](docs/02-architecture/system-overview.md).
4. Review the [architecture decisions](docs/06-adrs/README.md).
5. Begin with [Milestone 0](docs/05-delivery/milestones/M0-baseline-and-measurement.md), the [parallel-track roadmap](docs/05-delivery/roadmap.md), the [implementation-ready core slice](docs/05-delivery/issues/implementation-ready-core-slice.md), and the [issue backlog](docs/05-delivery/issues/backlog.md).
6. Review the [traceability matrix](docs/05-delivery/traceability.md) and [test strategy](docs/05-delivery/test-strategy.md).
7. Agents working in the repository must follow [AGENTS.md](AGENTS.md).
8. See [QUALITY_AUDIT.md](QUALITY_AUDIT.md) for the package verification record.

## Directory map

```text
.
├── AGENTS.md                         agent operating contract
├── NORTH_STAR.md                     enduring product direction
├── CONTRIBUTING.md                   human and agent contribution rules
├── docs/
│   ├── 00-context/                   upstream baseline, donor map, research synthesis
│   ├── 01-product/                   vision, scope, principles, user stories
│   ├── 02-architecture/              target architecture and boundaries
│   ├── 03-specs/                     normative interfaces and schemas
│   ├── 04-experiments/               measured learning program
│   ├── 05-delivery/                  roadmap, milestones, issues, release plan
│   ├── 06-adrs/                      architecture decision records
│   └── 07-references/                primary sources
└── templates/                        reusable implementation artifacts
```

## Guiding implementation rule

> First exhaust current Grok Build primitives. Then make the smallest native Rust addition that closes a measured gap. Add an external optimization API only when it demonstrably beats the native path enough to justify its complexity, cost, and failure surface.

## Status

This starter describes the intended Croc product and fork. It does not claim that the target capabilities already exist upstream. Every milestone begins with an explicit baseline and ends with evidence.


## Operational contracts added after the fresh-user review

- [Git, PR, CI, and merge delivery](docs/02-architecture/git-delivery-lifecycle.md)
- [durable job supervision](docs/02-architecture/job-supervisor.md)
- [first-class evaluators](docs/02-architecture/evaluator-framework.md)
- [resource and sandbox scheduling](docs/02-architecture/resource-and-sandbox-scheduling.md)
- [headless automation](docs/02-architecture/headless-and-automation.md)
- [project provider and tool policy](docs/02-architecture/project-provider-policy.md)
- [visual artifact review](docs/02-architecture/ui-artifact-review.md)
- [program unit operations](docs/02-architecture/program-unit-operations.md)

## Final planning controls

- [Parallel core, provider, experimental, and release tracks](docs/05-delivery/roadmap.md)
- [Release tiers](docs/05-delivery/release-tiers.md)
- [Upstream maintenance strategy](docs/05-delivery/upstream-maintenance.md)
- [Project-level success and kill criteria](docs/04-experiments/project-success-and-kill-criteria.md)
- [Product shell and lifecycle specification](docs/03-specs/product-shell-and-lifecycle.md)
- [Implementation-ready core slice](docs/05-delivery/issues/implementation-ready-core-slice.md)
