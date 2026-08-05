# Provider P1 — Provider Foundation


## Goal

In parallel with the core track, build the permanent fork from current upstream and support native Grok, Codex, and DeepSeek without an external gateway.

## Deliverables

- configure `upstream`, `origin`, and read-only Open Grok donor remotes;
- transplant Codex capabilities as independent commits with source maps;
- add direct DeepSeek V4 adapter and protocol fixtures;
- expose model capabilities, usage, cache metadata, and errors;
- define role profiles and configurable defaults;
- validate provider cancellation and long tool-call sessions.

## Exit criteria

Each provider completes the same focused tool-use fixture, reports normalized usage, preserves provider-native continuity, and passes recorded contract tests.

## Critical-path rule

This track does not block C1 or C2. Core fixtures use any already-working upstream provider. Stable release selection determines which P1 provider contracts are mandatory.
