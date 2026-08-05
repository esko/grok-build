# Model and Provider Strategy

## Roles, not permanent model identities

The runtime chooses models from capability profiles. The initial product may recommend named models, but persisted jobs should store both requested profile and resolved model so future releases can change defaults.

## Initial palette

- **Fast coordinator:** Grok 4.5 Fast or the current low-latency Grok coordinator model.
- **Strong planner/judge:** strong Grok or native Codex, selected by task and quota.
- **Population worker:** DeepSeek V4 Flash for exploration, mechanical changes, test generation, reduction, and first-pass repair.
- **Escalation worker:** DeepSeek V4 Pro, Codex, or strong Grok when evidence shows the cheaper worker is failing.
- **Independent reviewer:** preferably a different model family from the implementer for consequential changes.

## Why DeepSeek V4 Flash matters

The official service exposes very low token prices, large context, tool calls, and high account concurrency. This changes the economically sensible unit from “pick one model” to “allocate a population where verification exists.” The product must nevertheless treat provider limits and prices as live metadata rather than compiled constants.

## Direct adapter requirements

DeepSeek thinking-mode tool conversations require preserving provider reasoning content and non-null assistant content across tool-call turns. Unsupported request fields must be omitted. Contract tests must pin this behavior.

Codex support should be transplanted narrowly from Open Grok into current upstream: authentication, model catalog, Responses streaming and continuity, remote compaction, Code Mode, hosted search policy, and usage/quota reporting. Open Grok remains a donor, not an upstream.

## Routing inputs

Routing should use the structured `WorkPacket` plus observed execution telemetry:

- risk and blast radius;
- reversibility;
- ambiguity and architecture depth;
- partitionability and evaluator strength;
- required tools and modalities;
- attempts and prior rejection reasons;
- latency target;
- cost and quota shadow price;
- cache/session continuity benefit.

Do not route from the raw user prompt alone.

## Escalation

Escalate after concrete signals: repeated tool/protocol failure, failed deterministic verification, reviewer rejection, low-confidence contradictory evidence, inability to produce the required schema, or exceeded retry budget. Self-reported difficulty is advisory only.
