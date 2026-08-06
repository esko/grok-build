# AGENTS.md

This repository is expected to be developed heavily by coding agents. These rules are part of the product architecture, not general advice.

## Mission

Implement the smallest coherent Croc extension of upstream Grok Build that delivers the accepted milestone. Preserve upstream compatibility and avoid creating parallel infrastructure when an upstream primitive can be extended.

## Before changing code

1. Read the active milestone and issue.
2. Read the relevant ADRs and specifications.
3. Inspect the current upstream implementation; do not assume a capability is missing.
4. Write or update the issue's intent artifact: objective, acceptance criteria, constraints, explicit exclusions, decisions, and open product questions.
5. Identify how the change will be verified before implementation.

## Implementation rules

- Prefer in-process Rust and existing Grok crates.
- Use the existing workflow engine rather than introducing another scheduler or graph runtime.
- Use upstream hashline tools where available; do not add another editing protocol without measured evidence.
- Preserve provider-native semantics, especially reasoning-content replay, cache behavior, usage reporting, compaction, and stream continuity.
- Keep one writer per worktree or mutable artifact.
- Do not let two planning branches decide the same architecture boundary.
- Keep prompts short and role-specific. Encode stable invariants in types, tests, schemas, and tool boundaries where possible.
- Every retry loop must be bounded and observable.
- Every durable state transition must be idempotent.
- Unknown or unclassified consequential findings fail toward human review, not silent acceptance.
- Do not add a dependency because it is convenient in one experiment; first prove the need and write an ADR.

## Testing rules

- Add the cheapest deterministic test that would have caught the defect.
- For orchestration behavior, test state transitions, replay, cancellation, budget accounting, and restart recovery.
- For provider adapters, maintain recorded protocol fixtures and contract tests.
- For population logic, test stopping and widening decisions using deterministic synthetic result streams.
- For UI/computer-use features, preserve screenshots, action traces, state hashes, and reproduction steps as artifacts.
- A model-based reviewer is not a replacement for executable verification.

## Pull requests

A PR must include:

- linked issue and milestone;
- intent summary and explicit non-goals;
- architecture impact and relevant ADRs;
- verification evidence;
- telemetry impact;
- rollback or disable path;
- source attribution for transplanted donor code.

## Donor code

Open Grok is a one-time donor, never the effective upstream. Every transplant must record donor revision, source and destination paths, deliberate deviations, tests, and deletion conditions in `docs/ports/open-grok/` when that directory is introduced.

## Completion report

Return a compact report with outcome, behavior changes, verification, risks, findings repaired, unresolved items, and recommended action. Do not paste raw agent transcripts.

## Product identity

Use **Croc** for the product, `croc` CLI, Croc-owned state, branches, events, and delivery metadata. Use **Grok Build** only for the xAI upstream and **Grok** only for xAI models/provider identity. Do not rename upstream-compatible `.grok` content unless a migration is explicitly in scope.

## Issue readiness

The full backlog is a capability map. Implement only issues marked ready for the current milestone or explicitly selected by the coordinator. The initial executable sequence is `croc-project-plan-final/docs/05-delivery/issues/implementation-ready-core-slice.md`. Do not begin experimental population/UI work to unblock core delivery.

## Maintaining this file

Keep this file for knowledge useful to almost every future agent session in this project.
Do not repeat what the codebase already shows; point to the authoritative file or command instead.
Prefer rewriting or pruning existing entries over appending new ones.
When updating this file, preserve this bar for all agents and keep entries concise.
