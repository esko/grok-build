# What Happens to Your Code

Croc does not write autonomous changes directly into your current checkout by default.

## During work

Each writer receives an isolated worktree, branch, writable scope, base revision, and lease. Explorers and reviewers are read-only unless they intentionally produce a separate candidate.

```text
Repository:  ~/src/my-app
Job:         job_01J...
Worktree:    ~/.local/share/croc/worktrees/job_01J.../unit_fix-id
Branch:      croc/01J/fix-project-id
Base:        7fc2a9e
```

## Delivery targets

- `none`: keep evidence and diff only;
- `commit`: create commits on the job branch;
- `pr`: push and create or update a pull request;
- `merge`: request or perform merge after checks and approvals.

A job can choose a less-permissive target than project policy, never a more-permissive one.

## Inspect and deliver

```console
croc job show <job> --decisions
croc job artifacts <job> --type diff
croc job artifacts <job> --type tests
croc job deliver <job> --target pr
```

A generated PR contains objective, exclusions, behavior changes, evidence, migration/rollback notes, risk, and unresolved findings. A durable marker prevents duplicate PRs during recovery.

CI is classified before repair. Cancelled runs, outages, and flaky infrastructure do not automatically authorize code changes. Merge cannot bypass branch protection, blocking findings, security policy, or explicit exclusions.

## Cleanup

```console
croc job delete <job> --keep-delivery
croc storage prune --older-than 30d --dry-run
```

Local cleanup does not delete remote branches or PRs unless separately authorized.

Next: [First job](first-job.md) or [Git/PR/CI delivery](../guides/git-pr-ci-delivery.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
