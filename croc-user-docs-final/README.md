# Croc — Future-State User Documentation
> **Design exercise, not a released product.** This package documents the imagined finished form of **Croc**. Commands, URLs, model names, and compatibility claims are normative targets for implementation but are illustrative until backed by a Croc release.
>
> **Naming:** Croc is this product and its `croc` CLI. **Grok Build** is the xAI upstream codebase Croc extends. **Grok** also remains the name of xAI models and the `xai` provider; those references are intentionally not renamed.


Croc lets you give one software outcome to one fast coordinator. It inspects the relevant repositories, preserves your constraints, runs work in isolated Git worktrees, verifies the result, and delivers a diff, commit, or pull request according to your policy.

Small tasks stay small. A bug fix may use one worker and one test command. A migration or benchmark search can widen into many independent workers only while additional work continues to produce verified value.

## A normal example

```console
cd ~/src/my-app
croc projects add app .
croc --project app
```

Then ask:

> Fix the intermittent duplicate-notification bug. Reproduce it first, preserve notification ordering, add a regression test, and stop after a verified commit.

Croc records the objective and exclusions, creates an isolated branch, runs the smallest useful execution plan, verifies and repairs bounded failures, lets you inspect evidence, and asks before delivery when policy requires it.

## Who it is for

- developers who want autonomous work without manually managing several agent terminals;
- maintainers coordinating changes across repositories;
- teams running large migrations with isolated ownership and continuous integration;
- engineers exploring algorithms or performance with calibrated evaluators;
- frontend and QA users comparing UI candidates or probing apps through GUI chaos testing.

Use ordinary direct Croc mode when one interactive coding agent is enough and you do not need durable jobs, multi-project coordination, independent verification, or delivery automation.

## Start here

- [Understand the naming and upstream relationship](docs/getting-started/naming-and-compatibility.md)
- [Choose a documentation journey](docs/getting-started/journeys.md)
- [Understand Croc in five minutes](docs/getting-started/mental-model.md)
- [Install Croc](docs/getting-started/installation.md)
- [Complete the first job](docs/getting-started/first-job.md)
- [Learn what happens to your code](docs/getting-started/where-your-code-goes.md)

## Core ideas

- [How it works](docs/concepts/how-it-works.md)
- [Adaptive jobs](docs/concepts/adaptive-jobs.md)
- [Program jobs](docs/concepts/program-jobs.md)
- [Elastic populations](docs/concepts/elastic-populations.md)
- [Quality gates and repair](docs/concepts/quality-gates.md)
- [Models and providers](docs/concepts/models-and-providers.md)
- [Principles and dynamic procedures](docs/concepts/principles-and-dynamic-procedures.md)

## Practical guides

- [Git, PR, CI, and merge delivery](docs/guides/git-pr-ci-delivery.md)
- [Program operations](docs/guides/program-operations.md)
- [Evaluator authoring](docs/guides/evaluator-authoring.md)
- [Headless and CI](docs/guides/headless-and-ci.md)
- [Multi-project work](docs/guides/multi-project.md)
- [Large migrations](docs/guides/large-migrations.md)
- [Population search](docs/guides/population-search.md)
- [UI exploration](docs/guides/ui-exploration.md)
- [UI artifact review](docs/guides/ui-artifact-review.md)
- [GUI chaos testing](docs/guides/gui-chaos-testing.md)
- [Extensions](docs/guides/extensions.md)

## Operations and policy

- [Job supervisor and background execution](docs/operations/job-supervisor.md)
- [Resource and sandbox scheduling](docs/operations/resource-scheduling.md)
- [Project data and provider permissions](docs/operations/team-and-permissions.md)
- [Recovery](docs/operations/recovery.md)
- [Observability and costs](docs/operations/observability-and-costs.md)
- [Privacy and retention](docs/operations/privacy-and-retention.md)
- [Troubleshooting](docs/operations/troubleshooting.md)

## Reference

- [CLI](docs/reference/cli.md)
- [TUI](docs/reference/tui.md)
- [Configuration](docs/reference/configuration.md)
- [Model profiles](docs/reference/model-profiles.md)
- [Provider capabilities](docs/reference/provider-capabilities.md)
- [Population policy](docs/reference/population-policy.md)
- [Project registry](docs/reference/project-registry.md)
- [Job states](docs/reference/job-states.md)
- [Release tiers](docs/reference/release-tiers.md)
- [Artifacts](docs/reference/artifacts.md)
- [Events](docs/reference/events.md)

The governing rule is **fixed invariants, dynamic procedures**. Intent, ownership, evidence, safety, and approval remain stable; the coordinator chooses the smallest procedure that fits the task.
