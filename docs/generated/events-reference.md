# Events Reference — C1

> Generated from `xai_grok_config::croc_job_store` (JOB_EVENT_SCHEMA_VERSION=1) by `xai-grok-docs-gen`. Do not edit by hand.

## JobEvent

Stored as one JSON object per line in `$XDG_DATA_HOME/croc/jobs/<job-id>/events.jsonl` (append-only, `sync_data` fsynced before success). `job.json` is a rebuildable cache.

| Field | Type | Notes |
|---|---|---|
| `schema_version` | `u32` | Must be `1` |
| `job_id` | `JobId` (uuid v7) | |
| `sequence` | `u64` | Monotonic from 1, no gaps |
| `recorded_at_ms` | `u64` | Millis since epoch |
| `event_type` | `JobEventType` | `snake_case` serde |
| `actor` | `Actor { kind, id }` | `kind` in `coordinator`/`worker`/`user`/`system`; `id` 1..128 chars |
| `idempotency_key` | `string` | 1..256 chars; duplicate is `AlreadyApplied` |
| `owner_epoch` | `u64` | Fencing; stale rejected |
| `payload` | `Map<string, Value>` | Typed per `event_type`; credential-shaped keys rejected |
| `unknown` | `BTreeMap<string, Value>` | `#[serde(flatten)]` preserved for forward reader |

## Event types

| Wire name | Variant | Payload |
|---|---|---|
| `job_created` | JobCreated — initial durable acceptance | {} |
| `ownership_acquired` | OwnershipAcquired — fencing epoch bump | {} |
| `delivery_progress` | DeliveryProgress — CROC-060 delivery side-effect boundary (state-neutral) | `stage`, `branch?`, `commit_sha?`, `worktree_path?`, `error?` |
| `job_started` | JobStarted — carries name/intent/parameters | `name`, `intent`, `parameters` |
| `job_paused` | JobPaused — reason in payload | `reason` |
| `job_resumed` | JobResumed — empty payload | {} |
| `job_cancelled` | JobCancelled — reason in payload | `reason` |
| `job_succeeded` | JobSucceeded — result_summary | `result_summary` |
| `job_failed` | JobFailed — error + optional exit_code | `error`, `exit_code?` |

## Recovery

- Torn tail only: whitespace-only unterminated tail truncated; complete-but-unterminated final line kept; unparseable final line torn and truncated. Mid-file torn line is corruption (fail closed).
- `job.json` regenerated from `events.jsonl` when stale; log is authoritative.
