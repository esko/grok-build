# Models and Providers

Croc uses native adapters so each provider retains its own authentication, streaming, tool-use continuity, compaction, cache, and quota behavior.

## Typical role allocation

- Fast Grok model: interactive coordinator.
- Strong Grok or Codex: architecture, difficult planning, and consequential final judgment.
- DeepSeek V4 Flash: broad exploration, mechanical implementation, tests, review breadth, reduction, and repair.
- DeepSeek V4 Pro or another strong model: escalation when cheaper workers repeatedly fail.

These are defaults, not permanent rules. Configure role profiles rather than hardcoding model names into prompts.

## Provider commands

```console
croc auth login codex
croc models list
croc models test deepseek/deepseek-v4-flash
croc config explain models.profiles.cheap-worker
```

## Why no universal gateway is required

A generic gateway can simplify endpoints but often loses provider-specific advantages or protocol requirements. Croc normalizes orchestration metadata while allowing adapters to remain specialized.

## Detailed capabilities

See the [provider capability reference](../reference/provider-capabilities.md) for Codex OAuth/Responses/compaction/Code Mode/search/quota behavior, DeepSeek thinking/cache/concurrency semantics, and optional external CLI adapters.
## Permissions before optimization

Project policy filters providers and authentication modes before price or latency. See [Choose a provider](../getting-started/choose-a-provider.md) and [Team and permissions](../operations/team-and-permissions.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
