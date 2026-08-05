# Job Supervisor and Background Execution

## Does a job continue when the TUI closes?

Only when you explicitly detach it or choose detached exit behavior. The default foreground policy safely pauses new dispatch rather than pretending the job continues.

```console
croc supervisor start --detach
croc supervisor status
croc job detach <job>
```

The supervisor is the same `croc` binary running as your user. It owns job and resource leases, retries, event writing, and side-effect reconciliation. If ownership transfer cannot be confirmed, the job pauses.

```console
croc supervisor attach
croc supervisor stop --pause-jobs
```

`--cancel-active` requests cancellation before pausing. Existing external side effects are reconciled on restart.

`interrupted` means a nonterminal job has no valid owner. The durable phase is preserved. Resume validates events, worktrees, branches, provider attempts, resources, and external actions before acquiring a new epoch.

```console
croc supervisor status --format json
croc doctor jobs
```

Status shows PID, version, owned jobs, epochs, resources, provider backoff, and approvals.

Related: [Recovery](recovery.md), [Program operations](../guides/program-operations.md), and [States](../reference/job-states.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](troubleshooting.md)
