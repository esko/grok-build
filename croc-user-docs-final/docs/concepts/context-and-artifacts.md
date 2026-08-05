# Context and Artifact Management

Croc treats context as a budgeted resource. Large jobs fail when every agent carries every file, transcript, decision, and log.

## Role-specific context

- **Coordinator:** current intent, compact inventories, decisions, population metrics, gate status, and user messages.
- **Explorer:** one search question, target project or slice, read-only tools, and a strict result schema.
- **Planner:** intent, subsystem maps, architecture constraints, and unresolved decisions.
- **Worker:** one unit brief, relevant interfaces and examples, allowed scope, and verification commands.
- **Reviewer:** original intent, selected decisions, the artifact or diff, rubric, and evidence tools.
- **Reducer:** a bounded group of typed results, not original repository context unless needed to resolve contradictions.

## Artifact references

An agent result can contain:

```json
{
  "summary": "Two call sites still depend on the legacy field.",
  "artifacts": [
    {"id":"art-9f3","type":"inventory","sha256":"..."},
    {"id":"art-a11","type":"test-log","sha256":"..."}
  ]
}
```

The coordinator can inspect the artifact on demand without permanently carrying its contents.

## Compaction

Provider-native or upstream Grok Build compaction summarizes a session when needed, but durable intent and artifacts do not depend on one model's conversation memory. A compacted or replaced provider session can continue from the work packet and artifact index.

## Project field guide

Projects may maintain a small agent-authored field guide for surprising reusable facts, such as an undocumented build prerequisite or a counterintuitive lifecycle invariant. Entries require source evidence, freshness metadata, and a strict size budget. The guide is periodically pruned; it is not a transcript archive.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
