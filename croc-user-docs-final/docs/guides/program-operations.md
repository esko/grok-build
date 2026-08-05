# Operating a Program Job

Program jobs expose a durable frontier of units for long, multi-repository, or independently deliverable work.

## Start detached

```console
croc supervisor start --detach
croc job start --mode program --project api --project web   "Migrate both applications to the new authentication session format."
```

## Inspect and prioritize

```console
croc job show <job> --frontier
croc job units list <job> --state queued
croc job units show <job> <unit>
croc job units priority <job> web-session-reader 100
```

Each unit exposes dependencies, project, writable scope, attempt history, candidate, verification, and integration.

## Retry, skip, or invalidate

```console
croc job units retry <job> parser-migration --profile strong-worker
croc job units skip <job> legacy-demo --reason "removed from release scope"
croc job units invalidate <job> session-schema --downstream
```

Skipping required work forces an intent amendment or blocks completion. Invalidation creates a new frontier version and retains evidence.

## Integrate and partially deliver

```console
croc job units list <job> --state integration_queued
croc job integrate <job>
croc job approve <job> --choice deliver-phase-1
croc job deliver <job> --target pr
```

Partial delivery requires a coherent explicit deliverable and states remaining scope.

## Pause and recover

```console
croc job pause <job>
croc job resume <job>
croc job detach <job>
croc supervisor attach
```

Related: [Program jobs](../concepts/program-jobs.md), [Supervisor](../operations/job-supervisor.md), and [States](../reference/job-states.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
