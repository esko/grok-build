# Experiment: Cursor Harness Lessons

## Research question

Which coordination controls from Cursor's redesigned swarm improve Croc at realistic concurrency without requiring Cursor's custom version-control system or assuming extreme commit throughput?

## What Cursor redesigned

The improvement was not simply a better worker prompt. Cursor changed the harness so that coordination happened at observable ownership and artifact boundaries.

### Dynamic planner/worker tree

A planner decomposes the objective and delegates bounded leaves. The tree expands only where work is independently drainable. Expensive models hold architecture and decomposition context; cheaper workers consume most implementation tokens. This reduces context contamination and lets planner quality amortize across many workers.

### Single ownership for shared design decisions

Two subtrees are not allowed to independently choose the same architecture boundary. Agents may generate evidence and alternative designs in parallel, but one planner owns the decision. This prevents internally coherent subtrees from producing incompatible global models.

### Shared design artifacts and reconciliation

Important decisions are written into shared artifacts. When planners contradict one another, a separate reconciler resolves the disagreement before dependent work continues. The decision record includes rejected alternatives so later agents do not reopen settled questions accidentally.

### Isolated writers and neutral integration

Workers own separate writable state. A worker encountering unfamiliar changes does not merge them from partial context. A neutral integration agent receives both sides, the governing decision, and verification commands.

### Hotspot and package-proliferation controls

The harness measures files and modules that attract excessive writers or conflicts. A file can be temporarily blocked from further parallel writes while an outside agent decomposes it. Package count, duplicate abstractions, code growth, conflict density, and churn become architecture-health signals rather than after-the-fact style concerns.

### Controlled cross-scope changes

A worker may make a focused foundational change outside its original leaf when necessary, but it must record the rationale and expected downstream breakage. Compiler and test failures then reveal dependent adaptation work. This is safer than either forbidding every cross-scope correction or allowing silent broad edits.

### Decorrelated review

Reviewers vary model family, context slice, transcript access, rubric, and evidence view. No single lens catches everything. Agreement is weighted by independent evidence and diversity rather than raw vote count.

### Bounded agent-authored Field Guide

Agents may preserve surprising, reusable repository knowledge, but under a strict size budget and with evidence pointers. The guide is pruned rather than becoming a transcript dump.

### External held-out evaluator

Progress is measured by behavior, tests, and held-out queries instead of commits, lines, tokens, or self-reported completion. This is what makes large-scale search useful: weak or conflicting work can be discarded cheaply.

## Why the redesign mattered

The earlier run created extreme churn and conflict concentration. The redesigned harness produced fewer conflicts, fewer duplicated packages, less code, and better held-out behavior. The transferable lesson is not that every project needs the same hierarchy. It is that unconstrained population activity must be bounded by decision ownership, isolated mutation, architecture-health signals, compact evidence, and a reliable evaluator.

## Mechanisms to test independently

1. Planner owns each shared design boundary.
2. Isolated worker ownership with neutral integration.
3. Shared design-decision artifacts and contradiction detection.
4. File-hotspot, conflict, churn, code-growth, and package-proliferation telemetry.
5. Temporary write serialization or decomposition for an overgrown hotspot.
6. Controlled, recorded cross-scope foundational changes.
7. Decorrelated review lenses.
8. Bounded, evidence-backed agent-authored Field Guide.
9. Pilot-first dynamic tree expansion.

## Do not copy initially

- a custom high-throughput VCS;
- assumptions about thousands of commits per second;
- compile-checked references from source code to design documents;
- unrestricted intentional breakage;
- a fixed planner hierarchy independent of the task;
- global worker communication or self-assigned locking.

Git worktrees, append-only decisions, one writer per workspace, and measurable integration pressure are sufficient until a benchmark proves otherwise.

## Trial design

Run the same medium multi-module build under four arms:

1. flat self-assignment;
2. planner/worker tree only;
3. tree plus neutral integration and decision ownership;
4. tree plus hotspot control, Field Guide, and decorrelated review.

Repeat with at least one migration-like task and one architecture-heavy task. Hold user intent, model allocation, tool access, and evaluator constant where possible.

## Metrics

Measure:

- held-out behavior and acceptance-criterion coverage;
- conflict count and conflict concentration by file;
- duplicated modules or abstractions;
- package count and architecture drift;
- total code and unnecessary churn;
- planner and worker token distribution;
- integration and reducer cost;
- time to first verified unit and final completion;
- reviewer finding novelty and false-positive rate;
- number of human decisions required.

## Adoption rule

Adopt each mechanism only when it improves verified quality or materially reduces integration cost without imposing significant overhead on small jobs. Mechanisms remain independently disableable so a negative experiment can remove complexity cleanly.
