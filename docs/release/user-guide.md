# Croc User Guide

Croc is a job-oriented extension of Grok Build: it registers the Git
projects you care about, runs tracked jobs against them, and keeps every
job's state durable on disk so you can inspect, steer, pause, resume, or
cancel it. This guide takes a fresh user from an empty machine to a
completed multi-project job. Nothing here requires a provider call or
network access.

The wire-level details (exact JSON shapes, event and state names, schema
versions) live in the generated references under `docs/generated/`
(CLI reference, config reference, states, events, ship report, work
packet) — this guide uses them without duplicating their tables.

---

## 1. Prerequisites

- A checkout of the Croc repository (this repository), with the Rust
  toolchain (pinned 1.94.0 on Darwin; see `docs/implementation/status.md`
  for the current host record).
- `git` (used to materialize fixture repositories and project worktrees).
- Nothing else. The whole guide runs offline.

Build the `croc` binary once:

```sh
cargo build -p xai-grok-pager-bin
```

The binary is `target/debug/xai-grok-pager`. Throughout this guide,
`croc ...` means the same binary invoked through cargo:

```sh
alias croc='cargo run -p xai-grok-pager-bin -- croc'
```

## 2. Enable the C1 gate

Every `croc projects` and `croc job` command is gated on the runtime
setting `croc.jobs_core`, which defaults to **disabled** (fail closed).
Enable it per project or per user:

```sh
# Project-local override (wins over user config):
mkdir -p .croc && printf '[croc]\njobs_core = true\n' > .croc/config.toml

# Or user-wide:
mkdir -p "$XDG_CONFIG_HOME/croc" && printf '[croc]\njobs_core = true\n' > "$XDG_CONFIG_HOME/croc/config.toml"
```

Precedence: project `.croc/config.toml` > user `$XDG_CONFIG_HOME/croc/config.toml` >
built-in default (`false`). All settings are documented in the
[config reference](config-reference.md).

## 3. Register your projects

Croc works on **registered projects**: local Git repositories with a
stable `id`. Register as many as you need — the registry is the
multi-project foundation, and every project gets its own job lifecycle
later in this guide.

The repository ships offline fixtures that are not themselves Git
repositories, so materialize a git-initialized copy of each one:

```sh
WORKSPACE="$(git rev-parse --show-toplevel)"
mkdir -p /tmp/croc-first && cd /tmp/croc-first

# Project A: the C1 evaluation seed
mkdir -p proj-a && cp -r "$WORKSPACE/fixtures/croc-evaluation/seed/." proj-a/
(cd proj-a && git init -q && git add -A && git commit -qm init)

# Project B: the medium offline baseline
mkdir -p proj-b && cp -r "$WORKSPACE/fixtures/croc-baselines/medium/." proj-b/
(cd proj-b && git init -q && git add -A && git commit -qm init)
```

Register both (paths may contain spaces; quote them as one argv):

```sh
XDG_CONFIG_HOME="/tmp/croc-config" cargo run -p xai-grok-pager-bin -- \
  croc projects add api /tmp/croc-first/proj-a --risk medium
XDG_CONFIG_HOME="/tmp/croc-config" cargo run -p xai-grok-pager-bin -- \
  croc projects add pricing /tmp/croc-first/proj-b --risk low
```

Verify:

```sh
XDG_CONFIG_HOME="/tmp/croc-config" cargo run -p xai-grok-pager-bin -- croc projects list --format json
XDG_CONFIG_HOME="/tmp/croc-config" cargo run -p xai-grok-pager-bin -- croc projects validate --all --format json
```

The registry is stored at `$XDG_CONFIG_HOME/croc/projects.toml`
(`schema_version = 1`; unsupported versions fail closed). Each project has
an `id`, canonical non-bare Git path, `default_branch`, `risk`
(`low`/`medium`/`high`), optional command defaults, and conservative
policy defaults (`auto_merge = false`, `max_parallel_writers = 1`,
`allow_network = false`). Repository defaults can be layered from
`.croc/project.toml` inside the project — see the
[config reference](config-reference.md).

## 4. Your first job

Jobs are durable records with a lifecycle: `created → running → paused ⇄
resumed → succeeded | failed | cancelled`. Every transition is fsynced by
the store **before** the command reports success, so what you see is what
is durable.

Start a job with a name, an intent, and optional parameters:

```sh
export XDG_CONFIG_HOME="/tmp/croc-config" XDG_DATA_HOME="/tmp/croc-data"
croc job start --name "api-fix" --intent "Apply the evaluator patch in a worktree" --format json
# → { "success": true, "job_id": "<uuid>", ... }
```

`--parameters` is free-form JSON; when you have a work packet (the
coordinator→worker handoff, schema v1), pass it there. The generated
[work packet schema](../generated/schemas/work-packet-v1.md) defines the
fields: `objective`, `acceptance_criteria`, `constraints`, `exclusions`,
`decisions`, `risk`, `verification`, `budgets`.

Observe the job:

```sh
croc job list --format json
croc job show <job-id> --format json
# → { "state": "running", "event_count": 2, "metadata": { "name": "api-fix", ... }, ... }
```

Interrupt and resume at will — every command is idempotent:

```sh
croc job pause <job-id> --reason "awaiting review" --format json
croc job resume <job-id> --format json
croc job cancel <job-id> --reason "superseded" --format json   # only if you change your mind
```

## 5. Steer and approve

Coordinators steer jobs and record approvals with the shared lifecycle
tools (`job_steer`, `job_approve` — the same service behind the CLI):

```json
{ "job_id": "<job-id>", "instruction": "Prefer minimal patches; keep evaluator/ out of the seed" }
{ "job_id": "<job-id>", "approver": "croc" }
```

Steers are persisted durably per job (`steers.jsonl`, monotonic
sequence); approvals are a last-wins `approval.json` artifact.

## 6. A multi-project job

Multi-project means: **multiple registered projects, and work that runs
in isolated per-project worktrees**. When a workflow spawns an agent for a
registered project (agent options carry `project_id` and/or `cwd`), Croc
resolves the target against the registry and materializes a **standalone
worktree copy** of that project:

- the agent's working directory is inside the worktree copy — never your
  checkout (the primary repository is never modified);
- every agent gets its own worktree, so two agents — even on the same
  project — never share a writer;
- the worktree is removed after success, cancel, or any early return
  (idempotent cleanup).

With the two projects from section 3, run one job per project:

```sh
# Job 1 targets project "api":
croc job start --name "api-fix" \
  --intent "Fix the inventory bug; verify with the visible tests" \
  --parameters '{"project_id": "api", "cwd": ".", "work_packet": {"schema_version": 1, "objective": "Fix the inventory bug", "acceptance_criteria": ["visible tests pass"], "constraints": ["no new dependencies"], "exclusions": [], "decisions": [], "risk": "medium", "verification": ["cargo test"], "budgets": {"max_tool_calls": 80, "max_wall_clock_secs": 1200}}}' \
  --format json

# Job 2 targets project "pricing":
croc job start --name "pricing-check" \
  --intent "Verify pricing totals against the held-out evaluator" \
  --parameters '{"project_id": "pricing", "cwd": "."}' \
  --format json
```

Both jobs live in one durable store; each is tracked separately:

```sh
croc job list --format json
# both jobs, each with its own state
croc job show <api-job-id> --format json
croc job show <pricing-job-id> --format json
```

The work packet's `risk` and the registered project's `risk` feed the
topology planner (CROC-032): high-risk work is never parallelized
(`Sequential`), low-risk partitionable work may fan out, and the inherited
budget caps the worker count. The plan is deterministic and can be read
back per job; execution of that plan is a later milestone (evaluators and
repair loops are on the roadmap, not in this release).

Artifacts stay per job:

```sh
croc job artifacts <api-job-id> --format json
# work_packet.json, approval.json, gate results, ship_report.md (when complete)
```

Isolation is the point: after both jobs finish, the primary checkouts
(`/tmp/croc-first/proj-a`, `/tmp/croc-first/proj-b`) are byte-identical
to what you committed. Verify with the fixture's own verifier:

```sh
sh "$WORKSPACE/fixtures/croc-evaluation/scripts/verify.sh"
# Asserts the manifest, scenario contracts, and that the primary checkout
# stays unchanged after patching a worktree.
```

## 7. Completing a job

A job completes with a **ship report** — the 7-field, versioned
completion record (schema v1): `outcome`, `behavior_change`,
`verification`, `risk`, `findings`, `unresolved_items`,
`delivery_pointer`. All seven fields must be non-empty; completing a job
publishes the report (`artifacts/ship_report.md`) and transitions the job
to `succeeded` in one idempotent step. Retrying the same completion is a
no-op; completing with a different report after success fails closed.

```json
{ "job_id": "<api-job-id>",
  "report": {
    "schema_version": 1,
    "outcome": "Inventory bug fixed and verified",
    "behavior_change": "Fixed pricing totals; no public API changed",
    "verification": "cargo test -p inventory passes; held-out evaluator green",
    "risk": "No external integration was exercised",
    "findings": "One defect repaired: integer overflow on discount path",
    "unresolved_items": "None",
    "delivery_pointer": "worktree removed; diff documented in report" } }
```

Read the report back at any time (`job_ship_report`); a missing report is
reported as absent, not as an error.

## 8. Where state lives

| What | Where |
|---|---|
| Gate config | `.croc/config.toml` (project) or `$XDG_CONFIG_HOME/croc/config.toml` (user) |
| Project registry | `$XDG_CONFIG_HOME/croc/projects.toml` |
| Repository defaults | `<project>/.croc/project.toml` |
| Job event log | `$XDG_DATA_HOME/croc/jobs/<job-id>/events.jsonl` (append-only, fsynced, authoritative) |
| Job cache | `$XDG_DATA_HOME/croc/jobs/<job-id>/job.json` (rebuildable from the log) |
| Artifacts | `$XDG_DATA_HOME/croc/jobs/<job-id>/artifacts/` (`work_packet.json`, `approval.json`, `ship_report.md`, ...) |
| Steers | `$XDG_DATA_HOME/croc/jobs/<job-id>/steers.jsonl` |

`XDG_CONFIG_HOME`/`XDG_DATA_HOME` fall back to the platform config/data
directories when unset. The event log is the only source of truth:
`job.json` is regenerated from it when stale, and recovery handles a torn
tail (never a torn middle).

## 9. Troubleshooting

| Symptom | Cause / fix |
|---|---|
| `croc projects ...` fails with a gate error | `croc.jobs_core` is disabled; set it in `.croc/config.toml` or user config (section 2) |
| `projects add` rejects a path | Path must be a canonical non-bare Git worktree root; `git init` the directory first |
| `projects add` rejects a registry file | `schema_version` unsupported or an unknown field; the registry fails closed |
| `job start` reports an error after a crash | A retry may mint a fresh job (store `create` has no cross-job idempotency); documented, not papered over |
| Job directory surprises | Unknown artifact files are preserved but not listed; symlinked artifact paths fail closed |
| Command seems to hang | Every transition fsyncs before success; this is durable acceptance, not a bug |

## 10. What's next

- [Worked examples](examples.md) — single-project, multi-project, and
  interruption scenarios with full transcripts.
- [Config reference](config-reference.md) — every setting, file, and
  precedence rule.
- [Upgrade path](upgrade-path.md) — migrating from Grok Build.
- [Release checklist](RELEASE-CHECKLIST.md) — what a release must satisfy
  before shipping (mirrored by the executable gate
  `job_lifecycle::release_checklist::verify_release_readiness`).
- Generated references: [CLI](../generated/cli-reference.md),
  [config](../generated/config-reference.md),
  [events](../generated/events-reference.md),
  [states](../generated/states-reference.md), and the
  [tutorial](../generated/tutorial.md) (CROC-073) — the byte-exact,
  drift-checked layer.
