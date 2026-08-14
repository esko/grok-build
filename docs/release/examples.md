# Croc Worked Examples

Every example here is runnable offline against the committed fixtures and
the binary built from this workspace. They assume the setup from the
[user guide](user-guide.md): gate enabled, `croc` aliased to
`cargo run -p xai-grok-pager-bin -- croc`, and
`XDG_CONFIG_HOME=/tmp/croc-config XDG_DATA_HOME=/tmp/croc-data` exported.

> Paths may contain spaces: quote the path as one argv and the registry
> resolves the canonical worktree root.

---

## Example 1 — Single-project job, end to end

Register one project (git-init a copy of the C1 seed first):

```sh
WORKSPACE="$(git rev-parse --show-toplevel)"
mkdir -p /tmp/croc-ex1 && cd /tmp/croc-ex1
mkdir -p proj && cp -r "$WORKSPACE/fixtures/croc-evaluation/seed/." proj/
(cd proj && git init -q && git add -A && git commit -qm init)
croc projects add demo /tmp/croc-ex1/proj --risk low
```

Start, inspect, and complete the job:

```sh
croc job start --name "demo-fix" \
  --intent "Apply the evaluator patch in a worktree" --format json
# {"success":true,"message":"job started","job_id":"018a...","data":{...}}

croc job show 018a... --format json
# {"job_id":"018a...","state":"running","event_count":2,
#  "metadata":{"name":"demo-fix","intent":"Apply the evaluator patch in a worktree",...}}

croc job artifacts 018a... --format json
# {"success":true,"job_id":"018a...","artifacts":["work_packet.json",...]}
```

Complete with the 7-field ship report (schema v1) via the shared
`job_complete` coordinator tool (the same service behind the CLI — there
is no separate completion subcommand). All fields must be non-empty, and
the transition to `succeeded` is durable before success:

```json
{ "job_id": "018a...",
  "report": {
    "schema_version": 1,
    "outcome": "Patch applied and verified",
    "behavior_change": "Seed source unchanged; candidate worktree patched",
    "verification": "visible tests green; held-out evaluator green",
    "risk": "No provider or network exercised",
    "findings": "One pre-existing failure reproduced and fixed in candidate",
    "unresolved_items": "None",
    "delivery_pointer": "candidate worktree removed after proof" } }
```

Retrying the same completion is a no-op; completing with a different
report after `succeeded` fails closed.

## Example 2 — Multi-project jobs with isolated targeting

Two projects, two jobs, zero shared writers. Materialize and register
both fixtures:

```sh
mkdir -p /tmp/croc-ex2 && cd /tmp/croc-ex2
for name in api pricing; do
  mkdir -p "$name"
  cp -r "$WORKSPACE/fixtures/croc-baselines/medium/." "$name/"
  (cd "$name" && git init -q && git add -A && git commit -qm init)
done
croc projects add api /tmp/croc-ex2/api --risk medium
croc projects add pricing /tmp/croc-ex2/pricing --risk low
```

Start one job per project. The agent targeting (`project_id`, `cwd`) is
resolved at the spawn boundary: each agent works in its **own standalone
worktree copy** of the registered project — never in your checkout.

```sh
croc job start --name "api-fix" \
  --intent "Fix the inventory bug; visible tests must pass" \
  --parameters '{"project_id":"api","cwd":"."}' --format json

croc job start --name "pricing-check" \
  --intent "Verify totals against the held-out evaluator" \
  --parameters '{"project_id":"pricing","cwd":"."}' --format json
```

Both jobs are visible in one store, tracked independently:

```sh
croc job list --format json
# two jobs, each with its own state and event log
croc job show <api-job-id> --format json
croc job show <pricing-job-id> --format json
```

Steer each job durably (steers are per-job, monotonic, fsynced):

```json
{ "job_id": "<api-job-id>",
  "instruction": "Prefer minimal patch; do not touch tests/ scaffolding" }
{ "job_id": "<pricing-job-id>",
  "instruction": "Report the discrepancy instead of fixing silently" }
```

Prove isolation — the primary checkouts never change:

```sh
(cd /tmp/croc-ex2/api && git status --porcelain)   # empty
(cd /tmp/croc-ex2/pricing && git status --porcelain)  # empty
sh "$WORKSPACE/fixtures/croc-evaluation/scripts/verify.sh"
```

Complete both jobs with ship reports (Example 1 shows the shape), then
confirm terminal states and read the reports back.

## Example 3 — Interruption: pause, resume, cancel

```sh
croc job start --name "interrupted" --intent "Demo interruption" --format json
croc job pause <job-id> --reason "awaiting review" --format json
croc job show <job-id> --format json        # state: paused
croc job resume <job-id> --format json
croc job show <job-id> --format json        # state: running
croc job cancel <job-id> --reason "superseded" --format json
croc job show <job-id> --format json        # state: cancelled (terminal)
```

Every transition is idempotent: retrying `pause` or `resume` with the
same reason dedups on the store's idempotency key and is a no-op.
Cancellation is accepted from any non-terminal state; a terminal job
accepts no further events.

## Example 4 — Work packet and topology planning

A job's work packet drives deterministic topology planning (CROC-032):
high-risk work is never parallelized, low-risk partitionable work may fan
out, and the inherited budget caps the worker count.

```sh
croc job start --name "topology-demo" \
  --intent "Show risk-driven topology" \
  --parameters '{"work_packet": {
      "schema_version": 1,
      "objective": "Plan one low-risk partitionable unit",
      "acceptance_criteria": ["plan is sequential for high risk"],
      "constraints": ["no provider calls"],
      "exclusions": [],
      "decisions": [],
      "risk": "low",
      "verification": ["cargo test"],
      "budgets": {"max_tool_calls": 20, "max_wall_clock_secs": 600}}}' \
  --format json
```

The planner is a pure function: same packet, same risk, same budget ⇒
same plan, every time.

## Example 5 — Gate fail-closed behavior

With no `croc.jobs_core = true` anywhere, every registry and job command
fails closed:

```sh
XDG_CONFIG_HOME="/tmp/croc-empty" croc projects list --format json
# gate error: croc.jobs_core is disabled
XDG_CONFIG_HOME="/tmp/croc-empty" croc job list --format json
# gate error: croc.jobs_core is disabled
```

Enable it per project or per user (project-local wins), as shown in the
[user guide](user-guide.md).

## Example 6 — JSON output for tooling

All commands accept `--format json`; results are stable `serde_json`
values, so scripts and the TUI render one schema:

```sh
croc projects list --format json
# {"projects":[{"id":"api","path":"/tmp/croc-ex2/api",...},...]}
croc job list --format json
croc job show <job-id> --format json
```

Event records in `$XDG_DATA_HOME/croc/jobs/<job-id>/events.jsonl` are one
JSON object per line (schema v1, monotonic sequence, owner-epoch fencing,
idempotency keys) — the durable source of truth for every job.

## Also see

- [User guide](user-guide.md) — the full flow from scratch.
- [Config reference](config-reference.md) — every setting.
- [Upgrade path](upgrade-path.md) — migrating from Grok Build.
- [Release checklist](RELEASE-CHECKLIST.md) — the release gates.
