# Resource and Sandbox Scheduling

Cheap inference can make model calls abundant while CPU, memory, disk, worktrees, ports, browsers, application instances, accounts, and evaluator capacity remain scarce. Agent count is not an adequate scheduler input.

## Resource requests

Tasks declare provider slots, CPU weight, memory and disk, worktrees, exclusive keys, port leases, browser contexts, app instances, test accounts/databases, network policy, sandbox profile, and optional GPU/device access. Requirements may be hard, elastic, or mutually exclusive.

## Admission and backpressure

The supervisor admits a task only when all hard resources can be leased atomically. Queues use job priority, critical path, aging, fairness, and reserved reducer/integration capacity. Population widening pauses when unverified artifacts, reducer work, integration conflicts, or artifact volume exceed policy.

Example configuration:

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

## Sandboxes

A sandbox profile defines writable roots, read-only mounts, network mode and destinations, environment allowlist, scoped secrets, process limits, timeouts, browser transfer paths, destructive-action interception, and cleanup/reset commands. The initial implementation may use process groups, worktrees, temporary directories, and optional platform/container sandboxes; no particular container runtime is mandatory.

## GUI isolation

Each browser worker receives an isolated profile, port, application instance, account lease, artifact directory, and action budget. A lease returns to the pool only after process termination and reset verification.

## Failure classification

Out-of-memory, port collision, package-manager lock, no browser slot, disk quota, exhausted account pool, and failed reset are environment or scheduler findings. They do not authorize source edits.

## Recovery and telemetry

Leases include owner, unit, attempt, supervisor epoch, expiry, and cleanup status. Restart reconciles leaked processes, sockets, worktrees, profiles, and accounts. Telemetry records queue time, utilization, rejection reason, backlog, and cleanup failure by resource class.
