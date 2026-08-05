# North Star

## Product promise

Croc is the terminal control plane for autonomous software work. The user talks to one coordinator. The coordinator can operate across projects, delegate to different model providers, scale from one worker to a large population, recover durable jobs after interruption, and surface only decisions that require human judgment.

The product should feel less like configuring a workflow engine and more like briefing a capable technical lead.

## What success looks like

A successful system has the following properties:

- **One conversational front door.** The coordinator remains responsive and explains only consequential state.
- **Adaptive execution.** A trivial change may use one worker and one test. A migration may use dozens of isolated workers. A novel algorithm may use population search and an executable score.
- **Bounded coordination.** Large populations do not become large meetings. Most workers interact with isolated artifacts and evaluators, while fan-in remains hierarchical and compact.
- **Preserved intent.** Objectives, acceptance criteria, constraints, exclusions, and decisions survive every handoff.
- **Independent evidence.** Tests, benchmarks, type checks, screenshots, traces, and narrow reviewers determine whether work survives.
- **Cheap horizontal compute.** Fast, inexpensive models perform most exploration, mechanical implementation, test generation, and reduction. Expensive intelligence is reserved for decisions where it changes the outcome.
- **Native operation.** Core orchestration, job persistence, routing, gates, and telemetry live in the Croc Rust process, built by extending upstream Grok Build. Herdr provides terminal visibility, not orchestration.
- **Low ceremony.** The system does not force every task through planning, architecture, review panels, or swarms. Every extra agent and phase must earn its place.

## The governing abstraction

The system has two execution modes:

1. **Adaptive job** — the default. The coordinator constructs a task-specific execution graph from small primitives.
2. **Program job** — used when work spans many independent units, multiple repositories, restarts, or a duration longer than a single context.

Quality gates, population search, UI exploration, review ensembles, and repair are operations that either mode may invoke. They are not separate mandatory workflow families.

## End-state interaction

```text
User
  │ outcome, constraints, steering
  ▼
Fast coordinator
  │ WorkPacket + dynamic execution plan
  ▼
Durable job runtime
  ├── grounding/exploration workers
  ├── optional planner and plan challenger
  ├── isolated implementation workers
  ├── UI explorers and chaos testers
  ├── deterministic evaluators
  ├── narrow independent reviewers
  └── bounded repair workers
  │
  ▼
Evidence-backed ship report or a focused human decision
```

## Anti-goals

The project must not become:

- A second generic DAG engine beside Grok's existing workflow runtime.
- A large catalog of named procedures that the coordinator tries to match to every request.
- A dependency on CAO, OMP, LiteLLM, No Mistakes, pstack, or a separate orchestration daemon.
- A system where workers chat with every other worker or negotiate shared ownership.
- A system that equates commits, tokens, agent count, or lines of code with progress.
- A provider abstraction that erases native cache, reasoning, compaction, or session behavior.
- A memory platform or vector database before ordinary artifacts and repository documentation prove insufficient.

## Decision heuristic

When uncertain, prefer the design that:

1. preserves user intent more directly;
2. introduces fewer permanent concepts;
3. keeps mutable ownership isolated;
4. produces cheaper and stronger verification;
5. can be deleted if the experiment fails.
