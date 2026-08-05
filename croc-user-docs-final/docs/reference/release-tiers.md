# Release Tiers

Croc separates dependable daily operation from capabilities that still require calibration.

## Core preview

The preview proves one complete evidence-backed delivery journey:

- register one project;
- start an adaptive job;
- preserve intent in a WorkPacket;
- isolate the writer in a Git worktree;
- run deterministic verification and a typed gate;
- inspect evidence;
- deliver a commit;
- recover the job after interruption.

Preview commands and schemas may evolve, but migrations and explicit release notes are required.

## Stable

Stable adds multi-project targeting, pull-request and CI delivery, detached supervision, policy-aware model routing, headless JSON/JSONL, independent review, and generated command/configuration references. Stable features follow the compatibility and migration policy.

## Experimental

The following remain opt-in until their evaluators, economics, isolation, and stopping behavior have been measured:

- large elastic populations;
- population search and evolutionary optimization;
- UI candidate exploration and local visual gallery;
- GUI chaos testing;
- external coding-CLI adapters;
- architecture-health automation.

Experimental capabilities must have hard budgets, a disable path, telemetry, and an explicit warning in job artifacts. They may be removed when evidence does not justify their complexity.

## How to inspect maturity

```console
croc version --features
croc config explain features
croc job show <job> --decisions
```

A stable job may use experimental capability only after project policy and the user request permit it.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](cli.md) · [Troubleshooting](../operations/troubleshooting.md)
