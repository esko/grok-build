# Open Grok Codex Donor Map

## Purpose

Open Grok is a one-time source of narrowly scoped Codex capabilities. It is not merged wholesale, does not become the fork's upstream, and must not introduce replacement branding, updater behavior, state directories, unrelated providers, or broad configuration divergence.

The permanent remote layout is:

```text
upstream  xai-org/grok-build
origin    the maintained fork
donor     mweinbach/open-grok
```

Every transplant is implemented against current upstream Grok Build, reviewed as a separate feature, and recorded under `docs/ports/open-grok/` with the donor revision, source paths, destination paths, deliberate deviations, tests, and deletion conditions.

## Capabilities to transplant

### Provider identity and transport policy

Preserve the Codex-specific endpoint, headers, request identity, model capability metadata, error normalization, and transport behavior required by the service. Do not generalize provider-specific requirements into global defaults.

### ChatGPT OAuth

Port the interactive login, token refresh, account selection, secure token storage, logout, and auth-status behavior. Authentication must be testable without leaking credentials into logs, artifacts, worker prompts, or child-process environments.

### Live model catalog

Use the provider's live model metadata where available and cache it with a bounded lifetime. Persist the resolved model used by a job so a later catalog change does not make an audit ambiguous.

### Responses streaming and continuity

Port streamed event decoding, tool-call continuity, response continuation identifiers, cancellation, reconnect/error behavior, and usage aggregation. Contract tests must cover interleaved text, reasoning, tools, errors, cancellation, and continuation after tool results.

### Remote compaction V2

Preserve the provider's remote compaction protocol and continuity semantics. The local shared compaction engine remains available for other providers; Codex-specific remote behavior must not be flattened into a generic summary call.

### Code Mode

Port the Code Mode request policy, capability advertisement, tool integration, and fallback behavior. It must coexist with Croc's native role toolsets and must not bypass job policy, workspace isolation, or evidence capture.

### Provider-aware hosted search

Expose hosted search only when supported by the selected Codex model and policy. The coordinator must know whether search runs remotely, what evidence is returned, and whether project privacy policy permits it.

### Usage and quota reporting

Normalize input, cached input, output, reasoning, and provider-specific usage fields without discarding the raw provider payload. Surface quota windows and exhaustion signals to routing and the user while treating them as live, changeable metadata.

## Capabilities not to transplant

Do not import:

- Open Grok branding or product identity;
- `.opengrok` state paths;
- its updater, release, or distribution system;
- its repository history as the fork's base;
- Kimi, DeepSeek, Perplexity, or other unrelated provider code merely because it is adjacent;
- configuration defaults that diverge from current upstream without an accepted ADR;
- a second orchestration runtime or workflow catalog.

## Port ledger requirements

A port record must contain:

```yaml
donor_repository: mweinbach/open-grok
donor_revision: <full commit>
capability: <one bounded capability>
source_paths: []
destination_paths: []
deliberate_deviations: []
contract_tests: []
security_review: <artifact reference>
delete_when: <upstream capability or replacement condition>
```

The port is complete only when current-upstream behavior remains green, provider contract fixtures pass, credentials are redacted, and the feature can be disabled without corrupting unrelated Grok sessions.
