# States Reference — C1

> Generated from `xai_grok_config::croc_job_store::JobState` (JOB_STATE_SCHEMA_VERSION=1) by `xai-grok-docs-gen`. Do not edit by hand.

| Wire name | Variant | Terminal | Description |
|---|---|---|---|
| `created` | Created | no | |
| `running` | Running | no | |
| `paused` | Paused | no | |
| `cancelled` | Cancelled | yes | |
| `succeeded` | Succeeded | yes | |
| `failed` | Failed | yes | |

Materialized `job.json` (cache, rebuildable): `schema_version`, `job_id`, `state`, `last_sequence`, `owner_epoch`, `created_at_ms`, `updated_at_ms`.

Transition view (`job_lifecycle::types::transition_accepted`) agrees with the store for every (state, transition) pair — asserted by `transition_view_agrees_with_store`.
