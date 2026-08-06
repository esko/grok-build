# Provider Adapter Specification

## Interface goals

A provider adapter owns authentication, model discovery, request construction, streaming, tool-call continuity, cancellation, usage accounting, cache metadata, compaction hooks, and provider-specific errors.

The orchestration layer consumes capability metadata rather than assuming every provider behaves like OpenAI Chat Completions.

## DeepSeek requirements

- support `deepseek-v4-flash` and `deepseek-v4-pro` model discovery;
- preserve `reasoning_content` across thinking-mode tool turns;
- ensure assistant tool-call content satisfies provider requirements;
- omit unsupported `tool_choice` behavior;
- retain stable prompt prefix and tool ordering for cache reuse;
- report cache-hit usage when the API exposes it;
- handle high concurrency, 429 responses, and keep-alive frames;
- partition provider `user_id` by opaque job/project scope when configured.

## Codex transplant

Port narrowly from the selected Open Grok donor revision:

1. provider transport and identity policy;
2. ChatGPT OAuth;
3. live model catalog;
4. Responses streaming and continuation;
5. remote compaction V2;
6. Code Mode;
7. hosted-search policy;
8. usage and quota reporting.

Each port receives a source map, regression fixtures, and deletion condition. Do not import donor branding, updater, state directories, unrelated providers, or broad configuration divergence.

## External CLI adapters

Later adapters may launch installed CLI harnesses as subprocesses. Their
boundary follows the reviewed Forge design and must expose lifecycle,
readiness, session ID, stream events, cancellation, usage where available, and
a clear noninteractive authentication contract. A long-lived runtime/app-
server implementation may be evaluated using the Agent TUI shape, but only
behind the same boundary and only with measured warm-pool benefit.

The first candidates are Claude Code and Antigravity. Codex remains native by
default; a Codex CLI/app-server adapter requires a recorded behavior that the
native provider cannot reproduce. Legion's role discovery and bounded repair
ideas may inform capability profiles, but they do not authorize a fixed DAG or
gateway dependency. See the [fork design and capability donor map](../00-context/fork-design-donor-map.md).
