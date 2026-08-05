# Provider Capability Reference

Croc exposes model roles through native adapters. Available models, prices, and quotas are discovered at runtime; this page describes the stable capability contract.

## xAI / Grok

Provider ID: `xai`.

Grok is the default `fast-coordinator` when configured. It uses upstream Grok Build toolsets, workflow runtime, web capabilities where policy permits, native compaction, and session behavior. It can also fill `strong-planner` or `strong-worker` when the configured model is appropriate.

## Codex

Provider ID: `codex`.

The narrow donor transplant includes ChatGPT OAuth and account status, live model catalog, Responses streaming and continuation, remote compaction V2, Code Mode, provider-aware hosted search, usage/quota reporting, cancellation, errors, and session continuity. Codex is not routed through a lowest-common-denominator chat gateway.

## DeepSeek

Provider ID: `deepseek`.

DeepSeek V4 Flash is the default inexpensive `cheap-worker` candidate when project policy allows it. The adapter preserves thinking/non-thinking tool continuity, required reasoning content across tool turns, supported-field behavior, stable prefix/tool order where useful, provider cache and usage metadata, cancellation, 429/backoff classification, and optional opaque job partitioning.

Typical roles are exploration, mechanical implementation, test generation, review breadth, reduction, bounded repair, and population leaves. Stronger DeepSeek models may fill `strong-worker` after evidence-based escalation.

## Local and OpenAI-compatible endpoints

User-defined provider IDs such as `local` explicitly declare tool, vision, reasoning, usage, context, and authentication capabilities. Croc does not infer Codex-specific or provider-native features from protocol shape alone.

## External CLI adapters

Optional installed harnesses may be executed as subprocesses. An adapter defines lifecycle, session IDs, event streaming, cancellation, working directory, authentication behavior, usage, and capability limits. They are optional executors, not required orchestration services.

## Profile example

```toml
[models.profiles.fast-coordinator]
provider = "xai"
model = "grok-4.5-fast"

[models.profiles.cheap-worker]
provider = "deepseek"
model = "deepseek-v4-flash"

[models.profiles.independent-reviewer]
provider = "codex"
model = "auto"
```

A persisted attempt records the requested profile and resolved provider, model, endpoint behavior, and authentication mode.

## Routing

Project policy filters eligibility before the router considers capability, latency, cost, quota, cache/session continuity, prior failures, and reviewer evidence. Unknown price cannot satisfy a hard cost ceiling without a configured conservative bound. A worker's claim that a task is difficult is not sufficient for escalation.

## Deliberate non-features

Croc does not require LiteLLM, a Reasonix-style proxy/daemon/memory system, semantic cache, or custom compactor. Provider-specific repair is added only after reproducible failures justify it.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](cli.md) · [Troubleshooting](../operations/troubleshooting.md)
