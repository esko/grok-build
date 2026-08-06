# Croc delivery status

Updated: 2026-08-06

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
- CROC-004's offline harness is under active verification. Phase A shared-trace relabel protection
  now passes seven canaries (status 0); the full Slice D/offline validator run is still pending.
  The writer worktree is `/home/esko/.local/share/croc/worktrees/CROC-004` and remains uncommitted.
  Remove the known untracked `croc-test-marker` before accepting the candidate.
- CROC-004's twelve live provider trials still require explicit authority before M0 can close; no
  provider call has been made.
- The reviewed fork/design donor map was recorded in local commit `3264b22`. Its read-only review
  found one documentation repair still required before treating CROC-010 as complete: every donor
  row needs an explicit downstream issue mapping, and the Open Grok row must name the live model
  catalog and usage/quota transplant scope.
- Later core issues remain dependency-blocked until M0 evidence is green.

## Resume pointer

Continue CROC-004 from the isolated writer worktree. Poll the Phase A rerun, run the complete
offline verification and neutral review, repair only evidence-backed failures, then commit and
integrate. After CROC-004 is accepted, dispatch the next ready issue without waiting for routine
confirmation; escalate only at the human boundary in `croc-project-plan-final/AGENTS.md`.

## Orchestration model

The delegated-worker contract was amended on 2026-08-05 to use `gpt-5.6-terra` at high effort. That model and effort are exposed in the current session; delegated work is no longer blocked by model availability.

## Deferred external actions

No origin, push, pull request, remote merge, CI activation, release publication, or other external mutation is in scope.
