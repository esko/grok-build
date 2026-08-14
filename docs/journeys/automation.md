# Automation Journey — Headless and CI Integration

**Role:** automation

**Prerequisites:** the [New User Journey](new-user.md) completed (register, start, inspect, ship report), a CI or scheduled environment with the `croc` binary and `jq` available, and an event consumer that can restart from a stored sequence number. The headless interface is a stable surface (see [ADR-0019](../../croc-project-plan-final/docs/06-adrs/ADR-0019-provide-a-stable-headless-interface.md) and the [Headless API spec](../../croc-project-plan-final/docs/03-specs/headless-api.md)).

**Outcome:** a headless job is started from a request file, followed to a terminal state over the event stream with idempotent restarts, and its verified commit or PR plus ship report are consumable by your CI — with failures surfaced as CI failures, not logs.

## Steps

1. **Read the machine contract.** Study [Headless and CI usage](../../croc-user-docs-final/docs/guides/headless-and-ci.md) and the [CLI reference](../../croc-user-docs-final/docs/reference/cli.md): machine modes write JSON to stdout and diagnostics to stderr; exit classes distinguish invalid request, permission, approval required, unavailable resource, failed job, transient infrastructure, stale state, and internal consistency failure.
2. **Write the request file.** Include the objective, projects, mode, budget (cost and duration bounds), and delivery target:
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
   The budget is the hard bound — unknown prices cannot satisfy a hard cost ceiling without a configured bound (see [Observability and costs](../../croc-user-docs-final/docs/operations/observability-and-costs.md) and [limits and failure modes](../../croc-user-docs-final/docs/operations/limits-and-failure-modes.md)).
3. **Start and capture the job id.** Async start succeeds when the job is durably accepted:
   ```sh
   croc job start --request request.json --format json > start.json
   JOB_ID=$(jq -r .job_id start.json)
   ```
4. **Follow the event stream.** Consume events from sequence 0 in JSONL, exactly once per job:
   ```sh
   croc events follow --job "$JOB_ID" --after-seq 0 --format jsonl
   ```
   Event types and fields are defined in the [Events reference](../generated/events-reference.md) and the [Events spec](../../croc-project-plan-final/docs/03-specs/events.md).
5. **Restart idempotently.** On reconnect or CI retry, restart the follower from the last sequence number you stored and deduplicate event IDs — replays are safe and append-only (see [ADR-0008](../../croc-project-plan-final/docs/06-adrs/ADR-0008-persist-jobs-with-append-only-local-events.md) and the [Headless API spec](../../croc-project-plan-final/docs/03-specs/headless-api.md)).
6. **Handle approvals and gates.** If the job reaches an approval-required state, drive it through the documented approval flow (`croc job approve`) with a machine-readable approver identity, then continue following. Gate outcomes and infrastructure failures arrive as typed findings — classify them and fail the CI step accordingly (see the [Security Journey](security.md) step 6).
7. **Read the terminal evidence.** When the job reaches a terminal state, consume the ship report and the delivery pointer (commit or PR) from the job state, and let your CI verify the delivered artifact.

**Operational result:** your CI run ends with the job in a terminal state, the event stream consumed exactly once from a stored sequence, and a verified commit or PR with Croc metadata plus a readable ship report — the run is restart-safe and machine-checkable end to end.

## Next Steps

- Drive multi-job programs headlessly: see the [Program Operator Journey](program-operator.md).
- Enforce security gates in the same pipeline: see the [Security Journey](security.md).
- Confirm compatibility constraints before automation at scale: see the [Upstream Migrant Journey](upstream-migrant.md).

## Related Reference

- [Headless and CI usage](../../croc-user-docs-final/docs/guides/headless-and-ci.md)
- [CLI reference](../../croc-user-docs-final/docs/reference/cli.md)
- [Events reference](../generated/events-reference.md)
- [Git, PR, and CI delivery](../../croc-user-docs-final/docs/guides/git-pr-ci-delivery.md)
- [Observability and costs](../../croc-user-docs-final/docs/operations/observability-and-costs.md)
- [ADR-0019 — stable headless interface](../../croc-project-plan-final/docs/06-adrs/ADR-0019-provide-a-stable-headless-interface.md)
- [Headless API spec](../../croc-project-plan-final/docs/03-specs/headless-api.md)
- [Events spec](../../croc-project-plan-final/docs/03-specs/events.md)
- [Git delivery spec](../../croc-project-plan-final/docs/03-specs/git-delivery.md)
