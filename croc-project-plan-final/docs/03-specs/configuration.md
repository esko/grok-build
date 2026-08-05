# Configuration Specification

## Precedence

1. command-line flags;
2. project `.croc/config.toml`;
3. user `~/.config/croc/config.toml`;
4. built-in defaults.

Secrets are referenced through environment variables or the host secret mechanism and are never serialized into effective-config output.

## Example

```toml
[coordinator]
profile = "fast-coordinator"
model = "grok-4.5-fast"

[jobs]
store = "~/.local/share/croc/jobs"
max_active = 8

[population]
max_agents = 1024
max_concurrency = 96
initial_search_width = 4
reduction_fan_in = 8

[models.profiles.cheap-worker]
provider = "deepseek"
model = "deepseek-v4-flash"
thinking = "adaptive"

[gates.auto_fix]
test = 3
lint = 3
review = 1
ci = 3

[herdr]
enabled = true
emit_jsonl = "~/.local/state/croc/events.jsonl"
```

## Validation

Configuration validation rejects impossible budgets, unknown project IDs, insecure artifact paths, mutually exclusive provider options, and population concurrency above agent budget. `croc config explain` reports the source of every effective value.
