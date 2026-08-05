# Git, Pull Request, CI, and Merge Delivery

## Prerequisites

A registered Git project, known base revision, delivery policy, and repository-host authentication for PR or merge operations.

## Select a target

```console
croc job start --project api --delivery pr "Add idempotency keys to webhook delivery."
```

Targets are `none`, `commit`, `pr`, and `merge`.

## Isolated implementation and integration

`croc job show` displays worktree, branch, base, writable scope, and lease. Verified units produce coherent commits. For multiple units:

```console
croc job units list <job> --state completed
croc job integrate <job>
```

A neutral integrator handles overlaps using shared intent and both candidates' evidence.

## Pull request and CI

```console
croc job deliver <job> --target pr
croc job show <job> --events
```

The PR is idempotently created or updated by a durable marker. CI results distinguish code failure, flaky/nondeterministic, cancelled, infrastructure, permission/configuration, unknown, and passed. Only reproducible code failure enters source repair.

## Merge

```console
croc job approve <job> --choice merge
croc job deliver <job> --target merge
```

Branch protection, required checks, configured reviewers, blocking findings, and project approval all remain authoritative.

Human changes to a job branch invalidate stale verification and are never overwritten blindly.

Related: [What happens to your code](../getting-started/where-your-code-goes.md), [Recovery](../operations/recovery.md), and [Approvals](steering-and-approvals.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
