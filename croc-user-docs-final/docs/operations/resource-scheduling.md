# Resource and Sandbox Scheduling

Large model populations are often limited by local browsers, ports, application instances, CPU-heavy builds, memory, worktrees, accounts, and evaluator throughput.

```console
croc doctor resources
croc supervisor status
```

Example:

```toml
[resources]
max_cpu_heavy = 4
max_memory_mb = 16384
max_worktrees = 24
max_browsers = 8
max_app_instances = 4
port_range = "42000-42999"

[resources.pools.e2e_accounts]
size = 12
reset_command = "pnpm test:reset-account {lease}"
```

Waiting for a lease is queueing, not code failure. A browser worker receives its own profile, account, app instance, port, artifact path, and action budget. A pool item is reused only after reset verification.

Population widening pauses when evaluators, reducers, or integration cannot keep up. Crash recovery reconciles processes, sockets, worktrees, browser profiles, app instances, and account state before reuse.

Related: [GUI chaos](../guides/gui-chaos-testing.md), [Population policy](../reference/population-policy.md), and [Failure modes](limits-and-failure-modes.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](troubleshooting.md)
