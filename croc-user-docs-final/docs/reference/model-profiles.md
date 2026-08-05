# Model Profiles

Canonical built-in roles:

- `fast-coordinator`
- `strong-planner`
- `cheap-worker`
- `strong-worker`
- `independent-reviewer`
- `vision-explorer`
- `reducer`

```toml
[models.profiles.fast-coordinator]
provider = "xai"
model = "grok-4.5-fast"

[models.profiles.cheap-worker]
provider = "deepseek"
model = "deepseek-v4-flash"
thinking = "adaptive"
max_output_tokens = 12000

[models.profiles.independent-reviewer]
provider = "codex"
model = "auto"
```

Canonical provider IDs include `xai`, `codex`, `deepseek`, and user-defined IDs such as `local`. Jobs record resolved provider, model, endpoint behavior, and authentication mode.

Policies include `cheapest-eligible`, `fastest-eligible`, `private`, `local-only`, and `reproducible`. Project policy filters eligibility first. Unknown price cannot satisfy a hard cost limit without a configured bound. Quota fallbacks remain within policy.

Escalation requires evidence such as repeated verification failure or invalid tool behavior, not self-reported difficulty alone.

Related: [Provider choice](../getting-started/choose-a-provider.md), [Capabilities](provider-capabilities.md), and [Registry](project-registry.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](cli.md) · [Troubleshooting](../operations/troubleshooting.md)
