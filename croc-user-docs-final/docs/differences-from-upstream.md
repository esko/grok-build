# What This Adds to Upstream Grok Build

This version retains current upstream Grok Build as its permanent foundation and adds a coordinated product layer. It does not replace upstream with Open Grok or another harness.

## Added

- multi-project registry and explicit project/cwd execution;
- durable jobs, append-only events, typed artifacts, steering, approvals, reconciliation, and restart recovery;
- work packets that preserve objectives, acceptance criteria, constraints, exclusions, decisions, verification, risk, and budgets;
- adaptive jobs for ordinary work and program jobs for long, independently drainable frontiers;
- elastic population widening, stopping, reservations, hierarchical reduction, and marginal-yield telemetry;
- bounded delegation depth and role-specific toolsets;
- typed findings, read-only review, separate bounded repair, and infrastructure-failure classification;
- architecture-health signals for conflict hotspots, churn, and package proliferation;
- a concise prompt/principle library inspired by pstack without importing its workflow catalog;
- UI design exploration and GUI chaos testing with evidence capture and sandbox policy;
- Herdr lifecycle event integration;
- user-facing job, budget, population, decision, and artifact commands.

## Native Codex capabilities added to current upstream

- ChatGPT OAuth;
- live model catalog;
- Responses streaming and tool-call continuity;
- remote compaction V2;
- Code Mode;
- provider-aware hosted search;
- usage and quota reporting.

Open Grok is used only as a documented one-time donor for these capabilities.

## Direct DeepSeek support

The adapter supports DeepSeek V4 Flash and stronger escalation profiles while preserving thinking/tool-call semantics, stable provider prefixes, cache metadata, high-concurrency backoff, cancellation, and usage accounting. DeepSeek is used heavily for cheap horizontal exploration and execution when evidence can filter the output.

## Changed

- The built-in orchestrator becomes the primary conversational front door.
- Agent procedures are generated from primitives instead of selected from fixed workflow families.
- Provider routing uses grounded work packets and observed execution evidence rather than the raw prompt alone.
- Large outputs are stored as artifacts and referenced compactly.
- Large populations remain collections of isolated trajectories; they do not become all-to-all agent meetings.

## Preserved

- upstream Rust architecture and workflow runtime;
- native hashline editing;
- provider-specific toolsets, cache behavior, session continuity, and compaction;
- terminal-first operation;
- ordinary focused coding-agent use when orchestration is unnecessary.

## Deliberately not added

- CAO or another orchestrator above Croc;
- a required LiteLLM gateway, No Mistakes executable, pstack runtime, or Reasonix runtime;
- OMP/Pi-derived architecture;
- an external coordination daemon;
- unrestricted recursive subagents or all-to-all worker chat;
- a vector database, semantic memory, or generic RAG layer;
- Morph Fast Apply/Compact before native paths are measured;
- a custom VCS before Git worktrees become a proven bottleneck;
- Herdr as an authority over job correctness.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../README.md) · [CLI reference](reference/cli.md) · [Troubleshooting](operations/troubleshooting.md)
