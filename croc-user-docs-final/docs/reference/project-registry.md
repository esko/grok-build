# Project Registry and Policy Reference

```toml
[[project]]
id = "web"
path = "/home/me/src/web"
default_branch = "main"
risk = "medium"

[project.commands]
test = ["pnpm test"]
lint = ["pnpm lint"]
build = ["pnpm build"]

[project.policy]
data_class = "confidential"
allowed_providers = ["xai", "codex", "deepseek"]
local_only_artifacts = ["production_logs"]
allowed_network = ["github.com", "registry.npmjs.org"]
merge = "manual"
max_parallel_writers = 12

[project.delivery]
default = "pr"
branch_template = "croc/{job}/{purpose}"
required_checks = ["test", "lint", "build"]
allow_force_push = false

[project.ui]
launch = "pnpm dev --port {port}"
readiness = "http://127.0.0.1:{port}/health"
base_url = "http://127.0.0.1:{port}"
seed = "pnpm seed:e2e --account {account}"
reset = "pnpm reset:e2e --account {account}"

[project.resources]
max_parallel_writers = 8
max_browsers = 4
account_pool = "e2e_accounts"
```

Project configuration never grants another project's secrets, writable scope, provider access, or network capability. Global policy may narrow it.

```console
croc projects show web
croc projects validate web
croc projects policy web --explain
```

Related: [Permissions](../operations/team-and-permissions.md), [Resources](../operations/resource-scheduling.md), and [Delivery](../guides/git-pr-ci-delivery.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](cli.md) · [Troubleshooting](../operations/troubleshooting.md)
