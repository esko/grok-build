# Product and Engineering Principles

## 1. Fixed invariants, dynamic procedures

The product defines safety, ownership, evidence, and persistence contracts. The coordinator decides the procedure for each task.

## 2. Smallest sufficient topology

Start with the minimum number of agents and roles that can produce evidence. Widen only when marginal value remains positive.

## 3. Preserve intent as data

Objectives, acceptance criteria, constraints, exclusions, and decisions are typed artifacts. They are not repeatedly paraphrased through prompts.

## 4. Separate mutable ownership

One worker owns one writable workspace or artifact. Shared state is serialized through explicit integration mechanisms.

## 5. Parallelize uncertainty and coverage, not one coherent decision

Use populations for independent units, alternative hypotheses, candidates, UI perspectives, and review lenses. Give each architecture boundary one decision owner.

## 6. Verification before persuasion

Executable tests, benchmarks, compatibility checks, screenshots, traces, and reproduction scripts outrank confident prose.

## 7. Cheap breadth, expensive judgment

Fast inexpensive models perform leaf work. Strong models are reserved for decomposition, architecture, unresolved ambiguity, and final consequential judgment.

## 8. Context is a budgeted artifact

Do not forward transcripts. Store large evidence externally and return structured summaries with pointers.

## 9. Bounded autonomy

Retries, repair attempts, nesting depth, cost, time, and agent count are bounded and observable.

## 10. Let measured failures justify complexity

Do not add a service, cache, router, memory system, or editing mechanism based on speculative benefit.

## 11. Architecture health is runtime health

Track file hotspots, conflict density, package proliferation, repeated reversals, and integration cost—not just test pass rate.

## 12. Encode durable lessons below the prompt

Move stable rules into schemas, types, tests, tools, and repository structure. Keep prompts concise enough for models to exercise judgment.
