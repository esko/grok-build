# CROC-062 Intent — PR, CI, and Merge Adapters

Status: in progress on `croc/integration`
Intent version: 1
Updated: 2026-08-06

## Objective

Extend the CROC-060 commit-scope delivery with the repository-host boundary (C3 scope): idempotent PR create/update via the `gh` CLI, CI result classification that distinguishes code defects from cancelled/infrastructure-failure runs (a cancelled or infrastructure CI run never dispatches source repair), review-status tracking, and merge-policy enforcement (branch protection, required checks, configured reviewers, findings, and the CROC-036 Croc approval all gate merge).

## Acceptance criteria

- **Idempotent PR create/update:** the `PrReceipt` artifact (`pr_receipt.json`, `ArtifactKind::PrReceipt`) is the marker; a rerun of `deliver_pr` returns the same PR number and updates the existing PR in place (`gh pr edit`) instead of creating a second PR. A crash between `gh pr create` and the receipt write recovers on rerun through the host's "a pull request already exists for this branch" fallback (view + edit).
- **PR requires a delivery commit:** `deliver_pr` fails closed (`MissingDeliveryReceipt`) when the job has no CROC-060 `DeliveryReceipt` — a PR always delivers a commit.
- **CI classification:** `classify_ci_result(conclusion, detail)` maps `success` → `Passed`; `cancelled` → `Cancelled`; failed conclusions → `Failed` (code defect) unless the detail classifies via CROC-034 `classify_infrastructure_failure` (ENOSPC, 503, rate limit, …) → `InfrastructureFailure(class)`. `CiClassification::may_dispatch_source_repair()` is true only for `Failed`; cancelled and infrastructure failures never dispatch source repair. Unclassifiable statuses are `Unknown` and fail toward human review (merge blocked, no repair dispatched).
- **Merge-policy enforcement:** `check_merge_policy` gates merge on: PR open and mergeable (no conflicts), `require_ci_pass` (CI `Passed`), `require_approval` (CROC-036 policy satisfied by an `approval.json` artifact, evaluated exactly like `complete`), `require_reviewers` (GitHub `reviewDecision == APPROVED`), no blocker findings (severity `high`/`critical`), and all required status checks passing (configured `required_checks` plus the branch-protection contexts fetched from the host when `branch_protection` is on).
- **Merge executes only when every gate passes:** `merge_pr` uses `gh pr merge` only after the decision is `Allowed`; a blocked policy fails closed (`MergeBlocked` with reasons) before any remote write, and GitHub's own rejection surfaces as `MergeRejected`.
- **Review status tracking:** `refresh_pr` re-queries the host (`gh pr view --json state,mergeable,reviewDecision,statusCheckRollup`) and persists the fresh state, CI classification, and mergeability into the receipt.
- **No force-push:** the delivery branch is created on the remote once; an existing remote branch with a different SHA is refused (`RemoteBranchExists`) before any push.

## Constraints

- Extends CROC-060; the CROC-060 delivery state machine and receipt are unchanged and remain a prerequisite. PR delivery is additive (new module `delivery_pr.rs`, new artifact kind, new service methods, new coordinator tools).
- Use the `gh` CLI for PR operations (create/edit/view/merge, protection API) and the `git` CLI for the remote branch; no new dependencies. GitHub only (C3 scope): non-GitHub remotes are rejected (`UnsupportedHost`).
- No force-push, no `--force` flags anywhere.
- Every remote command is bounded (`ProcessRunner` timeout) and observable; there are no retry loops — a remote failure fails closed toward review.
- Match existing patterns: serde `rename_all = "snake_case"`, `deny_unknown_fields` on all Croc-owned types, typed `thiserror` variants, `JobLifecycleService` methods in a sibling module (delivery.rs pattern), idempotency via a marker artifact (CROC-060 DEC-3 pattern).
- Gate on the existing `croc.jobs_core` (CROC-020); no second gate.
- The remote boundary is injectable (`PrRemoteRunner`): the real runner shells out to gh/git; unit tests inject a scripted runner so the shell logic is exercised without a network.

## Explicit exclusions

- No new git hosting providers (GitHub only; no GitLab/Bitbucket/self-hosted).
- No CI execution or runner integration — Croc classifies CI results reported by the host/coordinator; it does not run CI.
- No source-repair dispatch wiring into CROC-035 (the repair loop already classifies gate failures); CROC-062 provides the CI classification predicate the repair decision uses.
- No PR cleanup or branch deletion after merge.
- No changes to the CROC-021 store, CROC-020 registry schema (no new registry fields; `MergePolicy` defaults stand in until a policy config issue lands), or the CROC-060 delivery worktree lifecycle.

## Decisions

| ID | Text | Source | Rationale |
|---|---|---|---|
| DEC-1 | The `PrReceipt` artifact is the idempotency marker for PR create/update/merge | coordinator | Mirrors CROC-060 DEC-3: the durable marker is the receipt; the host is the final authority (create-failure fallback to view + edit recovers crash gaps) |
| DEC-2 | CI classification uses CROC-034 `classify_infrastructure_failure` on the failure detail; `CiClassification::Failed` means "code defect", and `may_dispatch_source_repair()` is true only for it | coordinator | Reuses the existing classifier (CROC-037 rule: transient infrastructure failures never trigger code repair); an empty/unavailable detail classifies `Unknown`, failing toward human review rather than silently labeling a defect |
| DEC-3 | Merge policy integration with CROC-036: `merge_pr` evaluates the approval policy exactly like `complete` (risk + gate results + findings) and requires an `approval.json` artifact for a `RequiresApproval` decision; blocker findings additionally gate merge independently of the approval knob | coordinator | One approval semantics across completion and merge; findings are a hard merge gate per the acceptance criteria |
| DEC-4 | The remote boundary is the injectable `PrRemoteRunner` trait; the real runner (`ProcessRunner`) executes `gh`/`git` with a bounded timeout | coordinator | The remote boundary is the only untestable-in-unit-tests surface; injection keeps every PR/merge decision unit-testable without a network, matching the pure-engine/I-O split of CROC-035/CROC-036 |
| DEC-5 | Branch protection is enforced by fetching the base branch's required status-check contexts via `gh api` when `policy.branch_protection` is true and joining them with `required_checks`; a 404 (branch unprotected) is the normal absence signal, any other failure fails closed | coordinator | Required checks are host-owned; the policy's configured list is the Croc-owned addition |
| DEC-6 | Merge idempotency: a receipt already `Merged` returns immediately; a fresh view showing `MERGED` (a human merged on the host) persists the host state and returns success | coordinator | The host is the authority on merge; never attempt a second merge |
| DEC-7 | `gh` commands run with the delivery worktree as cwd (a valid git repo); the worktree gains the project's `origin` remote when absent so push and gh resolve the same remote | coordinator | The delivery worktree already holds the branch/commit; adding `origin` is local-only and idempotent |
| DEC-8 | `PrState` is a coarse lifecycle label (created/updated/ci_pending/ci_passed/ci_failed/merged/closed); the fine-grained CI nuance lives in `PrReceipt.ci_status` (`CiClassification`) | coordinator | Prevents conflating "CI hasn't passed" with "code defect" when mapping host state to a single label |

## Open product questions

- Whether `MergePolicy` should become a `.croc/project.toml` policy section (extending the CROC-020 registry policy) when a policy-config issue lands; today it is an explicit parameter with fail-safe defaults.
- Whether merged PRs should trigger branch/ref cleanup (`refs/croc/<job-id>/commit`, the remote branch) and when.
- Whether `Unknown` CI states should ever auto-rerun CI (e.g. on flaky-timeout evidence) — currently they only fail toward human review.

## Risk

- **Level:** Medium — the module shells out to `gh` and `git` at the remote boundary, but every decision is a pure function over parsed host output, the remote boundary is injected for tests, and all remote operations are bounded and fail closed.
- **Blast radius:** `xai-grok-shell` (`job_lifecycle/{delivery_pr.rs, artifacts.rs, service.rs, types.rs, coordinator_tools.rs, mod.rs, tests/}`) and `docs/implementation/issues/CROC-062/`. No changes to the CROC-021 store, CROC-020 registry, or workspace crates.

## Verification

- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` — includes the new `delivery_pr_tests`: PR create idempotency (same PR number, one create, one edit), cancelled CI never a defect, infrastructure CI (ENOSPC, 503) → `InfrastructureFailure` with no repair dispatch, code CI (assertion, compile error) → `Failed`, merge blocked without CI pass / without approval / without reviewers / with failing required checks / with blocker findings, merge allowed when every gate passes, remote-repo parsing, gh-view parsing, and branch-protection joining.
- `cargo build -p xai-grok-shell`.

## Telemetry

- New telemetry: PR create/update success/failure counts, PR refresh count, merge attempts with blocked-vs-allowed outcomes and reasons, remote command latency and timeouts.

## Rollback / Disable

- Gate behind `croc.jobs_core` as usual; `deliver_pr`/`refresh_pr`/`merge_pr` return `JobsCoreDisabled` before any remote operation.
- Revert `delivery_pr.rs`, `ArtifactKind::PrReceipt`, the service methods and runner field, and the three coordinator tools; CROC-060 commit delivery is unaffected (the PR layer is purely additive).
