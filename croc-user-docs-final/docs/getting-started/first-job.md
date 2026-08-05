# Your First Job: Request to Verified Commit

This fixture contains a CLI that accepts an empty project ID and fails later with a confusing path error.

## 1. Clone and register

```console
git clone https://github.com/croc-build/examples-first-job.git
cd examples-first-job
croc projects add first-job .
croc projects validate first-job
```

Expected summary shows the path, default branch, `cargo test`, delivery policy, and eligible profiles.

## 2. Start

```console
croc job start   --project first-job   --delivery commit   "Reject empty and whitespace-only project IDs at registration time. Preserve the existing error style and add regression tests."
```

The coordinator presents:

```text
Objective
  Invalid IDs fail during registration.
Acceptance
  empty and whitespace-only IDs rejected; valid IDs unchanged; tests pass
Constraint
  preserve existing error type and message style
Execution
  one isolated implementation worker; targeted and crate tests; no planner or population
Delivery
  verified commit; explicit approval
```

## 3. Watch

```console
croc job show <job-id>
```

Status includes worker profile, worktree, branch, current gate, resources, and latest evidence.

## 4. Observe bounded repair

The fixture's first candidate misses a tab-only ID. The test gate creates a typed `auto-fix` finding. A separate repair attempt changes the candidate and reruns the same gate; the reviewer cannot edit directly.

## 5. Inspect evidence

```console
croc job artifacts <job-id> --type intent
croc job artifacts <job-id> --type diff
croc job artifacts <job-id> --type tests
croc job artifacts <job-id> --type findings
```

## 6. Approve and deliver

```console
croc job approve <job-id> --choice deliver-commit
croc job deliver <job-id> --target commit
```

The report names branch, commit, tests, repair count, risk, and unresolved items. Your current branch is unchanged.

## 7. Review and cleanup

```console
git show <commit>
git cherry-pick <commit>
croc job delete <job-id> --keep-delivery
```

For PR-enabled projects, replace commit delivery with `--target pr`.

This demonstrates the core design: powerful machinery exists, but a small task uses one writer, deterministic evidence, one bounded repair, and explicit delivery.

Next: [What happens to your code](where-your-code-goes.md) or [Review and repair](../guides/review-and-repair.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
