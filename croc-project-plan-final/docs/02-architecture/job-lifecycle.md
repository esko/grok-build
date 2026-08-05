# Job Lifecycle

## States

```text
created
  → grounding
  → ready
  → running
  ↔ awaiting_user
  ↔ paused
  → verifying
  → repairing
  → completed
  → failed
  → cancelled
```

A job may return from `verifying` to `running` when a new execution wave is needed, and from `repairing` to `verifying` after a bounded fix.

## Durable identity

Every job has a stable ULID-like identifier, a user-facing short form, creation time, project set, intent artifact, budget, risk policy, and current materialized state. A workflow run or provider session is an attempt within the job and may be replaced without changing job identity.

## Event sourcing

Transitions are recorded as append-only events. `job.json` is a recoverable materialized view. The event stream is authoritative for audit and replay.

## Recovery

On startup the job service:

1. scans nonterminal jobs;
2. validates their event stream and artifact index;
3. marks active external attempts as interrupted;
4. reconciles worktrees and process handles;
5. resumes only idempotent pending work;
6. moves ambiguous side effects to `awaiting_user` or a recovery gate.

## Steering

Steering is a new event, not an edit to history. The coordinator updates the intent artifact by appending a decision or constraint amendment, invalidates plans or units that conflict with it, and preserves the old artifact for audit.

## Cancellation

Cancellation propagates through workflow and provider cancellation tokens. The system records which writes, commits, tests, and external side effects completed before cancellation.

## Completion

Completion requires a `ShipReport` artifact and all mandatory gates. The report records unresolved uncertainty even when policy permits completion.
