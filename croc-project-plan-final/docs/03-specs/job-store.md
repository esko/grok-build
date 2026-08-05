# Durable Job Store Specification

## Layout

```text
~/.local/share/croc/jobs/<job-id>/
├── job.json
├── events.jsonl
├── intent/
│   ├── v1.json
│   └── v2.json
├── artifacts/
│   ├── inventory/
│   ├── design/
│   ├── units/
│   ├── findings/
│   ├── tests/
│   ├── ui/
│   └── ship-report.md
├── attempts/
└── locks/
```

## Guarantees

- `events.jsonl` is append-only and fsync policy is documented.
- Every event has job ID, sequence, timestamp, type, schema version, actor, and payload.
- Materialized `job.json` can be rebuilt from events.
- Artifact writes are content-addressed or atomic-rename protected.
- Secrets are not persisted.
- Schema migrations are explicit and backward-compatible for at least one release window.

## Concurrency

One job coordinator process owns mutation. Read-only status commands may read snapshots concurrently. Cross-process ownership uses an advisory lock and recovery metadata.

## Retention

Completed jobs retain compact metadata and selected evidence. Raw logs and large media follow configurable retention and size policies. Deletion must preserve any artifacts referenced by a still-live project decision or release record.
