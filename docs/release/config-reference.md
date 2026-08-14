# Croc Configuration Reference

This reference documents every setting the Croc runtime reads. Wire-level
details (exact field names, validation rules, schema versions) are
generated from the Rust definitions and drift-checked by CI — see the
generated [config reference](../generated/config-reference.md),
[CLI reference](../generated/cli-reference.md), and
[events reference](../generated/events-reference.md). This page is the
narrative layer: what each file is for, where it lives, and how settings
combine.

---

## 1. Files at a glance

| File | Purpose | Created by |
|---|---|---|
| `$XDG_CONFIG_HOME/croc/config.toml` | User settings, including the `croc.jobs_core` gate | you |
| `.croc/config.toml` (project) | Project-local settings; overrides user config | you |
| `$XDG_CONFIG_HOME/croc/projects.toml` | The project registry (`schema_version = 1`) | `croc projects add` |
| `<project>/.croc/project.toml` | Per-repository command defaults and policy narrowing | you |
| `$XDG_DATA_HOME/croc/jobs/<job-id>/events.jsonl` | Job event log (append-only, fsynced, authoritative) | `croc job start` |
| `$XDG_DATA_HOME/croc/jobs/<job-id>/job.json` | Materialized job cache (rebuildable from the log) | runtime |
| `$XDG_DATA_HOME/croc/jobs/<job-id>/artifacts/` | Job artifacts (`work_packet.json`, `approval.json`, `ship_report.md`, gate results, ...) | runtime |

`XDG_CONFIG_HOME` and `XDG_DATA_HOME` fall back to the platform config
and data directories when unset.

## 2. The gate: `croc.jobs_core`

Every `croc projects` and `croc job` command checks the `JobsCoreGate`
and **fails closed** when it is disabled — there is no Cargo feature gate,
only this runtime setting.

```toml
# $XDG_CONFIG_HOME/croc/config.toml  (user-wide)
[croc]
jobs_core = true
```

```toml
# <project>/.croc/config.toml  (project-local override)
[croc]
jobs_core = true
```

Precedence (highest first):

1. project `.croc/config.toml`;
2. user `$XDG_CONFIG_HOME/croc/config.toml`;
3. built-in default: `false`.

## 3. The project registry: `projects.toml`

`$XDG_CONFIG_HOME/croc/projects.toml`, `schema_version = 1` (unsupported
versions fail closed). Written under a cross-process `fs2` exclusive lock
and published atomically; every read-validate-write cycle is
locked.

```toml
schema_version = 1

[[project]]
id = "api"
path = "/work/acme-api"
default_branch = "main"
risk = "medium"

[project.commands]
test = ["cargo", "test", "--workspace"]

[project.policy]
auto_merge = false
max_parallel_writers = 1
allow_network = false
```

| Field | Type | Rules |
|---|---|---|
| `schema_version` | integer | Must be `1` |
| `id` | `ProjectId` | `[a-z0-9][a-z0-9._-]{0,62}`, unique, immutable via `add` |
| `path` | path | Canonical non-bare Git worktree root; unique; spaces allowed; bare/non-repo rejected |
| `default_branch` | string | Discoverable HEAD, explicit value, or `main` fallback; existence not required |
| `risk` | `ProjectRisk` | `low` / `medium` / `high` (default `medium`) |
| `commands` | map | Exact argv arrays (TOML strings parsed with `shlex`); empty argv invalid |
| `policy` | table | Conservative defaults: `auto_merge = false`, `max_parallel_writers = 1`, `allow_network = false` |

Registry commands: `croc projects add|list|show|validate` (see the
generated CLI reference). `validate` checks one project, the current
repository, or `--all`.

## 4. Repository defaults: `.croc/project.toml`

A project may carry a `.croc/project.toml` (`schema_version = 1`) that
the registry merges when resolving the project's effective settings:

```toml
schema_version = 1

[commands]
lint = ["cargo", "clippy", "--workspace"]

[policy]
max_parallel_writers = 1
allow_network = false
```

Rules:

- May **add** missing command defaults (global wins on duplicates) and
  only **narrow** policy: booleans combine with `&&`, writers with `min`.
- Cannot change `id`, `path`, `default_branch`, or `risk`.
- Unknown fields are rejected (`deny_unknown_fields`).

## 5. Job parameters and work packets

`croc job start` takes `name`, `intent`, and optional `--parameters`
(free-form JSON). The coordinator→worker handoff is the **work packet**
(`xai_grok_config::croc_work_packet`, `schema_version = 1`):
`objective`, `acceptance_criteria`, `constraints`, `exclusions`,
`decisions`, `risk`, `verification`, `budgets`
(`max_tool_calls`, `max_wall_clock_secs`, both > 0). Validation is
strict: required fields non-empty, `deny_unknown_fields`, unsupported
schema versions fail closed. Example:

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

## 6. Environment variables

| Variable | Effect |
|---|---|
| `XDG_CONFIG_HOME` | Config root (`croc/config.toml`, `croc/projects.toml`) |
| `XDG_DATA_HOME` | Data root (`croc/jobs/...`) |
| `PATH`, `HOME`, `TMPDIR` | Used by fixture verifiers and worktree tooling; no provider or network use in the release flow |

## 7. Security notes

- The gate fails closed: disabled gate = no registry or job commands.
- Secrets: credential-shaped keys are rejected in event payloads; the
  security review is a release checklist gate (see
  [RELEASE-CHECKLIST.md](RELEASE-CHECKLIST.md)).
- Symlinked artifact paths fail closed; unknown artifact files are
  preserved but not listed.
- The event log is append-only with fsynced acceptance; `job.json` is a
  rebuildable cache, never the source of truth.

## 8. Related

- [User guide](user-guide.md) — end-to-end flow.
- [Generated config reference](../generated/config-reference.md) —
  byte-exact registry and gate tables from the Rust definitions.
- [Upgrade path](upgrade-path.md) — what changes when migrating from
  Grok Build.
