# Croc, Grok Build, and Grok

Three similar names appear in this documentation:

- **Croc** is the product described here. Its command is `croc`, its product-owned configuration lives under `.croc` and the XDG `croc` directories, and its branches default to `croc/...`.
- **Grok Build** is the upstream xAI codebase Croc follows and extends.
- **Grok** is also the name of xAI models. Croc may use Grok models through the canonical `xai` provider ID.

Croc preserves upstream-compatible direct coding behavior and existing `.grok/agents` or other upstream content where compatibility requires it. Croc-specific project policy, durable-job configuration, evaluators, and delivery settings use `.croc` so product state is not confused with the upstream namespace.

Open Grok appears only in maintainer-facing provenance because selected Codex capabilities are transplanted from it as a documented donor. It is not Croc's upstream and is not installed by users.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [Migration](../migration-from-upstream.md) · [Differences from upstream](../differences-from-upstream.md)
