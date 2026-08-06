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
  now passes eight canaries (status 0); a fresh clean-environment full Slice D/offline validator
  run is still pending. The writer worktree is `/home/esko/.local/share/croc/worktrees/CROC-004`
  and remains uncommitted. Earlier status-78 and missing-PATH runs are retained as failed evidence;
  no provider call has been made.
- CROC-020's project-registry candidate is under neutral review in
  `/home/esko/.local/share/croc/worktrees/CROC-020` and remains uncommitted. Its focused registry,
  gate, full configuration, formatting, and diff checks are green; the broad pager build reaches
  the unchanged upstream `sqlite-vec`/musl C-build failure before Croc Rust compilation. The
  candidate must still pass neutral diff review and receive a fresh local commit before integration.
- CROC-004's twelve live provider trials still require explicit authority before M0 can close; no
  provider call has been made.
- The reviewed fork/design donor map was recorded in local commits `3264b22` and `3f03d0e`. Its
  read-only review is now closed: every donor row has an explicit downstream issue mapping, and
  the Open Grok row names the live model catalog and usage/quota transplant scope.
- Later core issues remain dependency-blocked until M0 evidence is green.

## Resume pointer

Poll both isolated candidate worktrees. For CROC-004, require the fresh clean-environment full
offline verification and neutral review before committing. For CROC-020, inspect the complete diff,
preserve the recorded `sqlite-vec`/musl limitation, and require neutral review plus focused evidence
before committing. Cherry-pick only accepted local commits onto `croc/integration`; then dispatch
the next ready issue without waiting for routine confirmation. Escalate only at the human boundary
in `croc-project-plan-final/AGENTS.md`.

## Orchestration model

The delegated-worker contract was amended on 2026-08-05 to use `gpt-5.6-terra` at high effort. That model and effort are exposed in the current session; delegated work is no longer blocked by model availability.

Amended again on 2026-08-06 by explicit user authorization. Three writers now run concurrently:

- Codex writer on CROC-004, mutable scope `fixtures/croc-baselines/` and `docs/implementation/issues/CROC-004/`, worktree `/home/esko/.local/share/croc/worktrees/CROC-004`.
- Codex writer on CROC-020, mutable scope the project-registry/pager/shell files listed in its candidate and `docs/implementation/issues/CROC-020/`, worktree `/home/esko/.local/share/croc/worktrees/CROC-020`.
- Claude writer on CROC-021, mutable scope the new job-store module inside `crates/codegen/xai-grok-config/` and `docs/implementation/issues/CROC-021/`, worktree `/home/esko/.local/share/croc/worktrees/CROC-021`.

CROC-021 deliberately does not touch `crates/codegen/xai-grok-shell/src/croc/mod.rs`; that file has a single owner in the CROC-020 candidate, and the job-store re-export is deferred to the commit that lands second. The Codex coordinator retains sole ownership of cherry-picking accepted candidates onto `croc/integration`.

## Deferred external actions

No origin, push, pull request, remote merge, CI activation, release publication, or other external mutation is in scope.
