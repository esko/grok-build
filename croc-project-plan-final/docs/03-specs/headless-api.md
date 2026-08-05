# Headless Interface Specification

Commands that return data support `--format text|json|jsonl`. JSON modes write no prose to stdout and include schema version and correlation IDs.

A job request document includes schema version, objective, projects, mode, constraints, exclusions, budget, capabilities, policy narrowing, and delivery target.

```text
croc events follow --job <id> --after-seq <n> --format jsonl
```

Events are ordered per job and resumable. Clients deduplicate by event ID. Exit codes and schemas are defined in source and generated into user documentation. Async start succeeds when durably accepted, not when the job completes.
