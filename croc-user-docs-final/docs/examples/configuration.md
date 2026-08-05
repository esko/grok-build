# Configuration Examples

## Lean single-machine setup

```toml
[coordinator]
profile = "fast-coordinator"

[jobs]
max_active = 3

[population]
max_agents = 128
max_concurrency = 16
initial_search_width = 4

[models.profiles.cheap-worker]
provider = "deepseek"
model = "deepseek-v4-flash"
```

## Higher-concurrency experiment workstation

```toml
[population]
max_agents = 1024
max_concurrency = 96
initial_search_width = 8
reduction_fan_in = 8

[budgets]
default_max_cost_usd = 10
default_max_wall_time = "4h"
```

## Conservative approval policy

```toml
[approval]
low_risk = "auto"
medium_risk = "before_merge"
high_risk = "before_write"
unknown_finding = "ask_user"
```

## UI test project

```toml
[[project]]
id = "dashboard"
path = "/work/dashboard"

[project.ui]
launch = "pnpm dev"
base_url = "http://127.0.0.1:3000"
seed = "pnpm e2e:seed"
reset = "pnpm e2e:reset"

[project.policy]
max_parallel_writers = 8
```

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
