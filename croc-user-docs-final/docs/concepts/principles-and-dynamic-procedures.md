# Principles and Dynamic Procedures

Croc deliberately avoids asking you to choose among a large catalog of fixed workflows. The coordinator creates a small, task-specific procedure from reusable execution primitives and evidence rules.

## What stays fixed

The system enforces durable invariants:

- user intent, constraints, exclusions, and decisions survive handoffs;
- one owner decides each shared architecture boundary;
- writable workers operate in isolated scopes;
- reviewers do not edit what they judge;
- repair loops and delegation depth are bounded;
- consequential unknowns fail toward a focused human decision;
- completed work is supported by tests, traces, benchmarks, screenshots, or other inspectable evidence;
- jobs, events, artifacts, and provider usage remain auditable.

## What remains adaptive

The coordinator decides whether the current job needs:

- no explicit planner at all;
- repository explorers;
- a strong architecture planner and a different-model challenger;
- one implementation worker or a partitioned population;
- candidate search against an executable evaluator;
- hypothesis generation and falsification;
- several narrow review lenses;
- UI design exploration or GUI chaos testing;
- a durable program frontier across restarts.

A small, obvious change should not pay for every capability. A large migration should not be forced through the same shape as a concurrency redesign.

## Where pstack fits

Croc adapts useful pstack principles and prompt ideas—ground before judging, compare structurally different designs, require evidence, preserve rejected alternatives, and verify observable behavior. It does not import pstack's workflow catalog or runtime.

The product stores concise prompt fragments for grounding, architecture challenge, implementation briefs, review, repair, and synthesis. The coordinator composes only the fragments justified by the work packet. Stable safety and lifecycle behavior lives in code and schemas rather than ever-growing prompts.

## Role-specific context and tools

Explorers receive read-only search tools. Implementers receive hashline editing and scoped commands inside one workspace. Reviewers receive read-only evidence tools. UI navigators receive sandboxed computer-use tools. This keeps prompts shorter, reduces accidental capability, and preserves provider cache stability.

You express the outcome and constraints. You normally do not need to say “run workflow X.” You may still steer the strategy explicitly when the strategy itself matters.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
