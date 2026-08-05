# Headless and Automation Interface

Croc must work from a TUI, shell, CI job, scheduler, and another local tool without screen scraping.

## Interfaces

- human-readable CLI;
- `--format json` responses and `--format jsonl` streams;
- resumable event following by sequence;
- versioned job request documents;
- optional same-user local control socket used by the TUI and observers.

A remote web service is not required initially.

Machine output never mixes prose into stdout. Diagnostics use stderr. Objects include schema version, request ID, and job/event identifiers.

```console
croc job start --request task.json --format json
```

## Safety

Headless mode cannot guess open product decisions. Policy chooses pause, fail, or a preauthorized answer. Merge, destructive actions, secrets, and network side effects retain normal authorization.

## Idempotency and compatibility

Mutating requests accept an idempotency key. Repeating identical semantics returns the original operation; conflicting reuse fails. JSON schemas are additive within a major version, and command/state/event reference is generated from source.

## CI use cases

Start and await a bounded job, open a PR and stop at review-ready, run a read-only audit, follow and export artifacts, resume an interrupted job, or verify an existing candidate without write permission.

## Exit classes

Stable exit classes distinguish invalid request, permission, approval required, unavailable resource, failed job, transient infrastructure, stale state, and internal consistency failure.
