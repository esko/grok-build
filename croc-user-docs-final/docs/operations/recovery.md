# Recovery and Resumption

Jobs are durable, but continuation requires a supervisor. A nonterminal job without an owner is displayed as `interrupted`.

```console
croc job list --state interrupted
croc job show <job>
croc doctor jobs
croc job resume <job>
```

Resume reconciles event sequence, materialized state, lease epochs, worktrees, branches, provider attempts, commits, pushes, PR markers, CI, merge state, processes, ports, browsers, app instances, accounts, artifacts, and evaluator results.

Completed idempotent work is retained. Ambiguous side effects are inspected before retry. Existing PRs are found by marker. Stale worker output is quarantined.

Possible outcomes are resume next action, rerun a safe deterministic command, recreate a provider session from artifacts, reverify a human-updated branch, return a unit to integration, ask about an uncertain side effect, or fail closed on inconsistent evidence.

```console
croc job export <job> ./recovery-copy
```

`croc doctor jobs` may rebuild derived state from events but cannot invent missing evidence or discard conflicting remote changes.

Related: [Supervisor](job-supervisor.md), [Git delivery](../guides/git-pr-ci-delivery.md), and [States](../reference/job-states.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](troubleshooting.md)
