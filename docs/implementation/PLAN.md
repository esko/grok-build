# Croc maintained implementation plan

## Baseline and authority

- Permanent upstream: `https://github.com/xai-org/grok-build.git`
- Pinned fork point: `ed6d543643628663873c5de28298e022ed634238`
- Normative architecture and backlog: `croc-project-plan-final/`
- Future-state user contracts: `croc-user-docs-final/`; these do not describe implemented behavior until the corresponding acceptance gate passes.
- Delivery phase: local integration only. Do not configure `origin`, push, open pull requests, merge remotely, publish releases, or mutate remote services.

## Execution contract

Work continuously through the dependency-ordered ready backlog without pausing for routine user
confirmation. Before each issue, inspect upstream behavior, read the applicable ADRs/specifications,
maintain a versioned intent artifact, and define deterministic verification. Accept a candidate only
after inspecting its diff and verification evidence. Integrate accepted work as local commits on
`croc/integration`; ask the user only at the explicit human escalation boundary.

Delegated implementation is restricted to Codex-native `gpt-5.6-terra` agents at high effort, with at
most two independent writers and one read-only reviewer. Writers receive isolated worktrees and
non-overlapping mutable scopes. No other model or reasoning effort is silently substituted.

Amended 2026-08-06 by explicit user authorization: one additional Claude-native writer may run
concurrently with the two Codex writers, raising the cap to three independent writers plus one
read-only reviewer. The exemption is narrow. The Claude writer is not a silent substitution: it is
named in the delivery status artifact, receives its own isolated worktree, and holds a mutable scope
that does not overlap any Codex writer's scope. Every other rule — inspected diff, deterministic
verification, and acceptance before integration — applies to it unchanged.

## Dependency-ordered delivery

1. Bootstrap and M0: CROC-001 through CROC-005, including three repeated CROC-004 baseline runs for every core fixture.
2. Core state: CROC-020, CROC-021, CROC-022, CROC-024, and CROC-030.
3. Core execution: CROC-031, CROC-034, commit-only CROC-060, the C1 subset of CROC-073, and CROC-074.
4. Provider foundation: CROC-010 through CROC-017 may proceed after M0 but cannot block core delivery.
5. Core C2, then local C3, experimental E1/E2 behind gates, and local release hardening, as ordered by the accepted project-plan package.

Remote PR/CI/merge delivery, CROC-062, release publication, and external-system mutation remain deferred.

## Core implementation boundaries

- Produce a `croc` binary from the existing composition root while retaining direct-agent and `.grok` compatibility.
- Add Croc domain modules to the existing shell/runtime crate; do not add a parallel orchestrator runtime.
- Reuse upstream UUIDv7, locking, atomic-write, worktree, workflow, provider, cancellation, and telemetry primitives.
- Use XDG `croc` configuration/data paths, `.croc` repository policy, and feature gate `croc.jobs_core` until the complete first-job fixture passes.
- C1 delivery supports `none` and `commit`; `pr` and `merge` must be reported as unavailable.
- Durable acceptance precedes execution. Pause/cancel are observed at safe boundaries, restart is replay-safe, and ownership epochs prevent stale side effects.

## Verification policy

Run focused crate tests for every change, then affected integration and upstream compatibility tests. Required fixtures cover canonical paths (including spaces and neighboring repositories), event replay and torn tails, atomic artifacts, schema evolution, lifecycle transitions, interruption, stale ownership, preserved WorkPacket fields, isolated worktrees, gate classifications, approval, commit idempotency, and an unchanged primary checkout. Generated CLI/config/event references must fail verification when they drift from runtime definitions.

At each milestone, compare stock direct mode, the built-in orchestrator, and the smallest Croc topology. Features that add cost without verified value are redesigned or removed.
