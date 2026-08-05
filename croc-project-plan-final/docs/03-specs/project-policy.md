# Project Policy Specification

```toml
[project.policy]
data_class = "confidential"
allowed_providers = ["xai", "codex"]
denied_providers = ["deepseek"]
local_only_artifacts = ["screenshots", "production_logs"]
allowed_network = ["github.com", "registry.npmjs.org"]
allow_external_cli = ["codex"]
merge = "manual"
max_parallel_writers = 8

[project.policy.secrets]
allow = ["github:repo-write", "test:staging-account"]
```

Policy resolution returns an allowed capability set or a structured denial naming the controlling rule. Provider fallback never broadens permissions.
