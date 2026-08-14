# Program Operator Journey — Running Multi-Job Programs

**Role:** program-operator

**Prerequisites:** the [New User Journey](new-user.md) completed (register, start, inspect, ship report), a host that can run the detached supervisor, at least two repositories registered as projects, and authority for multi-project budget spend. Program jobs expose a durable frontier of units for long, multi-repository, or independently deliverable work (see [Program jobs](../../croc-user-docs-final/docs/concepts/program-jobs.md) and [ADR-0022](../../croc-project-plan-final/docs/06-adrs/ADR-0022-model-program-units-as-first-class-operational-objects.md)).

**Outcome:** a detached program job runs across both repositories with a prioritized unit frontier you can inspect, reorder, and recover from an interruption — and at least one unit delivered to its target with evidence intact.

## Steps

1. **Start the supervisor detached.** The job keeps running outside your terminal session:
   ```sh
   croc supervisor start --detach
   ```
   See [Job supervisor](../../croc-user-docs-final/docs/operations/job-supervisor.md) and [ADR-0016](../../croc-project-plan-final/docs/06-adrs/ADR-0016-use-an-optional-in-process-job-supervisor.md).
2. **Start the program job.** Follow [Operating a program job](../../croc-user-docs-final/docs/guides/program-operations.md):
   ```sh
   croc job start --mode program --project api --project web "Migrate both applications to the new authentication session format."
   ```
   Note the job id; the coordinator plans a frontier of units, each with dependencies, project, writable scope, attempt history, candidate, verification, and integration.
3. **Inspect the frontier.** See what exists and what is queued:
   ```sh
   croc job show <job> --frontier
   croc job units list <job> --state queued
   croc job units show <job> <unit>
   ```
4. **Prioritize.** Move the critical-path unit to the front so the frontier converges in the order you need:
   ```sh
   croc job units priority <job> web-session-reader 100
   ```
5. **Retry, skip, or invalidate units.** Correct the frontier when reality intervenes — retry with a stronger profile, skip what left release scope, or invalidate a unit whose premise broke, cascading to its downstream units:
   ```sh
   croc job units retry <job> parser-migration --profile strong-worker
   croc job units skip <job> legacy-demo --reason "removed from release scope"
   croc job units invalidate <job> session-schema --downstream
   ```
6. **Exercise recovery.** Interrupt the supervisor (or the machine), restart it, and confirm the program resumes replay-safe from durable state — pause/cancel are observed at safe boundaries, restart is replay-safe, and ownership epochs prevent stale side effects (see [Recovery](../../croc-user-docs-final/docs/operations/recovery.md), [ADR-0008](../../croc-project-plan-final/docs/06-adrs/ADR-0008-persist-jobs-with-append-only-local-events.md), and the [Supervisor spec](../../croc-project-plan-final/docs/03-specs/supervisor.md)).
7. **Close out delivered units.** For each delivered unit, read its ship report from the job artifacts (same `croc job artifacts <job>` surface as the new-user journey) and confirm the delivery target — commit or PR — exists with Croc metadata.

**Operational result:** the program job holds a frontier where at least one unit reached its delivery target with verification evidence and a ship report, the priority you set is visible in `croc job units list`, and one interruption was recovered with no lost or duplicated work — your program loop is observable and resumable.

## Next Steps

- Tune how units are generated and scored: see the [Population Experimenter Journey](population-experimenter.md).
- Run programs headlessly and follow them over the event stream: see the [Automation Journey](automation.md).
- Review delivered UI units in the gallery: see the [UI/QA Journey](ui-qa.md).

## Related Reference

- [Operating a program job](../../croc-user-docs-final/docs/guides/program-operations.md)
- [Program jobs (concept)](../../croc-user-docs-final/docs/concepts/program-jobs.md)
- [Job supervisor](../../croc-user-docs-final/docs/operations/job-supervisor.md)
- [Recovery](../../croc-user-docs-final/docs/operations/recovery.md)
- [Resource scheduling](../../croc-user-docs-final/docs/operations/resource-scheduling.md)
- [Limits and failure modes](../../croc-user-docs-final/docs/operations/limits-and-failure-modes.md)
- [ADR-0003 — adaptive jobs and program jobs](../../croc-project-plan-final/docs/06-adrs/ADR-0003-use-adaptive-jobs-and-program-jobs.md)
- [Program units spec](../../croc-project-plan-final/docs/03-specs/program-units.md)
- [Supervisor spec](../../croc-project-plan-final/docs/03-specs/supervisor.md)
