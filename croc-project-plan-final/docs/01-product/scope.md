# Scope and Non-Goals

## In scope for the first complete release

- Extend upstream Grok Build's orchestrator rather than introduce another coordinator runtime.
- Register and inspect multiple local projects.
- Start, inspect, steer, pause, resume, cancel, and approve durable jobs.
- Persist job events and typed artifacts locally.
- Generate task-specific workflows from a compact set of primitives.
- Support adaptive and program jobs.
- Use isolated worktrees and explicit mutable ownership.
- Support native Grok, Codex, and DeepSeek workers.
- Use a fast default coordinator and configurable stronger planners/reviewers.
- Implement typed findings, gates, bounded repair, and human escalation.
- Implement population widening, stopping, reduction, and telemetry.
- Support UI design exploration and exploratory/chaos interaction testing as optional capabilities.
- Emit lifecycle events usable by Herdr.
- Preserve hashline as the preferred native editing path.

## Explicitly out of scope initially

- CAO or another orchestrator above Grok.
- OMP/Pi-derived runtime architecture.
- LiteLLM as a universal gateway.
- A required No Mistakes executable.
- A Reasonix-style proxy, daemon, alternate runtime, semantic cache, memory layer, or custom compactor.
- Importing the entire pstack workflow catalog; only measured prompt fragments and principles are adapted.
- A new distributed scheduler, database server, or control plane.
- All-to-all agent communication.
- Unbounded recursive subagent spawning.
- A vector database, semantic memory service, or generic RAG layer.
- Morph Fast Apply or Compact before native paths are measured.
- A custom VCS replacing Git before real measured throughput requires it.
- A graphical IDE.
- Treating plugins as a native orchestration ABI; plugins remain content and integration bundles.

## Later candidates

- In-process direct Morph WarpGrep integration after A/B measurement.
- External CLI adapters for already installed Claude Code, Antigravity, or other harnesses.
- Remote execution pools.
- Shared team job stores.
- Learned population policies after sufficient telemetry exists.
