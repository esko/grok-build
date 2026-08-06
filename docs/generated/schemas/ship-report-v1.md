# Ship Report — Schema v1

> Generated from `xai_grok_shell::croc::job_lifecycle::ship_report::ShipReport` (SHIP_REPORT_SCHEMA_VERSION=1) by `xai-grok-docs-gen`. Do not edit by hand.

Artifact: `<job-dir>/artifacts/ship_report.md` (canonical name `ship_report.md`). JSON form is the same 7 fields plus `schema_version`.

| Field | Type | Notes |
|---|---|---|
| `schema_version` | `u32` | Must be 1 |
| `outcome` | `string` | What the job accomplished |
| `behavior_change` | `string` | What changed and what did not |
| `verification` | `string` | How the job proved its claims |
| `risk` | `string` | What remains uncertain or risky |
| `findings` | `string` | Defects found and repaired |
| `unresolved_items` | `string` | What remains open |
| `delivery_pointer` | `string` | Where the delivered work lives |

All 7 seam fields must be non-empty after trim; `deny_unknown_fields`; unsupported `schema_version` fails closed.

## Markdown rendering

```markdown
# Ship Report

Report schema version: 1

## Outcome

...

## Behavior Change

...

## Verification

...

## Risk

...

## Findings

...

## Unresolved Items

...

## Delivery Pointer

...
```
