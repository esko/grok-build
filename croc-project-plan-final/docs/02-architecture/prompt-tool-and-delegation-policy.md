# Prompt, Toolset, and Delegation Policy

## Purpose

The project should benefit from pstack's strongest principles and prompts without converting them into fixed workflow families or a large permanent instruction block. Stable behavior belongs in tools, types, schemas, tests, budgets, and repository structure. Prompts provide task-local judgment where code cannot decide safely.

## Prompt library, not workflow catalog

Maintain a small library of focused prompt fragments:

- repository grounding and subsystem mapping;
- architecture alternatives and tradeoff analysis;
- adversarial plan challenge;
- implementation brief generation;
- evidence-required review;
- bounded repair;
- candidate comparison and synthesis;
- UI task evaluation and GUI anomaly verification.

The coordinator composes only the fragments required by the current `WorkPacket`. It does not select a named pstack workflow and does not automatically run grounding, architecture arenas, review panels, or population search for every task.

Prompt fragments must define an outcome, evidence contract, scope, forbidden work, and output schema. They should avoid step-by-step micromanagement unless the sequence itself is a safety invariant.

## Role-specific toolsets

Use the smallest toolset that supports the role:

| Role | Default capabilities |
|---|---|
| Coordinator | project/job/workflow/status, compact read/search, planning, user decision, web where policy allows |
| Explorer | read, grep, list, LSP, repository-map output; no writes |
| Planner | read, grep, list, artifact read/write, design-decision output; no repository writes |
| Implementer | hashline edit, scoped shell, tests, artifact output inside one assigned workspace |
| Reviewer | read, grep, read-only shell, findings output; no repository writes |
| Repair worker | same bounded write scope as the failed unit plus the originating verification command |
| UI navigator | sandboxed computer-use actions, screenshot/DOM/accessibility/network capture; no production credentials |
| GUI verifier | read-only trace and evidence inspection; no navigation mutation unless reproducing in a reset sandbox |

Tool schemas and ordering remain stable within a provider/role profile to improve predictability and provider cache reuse.

## Context policy

The coordinator should remain context-clean. Explorers return compact subsystem maps and evidence pointers rather than raw file dumps. Workers receive derived unit briefs containing only relevant intent, decisions, files, commands, and constraints. Large outputs are written as artifacts and referenced by digest.

Initial controls:

- per-role maximum output size;
- bounded grep and test output with full logs stored separately;
- structured results for explorers, reviewers, reducers, and verifiers;
- prompt and tool-schema digests in attempt telemetry;
- stable provider prefix where the protocol benefits from prefix caching.

Later, telemetry may justify content-hash-based duplicate-read detection or a lazy in-process repository map. Read deduplication begins in observation-only mode because repeated reads can be intentional after a file changes or context is compacted.

## Delegation depth and budget

Default delegation is shallow:

```text
coordinator
  ├── leaf worker
  └── optional workstream lead
        └── leaf worker
```

The runtime enforces a global inherited agent-call budget and maximum depth. A child cannot reset or expand the parent's budget. Unrestricted recursive subagents are prohibited. A workstream lead is justified only when a coherent subtree has enough independently drainable work to reduce coordinator fan-in.

## Planning and challenge

The fast coordinator plans directly for local, reversible, pattern-following work. It delegates architecture planning when the task crosses subsystems, introduces a durable protocol or state model, has meaningful concurrency or security implications, is hard to reverse, or has several plausible whole-system designs.

For consequential plans:

1. the coordinator grounds the task;
2. one design owner proposes the plan;
3. a different model family or decorrelated reviewer challenges assumptions and interfaces;
4. the coordinator records the selected decision and rejected alternatives;
5. workers receive the resolved boundary rather than competing authority.

Parallel agents may gather evidence or generate alternatives, but exactly one owner selects each shared architecture boundary.

## DeepSeek-specific policy

DeepSeek V4 Flash is integrated directly through a small provider adapter. Preserve reasoning/tool-call protocol requirements, deterministic serialization, stable prompt/tool ordering, cache telemetry, pinned continuity, bounded retries, and result-size controls.

Do not port a Reasonix-style proxy, runtime, daemon, memory layer, semantic cache, custom compactor, or general harness. Add provider-specific repair only after recorded failures reveal a recurring, narrowly fixable pattern.

## Plugin boundary

Repository playbooks, prompt fragments, examples, and project-specific verification instructions may live in upstream-compatible `.grok` content or Croc-specific `.croc` project files. Durable job state, routing, isolation, budgets, gates, and population control remain native Rust runtime responsibilities. Plugins are content bundles, not an in-process orchestration ABI.
