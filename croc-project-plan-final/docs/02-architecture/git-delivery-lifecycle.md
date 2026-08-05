# Git, Pull Request, CI, and Merge Lifecycle

## Purpose

A job is not complete when an agent produces a diff. It is complete when the change can be located, reproduced, reviewed, verified, and delivered through the repository's normal Git and CI process. Delivery is a first-class durable phase.

## Invariants

1. Autonomous writers use owned worktrees; they do not silently edit the user's primary checkout.
2. Each branch, commit, pull request, CI run, and merge records job provenance and an idempotency key.
3. Workers do not resolve conflicts involving unfamiliar work. A neutral integrator receives both candidates and the shared intent.
4. CI failures are classified before repair. Cancelled jobs, runner outages, flaky tests, quota failures, and code defects follow different paths.
5. Merge authority is project policy, not an emergent agent decision.
6. Recovery reconciles remote state before retrying external side effects.

## State model

```text
implemented → locally_verified → integration_pending → integrated
    → commit_pending → committed → pr_pending → pr_open
    → ci_running → review_ready → merge_pending → merged
```

A job can stop earlier at artifacts, a local commit, or a review-ready pull request. Conflict, infrastructure retry, repair, approval, and failure are explicit side paths.

## Worktree, branch, and commit ownership

Each writer receives a job ID, unit ID, worktree, deterministic branch, writable scope, base revision, and lease epoch. A stale lease cannot authorize late writes after cancellation or reassignment.

Suggested branch name:

```text
croc/<job-short-id>/<unit-or-purpose>
```

The default commit policy is one coherent commit per independently reviewable unit, followed by integration commits only when needed. Mechanical migrations may batch by package or subsystem. Checkpoint-commit floods are prohibited.

Commit metadata may include trailers:

```text
Croc-Job: job_01J...
Croc-Unit: unit_auth_web
Croc-Intent-Hash: sha256:...
Croc-Evidence: artifact://job_01J.../verification/unit_auth_web.json
```

## Pull request contract

A generated pull request contains the objective, preserved exclusions, behavioral changes, verification evidence, migration and rollback notes, risk, unresolved findings, and a durable marker used for idempotent updates. Recovery searches for the marker before creating a PR.

## CI and repair

CI results normalize to `passed`, `code_failure`, `flaky_or_nondeterministic`, `cancelled`, `infrastructure_failure`, `permission_or_configuration_failure`, or `unknown`. Only reproducible `code_failure` results enter source repair automatically. Every repair reruns the originating local gate, affected deterministic checks, integration verification, and the relevant remote check.

## Merge policy

Projects choose `never`, `manual`, `green_and_low_risk`, or `repository_native`. Auto-merge cannot bypass branch protection, blocking findings, security policy, or explicit exclusions.

## Recovery and cleanup

Push, PR, CI, and merge operations are reconcile-first and idempotent. Human changes to a job branch invalidate stale verification and are never overwritten blindly. Cleanup of worktrees, branches, logs, and screenshots is explicit; remote delivery is not removed by local job cleanup unless separately authorized.

## Required evidence

- interruption tests before and after each side-effect boundary;
- branch-protection and approval-policy fixtures;
- conflict and neutral-integration tests;
- CI classification fixtures;
- a sample journey from objective to review-ready PR and approved merge.
