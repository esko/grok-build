# Choose and Configure a Provider

You need at least one provider. The simplest setup uses the same capable model for coordinator and worker; later you can add a fast coordinator, cheap workers, and a decorrelated reviewer.

## xAI

```console
croc auth login xai
croc models test xai/grok-4.5-fast
```

## Codex through ChatGPT OAuth

```console
croc auth login codex
croc models test codex/auto
```

The native adapter preserves the documented Codex catalog, stream, compaction, hosted-search, and usage behavior.

## DeepSeek API

```console
export DEEPSEEK_API_KEY='...'
croc auth status deepseek
croc models test deepseek/deepseek-v4-flash
```

DeepSeek is well suited to inexpensive bounded exploration, implementation slices, tests, review lenses, reducers, and repair. Project data policy is checked before routing.

## Local or OpenAI-compatible endpoint

```toml
[providers.local]
kind = "openai-compatible"
base_url = "http://127.0.0.1:8000/v1"
api_key_env = "LOCAL_LLM_API_KEY"
models = ["local-coder"]

[providers.local.capabilities]
tools = true
vision = false
reasoning = "unknown"
usage = "reported"
```

Compatibility is explicit; Croc does not assume every endpoint supports Codex-specific features.

## Authentication, price, quota, and privacy

```console
croc auth status
croc models list --pricing
croc models test --configured
```

Prices are labeled provider-reported, configured, cached, or unknown. Unknown price cannot satisfy a hard cost ceiling unless you configure a conservative bound. Quota fallback uses only providers allowed by project policy.

Useful routing policies include `private`, `local-only`, `reproducible`, `cheapest-eligible`, and `fastest-eligible`.

Next: [Quickstart](quickstart.md), [Model profiles](../reference/model-profiles.md), or [Team and permissions](../operations/team-and-permissions.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
