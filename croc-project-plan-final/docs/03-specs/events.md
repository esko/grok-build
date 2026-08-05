# Event Specification

## Envelope

```json
{
  "schema_version": 1,
  "sequence": 42,
  "event_id": "01J...",
  "job_id": "01J...",
  "timestamp": "2026-08-04T17:00:00Z",
  "actor": {"kind":"agent","id":"a-17"},
  "type": "gate.completed",
  "payload": {}
}
```

## Core event families

- `job.*`: created, state_changed, steered, paused, resumed, cancelled, completed, failed.
- `attempt.*`: started, interrupted, completed, failed.
- `agent.*`: spawned, output, cancelled, failed.
- `unit.*`: created, leased, completed, rejected, invalidated.
- `population.*`: pilot_started, widened, narrowed, stopped.
- `artifact.*`: written, superseded, deleted.
- `gate.*`: started, finding, completed.
- `repair.*`: started, completed, exhausted.
- `decision.*`: proposed, accepted, rejected.
- `budget.*`: reserved, spent, limit_reached.

## Compatibility

Consumers ignore unknown event types and fields. Breaking payload changes require a new event type or schema version and migration test.
