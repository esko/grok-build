# Project Data, Provider, and Permission Policy

Routing begins with permission, not price.

```text
Project data:  confidential
Source:        xAI and Codex allowed
Screenshots:   local only
DeepSeek:      denied by project policy
Network:       GitHub and package registries
Secrets:       test account; repository PR write
Merge:         manual approval
```

```toml
[project.policy]
data_class = "confidential"
allowed_providers = ["xai", "codex"]
denied_providers = ["deepseek"]
local_only_artifacts = ["screenshots", "production_logs"]
allowed_network = ["github.com", "registry.npmjs.org"]
merge = "manual"
```

Global policy may narrow this. Job options can narrow further but cannot broaden access. Workers receive scoped secret references, not every secret in the supervisor environment.

```console
croc projects policy web --explain
```

A denied profile returns the controlling rule and eligible alternatives. The first release is local and single-user; team policy can be versioned and audit artifacts shared, but remote multi-user control is later scope.

Related: [Security](../reference/security-and-privacy.md), [Provider choice](../getting-started/choose-a-provider.md), and [Registry](../reference/project-registry.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](troubleshooting.md)
