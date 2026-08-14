# CROC-060 Intent — Git Delivery State Machine (Commit Scope)

## Objective
Implement the Git delivery state machine through commit so a Croc job produces a version-controlled commit with job/unit/intent/evidence metadata in an isolated worktree, without modifying the user's primary checkout. The commit becomes a durable artifact referenced by the CROC-024 ship report's `delivery_pointer`. This is the C1 commit-only slice; PR, CI, merge, and force-push are out of scope.

## Acceptance Criteria
- **Isolated worktree:** delivery creates a standalone worktree via `xai-fast-worktree` (CROC-031 pattern), performs all git operations there, and never touches the user's checkout.
- **Commit metadata:** every delivery commit includes Croc job identity (Job-Id, Unit-Id workspace reference), schema version, and a stable pointer to the ship report as commit-message trailers (`Croc-Job-Id`, `Croc-Schema-Version`, `Croc-Intent-Objective`).
- **Content scope:** commit includes only work-scoped paths (respects `ProjectRef.scope`), not a blind `git add -A`. If a `diff.patch` artifact exists, it is applied before staging.
- **Idempotent rerun:** a duplicate delivery request returns the existing `DeliveryReceipt` without creating a duplicate commit. Idempotency is content-derived: hash the commit tree + message metadata, or scan existing commits for the same `Croc-Job-Id` trailer.
- **State transitions:** `none → worktree → branch → staged → committed` plus `failed` escape; each durable-observable side-effect boundary (worktree creation, branch creation, staging, commit) records an event in the CROC-021 job store.
- **Receipt artifact:** a `DeliveryReceipt` (git_receipt.json, `ArtifactKind::DeliveryReceipt`) records job_id, unit_id, branch, base_revision, commit_sha, worktree_path, created_at_ms.
- **Ship report pointer:** on successful commit, `ShipReport.delivery_pointer` is populated with the commit SHA.
- **Ref transfer:** the committed SHA is made reachable from the user's repo via `transfer_snapshot_to_repo` or an equivalent ref transfer (under `refs/croc/<job-id>/`), keeping the user's HEAD and working tree unchanged.
- **Reconciliation:** startup reconciler (CROC-023) checks for abandoned delivery worktrees and cleans them up.
- **Branch policy:** a rerun that would move an existing `croc/<job-id>` branch must refuse (no force-push in C1); fail toward human review.

## Constraints
- Use the **existing** `git_cli`/`commit()` from `xai-grok-workspace/src/session/git.rs` (line 2624); do not reimplement git operations.
- Use the **existing** `xai-fast-worktree` API for worktree creation and cleanup.
- Match the CROC-031 `TargetedWorktree` isolation pattern.
- Match existing error convention: typed `thiserror` variants, `deny_unknown_fields` on all public types.
- No force-push, no `git push`, no remote operations in C1.
- Commit-signing (GPG) is inherited from the worktree's git config; tests must disable `commit.gpgsign`.
- Secrets must not appear in commit metadata or receipts (the store's credential-shape-key rejection applies).

## Explicit Exclusions
- **No PR creation, CI triggering, merge, or remote push.** These are C3+ scope.
- No cleanup of committed worktrees (handled by CROC-023 reconciliation).
- No detached-HEAD delivery; must be on a named branch.
- No `.git/info/exclude` seeding (unlike the session `commit()` helper).

## Decisions
| ID | Text | Source | Rationale |
|---|---|---|---|
| DEC-1 | Metadata goes in commit-message trailers, not a committed `.croc/` file or git notes | coordinator | Trailers are machine-parseable via `git log --grep`, survive rebases, and don't pollute the worktree; notes require separate fetch/ref-namespace management |
| DEC-2 | Ref transferred under `refs/croc/<job-id>/commit` | coordinator | Keeps the commit reachable from the user's repo without polluting their branch namespace or touching HEAD |
| DEC-3 | Idempotency uses store-level idempotency key + delivery receipt presence check | coordinator | Matches the CROC-024 pattern: store `complete:{job_id}:{hash}` key + check for existing receipt before creating a new commit |
| DEC-4 | Delivery is a service method on `JobLifecycleService`, not a standalone module | coordinator | Matches `complete()`, `approve()`, `steer()` pattern; one implementation behind CLI and coordinator tools |
| DEC-5 | `DeliveryReceipt` is a new `ArtifactKind` with canonical file `git_receipt.json` | coordinator | Consistent with all other CROC-022 artifacts; tool-addressable by kind name |

## Open Product Questions
- **Cleanup retention policy:** how long should `refs/croc/<job-id>/commit` references persist after the job completes? (C3 cleanup story.)
- **Multi-unit jobs:** does one job produce one commit or one per unit? (C1: one commit per delivery call, tied to the job.)

## Risk
- **Level:** Medium — greenfield module touching real git operations, worktree creation, and ref transfer.
- **Rationale:** Existing `commit()` and worktree isolation primitives are battle-tested; the novel part is metadata trailers and ref transfer.
- **Blast radius:** `xai-grok-shell` (`job_lifecycle/delivery.rs`, `artifacts.rs`), `xai-grok-workspace` (ref transfer helper, if added).

## Verification
- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` — includes new `delivery_tests` (full flow, idempotent rerun, user checkout untouched, metadata parseable, state transitions, interruption recovery).
- `cargo build -p xai-grok-shell -p xai-grok-workspace`.
- Manual: `git log` and `git cat-file` on a delivery commit show expected trailers; `git show-ref refs/croc/` shows the ref.
- CROC-002 fixture repo exercises commit scope on a small code change.

## Execution Hints
- partitionability: medium, sequential_dependency: medium (needs CROC-024 ship report, CROC-031 targeting, CROC-034 findings), evaluator_strength: strong, suggested_roles: [worker, reviewer]

## Budgets
- max_cost_usd: 10, max_agents: 6, max_wall_seconds: 7200

## Telemetry
- New telemetry: delivery attempt, success/failure counts, delivery latency (ms), delivery receipt bytes.

## Rollback / Disable
- Gate behind `croc.jobs_core` as usual; delivery method returns `JobsCoreDisabled` before any git operation.
- Revert `delivery.rs`, `ArtifactKind::DeliveryReceipt`, and the coordinator tool addition; `ShipReport.delivery_pointer` remains a free-text field that can be populated manually.
