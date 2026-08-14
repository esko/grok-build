//! CROC-062 PR, CI, and merge adapters (C3 repository-host scope).
//!
//! Extends the CROC-060 commit-scope delivery with the repository-host
//! boundary:
//!
//! ```text
//! (CROC-060 receipt) ──► created ──► ci_passed ──► merged
//!                    │      └──► updated (rerun)    ▲
//!                    └──────► ci_failed ────────────┘
//!                     closed (human or host)
//! ```
//!
//! - **PR create/update is idempotent** through the [`PrReceipt`] artifact
//!   (`pr_receipt.json`, `ArtifactKind::PrReceipt`): a rerun of
//!   [`JobLifecycleService::deliver_pr`] returns the existing receipt and
//!   updates the PR in place (`gh pr edit`) instead of creating a second
//!   PR. A crash between `gh pr create` and the receipt write recovers on
//!   rerun through the host's "a pull request already exists" fallback
//!   (view + edit). A PR always delivers a commit: the CROC-060
//!   [`DeliveryReceipt`] must exist first.
//! - **CI classification** ([`classify_ci_result`]) distinguishes code
//!   defects from cancelled/infrastructure-failure runs using the CROC-034
//!   [`classify_infrastructure_failure`] classifier; only `Failed` (a code
//!   defect) may dispatch source repair ([`CiClassification::may_dispatch_source_repair`]).
//!   Unclassifiable states are `Unknown` and fail toward human review.
//! - **Merge policy enforcement** ([`check_merge_policy`]): the PR must be
//!   open and mergeable, CI passed, the CROC-036 approval satisfied,
//!   reviewers approved, no blocker findings, and all required status
//!   checks passing — configured [`MergePolicy::required_checks`] joined
//!   with the host's branch-protection contexts when
//!   [`MergePolicy::branch_protection`] is enabled. [`JobLifecycleService::merge_pr`]
//!   runs `gh pr merge` only when every gate passes; a blocked policy fails
//!   closed before any remote write.
//!
//! Every remote operation (gh, git push, ls-remote) goes through the
//! injectable [`PrRemoteRunner`]; the real runner ([`ProcessRunner`]) shells
//! out to the `gh` CLI (GitHub only, C3 scope) and `git` with a bounded
//! timeout, and no force-push is ever used. Unit tests inject a scripted
//! runner so the shell logic is exercised without a network.

use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use xai_grok_config::croc_job_store::{Actor, JobId, JobState, JobStoreError};
use xai_grok_config::croc_project_registry::{
    JobsCoreGate, ProjectId, ProjectRegistry, RegisteredProject, RegistryError,
};

use super::approval_policy::{ApprovalDecision, ApprovalPolicy, evaluate};
use super::artifacts::{Approval, ArtifactError, ArtifactKind, ArtifactStore};
use super::delivery::DeliveryReceipt;
use super::findings::{
    Finding, GateResult, InfrastructureFailure, classify_infrastructure_failure,
};
use super::service::JobLifecycleService;
use super::types::now_ms;

/// Bounded wait for one remote command. Network operations are slow, but
/// unbounded waits are not observable; 120s covers a slow-but-live gh call
/// and still fails closed.
pub const PR_COMMAND_TIMEOUT: Duration = Duration::from_secs(120);

/// CI conclusions GitHub reports as "the check failed".
const FAILED_CONCLUSIONS: [&str; 5] = [
    "FAILURE",
    "ERROR",
    "TIMED_OUT",
    "ACTION_REQUIRED",
    "STARTUP_FAILURE",
];

/// Coarse PR lifecycle state, as recorded in [`PrReceipt::state`]. The
/// fine-grained CI nuance lives in [`PrReceipt::ci_status`]
/// ([`CiClassification`]), so "CI has not passed" is never conflated with
/// "code defect".
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrState {
    /// The PR was created on the host; CI has not concluded.
    Created,
    /// The PR was updated in place on a rerun.
    Updated,
    /// The PR is open and CI has not concluded.
    CiPending,
    /// The PR is open and CI passed.
    CiPassed,
    /// The PR is open and CI failed.
    CiFailed,
    /// The PR was merged.
    Merged,
    /// The PR was closed without merging.
    Closed,
}

impl PrState {
    /// Wire name of the state, as recorded in the receipt.
    pub fn stage_name(&self) -> &'static str {
        match self {
            PrState::Created => "created",
            PrState::Updated => "updated",
            PrState::CiPending => "ci_pending",
            PrState::CiPassed => "ci_passed",
            PrState::CiFailed => "ci_failed",
            PrState::Merged => "merged",
            PrState::Closed => "closed",
        }
    }

    /// Whether the PR is open (any state before merge/close).
    pub fn is_open(&self) -> bool {
        !matches!(self, PrState::Merged | PrState::Closed)
    }
}

/// Classification of a CI run. `Failed` means a code defect (the failure
/// detail did not classify as infrastructure); only it may dispatch source
/// repair. `Unknown` fails toward human review: never repair, never merge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CiClassification {
    /// CI passed.
    Passed,
    /// CI failed with a code defect; source repair may dispatch.
    Failed,
    /// The CI run was cancelled; never dispatch source repair.
    Cancelled,
    /// CI failed with a classified infrastructure failure (CROC-034);
    /// never dispatch source repair.
    InfrastructureFailure(InfrastructureFailure),
    /// CI state could not be classified; fail toward human review.
    Unknown,
}

impl CiClassification {
    /// Whether this classification may dispatch source repair. Cancelled
    /// and infrastructure-failure runs never do (CROC-037 rule); `Unknown`
    /// fails toward human review, not silent repair.
    pub fn may_dispatch_source_repair(&self) -> bool {
        matches!(self, CiClassification::Failed)
    }
}

/// Merge-policy knobs. Every knob defaults to the fail-safe value: merge is
/// a consequential action, so anything unverified blocks it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MergePolicy {
    /// Merge requires `CiClassification::Passed`.
    pub require_ci_pass: bool,
    /// Merge requires the CROC-036 approval to be satisfied by an
    /// `approval.json` artifact (evaluated exactly like `complete`).
    pub require_approval: bool,
    /// Merge requires the host to report an approved review
    /// (`reviewDecision == APPROVED`).
    pub require_reviewers: bool,
    /// Named checks that must all report SUCCESS before merge.
    pub required_checks: Vec<String>,
    /// Respect GitHub branch protection on the base branch: the host's
    /// required status-check contexts join `required_checks`.
    pub branch_protection: bool,
}

impl Default for MergePolicy {
    fn default() -> Self {
        Self {
            require_ci_pass: true,
            require_approval: true,
            require_reviewers: true,
            required_checks: Vec::new(),
            branch_protection: true,
        }
    }
}

/// The decision of [`check_merge_policy`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MergeDecision {
    /// Every gate passed; merge may proceed.
    Allowed,
    /// At least one gate failed; the reasons name each failing gate
    /// (deduplicated, in evaluation order).
    Blocked { reasons: Vec<String> },
}

/// The durable PR receipt: the idempotency marker for PR create/update and
/// merge (`pr_receipt.json`, `ArtifactKind::PrReceipt`). Its presence means
/// the PR exists on the host; a rerun returns it and updates in place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrReceipt {
    pub job_id: JobId,
    /// The host PR number; stable across reruns (idempotency).
    pub pr_number: u64,
    pub pr_url: String,
    /// The delivery branch the PR's head is on (`croc/<job-id>`).
    pub branch: String,
    /// The PR's base branch (the project's `default_branch`).
    pub base_branch: String,
    pub state: PrState,
    pub ci_status: CiClassification,
    /// `true` when the host reports the PR mergeable (no conflicts).
    pub mergeable: bool,
    /// Milliseconds since the Unix epoch.
    pub created_at_ms: u64,
}

/// A typed view of `gh pr view --json` output. `checks` is the
/// `statusCheckRollup` subset Croc consumes; extra rollup fields are
/// ignored so host schema growth cannot break the parse.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GhPrView {
    pub number: u64,
    pub url: String,
    /// Host PR state: `OPEN`, `MERGED`, or `CLOSED`.
    pub state: String,
    /// Host mergeability: `MERGEABLE`, `CONFLICTING`, or `UNKNOWN`.
    pub mergeable: String,
    /// Host review decision: `APPROVED`, `CHANGES_REQUESTED`, or
    /// `REVIEW_REQUIRED` (absent when no reviews exist).
    pub review_decision: Option<String>,
    pub checks: Vec<GhCheckRun>,
}

/// One status-check rollup entry (CROC-owned subset of the host's fields).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GhCheckRun {
    pub name: String,
    pub status: String,
    /// `SUCCESS`/`FAILURE`/`CANCELLED`/…; `None` while the check is running.
    pub conclusion: Option<String>,
}

/// Output of one remote command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrCommandOutput {
    pub status: i32,
    pub stdout: String,
    pub stderr: String,
}

impl PrCommandOutput {
    /// Fails when the command exited nonzero.
    pub fn ok(&self, program: &str, args: &[&str]) -> Result<(), PrDeliveryError> {
        if self.status == 0 {
            Ok(())
        } else {
            Err(PrDeliveryError::CommandFailed {
                program: program.to_string(),
                args: args.join(" "),
                status: self.status,
                stderr: self.stderr.trim().to_string(),
            })
        }
    }
}

/// The remote boundary for PR operations. The real implementation shells
/// out to the `gh` CLI (GitHub only, C3 scope) and the `git` CLI with a
/// bounded timeout; unit tests inject a scripted runner so the shell logic
/// is exercised without a network.
pub trait PrRemoteRunner: Send + Sync {
    fn run(&self, cwd: &Path, program: &str, args: &[&str]) -> Result<PrCommandOutput, PrDeliveryError>;
}

/// Real runner: bounded `std::process::Command` execution, no shell, no
/// force flags.
#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessRunner;

impl PrRemoteRunner for ProcessRunner {
    fn run(&self, cwd: &Path, program: &str, args: &[&str]) -> Result<PrCommandOutput, PrDeliveryError> {
        use std::process::{Command, Stdio};
        let mut child = Command::new(program)
            .args(args)
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|source| PrDeliveryError::Spawn {
                program: program.to_string(),
                source,
            })?;
        // Bounded, observable wait: poll until exit or the deadline, then
        // kill and fail closed.
        let deadline = std::time::Instant::now() + PR_COMMAND_TIMEOUT;
        loop {
            match child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) => {
                    if std::time::Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        return Err(PrDeliveryError::CommandTimeout {
                            program: program.to_string(),
                            timeout_secs: PR_COMMAND_TIMEOUT.as_secs(),
                        });
                    }
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(source) => {
                    return Err(PrDeliveryError::Spawn {
                        program: program.to_string(),
                        source,
                    });
                }
            }
        }
        let output = child
            .wait_with_output()
            .map_err(|source| PrDeliveryError::Spawn {
                program: program.to_string(),
                source,
            })?;
        Ok(PrCommandOutput {
            status: output.status.code().unwrap_or(-1),
            stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
        })
    }
}

/// Classifies a CI run from the host's conclusion and the failure detail,
/// delegating to the CROC-034 infrastructure classifier: a failure whose
/// detail classifies as infrastructure is `InfrastructureFailure(class)`,
/// anything else a `Failed` code defect. Cancelled runs are never defects.
/// Unrecognized conclusions are `Unknown` (human review).
pub fn classify_ci_result(conclusion: &str, detail: &str) -> CiClassification {
    let conclusion = conclusion.trim().to_ascii_uppercase();
    match conclusion.as_str() {
        "SUCCESS" => CiClassification::Passed,
        "CANCELLED" | "CANCELED" => CiClassification::Cancelled,
        _ if FAILED_CONCLUSIONS.contains(&conclusion.as_str()) => {
            match classify_infrastructure_failure(detail) {
                InfrastructureFailure::Unknown => CiClassification::Failed,
                class => CiClassification::InfrastructureFailure(class),
            }
        }
        _ => CiClassification::Unknown,
    }
}

/// Classifies a PR's status-check rollup. All checks SUCCESS → `Passed`;
/// any CANCELLED → `Cancelled`; a failed conclusion needs the failure
/// detail to distinguish a defect from infrastructure — without detail the
/// state is `Unknown` (fail toward human review, never silently label a
/// defect). Pending/skipped/neutral checks are `Unknown` (not passable).
pub fn classify_pr_checks(checks: &[GhCheckRun], detail: &str) -> CiClassification {
    if checks.is_empty() {
        return CiClassification::Unknown;
    }
    if checks
        .iter()
        .all(|check| check.conclusion.as_deref() == Some("SUCCESS"))
    {
        return CiClassification::Passed;
    }
    if checks.iter().any(check_concluded("CANCELLED")) {
        return CiClassification::Cancelled;
    }
    if checks
        .iter()
        .any(|check| check.conclusion.as_deref().is_some_and(is_failed_conclusion))
    {
        if detail.trim().is_empty() {
            return CiClassification::Unknown;
        }
        return classify_ci_result("FAILURE", detail);
    }
    CiClassification::Unknown
}

/// True when a check conclusion is one of the host's failure conclusions.
fn is_failed_conclusion(conclusion: &str) -> bool {
    let conclusion = conclusion.trim().to_ascii_uppercase();
    FAILED_CONCLUSIONS.contains(&conclusion.as_str())
}

/// Builder for a "conclusion equals `expected`" check predicate.
fn check_concluded(expected: &'static str) -> impl Fn(&GhCheckRun) -> bool {
    move |check: &GhCheckRun| check.conclusion.as_deref() == Some(expected)
}

/// Maps the host PR state and CI classification to a [`PrState`]. The host
/// is the authority on merge/close; the CI classification fills the open
/// state's nuance.
pub fn derive_pr_state(gh_state: &str, ci: &CiClassification) -> PrState {
    match gh_state.trim().to_ascii_uppercase().as_str() {
        "MERGED" => PrState::Merged,
        "CLOSED" => PrState::Closed,
        _ => match ci {
            CiClassification::Passed => PrState::CiPassed,
            CiClassification::Failed => PrState::CiFailed,
            _ => PrState::CiPending,
        },
    }
}

/// True when the host reports the PR as approved for merge.
pub fn review_approved(decision: Option<&str>) -> bool {
    decision
        .map(|d| d.trim().to_ascii_uppercase() == "APPROVED")
        .unwrap_or(false)
}

/// True when every name in `required` is present in `checks` with a SUCCESS
/// conclusion. Vacuously true when nothing is required.
pub fn required_checks_passing(checks: &[GhCheckRun], required: &[String]) -> bool {
    required.iter().all(|name| {
        checks
            .iter()
            .any(|check| &check.name == name && check.conclusion.as_deref() == Some("SUCCESS"))
    })
}

/// Evaluates the merge policy in a fixed order (PR state, mergeability, CI,
/// Croc approval, reviewers, findings, required checks) so identical inputs
/// always produce identical output. Every failing gate names a reason;
/// reasons are deduplicated while preserving order. `Blocked` always
/// carries at least one reason.
pub fn check_merge_policy(
    policy: &MergePolicy,
    receipt: &PrReceipt,
    required_checks_passing: bool,
    review_approved: bool,
    approval_present: bool,
    findings: &[Finding],
) -> MergeDecision {
    let mut reasons: Vec<String> = Vec::new();
    if !receipt.state.is_open() {
        push_unique(
            &mut reasons,
            format!("PR is not open (state '{}')", receipt.state.stage_name()),
        );
    }
    if !receipt.mergeable {
        push_unique(
            &mut reasons,
            "PR is not mergeable (merge conflicts or unknown mergeability)".to_string(),
        );
    }
    if policy.require_ci_pass && receipt.ci_status != CiClassification::Passed {
        push_unique(
            &mut reasons,
            format!(
                "CI has not passed (classification {:?})",
                receipt.ci_status
            ),
        );
    }
    if policy.require_approval && !approval_present {
        push_unique(
            &mut reasons,
            "Croc approval is not recorded (approval.json missing; CROC-036 requires it)"
                .to_string(),
        );
    }
    if policy.require_reviewers && !review_approved {
        push_unique(
            &mut reasons,
            "configured reviewers have not approved the PR (reviewDecision != APPROVED)"
                .to_string(),
        );
    }
    for finding in findings {
        if finding.is_blocker() {
            push_unique(
                &mut reasons,
                format!(
                    "blocker finding '{}' (severity {:?}) blocks merge",
                    finding.id, finding.severity
                ),
            );
        }
    }
    if (policy.branch_protection || !policy.required_checks.is_empty())
        && !required_checks_passing
    {
        push_unique(
            &mut reasons,
            format!(
                "required status checks {:?} are not all passing (branch protection or required_checks policy)",
                policy.required_checks
            ),
        );
    }
    if reasons.is_empty() {
        MergeDecision::Allowed
    } else {
        MergeDecision::Blocked { reasons }
    }
}

fn push_unique(reasons: &mut Vec<String>, reason: String) {
    if !reasons.contains(&reason) {
        reasons.push(reason);
    }
}

/// Parses `gh pr view --json number,url,state,mergeable,reviewDecision,
/// statusCheckRollup` (or the subset `gh pr create` emits: number, url,
/// state) into a [`GhPrView`]. `number`/`url`/`state` are required; the
/// other fields are lenient so the create output parses and host schema
/// growth cannot break the read.
pub fn parse_gh_pr_view(json: &str) -> Result<GhPrView, PrDeliveryError> {
    let value: serde_json::Value =
        serde_json::from_str(json).map_err(|error| {
            PrDeliveryError::InvalidGhOutput(format!("not valid JSON: {error}"))
        })?;
    let number = json_u64(&value, "number")?;
    let url = json_str(&value, "url")?;
    let state = json_str(&value, "state")?;
    let mergeable = value
        .get("mergeable")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("UNKNOWN")
        .to_string();
    let review_decision = value
        .get("reviewDecision")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let mut checks = Vec::new();
    if let Some(rollup) = value.get("statusCheckRollup").and_then(serde_json::Value::as_array) {
        for item in rollup {
            let Some(name) = item.get("name").and_then(serde_json::Value::as_str) else {
                continue;
            };
            let status = item
                .get("status")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .to_string();
            let conclusion = item
                .get("conclusion")
                .and_then(serde_json::Value::as_str)
                .map(str::to_string);
            checks.push(GhCheckRun {
                name: name.to_string(),
                status,
                conclusion,
            });
        }
    }
    Ok(GhPrView {
        number,
        url,
        state,
        mergeable,
        review_decision,
        checks,
    })
}

fn json_str(value: &serde_json::Value, field: &str) -> Result<String, PrDeliveryError> {
    value
        .get(field)
        .and_then(serde_json::Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| PrDeliveryError::InvalidGhOutput(format!("missing string field '{field}'")))
}

fn json_u64(value: &serde_json::Value, field: &str) -> Result<u64, PrDeliveryError> {
    value
        .get(field)
        .and_then(serde_json::Value::as_u64)
        .ok_or_else(|| PrDeliveryError::InvalidGhOutput(format!("missing u64 field '{field}'")))
}

/// Normalizes a `git remote get-url origin` value to `owner/repo`. GitHub
/// only (C3 scope): `https://github.com/o/r[.git]`,
/// `git@github.com:o/r.git`, and `ssh://git@github.com/o/r.git` forms are
/// accepted; any other host or shape is rejected ([`PrDeliveryError::UnsupportedHost`]).
pub fn parse_remote_repo(url: &str) -> Result<String, PrDeliveryError> {
    let url = url.trim();
    let (host, path) = if let Some(rest) = url.strip_prefix("https://") {
        split_host_path(rest)
    } else if let Some(rest) = url.strip_prefix("http://") {
        split_host_path(rest)
    } else if let Some(rest) = url.strip_prefix("ssh://") {
        // ssh://git@github.com/o/r.git
        split_host_path(rest.trim_start_matches("git@"))
    } else if let Some((host, path)) = url.split_once(':') {
        // scp-like: git@github.com:owner/repo.git
        (host.trim_start_matches("git@"), path)
    } else {
        return Err(PrDeliveryError::UnsupportedHost {
            url: url.to_string(),
        });
    };
    if !host.contains("github.com") {
        return Err(PrDeliveryError::UnsupportedHost {
            url: url.to_string(),
        });
    }
    let path = path.trim_end_matches('/').trim_end_matches(".git");
    let mut parts = path.split('/').filter(|part| !part.is_empty());
    let owner = parts.next().ok_or_else(|| PrDeliveryError::UnsupportedHost {
        url: url.to_string(),
    })?;
    let repo = parts.next().ok_or_else(|| PrDeliveryError::UnsupportedHost {
        url: url.to_string(),
    })?;
    Ok(format!("{owner}/{repo}"))
}

fn split_host_path(rest: &str) -> (&str, &str) {
    rest.split_once('/').unwrap_or((rest, ""))
}

/// Applies a fresh host view to a receipt: state, mergeability, and CI
/// classification are refreshed; the PR number/url/branches never change.
pub fn apply_pr_view(mut receipt: PrReceipt, view: &GhPrView, detail: &str) -> PrReceipt {
    receipt.mergeable = view.mergeable == "MERGEABLE";
    receipt.ci_status = classify_pr_checks(&view.checks, detail);
    receipt.state = derive_pr_state(&view.state, &receipt.ci_status);
    receipt
}

/// The first SHA line of `git ls-remote` stdout, if any.
fn ls_remote_sha(stdout: &str) -> Option<String> {
    stdout
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().next())
        .map(str::to_string)
}

#[derive(Debug, thiserror::Error)]
pub enum PrDeliveryError {
    #[error("Croc jobs core is disabled; set `croc.jobs_core = true` in Croc configuration")]
    JobsCoreDisabled,
    #[error("job {job_id} is in state {state:?}; only a running job may be delivered as a PR")]
    NotRunning { job_id: JobId, state: JobState },
    #[error(
        "job {job_id} has no delivery receipt; a PR requires a CROC-060 delivery commit first"
    )]
    MissingDeliveryReceipt { job_id: JobId },
    #[error("job {job_id} has no PR receipt; run job_deliver_pr first")]
    MissingPrReceipt { job_id: JobId },
    #[error(
        "project {project_id} has no git remote `origin`; a PR requires a GitHub remote"
    )]
    NoRemoteConfigured { project_id: String },
    #[error("remote `{url}` is not a GitHub remote; CROC-062 C3 scope is GitHub only")]
    UnsupportedHost { url: String },
    #[error(
        "remote branch '{branch}' already exists at {remote_sha}; refusing to move it (no force-push)"
    )]
    RemoteBranchExists { branch: String, remote_sha: String },
    #[error("failed to push the delivery branch: {0}")]
    Push(String),
    #[error("command `{program} {args}` failed (exit {status}): {stderr}")]
    CommandFailed {
        program: String,
        args: String,
        status: i32,
        stderr: String,
    },
    #[error("command `{program}` timed out after {timeout_secs}s")]
    CommandTimeout { program: String, timeout_secs: u64 },
    #[error("failed to spawn `{program}`: {source}")]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
    #[error("unexpected gh output: {0}")]
    InvalidGhOutput(String),
    #[error("merge blocked by merge policy: {reasons:?}")]
    MergeBlocked { reasons: Vec<String> },
    #[error("GitHub rejected the merge of PR #{pr_number}: {reason}")]
    MergeRejected { pr_number: u64, reason: String },
    #[error(transparent)]
    Registry(#[from] RegistryError),
    #[error(transparent)]
    JobStore(#[from] JobStoreError),
    #[error(transparent)]
    Artifact(#[from] ArtifactError),
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

impl JobLifecycleService {
    /// C3 PR delivery: after the CROC-060 commit receipt exists, creates
    /// the PR for the delivery branch on GitHub (or updates it in place on
    /// a rerun) and records a [`PrReceipt`] artifact.
    ///
    /// Idempotent (DEC-1): the receipt's presence returns the existing PR —
    /// a rerun returns the same PR number and updates title/body via
    /// `gh pr edit`, it never creates a second PR. A crash between
    /// `gh pr create` and the receipt write recovers on rerun through the
    /// host's "a pull request already exists" fallback.
    ///
    /// Preconditions (each fails closed before any remote operation):
    /// - `croc.jobs_core` gate enabled;
    /// - job exists and is `Running`; `expected_owner_epoch` matches;
    /// - the project is registered and has a GitHub `origin` remote;
    /// - a CROC-060 [`DeliveryReceipt`] exists for the job.
    ///
    /// No force-push (DEC-7): the remote branch is created once; an
    /// existing remote branch with a different SHA is refused.
    pub fn deliver_pr(
        &self,
        job_id: &JobId,
        actor: &Actor,
        _idempotency_key: &str,
        expected_owner_epoch: u64,
        project_id: &str,
        title: &str,
        body: &str,
    ) -> Result<PrReceipt, PrDeliveryError> {
        let gate =
            JobsCoreGate::load(self.config_paths(), self.cwd_dir()).map_err(PrDeliveryError::Registry)?;
        if !gate.enabled {
            return Err(PrDeliveryError::JobsCoreDisabled);
        }
        let (_, current) = self.job_store().replay(job_id)?;
        if current.state != JobState::Running {
            return Err(PrDeliveryError::NotRunning {
                job_id: *job_id,
                state: current.state,
            });
        }
        if expected_owner_epoch != current.owner_epoch {
            return Err(PrDeliveryError::JobStore(JobStoreError::StaleOwner {
                expected: expected_owner_epoch,
                current: current.owner_epoch,
            }));
        }
        let artifact_store = ArtifactStore::new(self.paths().job_dir(job_id));
        // Idempotent rerun (DEC-1): a receipt means the PR exists — update
        // it in place and return the same PR number.
        if let Some(existing) = artifact_store.read_json::<PrReceipt>(ArtifactKind::PrReceipt)? {
            return self.update_existing_pr(job_id, project_id, existing, &artifact_store, title, body);
        }
        let project: ProjectId = project_id.parse().map_err(PrDeliveryError::Registry)?;
        let resolved = ProjectRegistry::new(self.config_paths().clone()).show(&project)?;
        let receipt = self.create_pr(job_id, &resolved.project, &artifact_store, title, body)?;
        Ok(receipt)
    }

    /// Re-queries the host and persists the fresh PR state, CI
    /// classification, and mergeability (review-status tracking). `detail`
    /// is the CI failure log excerpt when available, so a failed check can
    /// be classified as infrastructure vs defect; without detail a failed
    /// check records `Unknown` (fail toward human review).
    pub fn refresh_pr(
        &self,
        job_id: &JobId,
        actor: &Actor,
        _idempotency_key: &str,
        expected_owner_epoch: u64,
        project_id: &str,
        detail: &str,
    ) -> Result<PrReceipt, PrDeliveryError> {
        let gate =
            JobsCoreGate::load(self.config_paths(), self.cwd_dir()).map_err(PrDeliveryError::Registry)?;
        if !gate.enabled {
            return Err(PrDeliveryError::JobsCoreDisabled);
        }
        let (_, current) = self.job_store().replay(job_id)?;
        if current.state != JobState::Running {
            return Err(PrDeliveryError::NotRunning {
                job_id: *job_id,
                state: current.state,
            });
        }
        if expected_owner_epoch != current.owner_epoch {
            return Err(PrDeliveryError::JobStore(JobStoreError::StaleOwner {
                expected: expected_owner_epoch,
                current: current.owner_epoch,
            }));
        }
        let artifact_store = ArtifactStore::new(self.paths().job_dir(job_id));
        let Some(existing) = artifact_store.read_json::<PrReceipt>(ArtifactKind::PrReceipt)? else {
            return Err(PrDeliveryError::MissingPrReceipt { job_id: *job_id });
        };
        let (worktree, repo) = self.pr_worktree_and_repo(job_id, project_id)?;
        let view = self.fetch_pr_view(&worktree, &repo, &existing.pr_number.to_string())?;
        let refreshed = apply_pr_view(existing, &view, detail);
        artifact_store.write_json(ArtifactKind::PrReceipt, &refreshed)?;
        Ok(refreshed)
    }

    /// Merges the job's PR when every merge-policy gate passes (DEC-3,
    /// DEC-6): CI pass, CROC-036 approval, reviewer approval, no blocker
    /// findings, and all required status checks passing (configured plus
    /// branch-protection contexts). A blocked policy fails closed with the
    /// reasons before any remote write; GitHub's own rejection of the merge
    /// surfaces as [`PrDeliveryError::MergeRejected`].
    ///
    /// Idempotent: a receipt already `Merged` returns immediately; a fresh
    /// view showing the host already merged the PR persists that state and
    /// returns success — the host is the authority on merge.
    pub fn merge_pr(
        &self,
        job_id: &JobId,
        actor: &Actor,
        _idempotency_key: &str,
        expected_owner_epoch: u64,
        project_id: &str,
        policy: &MergePolicy,
    ) -> Result<PrReceipt, PrDeliveryError> {
        let gate =
            JobsCoreGate::load(self.config_paths(), self.cwd_dir()).map_err(PrDeliveryError::Registry)?;
        if !gate.enabled {
            return Err(PrDeliveryError::JobsCoreDisabled);
        }
        let (_, current) = self.job_store().replay(job_id)?;
        if current.state != JobState::Running {
            return Err(PrDeliveryError::NotRunning {
                job_id: *job_id,
                state: current.state,
            });
        }
        if expected_owner_epoch != current.owner_epoch {
            return Err(PrDeliveryError::JobStore(JobStoreError::StaleOwner {
                expected: expected_owner_epoch,
                current: current.owner_epoch,
            }));
        }
        let artifact_store = ArtifactStore::new(self.paths().job_dir(job_id));
        let Some(existing) = artifact_store.read_json::<PrReceipt>(ArtifactKind::PrReceipt)? else {
            return Err(PrDeliveryError::MissingPrReceipt { job_id: *job_id });
        };
        if existing.state == PrState::Merged {
            return Ok(existing);
        }
        let (worktree, repo) = self.pr_worktree_and_repo(job_id, project_id)?;
        let view = self.fetch_pr_view(&worktree, &repo, &existing.pr_number.to_string())?;
        // DEC-5: join the host's branch-protection contexts with the
        // configured required checks before evaluating the policy.
        let mut required = policy.required_checks.clone();
        if policy.branch_protection {
            let protected = self.fetch_required_checks(&worktree, &repo, &existing.base_branch)?;
            for name in protected {
                if !required.contains(&name) {
                    required.push(name);
                }
            }
        }
        let checks_passing = required_checks_passing(&view.checks, &required);
        // DEC-3: evaluate the CROC-036 approval policy exactly like
        // `complete` (risk, gate results, findings); a RequiresApproval
        // decision is satisfied only by an approval.json artifact.
        let project: ProjectId = project_id.parse().map_err(PrDeliveryError::Registry)?;
        let resolved = ProjectRegistry::new(self.config_paths().clone()).show(&project)?;
        let gate_results = artifact_store.read_json::<GateResult>(ArtifactKind::GateResult)?;
        let findings = artifact_store.read_json::<Finding>(ArtifactKind::Finding)?;
        let decision = evaluate(
            &ApprovalPolicy::default(),
            resolved.project.risk,
            gate_results.as_ref().map_or(&[], std::slice::from_ref),
            findings.as_ref().map_or(&[], std::slice::from_ref),
        );
        let approval_present = match decision {
            ApprovalDecision::AutoComplete => true,
            ApprovalDecision::RequiresApproval { .. } => artifact_store
                .read_json::<Approval>(ArtifactKind::Approval)?
                .is_some(),
        };
        let current = apply_pr_view(existing, &view, "");
        // DEC-6: a human merged on the host — persist the host state and
        // report success; never attempt a second merge.
        if current.state == PrState::Merged {
            artifact_store.write_json(ArtifactKind::PrReceipt, &current)?;
            return Ok(current);
        }
        let decision_outcome = check_merge_policy(
            policy,
            &current,
            checks_passing,
            review_approved(view.review_decision.as_deref()),
            approval_present,
            findings.as_ref().map_or(&[], std::slice::from_ref),
        );
        if let MergeDecision::Blocked { reasons } = decision_outcome {
            return Err(PrDeliveryError::MergeBlocked { reasons });
        }
        let merged = self.run(
            &worktree,
            "gh",
            &[
                "pr", "merge", &current.pr_number.to_string(), "--repo", &repo, "--merge",
            ],
        )?;
        if merged.status != 0 {
            return Err(PrDeliveryError::MergeRejected {
                pr_number: current.pr_number,
                reason: merged.stderr.trim().to_string(),
            });
        }
        let mut done = current;
        done.state = PrState::Merged;
        artifact_store.write_json(ArtifactKind::PrReceipt, &done)?;
        Ok(done)
    }

    /// First-time PR creation: pushes the delivery branch (create only, no
    /// force) and runs `gh pr create`, with the host's "already exists"
    /// fallback for crash recovery, then persists the receipt.
    fn create_pr(
        &self,
        job_id: &JobId,
        project: &RegisteredProject,
        artifact_store: &ArtifactStore,
        title: &str,
        body: &str,
    ) -> Result<PrReceipt, PrDeliveryError> {
        let Some(delivery) = artifact_store.read_json::<DeliveryReceipt>(ArtifactKind::DeliveryReceipt)?
        else {
            return Err(PrDeliveryError::MissingDeliveryReceipt { job_id: *job_id });
        };
        let remote_url = self.project_remote_url(project)?;
        let repo = parse_remote_repo(&remote_url)?;
        let branch = delivery.branch.clone();
        let base_branch = project.default_branch.clone();
        let worktree = delivery.worktree_path.clone();

        // The delivery worktree is standalone (CROC-031): give it the
        // project's origin so push and gh resolve the same remote.
        self.ensure_origin(&worktree, &remote_url)?;

        // No force-push (DEC-7): create the remote branch once; an existing
        // remote branch with a different sha is refused, an identical one
        // needs no push (crash-recovery rerun).
        let probe = self.run(&worktree, "git", &["ls-remote", "--exit-code", "origin", &branch])?;
        if probe.status == 0 {
            let remote_sha = ls_remote_sha(&probe.stdout).unwrap_or_default();
            let local_sha = self
                .run(&worktree, "git", &["rev-parse", &branch])?
                .stdout
                .trim()
                .to_string();
            if !remote_sha.is_empty() && remote_sha != local_sha {
                return Err(PrDeliveryError::RemoteBranchExists { branch, remote_sha });
            }
        } else {
            self.run(&worktree, "git", &["push", "origin", &branch])?
                .ok("git", &["push", "origin", &branch])?;
        }

        // Create the PR. A pre-existing PR for the branch (e.g. a crash
        // between push and the receipt write) makes gh exit nonzero with an
        // "already exists" message: fall back to view + edit instead of
        // failing the rerun.
        let created = self.run(
            &worktree,
            "gh",
            &[
                "pr", "create", "--repo", &repo, "--base", &base_branch, "--head", &branch,
                "--title", title, "--body", body, "--json", "number,url,state",
            ],
        )?;
        let view = if created.status == 0 {
            parse_gh_pr_view(&created.stdout)?
        } else if created.stderr.to_lowercase().contains("already exists") {
            self.fetch_pr_view(&worktree, &repo, &branch)?
        } else {
            return Err(PrDeliveryError::CommandFailed {
                program: "gh".to_string(),
                args: "pr create".to_string(),
                status: created.status,
                stderr: created.stderr.trim().to_string(),
            });
        };
        let full = self.fetch_pr_view(&worktree, &repo, &view.number.to_string())?;
        let ci = classify_pr_checks(&full.checks, "");
        let receipt = PrReceipt {
            job_id: *job_id,
            pr_number: full.number,
            pr_url: full.url.clone(),
            branch,
            base_branch,
            state: derive_pr_state(&full.state, &ci),
            ci_status: ci,
            mergeable: full.mergeable == "MERGEABLE",
            created_at_ms: now_ms(),
        };
        artifact_store.write_json(ArtifactKind::PrReceipt, &receipt)?;
        Ok(receipt)
    }

    /// Idempotent update of an existing PR: `gh pr edit` for title/body,
    /// then a fresh view applied to the receipt. A merged or closed PR is
    /// terminal — returned unchanged (editing a merged PR is meaningless).
    fn update_existing_pr(
        &self,
        job_id: &JobId,
        project_id: &str,
        mut receipt: PrReceipt,
        artifact_store: &ArtifactStore,
        title: &str,
        body: &str,
    ) -> Result<PrReceipt, PrDeliveryError> {
        if !receipt.state.is_open() {
            return Ok(receipt);
        }
        let (worktree, repo) = self.pr_worktree_and_repo(job_id, project_id)?;
        self.run(
            &worktree,
            "gh",
            &[
                "pr", "edit", &receipt.pr_number.to_string(), "--repo", &repo, "--title", title,
                "--body", body,
            ],
        )?
        .ok("gh", &["pr", "edit", &receipt.pr_number.to_string()])?;
        let view = self.fetch_pr_view(&worktree, &repo, &receipt.pr_number.to_string())?;
        let mut updated = apply_pr_view(receipt, &view, "");
        if updated.state.is_open() {
            updated.state = PrState::Updated;
        }
        artifact_store.write_json(ArtifactKind::PrReceipt, &updated)?;
        Ok(updated)
    }

    /// Resolves the delivery worktree and the GitHub `owner/repo` for a
    /// job's PR: the CROC-060 receipt names the worktree; the registered
    /// project's `origin` remote names the repo.
    fn pr_worktree_and_repo(
        &self,
        job_id: &JobId,
        project_id: &str,
    ) -> Result<(PathBuf, String), PrDeliveryError> {
        let artifact_store = ArtifactStore::new(self.paths().job_dir(job_id));
        let Some(delivery) = artifact_store.read_json::<DeliveryReceipt>(ArtifactKind::DeliveryReceipt)?
        else {
            return Err(PrDeliveryError::MissingDeliveryReceipt { job_id: *job_id });
        };
        let project: ProjectId = project_id.parse().map_err(PrDeliveryError::Registry)?;
        let resolved = ProjectRegistry::new(self.config_paths().clone()).show(&project)?;
        let remote_url = self.project_remote_url(&resolved.project)?;
        let repo = parse_remote_repo(&remote_url)?;
        Ok((delivery.worktree_path, repo))
    }

    /// The project's `origin` remote URL, or a typed failure when the
    /// project has none.
    fn project_remote_url(&self, project: &RegisteredProject) -> Result<String, PrDeliveryError> {
        let output = self.run(&project.path, "git", &["remote", "get-url", "origin"])?;
        if output.status != 0 || output.stdout.trim().is_empty() {
            return Err(PrDeliveryError::NoRemoteConfigured {
                project_id: project.id.to_string(),
            });
        }
        Ok(output.stdout.trim().to_string())
    }

    /// Adds `origin` to the delivery worktree when absent (local-only and
    /// idempotent).
    fn ensure_origin(&self, worktree: &Path, remote_url: &str) -> Result<(), PrDeliveryError> {
        let probe = self.run(worktree, "git", &["remote", "get-url", "origin"])?;
        if probe.status == 0 {
            return Ok(());
        }
        self.run(worktree, "git", &["remote", "add", "origin", remote_url])?
            .ok("git", &["remote", "add", "origin", remote_url])
    }

    /// One `gh pr view` against the host, parsed into a [`GhPrView`].
    fn fetch_pr_view(&self, worktree: &Path, repo: &str, selector: &str) -> Result<GhPrView, PrDeliveryError> {
        let args = [
            "pr", "view", selector, "--repo", repo, "--json",
            "number,url,state,mergeable,reviewDecision,statusCheckRollup",
        ];
        let output = self.run(worktree, "gh", &args)?;
        output.ok("gh", &["pr", "view", selector])?;
        parse_gh_pr_view(&output.stdout)
    }

    /// Reads the host's required status-check contexts for the base branch
    /// (DEC-5). A 404 means the branch is not protected — the normal
    /// absence signal; any other failure fails closed.
    fn fetch_required_checks(
        &self,
        worktree: &Path,
        repo: &str,
        base_branch: &str,
    ) -> Result<Vec<String>, PrDeliveryError> {
        let endpoint = format!("repos/{repo}/branches/{base_branch}/protection/required_status_checks");
        let args = ["api", &endpoint, "--jq", ".contexts[]"];
        let output = self.run(worktree, "gh", &args)?;
        if output.status != 0 {
            if output.stderr.contains("404") {
                return Ok(Vec::new());
            }
            return Err(PrDeliveryError::CommandFailed {
                program: "gh".to_string(),
                args: args.join(" "),
                status: output.status,
                stderr: output.stderr.trim().to_string(),
            });
        }
        Ok(output
            .stdout
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect())
    }

    /// Runs one remote command through the injected runner.
    fn run(&self, cwd: &Path, program: &str, args: &[&str]) -> Result<PrCommandOutput, PrDeliveryError> {
        self.pr_runner().run(cwd, program, args)
    }
}
