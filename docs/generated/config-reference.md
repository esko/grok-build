# Config Reference — C1

> Generated from `xai_grok_config::croc_project_registry` by `xai-grok-docs-gen`. Do not edit by hand.

## Registry file

- `$XDG_CONFIG_HOME/croc/projects.toml` (falls back to platform config dir + `croc`)
- `schema_version = 1` — unsupported versions fail closed
- Cross-process `fs2` exclusive lock over read-validate-write; `fs_atomic::write_atomically` publish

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

## Fields

| Field | Type | Notes |
|---|---|---|
| `id` | `ProjectId` | `[a-z0-9][a-z0-9._-]{0,62}`, unique, immutable via `add` |
| `path` | `PathBuf` | Canonical non-bare Git worktree root; unique; spaces allowed; descendant → worktree root; bare/non-repo rejected |
| `default_branch` | `string` | Discoverable HEAD or explicit or `main` fallback; existence not required |
| `risk` | `ProjectRisk` | `low`/`medium`/`high` (default `medium`) |
| `commands` | `BTreeMap<string, CommandArgv>` | Exact argv arrays; TOML string via `shlex` on read; empty argv invalid |
| `policy` | `InitialProjectPolicy` | `auto_merge=false`, `max_parallel_writers=1`, `allow_network=false` (conservative defaults) |

## Repository defaults — `.croc/project.toml`

- `schema_version = 1`
- May add missing command defaults (global wins) and only narrow policy (`&&` for bools, `min` for writers)
- Cannot change `id`, `path`, `default_branch`, `risk`; `deny_unknown_fields`

```toml
schema_version = 1

[commands]
lint = ["cargo", "clippy", "--workspace"]

[policy]
max_parallel_writers = 1
allow_network = false
```

## Gate — `croc.jobs_core`

- TOML key `croc.jobs_core: bool`, default `false`
- Precedence: project `.croc/config.toml` overrides user `$XDG_CONFIG_HOME/croc/config.toml` overrides built-in
- Every `croc projects`/`croc job` command checks `JobsCoreGate::load(...).require_enabled()` and fails closed when disabled
- No Cargo feature gate; runtime setting only
