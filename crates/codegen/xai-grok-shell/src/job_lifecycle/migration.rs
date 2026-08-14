//! CROC-082: state migrations and rollback markers.
//!
//! The operator surface for evolving Croc's durable state schemas: `croc
//! migrate inspect|apply`, per-migration backups with rollback markers,
//! deterministic integrity checks, and downgrade documentation.
//!
//! Layout (rooted at the job store's `<data_dir>`, see
//! [`xai_grok_config::croc_job_store`] for the store it migrates):
//! ```text
//! <data_dir>/schema_version.json         authoritative schema marker
//! <data_dir>/locks/migrate.lock          exclusive migration lock
//! <data_dir>/backups/<version>-<name>/   one backup dir per migration attempt
//!     schema_version.json                backed-up marker (pre-migration)
//!     job-<id>-events.jsonl              backed-up authoritative log
//!     job-<id>-job.json                  backed-up materialized projection
//!     migration.json                     rollback marker (the manifest)
//! ```
//!
//! A missing marker means the data directory is at [`INITIAL_SCHEMA_VERSION`]
//! (the store's current event schema). A marker version above the newest
//! version the registry can produce is a hard error everywhere: data written
//! by an incompatible (newer) croc is never touched.
//!
//! Every applied migration follows one crash-safe ordering, under the
//! exclusive migration lock:
//! 1. **Backup**: the marker plus each job's `events.jsonl` and `job.json`
//!    are copied flat into the backup directory, each file fsynced, with the
//!    job's own `locks/job.lock` held while its files are copied (a
//!    consistent per-job snapshot) and a cumulative byte budget enforced
//!    (fail closed). The `migration.json` manifest (rollback marker) is
//!    written with `applied: false` and fsynced.
//! 2. **Apply**: `migration.apply(ctx)` runs the transformation.
//! 3. **Marker**: `schema_version.json` is written temp + rename with fsync.
//! 4. The manifest is rewritten with `applied: true` (advisory; the marker
//!    is authoritative).
//!
//! A crash at any point leaves the marker at the last completed version and
//! the manifest at `applied: false`, so a re-run re-applies the same
//! migration from a fresh backup over the same deterministic directory —
//! every durable state transition is idempotent, bounded, and observable.
//! Pure `std::fs` only: no rsync, no walkdir, no filesystem recursion.
//!
//! The built-in [`MIGRATIONS`] registry is empty while the schema is at
//! version 1; the first real schema bump adds an entry there. All machinery
//! is exercised through explicit registries in tests, mirroring the
//! deterministic-input convention of [`super::setup_diagnostics`].

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use xai_grok_config::croc_job_store::{
    CrocJobPaths, JOB_EVENT_SCHEMA_VERSION, JobId, JobStore, JobStoreError,
};

use super::types::now_ms;

/// The version every croc build understands without any migration: the job
/// store's current event schema (CROC-021). A data directory without a
/// [`SchemaMarker`] is assumed to be at this version.
pub const INITIAL_SCHEMA_VERSION: u32 = JOB_EVENT_SCHEMA_VERSION;

/// File name of the authoritative schema marker inside the data directory.
pub const SCHEMA_MARKER_FILE: &str = "schema_version.json";

/// Directory under the data directory holding one backup directory per
/// migration attempt.
pub const BACKUPS_DIR: &str = "backups";

/// The migration lock path, relative to the data directory.
pub const MIGRATION_LOCK_REL: &str = "locks/migrate.lock";

/// Default cumulative backup budget per migration application; exceeding it
/// fails closed before the next file is copied.
pub const MAX_BACKUP_TOTAL_BYTES: u64 = 256 * 1024 * 1024;

/// Default migration lock acquisition attempts (bounded retry, mirroring the
/// job store's lock policy).
pub const MIGRATION_LOCK_ATTEMPTS: u32 = 50;

/// Default delay between migration lock retries.
pub const MIGRATION_LOCK_DELAY_MS: u64 = 100;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum MigrationError {
    #[error("io error at {path}: {source}", path = path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(
        "timed out acquiring the migration lock at {path} after {attempts} attempts",
        path = path.display()
    )]
    LockTimeout { path: PathBuf, attempts: u32 },
    #[error("refusing to follow symlink at {path}", path = path.display())]
    Symlink { path: PathBuf },
    #[error("path is not valid UTF-8: {path:?}")]
    NonUtf8Path { path: PathBuf },
    #[error("expected a regular file at {path}", path = path.display())]
    NotARegularFile { path: PathBuf },
    #[error(
        "schema marker at {path} is corrupt: {error}",
        path = path.display()
    )]
    CorruptMarker { path: PathBuf, error: String },
    #[error(
        "schema version {found} is outside the supported range 1..={supported_max}; data was written by an incompatible croc"
    )]
    UnsupportedMarkerVersion { found: u32, supported_max: u32 },
    #[error(
        "migration registry is not sequential: expected version {expected} after {previous}, found {found}"
    )]
    NonSequentialMigrations {
        expected: u32,
        previous: u32,
        found: u32,
    },
    #[error(
        "backup would exceed the {limit} byte budget ({bytes} bytes already copied); failing closed"
    )]
    BackupBudgetExceeded { bytes: u64, limit: u64 },
    #[error("migration {version} ({name}) failed: {error}")]
    ApplyFailed {
        version: u32,
        name: String,
        error: String,
    },
    #[error(
        "post-migration integrity verification found {issues} issue(s); the state requires human review"
    )]
    IntegrityIssues { issues: usize },
    #[error("serialization error: {0}")]
    Serialize(String),
    /// The underlying CROC-021 job store rejected an operation (e.g. data
    /// directory resolution).
    #[error(transparent)]
    DataDir(#[from] JobStoreError),
}

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

/// The authoritative schema version of a data directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SchemaMarker {
    pub schema_version: u32,
    pub updated_at_ms: u64,
}

/// One backed-up file inside a migration's backup directory. `name` is the
/// flat file name on disk; `restore_to` is the data-directory-relative path
/// a downgrade restores it over (the exact mapping the rollback instructions
/// in [`MigrationRecord::downgrade`] refer to).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BackupFile {
    pub name: String,
    pub restore_to: String,
}

/// The rollback marker (`migration.json`) of one migration attempt.
///
/// Advisory documentation: [`SchemaMarker`] is the authority. `applied`
/// marks the crash window between the apply step and the marker write, so
/// an operator can tell a half-finished migration from a completed one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MigrationRecord {
    pub version: u32,
    pub name: String,
    pub from_version: u32,
    pub to_version: u32,
    pub applied_at_ms: u64,
    /// False until the schema marker write completed.
    pub applied: bool,
    pub files: Vec<BackupFile>,
    pub bytes: u64,
    pub downgrade: String,
}

/// The context a migration's `apply` runs with: the data directory, the
/// directory its backup was written to, and the version span.
#[derive(Debug)]
pub struct MigrationContext<'a> {
    pub data: &'a CrocJobPaths,
    pub backup_dir: &'a Path,
    pub from_version: u32,
    pub to_version: u32,
}

impl MigrationContext<'_> {
    /// A store over the same data directory, for transformations that must
    /// go through the job store's own locking, validation, and recovery.
    pub fn store(&self) -> JobStore {
        JobStore::new(self.data.clone())
    }
}

/// One step in the migration registry: `apply` moves the data directory
/// from `version - 1` to `version`.
///
/// `apply` must be idempotent: a crash after a successful apply but before
/// the marker write makes the framework re-run the whole migration from a
/// fresh backup. It runs under the exclusive migration lock, after the
/// backup, before the marker write.
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    pub version: u32,
    pub name: &'static str,
    pub summary: &'static str,
    pub apply: fn(&MigrationContext<'_>) -> Result<(), MigrationError>,
}

/// One migration the data directory is behind on, as reported by
/// [`inspect_migrations`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PendingMigration {
    pub version: u32,
    pub name: String,
    pub summary: String,
    pub from_version: u32,
    pub to_version: u32,
}

/// The full `croc migrate inspect` result: where the data directory is,
/// where the registry can take it, and how healthy the state is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MigrationPlan {
    pub current_version: u32,
    pub marker: Option<SchemaMarker>,
    pub target_version: u32,
    pub pending: Vec<PendingMigration>,
    pub backup_required: bool,
    pub integrity: IntegrityReport,
}

/// One migration applied by [`apply_migrations`], with its backup directory
/// and rollback marker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppliedMigration {
    pub version: u32,
    pub name: String,
    pub backup_dir: PathBuf,
    pub record: MigrationRecord,
}

/// The full `croc migrate apply` result: the version span, every applied
/// migration with its rollback marker, and the post-apply integrity report.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MigrationResult {
    pub from_version: u32,
    pub to_version: u32,
    pub applied: Vec<AppliedMigration>,
    pub backup_dir: Option<PathBuf>,
    pub integrity: IntegrityReport,
}

/// What one integrity issue is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IntegrityIssueKind {
    /// The marker names a version no known registry can produce.
    UnsupportedMarkerVersion,
    /// The marker file is unreadable or does not parse.
    CorruptMarker,
    /// An entry under `jobs/` that is not a job id.
    NonJobDirectory,
    /// The job's event log does not replay (corruption, gaps, invalid
    /// transitions, unsupported event versions, symlinks).
    UnreadableEventLog,
    /// The job has no `job.json` projection (rebuildable from the log).
    MissingProjection,
    /// `job.json` exists but cannot be read or parsed.
    UnreadableProjection,
    /// `job.json` does not match the replayed event log (stale or foreign).
    StaleProjection,
}

/// One integrity problem. `job_id` is `None` for data-dir-level issues.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntegrityIssue {
    pub job_id: Option<String>,
    pub kind: IntegrityIssueKind,
    pub detail: String,
}

/// The result of [`verify_integrity`]: `ok` is true only when the marker is
/// valid and no issue was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IntegrityReport {
    pub marker_ok: bool,
    pub marker_detail: String,
    pub jobs_checked: usize,
    pub issues: Vec<IntegrityIssue>,
    pub ok: bool,
}

/// Deterministic budget and lock policy for [`apply_migrations_with`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrationSettings {
    pub backup_budget_bytes: u64,
    pub lock_attempts: u32,
    pub lock_delay: Duration,
}

impl Default for MigrationSettings {
    fn default() -> Self {
        Self {
            backup_budget_bytes: MAX_BACKUP_TOTAL_BYTES,
            lock_attempts: MIGRATION_LOCK_ATTEMPTS,
            lock_delay: Duration::from_millis(MIGRATION_LOCK_DELAY_MS),
        }
    }
}

// ---------------------------------------------------------------------------
// Registry
// ---------------------------------------------------------------------------

/// The built-in migration registry. Empty while the job store schema is at
/// [`INITIAL_SCHEMA_VERSION`]: the first real schema bump adds its
/// `Migration` here. CROC-082 delivers the machinery, not a migration.
pub const MIGRATIONS: &[Migration] = &[];

/// Validates that the registry is sequential: versions strictly increasing
/// by one, starting at [`INITIAL_SCHEMA_VERSION`] + 1. A gap or duplicate
/// would break the one-step-at-a-time rollback scheme.
pub fn validate_migration_registry(migrations: &[Migration]) -> Result<(), MigrationError> {
    let mut previous = INITIAL_SCHEMA_VERSION;
    for migration in migrations {
        let expected = previous + 1;
        if migration.version != expected {
            return Err(MigrationError::NonSequentialMigrations {
                expected,
                previous,
                found: migration.version,
            });
        }
        previous = migration.version;
    }
    Ok(())
}

/// The highest version a registry can land on: its last migration, or
/// [`INITIAL_SCHEMA_VERSION`] when the registry is empty.
pub fn registry_target_version(migrations: &[Migration]) -> u32 {
    migrations
        .iter()
        .map(|migration| migration.version)
        .max()
        .unwrap_or(INITIAL_SCHEMA_VERSION)
}

// ---------------------------------------------------------------------------
// Schema marker
// ---------------------------------------------------------------------------

fn marker_path(data: &CrocJobPaths) -> PathBuf {
    data.data_dir().join(SCHEMA_MARKER_FILE)
}

/// Reads the authoritative schema version of a data directory. A missing
/// marker is [`INITIAL_SCHEMA_VERSION`]; a version outside
/// `1..=supported_max` is a hard error (`UnsupportedMarkerVersion`) — data
/// written by an incompatible croc is never assumed compatible.
pub fn current_schema_version(
    data: &CrocJobPaths,
    supported_max: u32,
) -> Result<(u32, Option<SchemaMarker>), MigrationError> {
    let path = marker_path(data);
    ensure_utf8(&path)?;
    ensure_not_symlink(&path)?;
    let Some(text) = read_optional_plain(&path)? else {
        return Ok((INITIAL_SCHEMA_VERSION, None));
    };
    let marker: SchemaMarker =
        serde_json::from_str(&text).map_err(|error| MigrationError::CorruptMarker {
            path: path.clone(),
            error: error.to_string(),
        })?;
    if marker.schema_version < INITIAL_SCHEMA_VERSION || marker.schema_version > supported_max {
        return Err(MigrationError::UnsupportedMarkerVersion {
            found: marker.schema_version,
            supported_max,
        });
    }
    Ok((marker.schema_version, Some(marker)))
}

/// Writes the marker durably: temp + rename with fsync, so a torn marker
/// can never claim a version the data directory has not reached. Only the
/// migration lock holder writes the marker.
fn write_marker_sync(data: &CrocJobPaths, version: u32) -> Result<SchemaMarker, MigrationError> {
    let path = marker_path(data);
    ensure_utf8(&path)?;
    ensure_not_symlink(&path)?;
    let marker = SchemaMarker {
        schema_version: version,
        updated_at_ms: now_ms(),
    };
    let mut json = serde_json::to_string_pretty(&marker)
        .map_err(|error| MigrationError::Serialize(error.to_string()))?;
    json.push('\n');
    write_file_sync(&path, json.as_bytes())?;
    Ok(marker)
}

// ---------------------------------------------------------------------------
// Filesystem helpers (pure std::fs; no recursion anywhere)
// ---------------------------------------------------------------------------

fn ensure_utf8(path: &Path) -> Result<(), MigrationError> {
    if path.to_str().is_none() {
        return Err(MigrationError::NonUtf8Path {
            path: path.to_path_buf(),
        });
    }
    Ok(())
}

fn ensure_not_symlink(path: &Path) -> Result<(), MigrationError> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(MigrationError::Symlink {
            path: path.to_path_buf(),
        }),
        _ => Ok(()),
    }
}

fn ensure_dir(path: &Path) -> Result<(), MigrationError> {
    ensure_utf8(path)?;
    ensure_not_symlink(path)?;
    std::fs::create_dir_all(path).map_err(|source| MigrationError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Reads a file that may not exist. A symlink or non-regular file is a hard
/// error, mirroring the job store's fail-closed posture.
fn read_optional_plain(path: &Path) -> Result<Option<String>, MigrationError> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(MigrationError::Symlink {
            path: path.to_path_buf(),
        }),
        Ok(meta) if !meta.is_file() => Err(MigrationError::NotARegularFile {
            path: path.to_path_buf(),
        }),
        Ok(_) => Ok(Some(std::fs::read_to_string(path).map_err(|source| {
            MigrationError::Io {
                path: path.to_path_buf(),
                source,
            }
        })?)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(MigrationError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// True when `path` exists as a regular file (a symlink or non-file is a
/// hard error, mirroring the store's posture).
fn file_exists_regular(path: &Path) -> Result<bool, MigrationError> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(MigrationError::Symlink {
            path: path.to_path_buf(),
        }),
        Ok(meta) if !meta.is_file() => Err(MigrationError::NotARegularFile {
            path: path.to_path_buf(),
        }),
        Ok(_) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(source) => Err(MigrationError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Copies one file and fsyncs the copy before returning: the backup must be
/// durable before the apply step runs.
fn copy_fsync(src: &Path, dst: &Path) -> Result<(), MigrationError> {
    ensure_not_symlink(src)?;
    let mut reader = std::fs::File::open(src).map_err(|source| MigrationError::Io {
        path: src.to_path_buf(),
        source,
    })?;
    let mut writer = std::fs::File::create(dst).map_err(|source| MigrationError::Io {
        path: dst.to_path_buf(),
        source,
    })?;
    std::io::copy(&mut reader, &mut writer).map_err(|source| MigrationError::Io {
        path: dst.to_path_buf(),
        source,
    })?;
    writer.sync_all().map_err(|source| MigrationError::Io {
        path: dst.to_path_buf(),
        source,
    })
}

/// Copies one file into a backup directory, enforcing the cumulative byte
/// budget before the copy and recording the flat name plus the
/// data-relative restore path in the manifest list.
fn copy_budgeted(
    src: &Path,
    backup_name: &str,
    restore_to: &str,
    backup_dir: &Path,
    budget: u64,
    files: &mut Vec<BackupFile>,
    bytes: &mut u64,
) -> Result<(), MigrationError> {
    let len = std::fs::metadata(src)
        .map_err(|source| MigrationError::Io {
            path: src.to_path_buf(),
            source,
        })?
        .len();
    if bytes.saturating_add(len) > budget {
        return Err(MigrationError::BackupBudgetExceeded {
            bytes: *bytes,
            limit: budget,
        });
    }
    copy_fsync(src, &backup_dir.join(backup_name))?;
    *bytes += len;
    files.push(BackupFile {
        name: backup_name.to_string(),
        restore_to: restore_to.to_string(),
    });
    Ok(())
}

/// Best-effort directory fsync (unix): makes a rename durable. Windows
/// cannot fsync a directory handle; the file fsyncs still order writes.
#[cfg(unix)]
fn fsync_dir(dir: &Path) {
    if let Ok(file) = std::fs::File::open(dir) {
        let _ = file.sync_all();
    }
}

#[cfg(not(unix))]
fn fsync_dir(_dir: &Path) {}

/// Atomic durable write: temp + rename + fsync, so readers see the old or
/// the new file, never a torn one.
fn write_file_sync(final_path: &Path, contents: &[u8]) -> Result<(), MigrationError> {
    let dir = final_path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let name = final_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    let tmp = dir.join(format!("{name}.{}.tmp", std::process::id()));
    let result = (|| -> Result<(), MigrationError> {
        let mut file = std::fs::File::create(&tmp).map_err(|source| MigrationError::Io {
            path: tmp.clone(),
            source,
        })?;
        file.write_all(contents)
            .map_err(|source| MigrationError::Io {
                path: tmp.clone(),
                source,
            })?;
        file.sync_all().map_err(|source| MigrationError::Io {
            path: tmp.clone(),
            source,
        })?;
        std::fs::rename(&tmp, final_path).map_err(|source| MigrationError::Io {
            path: final_path.to_path_buf(),
            source,
        })?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    fsync_dir(&dir);
    result
}

// ---------------------------------------------------------------------------
// Locking
// ---------------------------------------------------------------------------

struct MigrationLockGuard {
    file: std::fs::File,
}

impl Drop for MigrationLockGuard {
    fn drop(&mut self) {
        // Best-effort unlock; the OS also releases the flock when `file`
        // closes at the end of this drop.
        let _ = fs2::FileExt::unlock(&self.file);
    }
}

/// Acquires an exclusive advisory lock with the store's bounded-retry
/// policy. Used for the data-dir migration lock and for each job's own lock
/// while its backup files are copied.
fn acquire_lock(
    path: &Path,
    attempts: u32,
    delay: Duration,
) -> Result<MigrationLockGuard, MigrationError> {
    if let Some(parent) = path.parent() {
        ensure_dir(parent)?;
    }
    ensure_not_symlink(path)?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|source| MigrationError::Io {
            path: path.to_path_buf(),
            source,
        })?;

    let attempts = attempts.max(1);
    let contended = fs2::lock_contended_error().raw_os_error();
    for attempt in 0..attempts {
        match fs2::FileExt::try_lock_exclusive(&file) {
            Ok(()) => return Ok(MigrationLockGuard { file }),
            Err(error) => {
                if error.raw_os_error() != contended {
                    return Err(MigrationError::Io {
                        path: path.to_path_buf(),
                        source: error,
                    });
                }
                if attempt + 1 == attempts {
                    return Err(MigrationError::LockTimeout {
                        path: path.to_path_buf(),
                        attempts,
                    });
                }
                std::thread::sleep(delay);
            }
        }
    }
    unreachable!("loop always returns before exhausting `attempts` iterations")
}

// ---------------------------------------------------------------------------
// Backup
// ---------------------------------------------------------------------------

fn backups_dir(data: &CrocJobPaths) -> PathBuf {
    data.data_dir().join(BACKUPS_DIR)
}

/// Takes the flat, budget-bounded backup of one migration: the schema
/// marker plus every job's `events.jsonl` and `job.json`, each copy fsynced
/// and each job's own lock held while its files are copied, then the
/// `migration.json` rollback marker written with `applied: false` and
/// fsynced.
fn take_backup(
    data: &CrocJobPaths,
    migration: &Migration,
    from_version: u32,
    backup_dir: &Path,
    settings: &MigrationSettings,
) -> Result<MigrationRecord, MigrationError> {
    ensure_dir(data.data_dir())?;
    ensure_dir(&backups_dir(data))?;
    ensure_not_symlink(backup_dir)?;
    std::fs::create_dir_all(backup_dir).map_err(|source| MigrationError::Io {
        path: backup_dir.to_path_buf(),
        source,
    })?;

    let mut files: Vec<BackupFile> = Vec::new();
    let mut bytes = 0u64;

    // The schema marker (absent on a data directory that never migrated).
    let marker = marker_path(data);
    if file_exists_regular(&marker)? {
        copy_budgeted(
            &marker,
            SCHEMA_MARKER_FILE,
            SCHEMA_MARKER_FILE,
            backup_dir,
            settings.backup_budget_bytes,
            &mut files,
            &mut bytes,
        )?;
    }

    // Each job's authoritative log and materialized projection. The job's
    // own lock is held so the snapshot is consistent with the store's
    // read → validate → append transaction.
    let store = JobStore::new(data.clone());
    for job_id in store.list()? {
        let _guard = acquire_lock(
            &data.lock_file(&job_id),
            settings.lock_attempts,
            settings.lock_delay,
        )?;
        let events = data.events_file(&job_id);
        if file_exists_regular(&events)? {
            copy_budgeted(
                &events,
                &format!("job-{job_id}-events.jsonl"),
                &format!("jobs/{job_id}/events.jsonl"),
                backup_dir,
                settings.backup_budget_bytes,
                &mut files,
                &mut bytes,
            )?;
        }
        let state = data.state_file(&job_id);
        if file_exists_regular(&state)? {
            copy_budgeted(
                &state,
                &format!("job-{job_id}-job.json"),
                &format!("jobs/{job_id}/job.json"),
                backup_dir,
                settings.backup_budget_bytes,
                &mut files,
                &mut bytes,
            )?;
        }
    }

    let downgrade = format!(
        "Stop all croc processes. Restore each listed file (name → restore_to) from \
         this backup directory over the same relative path in the data directory; \
         schema_version.json is restored at version {from_version}. Then run `croc \
         migrate inspect` and confirm the data directory reports version {from_version} \
         with no pending migrations and a clean integrity report."
    );
    let record = MigrationRecord {
        version: migration.version,
        name: migration.name.to_string(),
        from_version,
        to_version: migration.version,
        applied_at_ms: now_ms(),
        applied: false,
        files,
        bytes,
        downgrade,
    };
    write_manifest(backup_dir, &record)?;
    Ok(record)
}

fn manifest_path(backup_dir: &Path) -> PathBuf {
    backup_dir.join("migration.json")
}

/// Writes (or rewrites) the rollback marker durably.
fn write_manifest(backup_dir: &Path, record: &MigrationRecord) -> Result<(), MigrationError> {
    let mut json = serde_json::to_string_pretty(record)
        .map_err(|error| MigrationError::Serialize(error.to_string()))?;
    json.push('\n');
    write_file_sync(&manifest_path(backup_dir), json.as_bytes())
}

// ---------------------------------------------------------------------------
// Integrity
// ---------------------------------------------------------------------------

/// Verifies the integrity of a data directory:
/// - the schema marker parses and is within `1..=supported_max`; a *future*
///   marker version is an issue (data written by a newer croc must never be
///   touched). A missing marker is the classified initial state — the job
///   replay below proves every log is at `JOB_EVENT_SCHEMA_VERSION`, so it
///   is documented in `marker_detail`, never an issue;
/// - every job's event log replays through the store's own `replay`
///   (inheriting sequence-gap, transition, schema-version, and symlink
///   checks);
/// - every `job.json` matches the replayed materialization byte for byte
///   (the same criterion the store's stale-projection republish uses);
/// - entries under `jobs/` that are not job ids are reported.
///
/// Read-only apart from the store's own torn-tail recovery during replay
/// (the store's defined behavior on any operation). IO hazards on the data
/// directory itself are hard errors; per-file problems are report issues.
pub fn verify_integrity(
    data: &CrocJobPaths,
    supported_max: u32,
) -> Result<IntegrityReport, MigrationError> {
    ensure_utf8(data.data_dir())?;
    ensure_not_symlink(data.data_dir())?;
    let jobs_dir = data.jobs_dir();
    ensure_not_symlink(&jobs_dir)?;

    let mut issues: Vec<IntegrityIssue> = Vec::new();
    let mut marker_ok = true;
    let mut marker_detail = String::new();

    let has_jobs = match std::fs::read_dir(&jobs_dir) {
        Ok(mut entries) => entries.next().is_some(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => false,
        Err(_) => false, // surfaced as a hard error by the enumeration below
    };

    // Marker check.
    let marker = marker_path(data);
    match read_optional_plain(&marker) {
        Ok(None) => {
            // A missing marker is the classified initial state (DEC-1): the
            // job replay below proves every log is at the initial version,
            // so it is documented, never an issue. The marker is written by
            // the first migration.
            if has_jobs {
                marker_detail = format!(
                    "no schema marker; jobs replay at the initial version {INITIAL_SCHEMA_VERSION} (the marker is written by the first migration)"
                );
            } else {
                marker_detail = format!(
                    "no schema marker and no jobs; fresh data directory assumed at version {INITIAL_SCHEMA_VERSION}"
                );
            }
        }
        Ok(Some(text)) => match serde_json::from_str::<SchemaMarker>(&text) {
            Ok(found)
                if found.schema_version < INITIAL_SCHEMA_VERSION
                    || found.schema_version > supported_max =>
            {
                issues.push(IntegrityIssue {
                    job_id: None,
                    kind: IntegrityIssueKind::UnsupportedMarkerVersion,
                    detail: format!(
                        "schema version {} is outside the supported range 1..={supported_max}; data was written by an incompatible croc",
                        found.schema_version
                    ),
                });
                marker_ok = false;
            }
            Ok(found) => {
                marker_detail = format!("schema marker at version {}", found.schema_version);
            }
            Err(error) => {
                issues.push(IntegrityIssue {
                    job_id: None,
                    kind: IntegrityIssueKind::CorruptMarker,
                    detail: format!(
                        "{} does not parse as a schema marker: {error}",
                        marker.display()
                    ),
                });
                marker_ok = false;
            }
        },
        Err(error) => {
            issues.push(IntegrityIssue {
                job_id: None,
                kind: IntegrityIssueKind::CorruptMarker,
                detail: error.to_string(),
            });
            marker_ok = false;
        }
    }

    // Job checks.
    let entries = match std::fs::read_dir(&jobs_dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let ok = issues.is_empty() && marker_ok;
            return Ok(IntegrityReport {
                marker_ok,
                marker_detail,
                jobs_checked: 0,
                issues,
                ok,
            });
        }
        Err(source) => {
            return Err(MigrationError::Io {
                path: jobs_dir,
                source,
            });
        }
    };
    let mut jobs_checked = 0usize;
    for entry in entries {
        let entry = entry.map_err(|source| MigrationError::Io {
            path: jobs_dir.clone(),
            source,
        })?;
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        let Ok(job_id) = name.parse::<JobId>() else {
            issues.push(IntegrityIssue {
                job_id: None,
                kind: IntegrityIssueKind::NonJobDirectory,
                detail: format!(
                    "{name} under {} is not a job id; left for human review",
                    jobs_dir.display()
                ),
            });
            continue;
        };
        jobs_checked += 1;
        check_job_integrity(job_id, &path, data, &mut issues);
    }

    let ok = issues.is_empty() && marker_ok;
    Ok(IntegrityReport {
        marker_ok,
        marker_detail,
        jobs_checked,
        issues,
        ok,
    })
}

/// Checks one job: the directory shape, the event-log replay, and the
/// byte-identity of the materialized projection.
fn check_job_integrity(
    job_id: JobId,
    path: &Path,
    data: &CrocJobPaths,
    issues: &mut Vec<IntegrityIssue>,
) {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            issues.push(IntegrityIssue {
                job_id: Some(job_id.to_string()),
                kind: IntegrityIssueKind::UnreadableEventLog,
                detail: format!("job directory {} is a symlink; rejected", path.display()),
            });
            return;
        }
        Ok(meta) if !meta.is_dir() => {
            issues.push(IntegrityIssue {
                job_id: Some(job_id.to_string()),
                kind: IntegrityIssueKind::UnreadableEventLog,
                detail: format!("job path {} is not a directory", path.display()),
            });
            return;
        }
        Err(error) => {
            issues.push(IntegrityIssue {
                job_id: Some(job_id.to_string()),
                kind: IntegrityIssueKind::UnreadableEventLog,
                detail: format!("could not inspect {}: {error}", path.display()),
            });
            return;
        }
        Ok(_) => {}
    }

    let store = JobStore::new(data.clone());
    let materialized = match store.replay(&job_id) {
        Ok((_, materialized)) => materialized,
        Err(error) => {
            issues.push(IntegrityIssue {
                job_id: Some(job_id.to_string()),
                kind: IntegrityIssueKind::UnreadableEventLog,
                detail: format!("event log does not replay: {error}"),
            });
            return;
        }
    };

    let state_path = data.state_file(&job_id);
    let Some(text) = (match read_optional_plain(&state_path) {
        Ok(optional) => optional,
        Err(error) => {
            issues.push(IntegrityIssue {
                job_id: Some(job_id.to_string()),
                kind: IntegrityIssueKind::UnreadableProjection,
                detail: error.to_string(),
            });
            return;
        }
    }) else {
        issues.push(IntegrityIssue {
            job_id: Some(job_id.to_string()),
            kind: IntegrityIssueKind::MissingProjection,
            detail: format!(
                "{} is absent; rebuildable from the event log via the store's load",
                state_path.display()
            ),
        });
        return;
    };

    // Byte-identity with the replayed materialization: struct fields render
    // in declaration order, so this is the same staleness criterion the
    // store's `load` republish uses, and it also catches foreign fields.
    let expected = match serde_json::to_string_pretty(&materialized) {
        Ok(json) => format!("{json}\n"),
        Err(error) => {
            issues.push(IntegrityIssue {
                job_id: Some(job_id.to_string()),
                kind: IntegrityIssueKind::UnreadableProjection,
                detail: format!("could not render the replayed state: {error}"),
            });
            return;
        }
    };
    if text != expected {
        issues.push(IntegrityIssue {
            job_id: Some(job_id.to_string()),
            kind: IntegrityIssueKind::StaleProjection,
            detail: format!(
                "{} does not match the replayed event log (a stale or foreign materialization)",
                state_path.display()
            ),
        });
    }
}

// ---------------------------------------------------------------------------
// Inspect and apply
// ---------------------------------------------------------------------------

/// Inspects a data directory against a migration registry: current and
/// target schema versions, pending migrations, whether a backup is
/// required, and a full integrity report.
pub fn inspect_migrations(
    data: &CrocJobPaths,
    migrations: &[Migration],
) -> Result<MigrationPlan, MigrationError> {
    validate_migration_registry(migrations)?;
    let supported_max = registry_target_version(migrations);
    let (current_version, marker) = current_schema_version(data, supported_max)?;
    let pending: Vec<PendingMigration> = migrations
        .iter()
        .filter(|migration| migration.version > current_version)
        .map(|migration| PendingMigration {
            version: migration.version,
            name: migration.name.to_string(),
            summary: migration.summary.to_string(),
            from_version: migration.version - 1,
            to_version: migration.version,
        })
        .collect();
    let target_version = pending
        .last()
        .map(|pending| pending.to_version)
        .unwrap_or(current_version);
    let backup_required = !pending.is_empty();
    let integrity = verify_integrity(data, supported_max)?;
    Ok(MigrationPlan {
        current_version,
        marker,
        target_version,
        pending,
        backup_required,
        integrity,
    })
}

/// Applies every pending migration with the default budget and lock policy.
pub fn apply_migrations(
    data: &CrocJobPaths,
    migrations: &[Migration],
) -> Result<MigrationResult, MigrationError> {
    apply_migrations_with(data, migrations, &MigrationSettings::default())
}

/// Applies every pending migration with an explicit budget and lock policy
/// (deterministic for tests and embedders).
///
/// Fast path: with nothing pending the data directory is verified and
/// reported without taking the lock. Otherwise the exclusive migration lock
/// is acquired and the version re-read under it, so a concurrent migrator
/// that finished in between is respected. Each migration runs
/// backup → apply → marker (see the module docs for the crash ordering);
/// the whole run fails closed when the post-apply integrity check finds
/// issues.
pub fn apply_migrations_with(
    data: &CrocJobPaths,
    migrations: &[Migration],
    settings: &MigrationSettings,
) -> Result<MigrationResult, MigrationError> {
    validate_migration_registry(migrations)?;
    let supported_max = registry_target_version(migrations);
    let (precheck_version, _) = current_schema_version(data, supported_max)?;
    if !migrations
        .iter()
        .any(|migration| migration.version > precheck_version)
    {
        let integrity = verify_integrity(data, supported_max)?;
        if !integrity.ok {
            return Err(MigrationError::IntegrityIssues {
                issues: integrity.issues.len(),
            });
        }
        return Ok(MigrationResult {
            from_version: precheck_version,
            to_version: precheck_version,
            applied: Vec::new(),
            backup_dir: None,
            integrity,
        });
    }

    let _guard = acquire_lock(
        &data.data_dir().join(MIGRATION_LOCK_REL),
        settings.lock_attempts,
        settings.lock_delay,
    )?;
    // Re-read under the lock: a concurrent migrator may have finished
    // between the fast check and the lock acquisition.
    let (from_version, _) = current_schema_version(data, supported_max)?;
    let pending: Vec<&Migration> = migrations
        .iter()
        .filter(|migration| migration.version > from_version)
        .collect();

    let mut version = from_version;
    let mut applied: Vec<AppliedMigration> = Vec::new();
    let mut last_backup: Option<PathBuf> = None;
    for migration in pending {
        let backup_dir =
            backups_dir(data).join(format!("{}-{}", migration.version, migration.name));
        let mut record = take_backup(data, migration, version, &backup_dir, settings)?;
        let context = MigrationContext {
            data,
            backup_dir: &backup_dir,
            from_version: version,
            to_version: migration.version,
        };
        (migration.apply)(&context).map_err(|error| MigrationError::ApplyFailed {
            version: migration.version,
            name: migration.name.to_string(),
            error: error.to_string(),
        })?;
        write_marker_sync(data, migration.version)?;
        record.applied = true;
        if let Err(error) = write_manifest(&backup_dir, &record) {
            // The schema marker is authoritative; a stale `applied: false`
            // manifest is documentation drift, not state corruption.
            tracing::warn!(
                backup = %backup_dir.display(),
                %error,
                "rollback marker could not be marked applied; the schema marker remains authoritative"
            );
        }
        version = migration.version;
        last_backup = Some(backup_dir.clone());
        applied.push(AppliedMigration {
            version: migration.version,
            name: migration.name.to_string(),
            backup_dir,
            record,
        });
    }

    let integrity = verify_integrity(data, supported_max)?;
    if !integrity.ok {
        return Err(MigrationError::IntegrityIssues {
            issues: integrity.issues.len(),
        });
    }
    Ok(MigrationResult {
        from_version,
        to_version: version,
        applied,
        backup_dir: last_backup,
        integrity,
    })
}
