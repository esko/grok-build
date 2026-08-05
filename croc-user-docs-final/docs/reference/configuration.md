# Configuration Reference

## Files

```text
~/.config/croc/config.toml       user defaults
~/.config/croc/projects.toml     project registry
<repo>/.croc/config.toml         Croc project policy and job defaults
<repo>/.grok/                     preserved upstream Grok Build agents/content when supported
<repo>/AGENTS.md                 repository agent instructions
```

Precedence is command line, project config, user config, then built-in defaults.

## Main sections

### Coordinator

```toml
[coordinator]
profile = "fast-coordinator"
model = "grok-4.5-fast"
```

### Jobs

```toml
[jobs]
store = "~/.local/share/croc/jobs"
max_active = 8
artifact_retention_days = 30
```

### Populations

```toml
[population]
max_agents = 1024
max_concurrency = 96
initial_search_width = 4
reduction_fan_in = 8
duplicate_stop_ratio = 0.80
```

### Model profiles

```toml
[models.profiles.cheap-worker]
provider = "deepseek"
model = "deepseek-v4-flash"
thinking = "adaptive"

[models.profiles.independent-reviewer]
provider = "codex"
model = "auto"
```

### Gates

```toml
[gates.auto_fix]
test = 3
lint = 3
review = 1
ci = 3
```

### Herdr

```toml
[herdr]
enabled = true
emit_jsonl = "~/.local/state/croc/events.jsonl"
```

Run `croc config explain` to see the effective value and source of every setting.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](cli.md) · [Troubleshooting](../operations/troubleshooting.md)
