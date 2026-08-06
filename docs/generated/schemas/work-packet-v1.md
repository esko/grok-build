# Work Packet — Schema v1

> Generated from `xai_grok_config::croc_work_packet::WorkPacket` (WORK_PACKET_SCHEMA_VERSION=1) by `xai-grok-docs-gen`. Do not edit by hand.

| Field | Type | Notes |
|---|---|---|
| `schema_version` | `u32` | Must be 1 |
| `objective` | `string` | Non-empty — what the worker must achieve |
| `acceptance_criteria` | `string[]` | At least one non-empty criterion |
| `constraints` | `string[]` | Invariants the worker must respect |
| `exclusions` | `string[]` | Explicit non-goals |
| `decisions` | `Decision[]` | Coordinator decisions (question/choice/rationale) |
| `risk` | `RiskLevel` | low | medium | high |
| `verification` | `string[]` | At least one verification step |
| `budgets` | `Budgets` | max_tool_calls, max_wall_clock_secs > 0 |

Validation: objective non-empty; `acceptance_criteria` ≥1 non-empty; `verification` ≥1 non-empty; each `Decision { question, choice, rationale }` non-empty; `Budgets { max_tool_calls, max_wall_clock_secs }` >0; `deny_unknown_fields`; unsupported `schema_version` fails closed.

```json
{
  "schema_version": 1,
  "objective": "Implement the Croc work packet type",
  "acceptance_criteria": ["round trip preserves all fields"],
  "constraints": ["no new dependencies"],
  "exclusions": ["do not modify lib.rs"],
  "decisions": [{"question": "...", "choice": "...", "rationale": "..."}],
  "risk": "medium",
  "verification": ["cargo test -p xai-grok-config"],
  "budgets": {"max_tool_calls": 80, "max_wall_clock_secs": 1200}
}
```
