//! CROC-083: storage lifecycle and auditable deletion.
//!
//! Owns the operator surface for what Croc's data directory holds and what
//! can be freed: the storage report, prune planning and execution with an
//! exact dry-run, and whole-job export.
//!
//! Layout (the data directory is owned by CROC-021, see
//! [`xai_grok_config::croc_job_store::CrocJobPaths`]):
//! ```text
//! <data_dir>/jobs/<job-id>/events.jsonl       authoritative event log
//! <data_dir>/jobs/<job-id>/job.json           materialized projection
//! <data_dir>/jobs/<job-id>/artifacts/         durable job outputs
//! <data_dir>/jobs/<job-id>/steers.jsonl       coordinator steer log
//! <data_dir>/jobs/<job-id>/locks/job.lock     per-job advisory lock
//! <data_dir>/worktrees/deliver-<job-id>-...   CROC-060 delivery worktrees
//! <data_dir>/backups/                         CROC-082 migration backups
//! ```
//!
//! **Delivered Git objects are never disposable.** CROC-060 writes a
//! [`DeliveryReceipt`](super::delivery::DeliveryReceipt) (`git_receipt.json`)
//! only after the delivery commit is reachable from the user's project repo
//! under `refs/croc/<job-id>/commit`; those refs and commits live *outside*
//! the data directory and are never touched here. Because the receipt is
//! written only after the transfer is durable, receipt presence is the
//! storage lifecycle's proof of delivery:
//! - a delivered job (`has_delivery`) is **never** prunable, no matter its
//!   age or state;
//! - the report lists every delivery ref (`delivery_refs`) and calls out
//!   delivered jobs past the retention horizon as retention violations —
//!   data the policy cannot free;
//! - prune deletes only whole job directories under `jobs/`, so it cannot
//!   structurally reach a git object, a delivery worktree, or a backup.
//!
//! Prunable means: terminal state (`Succeeded`/`Failed`/`Cancelled`), at
//! least `older_than_days` old (from the replayed `created_at_ms`), and not
//! delivered. Active jobs (`Created`/`Running`/`Paused`) are never prunable,
//! and a job whose event log does not replay is never prunable — unclassified
//! state fails toward human review, which is exactly where the report's
//! `retention_violations` carry it.
//!
//! **Dry-run is exact.** [`plan_prune`] computes the identical plan whether
//! `dry_run` is true or false; the flag only marks the plan so
//! [`execute_prune`] is a documented no-op. `bytes_to_free` is the exact
//! recursive byte sum of the selected job directories, and an unchanged
//! execution frees exactly that many bytes (`bytes_freed == bytes_to_free`).
//! Before each deletion [`execute_prune`] re-verifies the job through the
//! store's own replay (state still terminal, receipt still absent, directory
//! still present) and skips with a recorded error anything whose
//! preconditions changed since planning — never delete what the plan did not
//! select. No outer lock is held across the delete: prune selects only
//! terminal jobs, and the store's transition table makes a terminal log
//! append-immutable (every append to it fails loudly), so a concurrent
//! append cannot interleave a successful write with the removal; the
//! delivery-receipt race is closed by the recheck-then-delete ordering and
//! the store's replay already takes the job's own lock for its read.
//!
//! [`export_job`] copies a job directory in full (event log, projection,
//! artifacts, steer log, locks) into `output_dir/<job-id>/`, each file
//! fsynced, fail-closed on any symlink in the source tree, refusing to
//! overwrite an existing export target. Export reads only: no store
//! mutation, no locks, no deletion.
//!
//! Pure `std::fs` plus the store's own `list`/`replay`; no rsync, no
//! walkdir, no git invocation.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use xai_grok_config::croc_job_store::{CrocJobPaths, JobId, JobState, JobStore, JobStoreError};

use super::artifacts::{ArtifactKind, ArtifactStore};
use super::delivery::DELIVERY_REF_PREFIX;
use super::types::{is_terminal_state, now_ms, state_name};

/// The retention horizon [`storage_report`] measures `disposable_bytes` and
/// `retention_violations` against. `storage_report` has a fixed signature
/// (no policy parameter), so the report uses this documented default; the
/// explicit-policy entry point is [`plan_prune`].
pub const DEFAULT_RETENTION_DAYS: u64 = 90;

/// Milliseconds in one day, matching the job store's `recorded_at_ms` unit.
const MS_PER_DAY: u64 = 86_400_000;

// ---------------------------------------------------------------------------
// Report types
// ---------------------------------------------------------------------------

/// A full storage snapshot of a Croc data directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StorageReport {
    /// Recursive regular-file byte sum of the whole data directory (jobs,
    /// delivery worktrees, migration backups, marker, locks): the true Croc
    /// footprint. Symlinks anywhere in the tree fail the report closed.
    pub total_bytes: u64,
    pub job_count: usize,
    pub jobs: Vec<JobStorageInfo>,
    /// Every `refs/croc/<job-id>/commit` implied by a durable
    /// [`DeliveryReceipt`](super::delivery::DeliveryReceipt) — delivered Git
    /// objects, **never** disposable, never counted in `disposable_bytes`.
    /// Derived from receipts, never read from the user's repo.
    pub delivery_refs: Vec<String>,
    /// Recursive byte sum of the job directories prune would delete at
    /// [`DEFAULT_RETENTION_DAYS`]: safe to prune.
    pub disposable_bytes: u64,
    /// Data the retention policy cannot free, each entry a human-readable
    /// reason: delivered jobs past the horizon (their Git objects are never
    /// disposable), active jobs past the horizon, jobs whose logs do not
    /// replay (unclassified state), and non-job entries under `jobs/`.
    pub retention_violations: Vec<String>,
}

/// One job's storage footprint and prunability inputs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobStorageInfo {
    pub job_id: JobId,
    pub state: JobState,
    /// Recursive regular-file byte sum of the job's `artifacts/` tree.
    pub artifact_bytes: u64,
    /// Byte size of the authoritative `events.jsonl`.
    pub event_log_bytes: u64,
    /// True when the durable `git_receipt.json` artifact exists: CROC-060
    /// writes it only after `refs/croc/<job-id>/commit` is reachable from
    /// the user's repo, so receipt presence implies delivery. A delivered
    /// job is never prunable.
    pub has_delivery: bool,
    /// Floor of `(now - created_at_ms) / 1 day`, from the replayed log.
    pub age_days: u64,
}

/// The result of [`plan_prune`]: exactly the jobs the retention policy
/// selects, with their exact byte cost. `dry_run` never changes the plan.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrunePlan {
    pub jobs_to_prune: Vec<JobId>,
    /// Exact recursive byte sum of `jobs_to_prune`'s directories at plan
    /// time; an unchanged execution frees exactly this many bytes.
    pub bytes_to_free: u64,
    /// When true, [`execute_prune`] is a verified no-op. The flag marks the
    /// plan; it does not change how the plan is computed, so a dry-run plan
    /// is byte-identical to the real plan.
    pub dry_run: bool,
}

/// The outcome of [`execute_prune`]. `errors` carries every job that was
/// skipped because its preconditions changed since planning (or could not be
/// re-verified) — fail toward review, never delete what the plan did not
/// select.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PruneResult {
    pub pruned_jobs: Vec<JobId>,
    pub bytes_freed: u64,
    pub errors: Vec<String>,
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("io error at {path}: {source}", path = path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("refusing to follow symlink at {path}", path = path.display())]
    Symlink { path: PathBuf },
    #[error("path is not valid UTF-8: {path:?}")]
    NonUtf8Path { path: PathBuf },
    #[error("expected a directory at {path}", path = path.display())]
    NotADirectory { path: PathBuf },
    #[error("expected a regular file at {path}", path = path.display())]
    NotARegularFile { path: PathBuf },
    #[error("job not found: {job_id}")]
    JobNotFound { job_id: JobId },
    #[error(
        "export target already exists at {path}; refusing to overwrite",
        path = path.display()
    )]
    ExportTargetExists { path: PathBuf },
    /// The CROC-021 store rejected an operation (e.g. a job whose event log
    /// does not replay).
    #[error(transparent)]
    JobStore(#[from] JobStoreError),
}

// ---------------------------------------------------------------------------
// Fail-closed filesystem helpers (pure std::fs)
// ---------------------------------------------------------------------------

fn ensure_utf8(path: &Path) -> Result<(), StorageError> {
    if path.to_str().is_none() {
        return Err(StorageError::NonUtf8Path {
            path: path.to_path_buf(),
        });
    }
    Ok(())
}

fn ensure_not_symlink(path: &Path) -> Result<(), StorageError> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(StorageError::Symlink {
            path: path.to_path_buf(),
        }),
        _ => Ok(()),
    }
}

fn ensure_dir(path: &Path) -> Result<(), StorageError> {
    ensure_utf8(path)?;
    ensure_not_symlink(path)?;
    std::fs::create_dir_all(path).map_err(|source| StorageError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Recursive regular-file byte sum of `path`. A symlink anywhere in the
/// tree is a hard error (fail closed); a missing directory is zero bytes.
fn dir_bytes(path: &Path) -> Result<u64, StorageError> {
    ensure_utf8(path)?;
    ensure_not_symlink(path)?;
    let entries = match std::fs::read_dir(path) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(source) => {
            return Err(StorageError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    let mut total = 0u64;
    for entry in entries {
        let entry = entry.map_err(|source| StorageError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        let meta = std::fs::symlink_metadata(entry.path()).map_err(|source| StorageError::Io {
            path: entry.path(),
            source,
        })?;
        if meta.file_type().is_symlink() {
            return Err(StorageError::Symlink {
                path: entry.path(),
            });
        }
        if meta.is_file() {
            total += meta.len();
        } else if meta.is_dir() {
            total += dir_bytes(&entry.path())?;
        } else {
            // A fifo/socket/device inside Croc-owned state is unclassified;
            // fail closed instead of silently skipping its size.
            return Err(StorageError::NotARegularFile {
                path: entry.path(),
            });
        }
    }
    Ok(total)
}

/// Length of a file that may not exist. A symlink or non-regular file is a
/// hard error, mirroring the store's fail-closed posture.
fn optional_file_len(path: &Path) -> Result<u64, StorageError> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(StorageError::Symlink {
            path: path.to_path_buf(),
        }),
        Ok(meta) if !meta.is_file() => Err(StorageError::NotARegularFile {
            path: path.to_path_buf(),
        }),
        Ok(meta) => Ok(meta.len()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(0),
        Err(source) => Err(StorageError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// True when `path` exists as a regular file; a symlink or non-file is a
/// hard error, mirroring the store's posture.
fn regular_file_exists(path: &Path) -> Result<bool, StorageError> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(StorageError::Symlink {
            path: path.to_path_buf(),
        }),
        Ok(meta) if !meta.is_file() => Err(StorageError::NotARegularFile {
            path: path.to_path_buf(),
        }),
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(source) => Err(StorageError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

// ---------------------------------------------------------------------------
// Per-job accounting
// ---------------------------------------------------------------------------

/// Gathers one job's storage inputs from the store's own replay — never
/// from a side reading of `job.json`. A job whose log does not replay
/// surfaces as a [`StorageError::JobStore`] error; callers decide whether
/// that is a report violation (never a deletion).
fn job_info(
    paths: &CrocJobPaths,
    store: &JobStore,
    job_id: &JobId,
) -> Result<JobStorageInfo, StorageError> {
    let (_, materialized) = store.replay(job_id)?;
    let artifacts = ArtifactStore::new(paths.job_dir(job_id));
    let artifact_bytes = dir_bytes(&artifacts.artifacts_dir())?;
    let event_log_bytes = optional_file_len(&paths.events_file(job_id))?;
    let has_delivery = regular_file_exists(&artifacts.path_for(ArtifactKind::DeliveryReceipt))?;
    let age_days = now_ms().saturating_sub(materialized.created_at_ms) / MS_PER_DAY;
    Ok(JobStorageInfo {
        job_id: *job_id,
        state: materialized.state,
        artifact_bytes,
        event_log_bytes,
        has_delivery,
        age_days,
    })
}

/// Whether the retention policy selects a job: terminal, old enough, and
/// not delivered. Active jobs and delivered jobs are never prunable.
fn prunable(state: JobState, has_delivery: bool, age_days: u64, older_than_days: u64) -> bool {
    is_terminal_state(state) && !has_delivery && age_days >= older_than_days
}

fn delivery_ref(job_id: &JobId) -> String {
    format!("{DELIVERY_REF_PREFIX}/{job_id}/commit")
}

// ---------------------------------------------------------------------------
// Storage report
// ---------------------------------------------------------------------------

/// Snapshot of a data directory: the full footprint, per-job breakdowns,
/// delivery refs (never disposable), what prune at the default horizon would
/// free, and what the retention policy cannot free.
///
/// Fail-closed posture: IO hazards on the data directory itself are hard
/// errors; per-job problems (a log that does not replay, a symlinked
/// artifact) are report entries in `retention_violations` — unknown state
/// fails toward human review, never silent acceptance.
pub fn storage_report(paths: &CrocJobPaths) -> Result<StorageReport, StorageError> {
    ensure_utf8(paths.data_dir())?;
    ensure_not_symlink(paths.data_dir())?;

    let total_bytes = dir_bytes(paths.data_dir())?;
    let store = JobStore::new(paths.clone());

    let mut jobs: Vec<JobStorageInfo> = Vec::new();
    let mut delivery_refs: Vec<String> = Vec::new();
    let mut disposable_bytes: u64 = 0;
    let mut retention_violations: Vec<String> = Vec::new();

    for job_id in store.list()? {
        match job_info(paths, &store, &job_id) {
            Ok(info) => {
                let job_bytes = dir_bytes(&paths.job_dir(&job_id))?;
                if info.has_delivery {
                    delivery_refs.push(delivery_ref(&job_id));
                }
                if prunable(
                    info.state,
                    info.has_delivery,
                    info.age_days,
                    DEFAULT_RETENTION_DAYS,
                ) {
                    disposable_bytes += job_bytes;
                } else if info.age_days >= DEFAULT_RETENTION_DAYS {
                    // Past the horizon and not prunable: the retention policy
                    // cannot free this data — say why, out loud.
                    if info.has_delivery {
                        retention_violations.push(format!(
                            "job {job_id} is {age_days} days old (past the {DEFAULT_RETENTION_DAYS}-day horizon) but has delivery ref {}; delivered Git objects are never disposable",
                            delivery_ref(&job_id),
                            job_id = info.job_id,
                            age_days = info.age_days,
                        ));
                    } else {
                        retention_violations.push(format!(
                            "job {job_id} is {age_days} days old and still {state}; only terminal jobs are prunable",
                            job_id = info.job_id,
                            age_days = info.age_days,
                            state = state_name(info.state),
                        ));
                    }
                }
                jobs.push(info);
            }
            Err(StorageError::JobStore(JobStoreError::JobNotFound { .. })) => {
                // Deleted between `list` and `replay`; skip quietly.
            }
            Err(error) => {
                // Unclassified job state fails toward human review: it is
                // reported and never pruned.
                retention_violations.push(format!(
                    "job {job_id} could not be classified ({error}); not prunable, left for human review"
                ));
            }
        }
    }

    // Non-job entries under `jobs/` cannot be pruned either; surface them
    // the same way CROC-082's integrity checker does. A missing `jobs/`
    // directory is the classified empty state (already covered by the byte
    // scan above); any other read error is a hard error.
    let jobs_dir = paths.jobs_dir();
    match std::fs::read_dir(&jobs_dir) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry.map_err(|source| StorageError::Io {
                    path: jobs_dir.clone(),
                    source,
                })?;
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.parse::<JobId>().is_err() {
                    retention_violations.push(format!(
                        "{name} under {} is not a job id; not prunable, left for human review",
                        jobs_dir.display()
                    ));
                }
            }
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(source) => {
            return Err(StorageError::Io {
                path: jobs_dir,
                source,
            });
        }
    }

    Ok(StorageReport {
        total_bytes,
        job_count: jobs.len(),
        jobs,
        delivery_refs,
        disposable_bytes,
        retention_violations,
    })
}

// ---------------------------------------------------------------------------
// Prune
// ---------------------------------------------------------------------------

/// Plans a prune at the given retention horizon. `dry_run` never changes
/// the plan — a dry-run plan is byte-identical to the real plan, and
/// [`execute_prune`] on a dry-run plan is a verified no-op. Jobs whose logs
/// do not replay are never selected (see [`storage_report`] for the
/// human-review channel).
pub fn plan_prune(
    paths: &CrocJobPaths,
    older_than_days: u64,
    dry_run: bool,
) -> Result<PrunePlan, StorageError> {
    let store = JobStore::new(paths.clone());
    let mut jobs_to_prune: Vec<JobId> = Vec::new();
    let mut bytes_to_free: u64 = 0;
    for job_id in store.list()? {
        let Ok(info) = job_info(paths, &store, &job_id) else {
            continue;
        };
        if prunable(info.state, info.has_delivery, info.age_days, older_than_days) {
            bytes_to_free += dir_bytes(&paths.job_dir(&job_id))?;
            jobs_to_prune.push(job_id);
        }
    }
    Ok(PrunePlan {
        jobs_to_prune,
        bytes_to_free,
        dry_run,
    })
}

/// Executes a [`PrunePlan`]. A dry-run plan is a verified no-op. Otherwise
/// each job is re-verified through the store's own replay immediately before
/// deletion (state still terminal, receipt still absent, directory still
/// present); a job whose preconditions changed since planning is skipped and
/// recorded in `errors` — never delete what the plan did not select. An
/// unchanged execution frees exactly `plan.bytes_to_free` bytes.
///
/// No lock is held across the removal: only terminal jobs are selected, and
/// the store's transition table makes every append to a terminal log fail
/// loudly, so no concurrent append can interleave a successful write with
/// the deletion. The delivery-receipt race is closed by recheck-then-delete.
pub fn execute_prune(paths: &CrocJobPaths, plan: &PrunePlan) -> PruneResult {
    if plan.dry_run {
        return PruneResult {
            pruned_jobs: Vec::new(),
            bytes_freed: 0,
            errors: Vec::new(),
        };
    }

    let store = JobStore::new(paths.clone());
    let mut jobs: Vec<JobId> = plan.jobs_to_prune.clone();
    jobs.sort();
    jobs.dedup();

    let mut pruned_jobs: Vec<JobId> = Vec::new();
    let mut bytes_freed: u64 = 0;
    let mut errors: Vec<String> = Vec::new();

    for job_id in jobs {
        let job_bytes = match recheck_prunable(paths, &store, &job_id) {
            Ok(Some(bytes)) => bytes,
            Ok(None) => {
                errors.push(format!(
                    "job {job_id} changed state after planning (terminal/delivery/absence); skipped"
                ));
                continue;
            }
            Err(error) => {
                errors.push(format!("job {job_id} could not be re-verified: {error}; skipped"));
                continue;
            }
        };

        let job_dir = paths.job_dir(&job_id);
        match std::fs::remove_dir_all(&job_dir) {
            Ok(()) => {
                pruned_jobs.push(job_id);
                bytes_freed += job_bytes;
            }
            Err(error) => {
                errors.push(format!(
                    "job {job_id} could not be removed at {}: {error}; skipped",
                    job_dir.display()
                ));
            }
        }
    }

    PruneResult {
        pruned_jobs,
        bytes_freed,
        errors,
    }
}

/// Re-verifies a job immediately before deletion: directory present (not a
/// symlink), event log replays, state still terminal, and no delivery
/// receipt. Returns the job directory's exact byte sum when prunable.
fn recheck_prunable(
    paths: &CrocJobPaths,
    store: &JobStore,
    job_id: &JobId,
) -> Result<Option<u64>, StorageError> {
    let job_dir = paths.job_dir(job_id);
    match std::fs::symlink_metadata(&job_dir) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(StorageError::Symlink { path: job_dir });
        }
        Ok(meta) if !meta.is_dir() => {
            return Err(StorageError::NotADirectory { path: job_dir });
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(StorageError::Io {
                path: job_dir,
                source,
            });
        }
        Ok(_) => {}
    }
    let info = job_info(paths, store, job_id)?;
    if !prunable(info.state, info.has_delivery, info.age_days, 0) {
        return Ok(None);
    }
    Ok(Some(dir_bytes(&job_dir)?))
}

// ---------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------

/// Copies a job directory in full — `events.jsonl`, `job.json`,
/// `artifacts/`, `steers.jsonl`, `locks/` — into `output_dir/<job-id>/`,
/// each file fsynced, fail-closed on any symlink in the source tree, and
/// refusing to overwrite an existing export target. Export reads only: no
/// store mutation, no locks, no deletion. On failure mid-copy the partial
/// export is removed so a retry is not blocked.
pub fn export_job(
    paths: &CrocJobPaths,
    job_id: &JobId,
    output_dir: &Path,
) -> Result<(), StorageError> {
    let source = paths.job_dir(job_id);
    ensure_utf8(&source)?;
    match std::fs::symlink_metadata(&source) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(StorageError::Symlink { path: source });
        }
        Ok(meta) if !meta.is_dir() => {
            return Err(StorageError::NotADirectory { path: source });
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Err(StorageError::JobNotFound { job_id: *job_id });
        }
        Err(source_error) => {
            return Err(StorageError::Io {
                path: source,
                source: source_error,
            });
        }
        Ok(_) => {}
    }

    ensure_utf8(output_dir)?;
    ensure_not_symlink(output_dir)?;
    std::fs::create_dir_all(output_dir).map_err(|source| StorageError::Io {
        path: output_dir.to_path_buf(),
        source,
    })?;

    let target = output_dir.join(job_id.to_string());
    match std::fs::symlink_metadata(&target) {
        Ok(_) => {
            return Err(StorageError::ExportTargetExists {
                path: target,
            });
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(source) => {
            return Err(StorageError::Io {
                path: target.clone(),
                source,
            });
        }
    }

    let result = copy_tree(&source, &target);
    if result.is_err() {
        // Fail closed: never leave a half-written export that a retry would
        // refuse to overwrite.
        let _ = std::fs::remove_dir_all(&target);
    }
    result
}

/// Recursively copies one directory tree, file contents fsynced and source
/// permissions preserved. Any symlink encountered is a hard error.
fn copy_tree(src: &Path, dst: &Path) -> Result<(), StorageError> {
    let entries = std::fs::read_dir(src).map_err(|source| StorageError::Io {
        path: src.to_path_buf(),
        source,
    })?;
    for entry in entries {
        let entry = entry.map_err(|source| StorageError::Io {
            path: src.to_path_buf(),
            source,
        })?;
        let name = entry.file_name();
        let from = entry.path();
        let to = dst.join(&name);
        let meta = std::fs::symlink_metadata(&from).map_err(|source| StorageError::Io {
            path: from.clone(),
            source,
        })?;
        if meta.file_type().is_symlink() {
            return Err(StorageError::Symlink { path: from });
        }
        if meta.is_dir() {
            std::fs::create_dir_all(&to).map_err(|source| StorageError::Io {
                path: to.clone(),
                source,
            })?;
            copy_tree(&from, &to)?;
        } else if meta.is_file() {
            copy_fsync(&from, &to)?;
        } else {
            return Err(StorageError::NotARegularFile { path: from });
        }
    }
    Ok(())
}

/// Copies one file, fsyncing the copy before returning (the CROC-082 backup
/// pattern) and preserving the source permissions.
fn copy_fsync(src: &Path, dst: &Path) -> Result<(), StorageError> {
    ensure_not_symlink(src)?;
    let mut reader = std::fs::File::open(src).map_err(|source| StorageError::Io {
        path: src.to_path_buf(),
        source,
    })?;
    let mut writer = std::fs::File::create(dst).map_err(|source| StorageError::Io {
        path: dst.to_path_buf(),
        source,
    })?;
    std::io::copy(&mut reader, &mut writer).map_err(|source| StorageError::Io {
        path: src.to_path_buf(),
        source,
    })?;
    writer.sync_all().map_err(|source| StorageError::Io {
        path: dst.to_path_buf(),
        source,
    })?;
    let permissions = std::fs::metadata(src)
        .map_err(|source| StorageError::Io {
            path: src.to_path_buf(),
            source,
        })?
        .permissions();
    std::fs::set_permissions(dst, permissions).map_err(|source| StorageError::Io {
        path: dst.to_path_buf(),
        source,
    })
}
