# Headless and CI Usage

## Request file

```json
{
  "schema_version": 1,
  "objective": "Audit authentication changes and open a PR for verified fixes.",
  "projects": ["api"],
  "mode": "adaptive",
  "budget": {"max_cost_usd": 4, "max_duration": "20m"},
  "delivery": {"target": "pr"}
}
```

```console
croc job start --request request.json --format json > start.json
JOB_ID=$(jq -r .job_id start.json)
croc events follow --job "$JOB_ID" --after-seq 0 --format jsonl
```

Restart followers from the last sequence and deduplicate event IDs.

## Idempotency and approvals

```console
croc job start --request request.json   --idempotency-key "$CI_PIPELINE_ID-auth-audit" --format json
```

A matching retry returns the existing operation; conflicting reuse fails. Headless policy may pause, fail, or use a preauthorized answer for `awaiting_user`, but it never invents a product decision.

## Export

```console
croc job export "$JOB_ID" artifacts/
```

The async start command succeeds when durably accepted. Waiting wrappers distinguish approval, failed job, transient infrastructure, stale state, and internal inconsistency.

Related: [CLI](../reference/cli.md), [Events](../reference/events.md), and [Supervisor](../operations/job-supervisor.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
