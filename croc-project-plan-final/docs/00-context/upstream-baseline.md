# Upstream Baseline

## Why this document exists

The fork should begin from current upstream Grok Build, not from an older derivative. Before implementing any milestone, refresh this inventory against `xai-org/grok-build` and record the commit used for the baseline.

## Capabilities already present upstream

Current upstream already provides much of the execution substrate:

- A built-in `grok-build-orchestrator` profile whose coordinator is instructed to plan, coordinate, and review while delegating modifications, deep exploration, builds, and tests.
- Subagent spawning, background execution, waiting, cancellation, context forking, session continuation, and typed output schemas.
- A deterministic Rhai workflow runtime with parallel agent calls, phases, journaling, scratch files, token and agent budgets, cancellation, and pause outcomes.
- An agent budget default of 128 and a supported maximum of 1,024 agent calls in a workflow.
- Isolated worktree execution in workflow agent options.
- Hashline read, grep, and atomic edit tools implemented in Rust.
- A shared compaction engine with host-owned trigger, transport, persistence, and metrics.
- Provider-specific toolsets and an extensible preset registry.

## Known gaps to close

The target design primarily needs coordination and persistence above these primitives:

- workflow agents need an explicit project or working-directory target;
- jobs need durable identity, state, artifacts, recovery, and steering outside one workflow evaluation;
- the coordinator needs project registry tools and a structured `WorkPacket`;
- quality gates need a typed finding/action model and bounded repair loop;
- elastic populations need widening and stopping policy, hierarchical reduction, and useful-yield telemetry;
- provider adapters need a direct, tested Codex transplant and correct DeepSeek V4 protocol semantics;
- Herdr needs lifecycle events rather than orchestration authority.

## Baseline rule

No issue may begin with “implement feature X” until the assignee has demonstrated that X is absent or materially insufficient upstream. The baseline report belongs in the issue or experiment artifact.

## Related baselines

- [Open Grok Codex donor map](open-grok-donor-map.md)
- [Prompt, toolset, and delegation policy](../02-architecture/prompt-tool-and-delegation-policy.md)
- [Failure modes](../02-architecture/failure-modes.md)
