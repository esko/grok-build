//! CROC-060 git delivery state machine (commit scope).
//!
//! Delivery turns a running job's work into a version-controlled commit
//! without ever touching the user's checkout:
//!
//! ```text
//! none → worktree_created → branch_created → staged → committed
//!                                    └───────────────→ failed (escape)
//! ```
//!
//! Every durable-observable side-effect boundary (worktree creation, branch
//! creation, staging, commit) appends a `DeliveryProgress` event to the
//! CROC-021 job store, so a crash mid-delivery leaves a trace for the
//! CROC-023 reconciler. Each boundary is idempotent under the store's
//! idempotency key; the final dedup for a *duplicate delivery request* is
//! the presence of the [`DeliveryReceipt`] artifact — a rerun returns the
//! existing receipt without creating a second commit.
//!
//! Mechanics:
//! - An isolated **standalone** worktree (CROC-031 pattern) is created under
//!   the Croc data root with `WorkingTreeMode::CleanTracked`, so the user's
//!   local modifications and untracked files never enter the delivery.
//! - A named branch `croc/<job-id>` is created in the worktree (never a
//!   detached HEAD).
//! - A `diff.patch` artifact, when present, is applied before staging.
//! - Staging respects `ProjectRef.scope` from the work packet (CROC-030):
//!   only work-scoped paths are staged, never a blind `git add -A` over the
//!   user's checkout. Without a scope, `git add -A` is bounded to the clean
//!   isolated worktree.
//! - The commit carries Croc metadata trailers ([DEC-1]) and is made
//!   reachable from the user's repo under `refs/croc/<job-id>/commit`
//!   ([DEC-2]) via [`transfer_snapshot_to_repo`]; HEAD and the working tree
//!   of the user's repo are never changed. C1 is commit-only: no push, no
//!   PR, no CI, no force-update of an existing ref.
//!
//! [DEC-1]: https://github.com/xai-org/grok-build/blob/main/docs/implementation/issues/CROC-060/intent.md
//! [DEC-2]: https://github.com/xai-org/grok-build/blob/main/docs/implementation/issues/CROC-060/intent.md

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use xai_fast_worktree::{
    CreationMode, IgnoredFilesMode, WorktreeBuilder, WorktreeKind, WorkingTreeMode,
    transfer_snapshot_to_repo,
};
use xai_grok_config::croc_job_store::{
    Actor, JobEvent, JobEventType, JobId, JobState, JobStoreError,
};
use xai_grok_config::croc_project_registry::{JobsCoreGate, ProjectId, ProjectRegistry, RegistryError};
use xai_grok_config::croc_work_packet::WorkPacket;
use xai_grok_workspace::session::git::{GitCommitReq, checkout_branch, commit, git_cli};

use super::artifacts::{ArtifactError, ArtifactKind, ArtifactStore, DiffArtifact};
use super::events;
use super::observer::LifecycleEvent;
use super::service::JobLifecycleService;
use super::types::now_ms;

/// Schema version stamped on every delivery commit trailer
/// (`Croc-Schema-Version`) and shared by the receipt vocabulary.
pub const DELIVERY_SCHEMA_VERSION: u32 = 1;

/// Named-branch prefix inside the delivery worktree: `croc/<job-id>`.
pub const DELIVERY_BRANCH_PREFIX: &str = "croc";

/// Ref namespace in the user's repo: `refs/croc/<job-id>/commit` (DEC-2).
pub const DELIVERY_REF_PREFIX: &str = "refs/croc";

/// Directory under the Croc data root holding delivery worktrees (same base
/// CROC-031 targeting uses). `pub(crate)` so the CROC-023 reconciler scans
/// exactly the directory delivery creates worktrees in.
pub(crate) const DELIVERY_WORKTREES_DIR: &str = "worktrees";

/// Name prefix of delivery worktree directories: `deliver-<job-id>-<short
/// rev>-<uuid>`. `pub(crate)` so the CROC-023 reconciler only ever treats
/// delivery-named directories as its own, never CROC-031 targeting
/// worktrees (`<project-id>-<uuid>`) that share the same base directory.
pub(crate) const DELIVERY_WORKTREE_PREFIX: &str = "deliver-";

/// Trailer values are flattened to one line; a very long objective is
/// truncated so the commit message stays bounded.
const DELIVERY_OBJECTIVE_MAX_CHARS: usize = 200;

/// Failure messages recorded in the `failed` progress event are truncated so
/// the event log stays bounded.
const DELIVERY_ERROR_MAX_CHARS: usize = 1000;

/// A durable delivery receipt: the CROC-022 artifact (`git_receipt.json`,
/// `ArtifactKind::DeliveryReceipt`) that proves one delivery commit exists
/// and is reachable from the user's repo under `refs/croc/<job-id>/commit`.
///
/// Its presence is the idempotency check for duplicate delivery requests
/// (DEC-3): a rerun returns the existing receipt without a second commit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeliveryReceipt {
    pub job_id: JobId,
    /// CROC-060 C1: one commit per delivery call, tied to the job, so the
    /// unit is the job itself. C3 multi-unit delivery may split this.
    pub unit_id: String,
    /// The named branch the commit lives on in the delivery worktree
    /// (`croc/<job-id>`); delivery never commits on a detached HEAD.
    pub branch: String,
    /// The user's repo HEAD the delivery commit was built on.
    pub base_revision: String,
    /// The delivered commit SHA (also `ShipReport.delivery_pointer`).
    pub commit_sha: String,
    /// The isolated worktree the commit was created in; left in place for
    /// CROC-023 reconciliation (explicit C1 exclusion: no cleanup here).
    pub worktree_path: PathBuf,
    /// Milliseconds since the Unix epoch.
    pub created_at_ms: u64,
}

/// The delivery state machine (C1: commit scope). Stages map 1:1 to
/// `DeliveryProgress` event payload `stage` values and to the durable
/// side-effect boundaries each event records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeliveryState {
    None,
    WorktreeCreated,
    BranchCreated,
    Staged,
    Committed,
    Failed(String),
}

impl DeliveryState {
    /// Wire name of the stage, as recorded in `DeliveryProgress` payloads.
    pub fn stage_name(&self) -> &'static str {
        match self {
            DeliveryState::None => "none",
            DeliveryState::WorktreeCreated => "worktree_created",
            DeliveryState::BranchCreated => "branch_created",
            DeliveryState::Staged => "staged",
            DeliveryState::Committed => "committed",
            DeliveryState::Failed(_) => "failed",
        }
    }
}

/// Delivery failures fail toward review: every variant is typed and carries
/// enough context for a human (or the coordinator) to decide the next step.
#[derive(Debug, thiserror::Error)]
pub enum DeliveryError {
    #[error("Croc jobs core is disabled; set `croc.jobs_core = true` in Croc configuration")]
    JobsCoreDisabled,
    #[error("job {job_id} is in state {state:?}; only a running job may be delivered")]
    NotRunning { job_id: JobId, state: JobState },
    #[error(
        "job {job_id} has no objective; a delivery commit requires a work packet objective or start intent for the Croc-Intent-Objective trailer"
    )]
    MissingObjective { job_id: JobId },
    #[error(transparent)]
    Registry(#[from] RegistryError),
    #[error(transparent)]
    JobStore(#[from] JobStoreError),
    #[error(transparent)]
    Artifact(#[from] ArtifactError),
    #[error("delivery worktree creation failed: {0}")]
    Worktree(String),
    #[error(
        "branch '{branch}' already exists in the project repository; refusing to move it (C1: no force-push)"
    )]
    BranchExists { branch: String },
    #[error(
        "delivery ref {reference} already exists in the project repository; refusing to move it (C1: no force-push)"
    )]
    RefExists { reference: String },
    #[error("git operation failed: {0}")]
    Git(String),
    #[error("job {job_id} has no changes to commit; nothing was staged in the delivery worktree")]
    NothingToCommit { job_id: JobId },
    #[error("ref transfer into the project repository failed: {0}")]
    RefTransfer(String),
    #[error("failed to build the tokio runtime for git operations: {0}")]
    Runtime(String),
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

impl JobLifecycleService {
    /// Delivers a running job's work as one git commit in an isolated
    /// worktree, transfers the commit ref into the user's repo under
    /// `refs/croc/<job-id>/commit`, and records a [`DeliveryReceipt`]
    /// artifact. Idempotent: a rerun (same job, receipt present) returns the
    /// existing receipt without creating a second commit.
    ///
    /// Preconditions (each fails closed before any side effect):
    /// - `croc.jobs_core` gate enabled;
    /// - job exists and is `Running` (delivery never runs on a terminal,
    ///   paused, or created job);
    /// - `expected_owner_epoch` matches the job's current owner epoch;
    /// - the project is registered;
    /// - `refs/croc/<job-id>/commit` does not already exist in the user's
    ///   repo (an existing ref without a receipt is an inconsistent state
    ///   that needs human review, and C1 never force-updates a ref).
    pub fn deliver(
        &self,
        job_id: &JobId,
        actor: &Actor,
        idempotency_key: &str,
        expected_owner_epoch: u64,
        project_id: &str,
    ) -> Result<DeliveryReceipt, DeliveryError> {
        let gate =
            JobsCoreGate::load(self.config_paths(), self.cwd_dir()).map_err(DeliveryError::Registry)?;
        if !gate.enabled {
            return Err(DeliveryError::JobsCoreDisabled);
        }
        let (events, current) = self.job_store().replay(job_id)?;
        if current.state != JobState::Running {
            return Err(DeliveryError::NotRunning {
                job_id: *job_id,
                state: current.state,
            });
        }
        if expected_owner_epoch != current.owner_epoch {
            return Err(DeliveryError::JobStore(JobStoreError::StaleOwner {
                expected: expected_owner_epoch,
                current: current.owner_epoch,
            }));
        }
        // Idempotent rerun (DEC-3): a receipt means the commit is already
        // durable and reachable — return it, never commit twice.
        let artifact_store = ArtifactStore::new(self.paths().job_dir(job_id));
        if let Some(existing) =
            artifact_store.read_json::<DeliveryReceipt>(ArtifactKind::DeliveryReceipt)?
        {
            return Ok(existing);
        }
        let project: ProjectId = project_id.parse().map_err(DeliveryError::Registry)?;
        let resolved = ProjectRegistry::new(self.config_paths().clone()).show(&project)?;
        let project_path = resolved.project.path.clone();
        let objective = resolve_objective(job_id, &events, &artifact_store)?;

        let branch = format!("{DELIVERY_BRANCH_PREFIX}/{job_id}");
        let reference = format!("{DELIVERY_REF_PREFIX}/{job_id}/commit");
        let stage_key = |stage: &str| format!("deliver:{job_id}:{idempotency_key}:{stage}");

        let outcome = self.deliver_to_repo(
            job_id,
            actor,
            expected_owner_epoch,
            &project_path,
            project_id,
            &branch,
            &reference,
            &objective,
            &artifact_store,
            &stage_key,
        );
        match outcome {
            Ok(receipt) => Ok(receipt),
            Err(error) => {
                // The `failed` escape is durable-observable too: best-effort
                // append so a crashed or failed delivery leaves a trace
                // (the primary error is returned regardless).
                self.record_progress(
                    job_id,
                    actor,
                    expected_owner_epoch,
                    &stage_key("failed"),
                    DeliveryState::Failed(error.to_string()).stage_name(),
                    None,
                    None,
                    None,
                    Some(&error.to_string()),
                );
                Err(error)
            }
        }
    }

    /// The git flow, separated from [`Self::deliver`] so the `failed` escape
    /// event is recorded exactly once per attempt.
    fn deliver_to_repo(
        &self,
        job_id: &JobId,
        actor: &Actor,
        epoch: u64,
        project_path: &Path,
        project_id: &str,
        branch: &str,
        reference: &str,
        objective: &str,
        artifact_store: &ArtifactStore,
        stage_key: &dyn Fn(&str) -> String,
    ) -> Result<DeliveryReceipt, DeliveryError> {
        // Base and no-force pre-check on the user's repo, before any worktree
        // side effect: an existing delivery ref without a receipt is an
        // inconsistent state that must go to human review, not be overwritten.
        let base_revision = run_blocking(git_cli(project_path, &["rev-parse", "HEAD"]))?;
        if run_blocking(git_cli(
            project_path,
            &["show-ref", "--verify", "--quiet", reference],
        ))
        .is_ok()
        {
            return Err(DeliveryError::RefExists {
                reference: reference.to_string(),
            });
        }

        let worktree_path = self.create_worktree(project_path, job_id, &base_revision)?;
        self.record_progress(
            job_id,
            actor,
            epoch,
            &stage_key("worktree"),
            DeliveryState::WorktreeCreated.stage_name(),
            None,
            None,
            Some(&worktree_path.display().to_string()),
            None,
        );

        // Named branch only (C1 exclusion: no detached-HEAD delivery). A
        // pre-existing `croc/<job-id>` branch in the project is refused, not
        // moved.
        if let Err(error) = run_blocking(checkout_branch(&worktree_path, branch, true)) {
            let message = error.to_string();
            return Err(if message.contains("already exists") {
                DeliveryError::BranchExists {
                    branch: branch.to_string(),
                }
            } else {
                DeliveryError::Git(message)
            });
        }
        self.record_progress(
            job_id,
            actor,
            epoch,
            &stage_key("branch"),
            DeliveryState::BranchCreated.stage_name(),
            Some(branch),
            None,
            Some(&worktree_path.display().to_string()),
            None,
        );

        // A worker-produced diff, when present, is applied before staging.
        self.apply_diff_patch(&worktree_path, artifact_store)?;
        self.stage_work(&worktree_path, artifact_store, project_id)?;
        self.record_progress(
            job_id,
            actor,
            epoch,
            &stage_key("staged"),
            DeliveryState::Staged.stage_name(),
            Some(branch),
            None,
            Some(&worktree_path.display().to_string()),
            None,
        );

        let commit_sha = self.commit_delivery(&worktree_path, job_id, branch, objective)?;
        // The commit boundary is durable-observable the moment it exists; the
        // sha is part of the key so a crash-retry that commits again records
        // an honest second boundary instead of deduping to the old one.
        self.record_progress(
            job_id,
            actor,
            epoch,
            &stage_key(&format!("committed:{commit_sha}")),
            DeliveryState::Committed.stage_name(),
            Some(branch),
            Some(&commit_sha),
            Some(&worktree_path.display().to_string()),
            None,
        );

        // Make the commit reachable from the user's repo under the delivery
        // ref (DEC-2): first in the worktree, then transfer. The pre-check
        // above guarantees this is a create, never a force-update. HEAD and
        // the user's working tree are untouched.
        run_blocking(git_cli(&worktree_path, &["update-ref", reference, &commit_sha]))?;
        transfer_snapshot_to_repo(&worktree_path, project_path, reference)
            .map_err(|error| DeliveryError::RefTransfer(error.to_string()))?;

        // The receipt is written only after the ref transfer is durable, so
        // a receipt always implies the commit is reachable from the user's
        // repo. A crash before this point leaves no receipt, and the rerun is
        // refused by the ref pre-check — human review, never a duplicate.
        let receipt = DeliveryReceipt {
            job_id: *job_id,
            unit_id: job_id.to_string(),
            branch: branch.to_string(),
            base_revision,
            commit_sha,
            worktree_path,
            created_at_ms: now_ms(),
        };
        artifact_store.write_json(ArtifactKind::DeliveryReceipt, &receipt)?;
        Ok(receipt)
    }

    /// Creates the isolated standalone delivery worktree: a clean copy of
    /// the project at HEAD (`CleanTracked` — the user's local modifications
    /// and untracked files never enter the delivery), with its own `.git`
    /// (CROC-031 `Standalone` pattern: nothing is written to the user's
    /// checkout and no linked-worktree registration happens there).
    fn create_worktree(
        &self,
        project_path: &Path,
        job_id: &JobId,
        base_revision: &str,
    ) -> Result<PathBuf, DeliveryError> {
        let base = self.paths().data_dir().join(DELIVERY_WORKTREES_DIR);
        std::fs::create_dir_all(&base).map_err(|source| DeliveryError::Io {
            path: base.clone(),
            source,
        })?;
        let short_rev: String = base_revision.chars().take(8).collect();
        let dest = base.join(format!(
            "{DELIVERY_WORKTREE_PREFIX}{job_id}-{short_rev}-{}",
            uuid::Uuid::now_v7().simple()
        ));
        WorktreeBuilder::new(project_path, &dest)
            .working_tree_mode(WorkingTreeMode::CleanTracked)
            .ignored_files_mode(IgnoredFilesMode::Skip)
            .creation_mode(CreationMode::Standalone)
            .worktree_kind(WorktreeKind::Manual)
            .session_id(job_id.to_string())
            .create()
            .map(|report| report.worktree_path)
            .map_err(|error| DeliveryError::Worktree(error.to_string()))
    }

    /// Applies the job's `diff.patch` artifact to the delivery worktree, if
    /// present. The patch is written to a sibling file (never inside the
    /// worktree, so staging cannot sweep it in) and removed afterwards.
    fn apply_diff_patch(
        &self,
        worktree: &Path,
        artifact_store: &ArtifactStore,
    ) -> Result<(), DeliveryError> {
        let Some(raw) = artifact_store.read(ArtifactKind::Diff)? else {
            return Ok(());
        };
        // Canonical content is a raw unified patch; the typed JSON form
        // (write_artifact_json with DiffArtifact) is also accepted.
        let patch = if raw.trim_start().starts_with('{') {
            let typed: DiffArtifact = serde_json::from_str(&raw).map_err(|error| {
                DeliveryError::Git(format!(
                    "diff.patch artifact is JSON but not a valid DiffArtifact: {error}"
                ))
            })?;
            typed.git_patch
        } else {
            raw
        };
        if patch.trim().is_empty() {
            return Ok(());
        }
        let patch_path = worktree.with_extension("patch");
        std::fs::write(&patch_path, &patch).map_err(|source| DeliveryError::Io {
            path: patch_path.clone(),
            source,
        })?;
        let patch_arg = patch_path.to_string_lossy().into_owned();
        let applied = run_blocking(git_cli(worktree, &["apply", "--whitespace=nowarn", &patch_arg]));
        let _ = std::fs::remove_file(&patch_path);
        applied?;
        Ok(())
    }

    /// Stages only work-scoped paths (CROC-030 `ProjectRef.scope` for this
    /// project), never a blind `git add -A` over the user's checkout. With
    /// no work packet or no scope for the project, `git add -A` is bounded
    /// to the clean isolated worktree, so it can only stage the applied
    /// diff.patch.
    fn stage_work(
        &self,
        worktree: &Path,
        artifact_store: &ArtifactStore,
        project_id: &str,
    ) -> Result<(), DeliveryError> {
        let scope = artifact_store
            .read_json::<WorkPacket>(ArtifactKind::WorkPacket)?
            .and_then(|packet| {
                packet
                    .projects
                    .iter()
                    .find(|project| project.id == project_id)
                    .map(|project| project.scope.clone())
            })
            .unwrap_or_default();
        if scope.is_empty() {
            run_blocking(git_cli(worktree, &["add", "-A"]))?;
            return Ok(());
        }
        let mut args: Vec<&str> = vec!["add", "--"];
        let paths: Vec<String> = scope.iter().map(|path| path.trim().to_string()).collect();
        if paths.iter().any(|path| path.is_empty()) {
            return Err(DeliveryError::Git(
                "work packet scope contains an empty path".to_string(),
            ));
        }
        args.extend(paths.iter().map(String::as_str));
        run_blocking(git_cli(worktree, &args))?;
        Ok(())
    }

    /// Commits the staged content with Croc metadata trailers (DEC-1):
    /// `Croc-Job-Id`, `Croc-Schema-Version`, `Croc-Intent-Objective`. The
    /// commit happens on the named branch in the isolated worktree;
    /// commit-signing config is inherited from the worktree's git config.
    fn commit_delivery(
        &self,
        worktree: &Path,
        job_id: &JobId,
        branch: &str,
        objective: &str,
    ) -> Result<String, DeliveryError> {
        // `git diff --cached --quiet` exits 0 when nothing is staged; a
        // non-zero exit (or git failure) proceeds and the commit itself
        // surfaces real errors. This gives the coordinator a typed
        // NothingToCommit instead of a raw git error.
        if run_blocking(git_cli(worktree, &["diff", "--cached", "--quiet"])).is_ok() {
            return Err(DeliveryError::NothingToCommit { job_id: *job_id });
        }
        let message = format!(
            "croc: deliver job {job_id}\n\n\
             Croc-Job-Id: {job_id}\n\
             Croc-Schema-Version: {DELIVERY_SCHEMA_VERSION}\n\
             Croc-Intent-Objective: {objective}"
        );
        let req = GitCommitReq {
            git_root: None,
            message,
            amend: false,
            signoff: false,
            push: false,
            sync: false,
            stage_all: false,
            seed_default_excludes: false,
            expected_branch: Some(branch.to_string()),
        };
        let result = run_blocking(commit(worktree, &req))?;
        result.data.commit_hash.ok_or_else(|| {
            DeliveryError::Git("commit succeeded but HEAD could not be resolved".to_string())
        })
    }

    /// Appends one `DeliveryProgress` event (best-effort: the store is the
    /// durable trace, but a failure to record must never mask the operation
    /// that just succeeded or failed).
    fn record_progress(
        &self,
        job_id: &JobId,
        actor: &Actor,
        epoch: u64,
        key: &str,
        stage: &str,
        branch: Option<&str>,
        commit_sha: Option<&str>,
        worktree_path: Option<&str>,
        error: Option<&str>,
    ) {
        // CROC-025: the observer stream mirrors the boundary as it becomes
        // durable-observable. Fire-and-forget like the store event below;
        // the observer list is empty in the common case.
        self.notify_observers(|| LifecycleEvent::DeliveryProgress {
            job_id: *job_id,
            stage: stage.to_string(),
            commit_sha: commit_sha.map(str::to_string),
        });
        let error = error.map(|text| {
            let text = text.trim();
            let mut bounded = String::new();
            for ch in text.chars().take(DELIVERY_ERROR_MAX_CHARS) {
                bounded.push(ch);
            }
            if text.chars().count() > DELIVERY_ERROR_MAX_CHARS {
                bounded.push_str(" [truncated]");
            }
            bounded
        });
        let payload = events::delivery_progress_payload(
            stage,
            branch,
            commit_sha,
            worktree_path,
            error.as_deref(),
        );
        if let Err(error) = self.job_store().append(
            job_id,
            JobEventType::DeliveryProgress,
            actor,
            key,
            epoch,
            payload,
        ) {
            tracing::warn!(job_id = %job_id, stage, %error, "delivery progress event not recorded");
        }
    }
}

/// The objective for the `Croc-Intent-Objective` trailer: the work packet's
/// objective when present, else the job's start intent. Both absent → fail
/// closed ([`DeliveryError::MissingObjective`]).
fn resolve_objective(
    job_id: &JobId,
    events: &[JobEvent],
    artifact_store: &ArtifactStore,
) -> Result<String, DeliveryError> {
    if let Some(packet) = artifact_store.read_json::<WorkPacket>(ArtifactKind::WorkPacket)? {
        let objective = packet.objective.trim();
        if !objective.is_empty() {
            return Ok(sanitize_trailer_value(objective));
        }
    }
    if let Some(metadata) = events::metadata_from_events(events) {
        let intent = metadata.intent.trim();
        if !intent.is_empty() {
            return Ok(sanitize_trailer_value(intent));
        }
    }
    Err(DeliveryError::MissingObjective { job_id: *job_id })
}

/// Flattens a trailer value to a single bounded line: newlines are replaced
/// with spaces and the value is truncated, so the commit message can never
/// be split into forged trailer lines.
pub(crate) fn sanitize_trailer_value(text: &str) -> String {
    let flat: String = text
        .chars()
        .map(|ch| if ch == '\n' || ch == '\r' { ' ' } else { ch })
        .collect();
    let trimmed = flat.trim();
    let mut out = String::new();
    for ch in trimmed.chars().take(DELIVERY_OBJECTIVE_MAX_CHARS) {
        out.push(ch);
    }
    if trimmed.chars().count() > DELIVERY_OBJECTIVE_MAX_CHARS {
        out.push_str(" [truncated]");
    }
    out
}

/// Runs a future on a tokio runtime, reusing a caller's runtime when one is
/// already current (the coordinator tools may run on a runtime thread) and
/// building a current-thread runtime otherwise. Git futures use
/// `tokio::process::Command`, so a tokio runtime context is required.
fn run_blocking<T>(
    future: impl std::future::Future<Output = anyhow::Result<T>>,
) -> Result<T, DeliveryError> {
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => handle
            .block_on(future)
            .map_err(|error| DeliveryError::Git(error.to_string())),
        Err(_) => {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|error| DeliveryError::Runtime(error.to_string()))?;
            runtime
                .block_on(future)
                .map_err(|error| DeliveryError::Git(error.to_string()))
        }
    }
}
