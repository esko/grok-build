# Extending Croc

Supported extension surfaces include `.croc/agents/*.md`, skills and commands, coordinator-selected prompt fragments, model profiles/endpoints, evaluator definitions, gates, public/internal toolset presets, observer hooks, and optional subprocess adapters.

Extensions cannot grant themselves providers, tools, network, secrets, or writable paths beyond project policy. Evaluators declare resources and sandboxes; subprocess adapters receive scoped environments and working directories.

Pstack-style material belongs in small fragments—grounding, architecture challenge, adversarial review, evidence review, synthesis—not mandatory workflow families.

```toml
[evaluators.bundle-size]
version = "1.0.0"
kind = "scalar"
command = "./scripts/measure-bundle {candidate}"
metric = "bytes"
direction = "minimize"
```

Calibrate before automatic widening. Existing upstream agents and skills remain supported when their schemas and tools are compatible; `croc migrate inspect` reports differences.

Related: [Differences from upstream](../differences-from-upstream.md), [Provider capabilities](../reference/provider-capabilities.md), and [Project policy](../reference/project-registry.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
