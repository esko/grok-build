# CLI Reference

This reference is generated from release command definitions. Examples elsewhere must use commands listed here.

## Coordinator and supervisor

```text
croc [--project ID] [--model PROFILE]
croc setup
croc version [--features]
croc supervisor start [--detach]
croc supervisor status [--format text|json]
croc supervisor stop [--pause-jobs|--cancel-active]
croc supervisor attach
```

## Projects

```text
croc projects add <id> <path>
croc projects remove <id>
croc projects list [--format text|json]
croc projects show <id>
croc projects validate [<id>|--all]
croc projects policy <id> [--explain]
```

## Jobs

```text
croc job start [OPTIONS] <objective>
croc job start --request <file> [OPTIONS]
croc job list [--state STATE]
croc job show <job> [--events|--population|--frontier|--decisions|--candidates]
croc job steer <job> <instruction>
croc job pause <job>
croc job resume <job>
croc job detach <job>
croc job cancel <job>
croc job approve <job> [--choice VALUE]
croc job artifacts <job> [--type TYPE] [--open]
croc job export <job> <directory>
croc job delete <job> [--keep-delivery] [--yes]
croc job integrate <job> [--unit ID]
croc job deliver <job> --target none|commit|pr|merge
```

Start options:

```text
--project ID
--mode adaptive|program
--profile ROLE=PROFILE
--max-agents N
--max-concurrency N
--max-cost USD
--max-duration DURATION
--capability NAME
--forbid CAPABILITY
--sandbox PROFILE
--delivery none|commit|pr|merge
--require-approval LEVEL
--idempotency-key VALUE
--format text|json|jsonl
```

## Program units

```text
croc job units list <job> [--state STATE] [--project ID]
croc job units show <job> <unit>
croc job units retry <job> <unit> [--profile PROFILE]
croc job units skip <job> <unit> --reason TEXT
croc job units priority <job> <unit> <value>
croc job units invalidate <job> <unit> [--downstream]
croc job units integrate <job> <unit>...
```

## Evaluators

```text
croc evaluator list
croc evaluator show <id>
croc evaluator calibrate <id> [--project ID]
croc evaluator run <id> --candidate PATH
croc evaluator compare <id> <artifact>...
```

## Models and authentication

```text
croc auth login <provider>
croc auth logout <provider>
croc auth status [<provider>]
croc models list [--provider ID] [--pricing]
croc models test <provider/model> [--tools]
croc models test --configured
```

## Events, health, migration, and storage

```text
croc events follow [--job ID] [--after-seq N] --format jsonl
croc doctor [providers|projects|jobs|resources]
croc config show
croc config explain [key]
croc migrate inspect [--format text|json]
croc migrate apply [--backup PATH]
croc update check
croc update apply
croc storage report
croc storage prune [--older-than DURATION] [--dry-run]
croc completions <shell>
```

Machine modes write JSON to stdout and diagnostics to stderr. Async start succeeds when durably accepted. Exit classes distinguish invalid request, permission, approval required, unavailable resource, failed job, transient infrastructure, stale state, and internal consistency failure.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [Troubleshooting](../operations/troubleshooting.md)
