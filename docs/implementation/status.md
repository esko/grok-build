# Croc delivery status

Updated: 2026-08-06

## Repository

- Integration branch: `croc/integration`
- Fork point: `ed6d543643628663873c5de28298e022ed634238`
- Remotes: `upstream` only; `origin` intentionally absent.
- Reference packages preserved at `croc-project-plan-final/` and `croc-user-docs-final/`.

## Environment

- Rust: 1.94.0 (pinned toolchain installed with rustfmt and clippy) on Darwin arm64 (Mac) — 2026-08-06 migration from Linux; MUSL/`sqlite-vec` C-build failures previously observed on Alpine/Linux are not applicable on this host. Full `xai-grok-shell` and `xai-grok-pager` builds now link and test cleanly via the native Darwin toolchain.
- DotSlash: 0.5.7 (not required on Darwin; retained for Linux CI)
- protoc: 29.3 through `bin/protoc` (or `protoc` from Homebrew on Darwin)
- Bubblewrap: Linux-only; not available on Darwin. C1 therefore uses worktree/process isolation; the resource-scheduler milestone must retain this sandbox limitation and add a Darwin-specific isolation note.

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
- An external Antigravity writer is taking CROC-022. Its mutable scope and isolated worktree are
  managed outside this Codex team; the coordinator retains sole ownership of reviewing and
  cherry-picking any accepted local commit onto `croc/integration`.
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

Superseded 2026-08-06 (later): the Codex coordinator exhausted its weekly quota (`weekly 0% left`,
resets 2026-08-12) and Antigravity exhausted its own. By explicit user instruction the Claude writer
took over the orchestrator role, including review and integration onto `croc/integration`. Codex and
Antigravity are unavailable, not merely idle; do not dispatch to them before their reset.

Current fleet: Claude as orchestrator/reviewer/integrator; Pi (`herdr` tab 3, `w2:p4`) as a writer
suited to narrow, mechanically checkable tasks; Reasonix and DeepSeek being brought up in tab 4.

Integrated so far: CROC-020 at `73487eb`, CROC-021 at `40c39f4`, its API contract at `f946609`, its
acceptance record at `9a151e6`, and the partial CROC-030 WorkPacket artifact type at `34f28c0`. The
configuration crate suite stands at 225 passing, 0 failing.

CROC-030 is deliberately partial: the artifact type only. Coordinator grounding output and workflow
argument wiring depend on CROC-022 and were not attempted.

CROC-022 is unowned. Codex ran out of quota mid-brief and never created its worktree.

Two operational findings from this session, both worth keeping:

- The Pi worker wiped the git index of its own worktree and deleted `crates/common/` from disk
  mid-task. Worktree isolation contained it completely: nothing outside
  `/home/esko/.local/share/croc/worktrees/CROC-030` was touched, and a `reset --hard` plus
  `clean -fd` restored it after clearing a stale `index.lock`. This is the concrete argument for
  the one-writer-per-worktree rule, and against letting any writer work in the integration root.
- Pi's implementation was correct but one of its own tests was not: it appended an empty entry to a
  non-empty vector and asserted the reported index was 0. A delegated worker's passing-test claim
  is not evidence; every result in this session was re-run before acceptance.

The first CROC-022 attempt is archived unmodified at
`/home/esko/.local/share/croc/abandoned/CROC-022-antigravity-2026-08-06/`. Roughly 1,100 of its
1,847 lines duplicated the job store and are superseded by CROC-021; its `cli_commands.rs`,
`coordinator_tools.rs`, `artifacts.rs`, and `ship_report.rs` remain useful source material. Its
`TEST_READY.md` claims a passing suite, which this host could not have produced — treat that claim
as unverified.

The earlier amendment, retained for history:

Amended again on 2026-08-06 by explicit user authorization. Four writers now run concurrently:

- Codex writer on CROC-004, mutable scope `fixtures/croc-baselines/` and `docs/implementation/issues/CROC-004/`, worktree `/home/esko/.local/share/croc/worktrees/CROC-004`.
- Codex writer on CROC-020, mutable scope the project-registry/pager/shell files listed in its candidate and `docs/implementation/issues/CROC-020/`, worktree `/home/esko/.local/share/croc/worktrees/CROC-020`.
- Claude writer on CROC-021, mutable scope the new job-store module inside `crates/codegen/xai-grok-config/` and `docs/implementation/issues/CROC-021/`, worktree `/home/esko/.local/share/croc/worktrees/CROC-021`.
- Antigravity writer on CROC-022, mutable scope and worktree not yet declared to the other writers.

CROC-021 deliberately does not touch `crates/codegen/xai-grok-shell/src/croc/mod.rs`; that file has a single owner in the CROC-020 candidate, and the job-store re-export is deferred to the commit that lands second. The Codex coordinator retains sole ownership of cherry-picking accepted candidates onto `croc/integration`.

### Open coordination risk on CROC-022

CROC-022 was dispatched while both of its declared dependencies are still uncommitted candidates. Three concrete hazards follow, and none of them are resolved yet:

- **Unstable API surface.** CROC-022 consumes the CROC-021 job store, whose Rust API is still being written and has not been reviewed or accepted. Any CROC-022 code compiled against a guessed signature will need rework.
- **Scope collision with CROC-020, not CROC-021.** The `croc job ...` command surface lands in `crates/codegen/xai-grok-pager/src/app/cli.rs`, `crates/codegen/xai-grok-pager-bin/`, and the Croc shell module — exactly the files the CROC-020 candidate already modifies. Two writers editing that command surface concurrently is the collision AGENTS.md's one-writer-per-mutable-artifact rule exists to prevent.
- **Gate ownership.** `croc.jobs_core` is defined by the CROC-020 candidate. CROC-022 must gate its commands on it rather than introducing a second gate.

Recommended sequencing: hold CROC-022's command-surface edits until CROC-020 is accepted and CROC-021's API is published, or restrict CROC-022's initial mutable scope to files no other writer owns.

## Deferred external actions

No origin, push, pull request, remote merge, CI activation, release publication, or other external mutation is in scope.
