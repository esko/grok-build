# Program Jobs

Program jobs are durable, multi-unit jobs for work too large or long-lived for one execution context.

## Use a program job when

- many independent units can be completed and integrated continuously;
- several repositories are involved;
- the work may span restarts or days;
- different units need different models or verification;
- a migration, backlog, or compatibility matrix has a durable frontier.

## How they work

A program job maintains a queue of units with explicit scope, dependencies, ownership, status, verification, and artifact references. Workers lease units in isolated worktrees. Completed units pass gates and move into neutral integration. Failed patterns can amend future unit briefs without rewriting completed history.

## Example

```console
croc job start --mode program --project monorepo   "Migrate all packages from ErrorV1 to ErrorV2, preserve serialized compatibility, and land verified packages continuously."
```

## Rolling execution

Croc does not wait for every worker in a giant batch. It maintains a rolling window, integrates completed work, and widens or narrows based on useful throughput and conflict pressure.
## Operating model

Program jobs require a foreground or detached supervisor and expose durable unit operations. See [Program operations](../guides/program-operations.md) and [Job supervisor](../operations/job-supervisor.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
