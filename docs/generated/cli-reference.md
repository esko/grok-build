# CLI Reference — C1

> Generated from Rust definitions by `xai-grok-docs-gen`. Do not edit by hand; CI fails on drift (`cargo test -p xai-grok-docs-gen`).

Gate: every `croc projects` and `croc job` command requires `croc.jobs_core = true` (user `$XDG_CONFIG_HOME/croc/config.toml` or project `.croc/config.toml`; built-in default is disabled).

## croc projects — project registry (CROC-020)

| Command | Description |
|---|---|
| `croc projects add` | Register a local Git project (id, path, --default-branch, --risk) |
| `croc projects list` | List registered projects |
| `croc projects show` | Show one project with effective repository defaults |
| `croc projects validate` | Validate one project, the current repository, or --all |

### Examples

```sh
# Enable the C1 gate (project-local override wins over user config):
mkdir -p .croc && printf '[croc]\njobs_core = true\n' > .croc/config.toml

# Register the fixture repository (path may contain spaces — quoted as one argv):
cargo run -p xai-grok-pager-bin -- croc projects add demo "fixtures/croc-evaluation/seed" --risk low
cargo run -p xai-grok-pager-bin -- croc projects list --format json
cargo run -p xai-grok-pager-bin -- croc projects show demo --format json
cargo run -p xai-grok-pager-bin -- croc projects validate --all --format json
```

## croc job — job lifecycle (CROC-022)

| Command | Description | Required params |
|---|---|---|
| `croc job start` | Create and start a Croc job (name, intent, parameters) | name, intent, parameters |
| `croc job show` | Show a job's materialized state and lifecycle views | job_id |
| `croc job pause` | Pause a running job | job_id, reason |
| `croc job resume` | Resume a paused job | job_id |
| `croc job cancel` | Cancel a job from any non-terminal state | job_id, reason |
| `croc job artifacts` | List a job's artifacts (optional --kind filter) | job_id, kind |
| `croc job list` | List all jobs with current state | — |
| `croc job steer` | Record a coordinator steer instruction durably (coordinator tool) | job_id, instruction |
| `croc job approve` | Record an approval artifact for a job (coordinator tool) | job_id, approver |

Notes:

- `steer` and `approve` are coordinator tools (`job_steer`, `job_approve`) sharing the same `JobLifecycleService`; they are not `croc job` CLI subcommands but are documented here as part of the C1 lifecycle surface.
- `artifacts` lists `artifacts/<kind>.json` under the job directory; `list` enumerates all jobs.
- Every transition is fsynced by the CROC-021 store before the CLI/tool reports success.

### Examples

```sh
# Start a job (idempotent key derived from CLI pid + timestamp; coordinator uses tool:job_start:<uuid>):
cargo run -p xai-grok-pager-bin -- croc job start --name "demo-fix" --intent "Apply evaluator patch in worktree" --format json
cargo run -p xai-grok-pager-bin -- croc job show <job-id> --format json
cargo run -p xai-grok-pager-bin -- croc job pause <job-id> --reason "awaiting review" --format json
cargo run -p xai-grok-pager-bin -- croc job resume <job-id> --format json
cargo run -p xai-grok-pager-bin -- croc job cancel <job-id> --reason "superseded" --format json
cargo run -p xai-grok-pager-bin -- croc job artifacts <job-id> --format json
```
