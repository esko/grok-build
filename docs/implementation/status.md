# Croc delivery status

Updated: 2026-08-05

## Repository

- Integration branch: `croc/integration`
- Fork point: `ed6d543643628663873c5de28298e022ed634238`
- Remotes: `upstream` only; `origin` intentionally absent.
- Reference packages preserved at `croc-project-plan-final/` and `croc-user-docs-final/`.

## Environment

- Rust: 1.94.0 (pinned toolchain installed with rustfmt and clippy)
- DotSlash: 0.5.7
- protoc: 29.3 through `bin/protoc`
- Bubblewrap: 0.11.0 is installed, but the capability probe fails because the kernel does not permit creating the required user namespace. C1 therefore uses worktree/process isolation; the resource-scheduler milestone must retain this sandbox limitation.

## Active work

- CROC-001 is accepted locally with source-linked inventory and focused upstream tests.
- CROC-002 is accepted locally; its offline verifier covers semantic schema negatives, held-out
  evaluation, isolated candidate changes, and protected-primary evidence.
- CROC-003 is accepted locally with a deterministic synthetic envelope, typed tool failures,
  normalized usage/cost semantics, safe artifact references, and forward-reader evidence.
- CROC-004 has an executable intent and is ready for an offline harness; its twelve live provider
  trials require explicit model, spend/time bounds, and provider-call authority.
- CROC-005 is accepted locally. Its deterministic native trace measures complete finalized tool
  definitions and fair standard-versus-hashline cases; its versioned Croc role-tool policy is
  explicitly data-only and not runtime-enforced.
- CROC-004's offline harness remains under verification. Its twelve live provider trials still
  require explicit authority before M0 can close.
- Later core issues remain dependency-blocked until M0 evidence is green.

## Orchestration model

The delegated-worker contract was amended on 2026-08-05 to use `gpt-5.6-terra` at high effort. That model and effort are exposed in the current session; delegated work is no longer blocked by model availability.

## Deferred external actions

No origin, push, pull request, remote merge, CI activation, release publication, or other external mutation is in scope.
