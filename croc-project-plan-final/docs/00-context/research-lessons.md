# Research Lessons

This project borrows mechanisms from recent multi-agent systems without copying their workflows wholesale.

## Cursor's redesigned swarm

Cursor's newer swarm replaced an effectively uncontrolled population with a dynamic planner/worker tree. Planners own decomposition and architecture decisions; workers execute bounded leaves. The redesign also added coordination mechanisms where problems became observable:

- a version-control layer able to observe collisions at swarm speed;
- explicit prevention of two delegated subtrees deciding the same design question;
- shared design documents and a reconciler for contradictory planner decisions;
- neutral conflict-resolution agents instead of asking context-poor workers to merge;
- megafile detection that blocks new commits until an outside agent decomposes the hotspot;
- controlled permission for a worker to make a focused cross-scope breaking change with recorded rationale;
- decorrelated review lenses;
- a line-budgeted, agent-authored field guide for surprising reusable knowledge;
- an external held-out evaluator rather than activity metrics.

The result was dramatically less churn: fewer commits and conflicts, a stable package structure, much less code, and better held-out behavior.

## Transferable lessons

1. **The task topology should grow from the problem.** Do not select a fixed workflow family first.
2. **Design decisions need one owner.** Parallelize evidence and alternatives; serialize the actual boundary decision.
3. **Coordination belongs at artifact boundaries.** Detect collisions, oversized modules, and contradictory decisions where they become concrete.
4. **Workers should not merge their own collisions.** Use isolated ownership and a neutral integration path.
5. **Architecture health is an operational signal.** Track conflict density, hotspot fan-in, package proliferation, churn, and code growth.
6. **Review benefits from decorrelation.** Different context slices, rubrics, and model families catch different failures.
7. **Cheap workers become valuable after ambiguity is collapsed.** Planner efficiency affects total worker cost.
8. **The evaluator determines whether scaling is useful.** Without a reliable score, more trajectories can become more noise.

## Anthropic and research-agent lessons

- Orchestrator-worker patterns are effective for breadth-heavy tasks.
- Human-prescribed detailed procedures can reduce performance; distinct search directions and compact return contracts are more useful.
- Large artifacts should live outside the lead agent context.
- GUI defect discovery improves when navigation and verification are separated; goal-directed agents otherwise overlook anomalies or blame themselves for product defects.

## Google DeepMind and evolutionary search

AlphaEvolve demonstrates the high-value case for population-scale inference: broad cheap generation, stronger occasional depth, automated execution and scoring, and an evolutionary database that chooses the next parents. This transfers to software tasks with objective oracles such as performance, compatibility, fuzzing, and property checks.

## Research caution

Agent count is not a capability metric. Multi-agent systems can degrade sequential or tightly coupled tasks, amplify shared misconceptions, and overwhelm aggregation. The fork must measure marginal verified yield and stop widening when the evaluator, integration layer, or information novelty becomes the bottleneck.
