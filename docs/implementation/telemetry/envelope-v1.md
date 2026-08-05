# Croc telemetry envelope v1

CROC-003 defines a fixture-only envelope for baseline evidence. It is not a durable job event,
provider exporter, or public API. The emitter writes an envelope and its referenced files under a
caller-provided, initially empty output directory. It never writes into the Croc checkout.

## Envelope contract

`envelope.json` has `schema_version: 1` and these required known fields. Readers ignore unknown
fields to permit compatible forward additions; they reject unknown values for consequential enums.

| Field | Contract |
| --- | --- |
| `subject` | The measured object: fixed `fixture` / `c1-small-release-branch` for this evidence. |
| `run` | Stable fixture run identity, not a future durable job ID. |
| `provenance` | `measurement: synthetic`, fixed source ID, and `live_baseline: false`. |
| `outcome` | Deterministic `passed` result. Unknown status values fail closed. |
| `metrics` | Latency, normalized token counters, USD ticks, typed tool-failure records, and retry arithmetic. |
| metric object | `{state, value}` where `reported`/`synthetic` require a non-negative integer and `not_reported` requires `null`. |
| `tool_failures` | An array of typed records with a bounded failure class, non-empty `tool_id`, required `model_id` that is `null` or a non-empty string, and a one-based `attempt_number`. |
| `delivery` | CROC-003 only permits `{mode: none, status: not_attempted, commit: null}`. |
| `artifacts` | Unique `{id, kind, path, media_type, sha256}` references to regular files inside the bundle. |

The metric-object vocabulary includes `reported` for the later runtime mapping, but this fixed
synthetic profile intentionally rejects `reported` values. It emits only synthetic and
not-reported observations, so its provenance can never be presented as a CROC-004 direct or
orchestrator baseline.

`cost_usd_ticks` preserves upstream integer units: **1 USD = 10,000,000,000 ticks**. The fixed
synthetic value is an observation fixture, not a price calculation.

Retry arithmetic is `attempts = retries + 1` whenever values are present. Both retry metric objects
must use the same state; `not_reported` values are both `null`.

When prompt, completion, and total token values are present, they share a state and satisfy
`total = prompt + completion`. Cached prompt tokens are either `not_reported` or share that state
and satisfy `cached_prompt <= prompt`; they remain a subset of prompt tokens. If prompt tokens are
not reported, completion, total, reasoning, and cached-prompt tokens must all be not reported—no
zero is invented. Tool-failure records correlate to an existing one-based attempt and use only
`tool_exit_nonzero`, `tool_timeout`, `tool_protocol_error`, `tool_unavailable`, or
`tool_cancelled` classes, plus the bounded `tool_unclassified` class when the producing tool cannot
classify an error. `tool_unclassified` preserves its tool/model/attempt correlation for later
consequential handling, which must route it to review rather than silently accepting it.

## Upstream mapping reserved for later runtime integration

The fixture does not couple to upstream runtime code, but fixes the mapping boundary:

- `crates/codegen/xai-workflow/src/host.rs` `AgentResult` supplies agent identity, success,
  cancellation, `tokens_used`, and `duration_ms`.
- `crates/codegen/xai-workflow/src/host.rs` `WorkflowHostRequest::Telemetry` and the shell
  workflow host preserve named JSON telemetry with a replay marker.
- `crates/codegen/xai-grok-sampling-types/src/conversation.rs` `TokenUsage` defines normalized
  prompt/completion/total/reasoning/cache counters; cached prompt tokens remain a subset of prompt
  tokens rather than being subtracted.
- The same `ConversationResponse` defines nullable `cost_usd_ticks`; sampler response handling
  carries server-reported ticks without pricing inference.

## Commands

```sh
mkdir /tmp/croc-telemetry-bundle
sh fixtures/croc-evaluation/scripts/emit-telemetry.sh /tmp/croc-telemetry-bundle
sh fixtures/croc-evaluation/scripts/validate-telemetry.sh /tmp/croc-telemetry-bundle
sh fixtures/croc-evaluation/scripts/verify-telemetry.sh
```

The last command exercises two clean bundles, forward-reader acceptance, and negative validation
cases. Roll back CROC-003 by deleting this document, the fixture telemetry files, and scripts; no
runtime behavior changes.
