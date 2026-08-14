//! Croc's event-sourced job store.
//!
//! A job owns an append-only `events.jsonl` log (authoritative) and a
//! materialized `job.json` projection (a rebuildable cache). Every mutation
//! goes through a read → validate → append → publish transaction guarded by
//! an `fs2` exclusive advisory lock on `locks/job.lock`.
//!
//! On-disk layout, rooted at [`CrocJobPaths::data_dir`]:
//! ```text
//! <data_dir>/jobs/<job-id>/events.jsonl
//! <data_dir>/jobs/<job-id>/job.json
//! <data_dir>/jobs/<job-id>/locks/job.lock
//! ```
//!
//! Durability is asymmetric and deliberate: every event append is
//! `sync_data`-fsynced before it is reported successful, because the log is
//! authoritative. The materialized `job.json` is published with
//! [`crate::fs_atomic::write_atomically`], which performs no fsync; that is
//! acceptable precisely because a lost or stale materialization is
//! rebuildable from the log (see [`JobStore::load`]).
//!
//! Torn-tail recovery mirrors `xai_workflow::journal::Journal::load` (see
//! `crates/codegen/xai-workflow/src/journal.rs`): a whitespace-only
//! unterminated tail is truncated away, a complete-but-unterminated final
//! line is kept and gains its newline, and an unparseable final line is a
//! torn write that is truncated back to the last complete record. A
//! terminated line that fails to parse anywhere in the file is corruption
//! and is a hard error — it is never silently dropped.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;

/// Schema version stamped on every persisted [`JobEvent`].
pub const JOB_EVENT_SCHEMA_VERSION: u32 = 1;
/// Schema version stamped on the materialized [`MaterializedJob`] cache.
pub const JOB_STATE_SCHEMA_VERSION: u32 = 1;

/// Hard cap on the number of events a single job's log may hold.
pub const MAX_EVENTS_PER_JOB: usize = 100_000;
/// Hard cap on the byte size of a single job's `events.jsonl`.
pub const MAX_EVENTS_BYTES: u64 = 64 * 1024 * 1024;

const MAX_ACTOR_ID_CHARS: usize = 128;
const MAX_IDEMPOTENCY_KEY_CHARS: usize = 256;

/// Case-insensitive substrings that make a payload key credential-shaped.
/// Matched anywhere in the (lowercased) key, not just as an exact match.
const SECRET_KEY_PATTERNS: &[&str] = &[
    "api_key",
    "apikey",
    "secret",
    "password",
    "passwd",
    "token",
    "authorization",
    "bearer",
    "private_key",
    "credential",
];

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, thiserror::Error)]
pub enum JobStoreError {
    #[error("XDG_DATA_HOME must be an absolute path, got {path:?}")]
    RelativeDataDir { path: PathBuf },
    #[error("could not resolve a platform data directory")]
    NoPlatformDataDir,
    #[error("path is not valid UTF-8: {path:?}")]
    NonUtf8Path { path: PathBuf },
    #[error("refusing to follow symlink at {path}", path = path.display())]
    Symlink { path: PathBuf },
    #[error("expected a directory at {path}", path = path.display())]
    NotADirectory { path: PathBuf },
    #[error("expected a regular file at {path}", path = path.display())]
    NotARegularFile { path: PathBuf },
    #[error("invalid job id: {value:?}")]
    InvalidJobId { value: String },
    #[error("job not found: {job_id}")]
    JobNotFound { job_id: JobId },
    #[error("actor id must not be empty")]
    EmptyActorId,
    #[error("actor id too long ({len} chars, max {MAX_ACTOR_ID_CHARS})")]
    ActorIdTooLong { len: usize },
    #[error("idempotency key must not be empty")]
    EmptyIdempotencyKey,
    #[error("idempotency key too long ({len} chars, max {MAX_IDEMPOTENCY_KEY_CHARS})")]
    IdempotencyKeyTooLong { len: usize },
    #[error("sequence gap for job {job_id}: expected {expected}, found {actual}")]
    SequenceGap {
        job_id: JobId,
        expected: u64,
        actual: u64,
    },
    #[error(
        "corrupt event line in {path} at line {line}: {error}",
        path = path.display()
    )]
    CorruptEventLine {
        path: PathBuf,
        line: usize,
        error: String,
    },
    #[error("unsupported job event schema version: {found}")]
    UnsupportedEventSchemaVersion { found: u32 },
    #[error("invalid transition: {event:?} from {from:?}")]
    InvalidTransition {
        from: Option<JobState>,
        event: JobEventType,
    },
    #[error("stale owner epoch: expected {expected}, current {current}")]
    StaleOwner { expected: u64, current: u64 },
    #[error("payload contains a credential-shaped key: {key}")]
    SecretKeyRejected { key: String },
    #[error("job {job_id} exceeds the maximum of {limit} events")]
    TooManyEvents { job_id: JobId, limit: usize },
    #[error(
        "events file at {path} exceeds {limit} bytes",
        path = path.display()
    )]
    EventsTooLarge { path: PathBuf, limit: u64 },
    #[error(
        "timed out acquiring lock at {path} after {attempts} attempts",
        path = path.display()
    )]
    LockTimeout { path: PathBuf, attempts: u32 },
    #[error("io error at {path}: {source}", path = path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to serialize job {job_id}: {error}")]
    Serialize { job_id: JobId, error: String },
}

// ---------------------------------------------------------------------------
// Paths
// ---------------------------------------------------------------------------

/// Resolves the on-disk locations for the job store.
#[derive(Debug, Clone)]
pub struct CrocJobPaths {
    data_dir: PathBuf,
}

impl CrocJobPaths {
    /// Build paths rooted at an explicit data directory. Callers in tests
    /// should always use this with a `tempfile::tempdir()` — never the real
    /// user directories.
    pub fn new(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }

    /// Resolve the data directory from the environment: `$XDG_DATA_HOME/croc`
    /// when `XDG_DATA_HOME` is set and absolute (a relative value is a typed
    /// error), else the platform data root (via [`dirs::data_dir`]) joined
    /// with `croc`.
    pub fn from_env() -> Result<Self, JobStoreError> {
        if let Some(raw) = std::env::var_os("XDG_DATA_HOME") {
            let path = PathBuf::from(raw);
            if !path.is_absolute() {
                return Err(JobStoreError::RelativeDataDir { path });
            }
            return Ok(Self::new(path.join("croc")));
        }
        let base = dirs::data_dir().ok_or(JobStoreError::NoPlatformDataDir)?;
        Ok(Self::new(base.join("croc")))
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn jobs_dir(&self) -> PathBuf {
        self.data_dir.join("jobs")
    }

    pub fn job_dir(&self, id: &JobId) -> PathBuf {
        self.jobs_dir().join(id.to_string())
    }

    pub fn events_file(&self, id: &JobId) -> PathBuf {
        self.job_dir(id).join("events.jsonl")
    }

    pub fn state_file(&self, id: &JobId) -> PathBuf {
        self.job_dir(id).join("job.json")
    }

    pub fn lock_file(&self, id: &JobId) -> PathBuf {
        self.job_dir(id).join("locks").join("job.lock")
    }
}

// ---------------------------------------------------------------------------
// Identifiers and enums
// ---------------------------------------------------------------------------

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(transparent)]
pub struct JobId(uuid::Uuid);

impl JobId {
    fn new() -> Self {
        Self(uuid::Uuid::now_v7())
    }
}

impl std::fmt::Display for JobId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(&self.0, f)
    }
}

impl std::str::FromStr for JobId {
    type Err = JobStoreError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        uuid::Uuid::parse_str(s)
            .map(JobId)
            .map_err(|_| JobStoreError::InvalidJobId {
                value: s.to_string(),
            })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Created,
    Running,
    Paused,
    Cancelled,
    Succeeded,
    Failed,
}

impl JobState {
    fn is_terminal(self) -> bool {
        matches!(
            self,
            JobState::Cancelled | JobState::Succeeded | JobState::Failed
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    Coordinator,
    Worker,
    User,
    System,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Actor {
    pub kind: ActorKind,
    pub id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobEventType {
    JobCreated,
    OwnershipAcquired,
    /// CROC-060: a delivery state-machine boundary (worktree created, branch
    /// created, staged, committed, failed). Valid in any non-terminal state
    /// and leaves the job state unchanged, mirroring `OwnershipAcquired`.
    DeliveryProgress,
    JobStarted,
    JobPaused,
    JobResumed,
    JobCancelled,
    JobSucceeded,
    JobFailed,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct JobEvent {
    pub schema_version: u32,
    pub job_id: JobId,
    pub sequence: u64,
    pub recorded_at_ms: u64,
    pub event_type: JobEventType,
    pub actor: Actor,
    pub idempotency_key: String,
    pub owner_epoch: u64,
    pub payload: serde_json::Map<String, Value>,
    /// Unknown top-level fields, preserved verbatim so a forward reader can
    /// round-trip a record written by a newer minor version without
    /// corrupting it.
    #[serde(flatten)]
    pub unknown: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct MaterializedJob {
    pub schema_version: u32,
    pub job_id: JobId,
    pub state: JobState,
    pub last_sequence: u64,
    pub owner_epoch: u64,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AppendOutcome {
    Appended(MaterializedJob),
    AlreadyApplied { sequence: u64, job: MaterializedJob },
}

// ---------------------------------------------------------------------------
// Validation helpers
// ---------------------------------------------------------------------------

fn validate_actor(actor: &Actor) -> Result<(), JobStoreError> {
    if actor.id.is_empty() {
        return Err(JobStoreError::EmptyActorId);
    }
    let len = actor.id.chars().count();
    if len > MAX_ACTOR_ID_CHARS {
        return Err(JobStoreError::ActorIdTooLong { len });
    }
    Ok(())
}

fn validate_idempotency_key(key: &str) -> Result<(), JobStoreError> {
    if key.is_empty() {
        return Err(JobStoreError::EmptyIdempotencyKey);
    }
    let len = key.chars().count();
    if len > MAX_IDEMPOTENCY_KEY_CHARS {
        return Err(JobStoreError::IdempotencyKeyTooLong { len });
    }
    Ok(())
}

fn reject_secrets(payload: &serde_json::Map<String, Value>) -> Result<(), JobStoreError> {
    scan_secret_map(payload)
}

fn scan_secret_map(map: &serde_json::Map<String, Value>) -> Result<(), JobStoreError> {
    for (key, value) in map {
        let lower = key.to_ascii_lowercase();
        if SECRET_KEY_PATTERNS
            .iter()
            .any(|pattern| lower.contains(pattern))
        {
            return Err(JobStoreError::SecretKeyRejected { key: key.clone() });
        }
        scan_secret_value(value)?;
    }
    Ok(())
}

fn scan_secret_value(value: &Value) -> Result<(), JobStoreError> {
    match value {
        Value::Object(map) => scan_secret_map(map),
        Value::Array(items) => {
            for item in items {
                scan_secret_value(item)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

fn ensure_utf8(path: &Path) -> Result<(), JobStoreError> {
    if path.to_str().is_none() {
        return Err(JobStoreError::NonUtf8Path {
            path: path.to_path_buf(),
        });
    }
    Ok(())
}

/// Best-effort symlink guard: rejects a path that currently exists as a
/// symlink. A path that doesn't exist yet, or that can't be stat'ed for some
/// other reason, is left to the subsequent real filesystem operation to
/// report — this call is a fail-closed *check*, not the source of truth.
fn ensure_not_symlink(path: &Path) -> Result<(), JobStoreError> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(JobStoreError::Symlink {
            path: path.to_path_buf(),
        }),
        _ => Ok(()),
    }
}

fn ensure_dir(path: &Path) -> Result<(), JobStoreError> {
    ensure_utf8(path)?;
    ensure_not_symlink(path)?;
    std::fs::create_dir_all(path).map_err(|source| JobStoreError::Io {
        path: path.to_path_buf(),
        source,
    })
}

// ---------------------------------------------------------------------------
// Log parsing / torn-tail recovery
// ---------------------------------------------------------------------------

struct RawLoad {
    events: Vec<JobEvent>,
}

fn read_bounded_file(path: &Path) -> Result<Vec<u8>, JobStoreError> {
    let metadata = match std::fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(JobStoreError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    };
    if metadata.file_type().is_symlink() {
        return Err(JobStoreError::Symlink {
            path: path.to_path_buf(),
        });
    }
    if !metadata.is_file() {
        return Err(JobStoreError::NotARegularFile {
            path: path.to_path_buf(),
        });
    }
    if metadata.len() > MAX_EVENTS_BYTES {
        return Err(JobStoreError::EventsTooLarge {
            path: path.to_path_buf(),
            limit: MAX_EVENTS_BYTES,
        });
    }
    let content = std::fs::read(path).map_err(|source| JobStoreError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    if content.len() as u64 > MAX_EVENTS_BYTES {
        return Err(JobStoreError::EventsTooLarge {
            path: path.to_path_buf(),
            limit: MAX_EVENTS_BYTES,
        });
    }
    Ok(content)
}

fn parse_event_line(bytes: &[u8]) -> Result<JobEvent, String> {
    serde_json::from_slice::<JobEvent>(bytes).map_err(|error| error.to_string())
}

fn validate_loaded_event(prior_len: usize, event: &JobEvent) -> Result<(), JobStoreError> {
    if event.schema_version != JOB_EVENT_SCHEMA_VERSION {
        return Err(JobStoreError::UnsupportedEventSchemaVersion {
            found: event.schema_version,
        });
    }
    validate_actor(&event.actor)?;
    validate_idempotency_key(&event.idempotency_key)?;
    let expected = prior_len as u64 + 1;
    if event.sequence != expected {
        return Err(JobStoreError::SequenceGap {
            job_id: event.job_id,
            expected,
            actual: event.sequence,
        });
    }
    Ok(())
}

fn truncate_tail(path: &Path, len: u64) -> Result<(), JobStoreError> {
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .map_err(|source| JobStoreError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    file.set_len(len).map_err(|source| JobStoreError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    file.sync_data().map_err(|source| JobStoreError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn terminate_line(path: &Path) -> Result<(), JobStoreError> {
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(path)
        .map_err(|source| JobStoreError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    file.write_all(b"\n").map_err(|source| JobStoreError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    file.sync_data().map_err(|source| JobStoreError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Load `events.jsonl`, recovering a torn tail exactly as
/// `xai_workflow::journal::Journal::load` does:
/// - a whitespace-only unterminated tail is truncated away;
/// - a complete-but-unterminated final line is kept and gains its `\n`;
/// - an unparseable final line is a torn write and is truncated back to the
///   end of the last complete line.
///
/// A **terminated** line that fails to parse, anywhere in the file, is
/// corruption and is a hard error — it is never silently dropped.
fn load_events_recovering(path: &Path) -> Result<RawLoad, JobStoreError> {
    let content = read_bounded_file(path)?;
    let mut events: Vec<JobEvent> = Vec::new();
    let mut offset = 0usize;
    let mut line_number = 0usize;

    while offset < content.len() {
        line_number += 1;
        let Some(relative_newline) = content[offset..].iter().position(|byte| *byte == b'\n')
        else {
            let tail = &content[offset..];
            if tail.iter().all(u8::is_ascii_whitespace) {
                truncate_tail(path, offset as u64)?;
                break;
            }
            match parse_event_line(tail) {
                Ok(event) => {
                    validate_loaded_event(events.len(), &event)?;
                    events.push(event);
                    terminate_line(path)?;
                }
                Err(_) => {
                    // Torn write: the process died mid-append. Discard the
                    // incomplete tail; it was never reported as durable.
                    truncate_tail(path, offset as u64)?;
                }
            }
            break;
        };
        let end = offset + relative_newline;
        let line = &content[offset..end];
        offset = end + 1;
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let event = parse_event_line(line).map_err(|error| JobStoreError::CorruptEventLine {
            path: path.to_path_buf(),
            line: line_number,
            error,
        })?;
        validate_loaded_event(events.len(), &event)?;
        events.push(event);
    }

    if events.len() > MAX_EVENTS_PER_JOB {
        let job_id = events[0].job_id;
        return Err(JobStoreError::TooManyEvents {
            job_id,
            limit: MAX_EVENTS_PER_JOB,
        });
    }

    Ok(RawLoad { events })
}

// ---------------------------------------------------------------------------
// State machine
// ---------------------------------------------------------------------------

fn materialize(job_id: JobId, events: &[JobEvent]) -> Result<MaterializedJob, JobStoreError> {
    let mut state: Option<JobState> = None;
    let mut last_sequence = 0u64;
    let mut owner_epoch = 0u64;
    let mut created_at_ms = 0u64;
    let mut updated_at_ms = 0u64;

    for event in events {
        if let Some(current) = state {
            if current.is_terminal() {
                return Err(JobStoreError::InvalidTransition {
                    from: state,
                    event: event.event_type,
                });
            }
        }

        let next_state = match (state, event.event_type) {
            (None, JobEventType::JobCreated) => {
                if event.sequence != 1 {
                    return Err(JobStoreError::InvalidTransition {
                        from: state,
                        event: event.event_type,
                    });
                }
                created_at_ms = event.recorded_at_ms;
                JobState::Created
            }
            (None, _) => {
                return Err(JobStoreError::InvalidTransition {
                    from: state,
                    event: event.event_type,
                });
            }
            (Some(_), JobEventType::JobCreated) => {
                return Err(JobStoreError::InvalidTransition {
                    from: state,
                    event: event.event_type,
                });
            }
            // OwnershipAcquired is valid in any non-terminal state (already
            // excluded above) and leaves the state unchanged.
            (Some(current), JobEventType::OwnershipAcquired) => current,
            // DeliveryProgress (CROC-060) is valid in any non-terminal state
            // and leaves the state unchanged: delivery side-effect boundaries
            // are observable progress, not job-state transitions.
            (Some(current), JobEventType::DeliveryProgress) => current,
            (Some(JobState::Created), JobEventType::JobStarted) => JobState::Running,
            (Some(JobState::Paused), JobEventType::JobStarted) => JobState::Running,
            (Some(_), JobEventType::JobStarted) => {
                return Err(JobStoreError::InvalidTransition {
                    from: state,
                    event: event.event_type,
                });
            }
            (Some(JobState::Running), JobEventType::JobPaused) => JobState::Paused,
            (Some(_), JobEventType::JobPaused) => {
                return Err(JobStoreError::InvalidTransition {
                    from: state,
                    event: event.event_type,
                });
            }
            (Some(JobState::Paused), JobEventType::JobResumed) => JobState::Running,
            (Some(_), JobEventType::JobResumed) => {
                return Err(JobStoreError::InvalidTransition {
                    from: state,
                    event: event.event_type,
                });
            }
            // Any non-terminal state (already excluded above) may cancel.
            (Some(_), JobEventType::JobCancelled) => JobState::Cancelled,
            (Some(JobState::Running), JobEventType::JobSucceeded) => JobState::Succeeded,
            (Some(_), JobEventType::JobSucceeded) => {
                return Err(JobStoreError::InvalidTransition {
                    from: state,
                    event: event.event_type,
                });
            }
            (Some(JobState::Running), JobEventType::JobFailed) => JobState::Failed,
            (Some(_), JobEventType::JobFailed) => {
                return Err(JobStoreError::InvalidTransition {
                    from: state,
                    event: event.event_type,
                });
            }
        };

        state = Some(next_state);
        last_sequence = event.sequence;
        owner_epoch = event.owner_epoch;
        updated_at_ms = event.recorded_at_ms;
    }

    let state = state.ok_or(JobStoreError::JobNotFound { job_id })?;
    Ok(MaterializedJob {
        schema_version: JOB_STATE_SCHEMA_VERSION,
        job_id,
        state,
        last_sequence,
        owner_epoch,
        created_at_ms,
        updated_at_ms,
    })
}

fn render_state_json(job: &MaterializedJob) -> Result<String, JobStoreError> {
    let mut json = serde_json::to_string_pretty(job).map_err(|error| JobStoreError::Serialize {
        job_id: job.job_id,
        error: error.to_string(),
    })?;
    json.push('\n');
    Ok(json)
}

fn read_state_file(path: &Path) -> Result<Option<String>, JobStoreError> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(JobStoreError::Symlink {
            path: path.to_path_buf(),
        }),
        Ok(meta) if !meta.is_file() => Err(JobStoreError::NotARegularFile {
            path: path.to_path_buf(),
        }),
        Ok(_) => {
            let content = std::fs::read_to_string(path).map_err(|source| JobStoreError::Io {
                path: path.to_path_buf(),
                source,
            })?;
            Ok(Some(content))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(JobStoreError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

// ---------------------------------------------------------------------------
// Locking
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy)]
struct LockPolicy {
    attempts: u32,
    delay: Duration,
}

impl Default for LockPolicy {
    fn default() -> Self {
        Self {
            attempts: 50,
            delay: Duration::from_millis(100),
        }
    }
}

struct LockGuard {
    file: std::fs::File,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        // Best-effort unlock; the OS also releases the flock when `file`
        // closes at the end of this drop.
        let _ = fs2::FileExt::unlock(&self.file);
    }
}

fn acquire_lock(lock_path: &Path, policy: LockPolicy) -> Result<LockGuard, JobStoreError> {
    if let Some(parent) = lock_path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| JobStoreError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    ensure_not_symlink(lock_path)?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(lock_path)
        .map_err(|source| JobStoreError::Io {
            path: lock_path.to_path_buf(),
            source,
        })?;

    let attempts = policy.attempts.max(1);
    let contended = fs2::lock_contended_error().raw_os_error();
    for attempt in 0..attempts {
        match fs2::FileExt::try_lock_exclusive(&file) {
            Ok(()) => return Ok(LockGuard { file }),
            Err(error) => {
                if error.raw_os_error() != contended {
                    return Err(JobStoreError::Io {
                        path: lock_path.to_path_buf(),
                        source: error,
                    });
                }
                if attempt + 1 == attempts {
                    return Err(JobStoreError::LockTimeout {
                        path: lock_path.to_path_buf(),
                        attempts,
                    });
                }
                std::thread::sleep(policy.delay);
            }
        }
    }
    unreachable!("loop always returns before exhausting `attempts` iterations")
}

// ---------------------------------------------------------------------------
// Store
// ---------------------------------------------------------------------------

fn real_now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub struct JobStore {
    paths: CrocJobPaths,
    now_ms: fn() -> u64,
    lock_policy: LockPolicy,
}

impl JobStore {
    pub fn new(paths: CrocJobPaths) -> Self {
        Self {
            paths,
            now_ms: real_now_ms,
            lock_policy: LockPolicy::default(),
        }
    }

    #[cfg(test)]
    fn with_clock(mut self, now_ms: fn() -> u64) -> Self {
        self.now_ms = now_ms;
        self
    }

    #[cfg(test)]
    fn with_lock_policy(mut self, attempts: u32, delay: Duration) -> Self {
        self.lock_policy = LockPolicy { attempts, delay };
        self
    }

    fn ensure_job_tree(&self, job_id: &JobId) -> Result<(), JobStoreError> {
        ensure_dir(self.paths.data_dir())?;
        ensure_dir(&self.paths.jobs_dir())?;
        ensure_dir(&self.paths.job_dir(job_id))?;
        let lock_file = self.paths.lock_file(job_id);
        let locks_dir = lock_file.parent().expect("lock file always has a parent");
        ensure_dir(locks_dir)?;
        Ok(())
    }

    /// Confirms `data_dir`, `jobs_dir`, and the specific job directory exist,
    /// are UTF-8, and are not symlinks. Returns [`JobStoreError::JobNotFound`]
    /// when the job directory is simply absent.
    fn check_job_dir_safe(&self, job_id: &JobId) -> Result<(), JobStoreError> {
        ensure_utf8(self.paths.data_dir())?;
        ensure_not_symlink(self.paths.data_dir())?;
        ensure_not_symlink(&self.paths.jobs_dir())?;
        let job_dir = self.paths.job_dir(job_id);
        match std::fs::symlink_metadata(&job_dir) {
            Ok(meta) if meta.file_type().is_symlink() => {
                Err(JobStoreError::Symlink { path: job_dir })
            }
            Ok(meta) if !meta.is_dir() => Err(JobStoreError::NotADirectory { path: job_dir }),
            Ok(_) => Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Err(JobStoreError::JobNotFound { job_id: *job_id })
            }
            Err(source) => Err(JobStoreError::Io {
                path: job_dir,
                source,
            }),
        }
    }

    fn append_event_line(&self, path: &Path, event: &JobEvent) -> Result<(), JobStoreError> {
        let mut line = serde_json::to_string(event).map_err(|error| JobStoreError::Serialize {
            job_id: event.job_id,
            error: error.to_string(),
        })?;
        line.push('\n');
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|source| JobStoreError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        file.write_all(line.as_bytes())
            .map_err(|source| JobStoreError::Io {
                path: path.to_path_buf(),
                source,
            })?;
        // Durability before success: the log is authoritative.
        file.sync_data().map_err(|source| JobStoreError::Io {
            path: path.to_path_buf(),
            source,
        })
    }

    fn publish_state(&self, job_id: &JobId, job: &MaterializedJob) -> Result<(), JobStoreError> {
        let path = self.paths.state_file(job_id);
        ensure_not_symlink(&path)?;
        let json = render_state_json(job)?;
        // No fsync here: `write_atomically` is temp+rename, which is safe
        // against torn writes, but a lost or stale `job.json` is always
        // rebuildable from the authoritative, fsynced `events.jsonl`.
        crate::fs_atomic::write_atomically(&path, &json, Some(0o600))
            .map_err(|source| JobStoreError::Io { path, source })
    }

    fn republish_state_if_stale(
        &self,
        job_id: &JobId,
        job: &MaterializedJob,
    ) -> Result<(), JobStoreError> {
        let path = self.paths.state_file(job_id);
        let expected = render_state_json(job)?;
        let current = read_state_file(&path)?;
        if current.as_deref() != Some(expected.as_str()) {
            self.publish_state(job_id, job)?;
        }
        Ok(())
    }

    fn check_event_bytes_budget(
        &self,
        events_path: &Path,
        existing_len: u64,
        new_line_len: u64,
    ) -> Result<(), JobStoreError> {
        if existing_len.saturating_add(new_line_len) > MAX_EVENTS_BYTES {
            return Err(JobStoreError::EventsTooLarge {
                path: events_path.to_path_buf(),
                limit: MAX_EVENTS_BYTES,
            });
        }
        Ok(())
    }

    /// Create a new job. Always mints a fresh [`JobId`] (`uuid::Uuid::now_v7`),
    /// so job directories sort in creation order and no idempotency scan
    /// against other jobs is meaningful here.
    pub fn create(
        &self,
        actor: &Actor,
        idempotency_key: &str,
    ) -> Result<(JobId, MaterializedJob), JobStoreError> {
        validate_actor(actor)?;
        validate_idempotency_key(idempotency_key)?;

        let job_id = JobId::new();
        self.ensure_job_tree(&job_id)?;
        let lock_path = self.paths.lock_file(&job_id);
        let _guard = acquire_lock(&lock_path, self.lock_policy)?;

        let events_path = self.paths.events_file(&job_id);
        let event = JobEvent {
            schema_version: JOB_EVENT_SCHEMA_VERSION,
            job_id,
            sequence: 1,
            recorded_at_ms: (self.now_ms)(),
            event_type: JobEventType::JobCreated,
            actor: actor.clone(),
            idempotency_key: idempotency_key.to_string(),
            owner_epoch: 1,
            payload: serde_json::Map::new(),
            unknown: BTreeMap::new(),
        };
        let materialized = materialize(job_id, std::slice::from_ref(&event))?;

        self.append_event_line(&events_path, &event)?;
        self.publish_state(&job_id, &materialized)?;
        Ok((job_id, materialized))
    }

    /// Append a new event to `job_id`'s log. Returns
    /// [`AppendOutcome::AlreadyApplied`] without writing anything when
    /// `idempotency_key` already appears in the log. The owner-epoch check
    /// happens before the idempotency scan, so a stale owner never gets a
    /// success answer even for a key it has seen before.
    pub fn append(
        &self,
        job_id: &JobId,
        event_type: JobEventType,
        actor: &Actor,
        idempotency_key: &str,
        expected_owner_epoch: u64,
        payload: serde_json::Map<String, Value>,
    ) -> Result<AppendOutcome, JobStoreError> {
        validate_actor(actor)?;
        validate_idempotency_key(idempotency_key)?;
        reject_secrets(&payload)?;
        self.check_job_dir_safe(job_id)?;

        let lock_path = self.paths.lock_file(job_id);
        let _guard = acquire_lock(&lock_path, self.lock_policy)?;

        let events_path = self.paths.events_file(job_id);
        let RawLoad { events } = load_events_recovering(&events_path)?;
        if events.is_empty() {
            return Err(JobStoreError::JobNotFound { job_id: *job_id });
        }
        let current = materialize(*job_id, &events)?;

        // Epoch check BEFORE the idempotency short-circuit: a stale owner
        // must not get a success answer, even for a key it has seen before.
        if expected_owner_epoch != current.owner_epoch {
            return Err(JobStoreError::StaleOwner {
                expected: expected_owner_epoch,
                current: current.owner_epoch,
            });
        }

        if let Some(existing) = events
            .iter()
            .find(|event| event.idempotency_key == idempotency_key)
        {
            return Ok(AppendOutcome::AlreadyApplied {
                sequence: existing.sequence,
                job: current,
            });
        }

        if events.len() + 1 > MAX_EVENTS_PER_JOB {
            return Err(JobStoreError::TooManyEvents {
                job_id: *job_id,
                limit: MAX_EVENTS_PER_JOB,
            });
        }

        let event = JobEvent {
            schema_version: JOB_EVENT_SCHEMA_VERSION,
            job_id: *job_id,
            sequence: current.last_sequence + 1,
            recorded_at_ms: (self.now_ms)(),
            event_type,
            actor: actor.clone(),
            idempotency_key: idempotency_key.to_string(),
            owner_epoch: current.owner_epoch,
            payload,
            unknown: BTreeMap::new(),
        };

        let mut candidate_line =
            serde_json::to_string(&event).map_err(|error| JobStoreError::Serialize {
                job_id: *job_id,
                error: error.to_string(),
            })?;
        candidate_line.push('\n');
        let existing_bytes = std::fs::metadata(&events_path)
            .map(|m| m.len())
            .unwrap_or(0);
        self.check_event_bytes_budget(&events_path, existing_bytes, candidate_line.len() as u64)?;

        // Validate the transition against the hypothetical full log BEFORE
        // writing anything, so an invalid transition writes nothing.
        let mut all_events = events;
        all_events.push(event.clone());
        let new_materialized = materialize(*job_id, &all_events)?;

        self.append_event_line(&events_path, &event)?;
        self.publish_state(job_id, &new_materialized)?;
        Ok(AppendOutcome::Appended(new_materialized))
    }

    /// Append an `OwnershipAcquired` event, bumping the owner epoch by one.
    pub fn acquire_ownership(
        &self,
        job_id: &JobId,
        actor: &Actor,
        idempotency_key: &str,
    ) -> Result<(u64, MaterializedJob), JobStoreError> {
        validate_actor(actor)?;
        validate_idempotency_key(idempotency_key)?;
        self.check_job_dir_safe(job_id)?;

        let lock_path = self.paths.lock_file(job_id);
        let _guard = acquire_lock(&lock_path, self.lock_policy)?;

        let events_path = self.paths.events_file(job_id);
        let RawLoad { events } = load_events_recovering(&events_path)?;
        if events.is_empty() {
            return Err(JobStoreError::JobNotFound { job_id: *job_id });
        }
        let current = materialize(*job_id, &events)?;

        if let Some(existing) = events
            .iter()
            .find(|event| event.idempotency_key == idempotency_key)
        {
            return Ok((existing.owner_epoch, current));
        }

        if events.len() + 1 > MAX_EVENTS_PER_JOB {
            return Err(JobStoreError::TooManyEvents {
                job_id: *job_id,
                limit: MAX_EVENTS_PER_JOB,
            });
        }

        let new_epoch = current.owner_epoch + 1;
        let event = JobEvent {
            schema_version: JOB_EVENT_SCHEMA_VERSION,
            job_id: *job_id,
            sequence: current.last_sequence + 1,
            recorded_at_ms: (self.now_ms)(),
            event_type: JobEventType::OwnershipAcquired,
            actor: actor.clone(),
            idempotency_key: idempotency_key.to_string(),
            owner_epoch: new_epoch,
            payload: serde_json::Map::new(),
            unknown: BTreeMap::new(),
        };

        let mut candidate_line =
            serde_json::to_string(&event).map_err(|error| JobStoreError::Serialize {
                job_id: *job_id,
                error: error.to_string(),
            })?;
        candidate_line.push('\n');
        let existing_bytes = std::fs::metadata(&events_path)
            .map(|m| m.len())
            .unwrap_or(0);
        self.check_event_bytes_budget(&events_path, existing_bytes, candidate_line.len() as u64)?;

        let mut all_events = events;
        all_events.push(event.clone());
        let new_materialized = materialize(*job_id, &all_events)?;

        self.append_event_line(&events_path, &event)?;
        self.publish_state(job_id, &new_materialized)?;
        Ok((new_epoch, new_materialized))
    }

    /// Replay the log and return the materialized projection, rewriting
    /// `job.json` from the log when it is missing or stale. The log always
    /// wins.
    pub fn load(&self, job_id: &JobId) -> Result<MaterializedJob, JobStoreError> {
        let (_, materialized) = self.replay(job_id)?;
        self.republish_state_if_stale(job_id, &materialized)?;
        Ok(materialized)
    }

    /// Replay `events.jsonl` from scratch, recovering a torn tail as needed,
    /// and return both the full event list and the materialized projection.
    /// Performs no writes other than torn-tail recovery truncation/newline
    /// termination on the log itself.
    pub fn replay(
        &self,
        job_id: &JobId,
    ) -> Result<(Vec<JobEvent>, MaterializedJob), JobStoreError> {
        self.check_job_dir_safe(job_id)?;
        let lock_path = self.paths.lock_file(job_id);
        let _guard = acquire_lock(&lock_path, self.lock_policy)?;

        let events_path = self.paths.events_file(job_id);
        let RawLoad { events } = load_events_recovering(&events_path)?;
        if events.is_empty() {
            return Err(JobStoreError::JobNotFound { job_id: *job_id });
        }
        let materialized = materialize(*job_id, &events)?;
        Ok((events, materialized))
    }

    /// List all job IDs under the jobs directory, sorted.
    pub fn list(&self) -> Result<Vec<JobId>, JobStoreError> {
        let jobs_dir = self.paths.jobs_dir();
        ensure_not_symlink(&jobs_dir)?;
        let read_dir = match std::fs::read_dir(&jobs_dir) {
            Ok(read_dir) => read_dir,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => {
                return Err(JobStoreError::Io {
                    path: jobs_dir,
                    source,
                });
            }
        };
        let mut ids = Vec::new();
        for entry in read_dir {
            let entry = entry.map_err(|source| JobStoreError::Io {
                path: jobs_dir.clone(),
                source,
            })?;
            if let Some(name) = entry.file_name().to_str() {
                if let Ok(id) = name.parse::<JobId>() {
                    ids.push(id);
                }
            }
        }
        ids.sort();
        Ok(ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn actor(id: &str) -> Actor {
        Actor {
            kind: ActorKind::Coordinator,
            id: id.to_string(),
        }
    }

    fn store_in(dir: &Path) -> JobStore {
        JobStore::new(CrocJobPaths::new(dir.to_path_buf()))
    }

    #[test]
    fn croc_job_store_replay_matches_load_and_state_file_is_byte_identical() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let (job_id, _created) = store.create(&actor("croc"), "create:1").unwrap();
        store
            .append(
                &job_id,
                JobEventType::JobStarted,
                &actor("croc"),
                "start:1",
                1,
                serde_json::Map::new(),
            )
            .unwrap();
        store
            .append(
                &job_id,
                JobEventType::JobSucceeded,
                &actor("croc"),
                "succeed:1",
                1,
                serde_json::Map::new(),
            )
            .unwrap();

        let (_events, replayed) = store.replay(&job_id).unwrap();
        let loaded = store.load(&job_id).unwrap();
        assert_eq!(replayed, loaded);

        let state_path = store.paths.state_file(&job_id);
        let on_disk = std::fs::read_to_string(&state_path).unwrap();
        let fresh = render_state_json(&replayed).unwrap();
        assert_eq!(on_disk, fresh);
    }

    #[test]
    fn croc_job_store_deleting_job_json_regenerates_it_identically() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let (job_id, _created) = store.create(&actor("croc"), "create:1").unwrap();
        store
            .append(
                &job_id,
                JobEventType::JobStarted,
                &actor("croc"),
                "start:1",
                1,
                serde_json::Map::new(),
            )
            .unwrap();

        let state_path = store.paths.state_file(&job_id);
        let before = std::fs::read_to_string(&state_path).unwrap();
        std::fs::remove_file(&state_path).unwrap();
        assert!(!state_path.exists());

        let loaded = store.load(&job_id).unwrap();
        let after = std::fs::read_to_string(&state_path).unwrap();
        assert_eq!(before, after);
        assert_eq!(loaded.last_sequence, 2);
    }

    #[test]
    fn croc_job_store_hand_edited_sequence_gap_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let (job_id, _created) = store.create(&actor("croc"), "create:1").unwrap();

        let events_path = store.paths.events_file(&job_id);
        let mut content = std::fs::read_to_string(&events_path).unwrap();
        content.push_str(
            "{\"schema_version\":1,\"job_id\":\"00000000-0000-7000-8000-000000000000\",\"sequence\":3,\
             \"recorded_at_ms\":1,\"event_type\":\"job_started\",\"actor\":{\"kind\":\"coordinator\",\"id\":\"x\"},\
             \"idempotency_key\":\"gap\",\"owner_epoch\":1,\"payload\":{}}\n",
        );
        std::fs::write(&events_path, content).unwrap();

        let error = store.load(&job_id).unwrap_err();
        assert!(
            matches!(
                error,
                JobStoreError::SequenceGap {
                    expected: 2,
                    actual: 3,
                    ..
                }
            ),
            "{error}"
        );
    }

    #[test]
    fn croc_job_store_torn_tail_is_recovered_and_next_append_lands_at_correct_sequence() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let (job_id, _created) = store.create(&actor("croc"), "create:1").unwrap();
        store
            .append(
                &job_id,
                JobEventType::JobStarted,
                &actor("croc"),
                "start:1",
                1,
                serde_json::Map::new(),
            )
            .unwrap();

        let events_path = store.paths.events_file(&job_id);
        let content = std::fs::read_to_string(&events_path).unwrap();
        assert_eq!(content.lines().count(), 2);
        let clean_len = content.len() as u64;
        // Simulate a crash mid-write of a third event: append a truncated,
        // unparseable fragment with no trailing newline.
        let mut corrupted = content;
        corrupted.push_str("{\"schema_version\":1,\"sequence\":3,\"TORN_GARBAGE_MARKER");
        std::fs::write(&events_path, &corrupted).unwrap();

        let (events, materialized) = store.replay(&job_id).unwrap();
        assert_eq!(events.len(), 2);
        assert_eq!(materialized.last_sequence, 2);
        let recovered = std::fs::read_to_string(&events_path).unwrap();
        assert_eq!(recovered.lines().count(), 2);
        assert!(!recovered.contains("TORN_GARBAGE_MARKER"));
        assert_eq!(recovered.len() as u64, clean_len);

        let outcome = store
            .append(
                &job_id,
                JobEventType::JobSucceeded,
                &actor("croc"),
                "succeed:1",
                1,
                serde_json::Map::new(),
            )
            .unwrap();
        match outcome {
            AppendOutcome::Appended(job) => assert_eq!(job.last_sequence, 3),
            other => panic!("expected Appended, got {other:?}"),
        }
    }

    #[test]
    fn croc_job_store_complete_unterminated_final_line_is_kept_and_terminated() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let (job_id, _created) = store.create(&actor("croc"), "create:1").unwrap();

        let events_path = store.paths.events_file(&job_id);
        let content = std::fs::read_to_string(&events_path).unwrap();
        let trimmed = content.trim_end_matches('\n').to_string();
        std::fs::write(&events_path, &trimmed).unwrap();
        assert!(
            !std::fs::read_to_string(&events_path)
                .unwrap()
                .ends_with('\n')
        );

        let (events, _materialized) = store.replay(&job_id).unwrap();
        assert_eq!(events.len(), 1);
        let after = std::fs::read_to_string(&events_path).unwrap();
        assert!(after.ends_with('\n'));
        assert_eq!(after, format!("{trimmed}\n"));
    }

    #[test]
    fn croc_job_store_whitespace_only_unterminated_tail_is_truncated_away() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let (job_id, _created) = store.create(&actor("croc"), "create:1").unwrap();

        let events_path = store.paths.events_file(&job_id);
        let mut content = std::fs::read_to_string(&events_path).unwrap();
        assert!(content.ends_with('\n'));
        content.push_str("   ");
        std::fs::write(&events_path, &content).unwrap();

        let (events, _materialized) = store.replay(&job_id).unwrap();
        assert_eq!(events.len(), 1);
        let after = std::fs::read_to_string(&events_path).unwrap();
        assert!(!after.ends_with("   "));
        assert_eq!(after.trim_end_matches('\n').lines().count(), 1);
    }

    #[test]
    fn croc_job_store_terminated_malformed_line_mid_file_is_a_hard_error() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let (job_id, _created) = store.create(&actor("croc"), "create:1").unwrap();
        store
            .append(
                &job_id,
                JobEventType::JobStarted,
                &actor("croc"),
                "start:1",
                1,
                serde_json::Map::new(),
            )
            .unwrap();

        let events_path = store.paths.events_file(&job_id);
        let mut content = std::fs::read_to_string(&events_path).unwrap();
        // Corrupt the FIRST line (mid-file relative to what follows), but
        // keep it newline-terminated: this must be a hard parse error, not a
        // silently dropped record.
        let mut lines: Vec<&str> = content.lines().collect();
        let corrupted = "not-json-but-terminated";
        lines[0] = corrupted;
        content = lines.join("\n");
        content.push('\n');
        std::fs::write(&events_path, &content).unwrap();

        let error = store.replay(&job_id).unwrap_err();
        assert!(
            matches!(error, JobStoreError::CorruptEventLine { line: 1, .. }),
            "{error}"
        );
    }

    #[test]
    fn croc_job_store_duplicate_idempotency_key_on_reopened_store_is_already_applied() {
        let dir = tempfile::tempdir().unwrap();
        let (job_id, first_sequence) = {
            let store = store_in(dir.path());
            let (job_id, _created) = store.create(&actor("croc"), "create:1").unwrap();
            let outcome = store
                .append(
                    &job_id,
                    JobEventType::JobStarted,
                    &actor("croc"),
                    "start:1",
                    1,
                    serde_json::Map::new(),
                )
                .unwrap();
            let sequence = match outcome {
                AppendOutcome::Appended(job) => job.last_sequence,
                other => panic!("expected Appended, got {other:?}"),
            };
            (job_id, sequence)
        };

        let events_path = CrocJobPaths::new(dir.path().to_path_buf()).events_file(&job_id);
        let bytes_before = std::fs::metadata(&events_path).unwrap().len();

        // A brand-new store instance over the same directory: dedup must
        // work from the log alone, with no side index.
        let reopened = store_in(dir.path());
        let outcome = reopened
            .append(
                &job_id,
                JobEventType::JobStarted,
                &actor("croc"),
                "start:1",
                1,
                serde_json::Map::new(),
            )
            .unwrap();
        match outcome {
            AppendOutcome::AlreadyApplied { sequence, .. } => assert_eq!(sequence, first_sequence),
            other => panic!("expected AlreadyApplied, got {other:?}"),
        }
        let bytes_after = std::fs::metadata(&events_path).unwrap().len();
        assert_eq!(bytes_before, bytes_after);
    }

    #[test]
    fn croc_job_store_stale_owner_epoch_is_rejected_then_acquire_bumps_it() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let (job_id, _created) = store.create(&actor("croc"), "create:1").unwrap();

        let events_path = store.paths.events_file(&job_id);
        let bytes_before = std::fs::metadata(&events_path).unwrap().len();

        let error = store
            .append(
                &job_id,
                JobEventType::JobStarted,
                &actor("croc"),
                "start:1",
                99,
                serde_json::Map::new(),
            )
            .unwrap_err();
        assert!(
            matches!(
                error,
                JobStoreError::StaleOwner {
                    expected: 99,
                    current: 1
                }
            ),
            "{error}"
        );
        let bytes_after = std::fs::metadata(&events_path).unwrap().len();
        assert_eq!(bytes_before, bytes_after);

        let (new_epoch, _job) = store
            .acquire_ownership(&job_id, &actor("croc"), "acquire:1")
            .unwrap();
        assert_eq!(new_epoch, 2);

        let outcome = store
            .append(
                &job_id,
                JobEventType::JobStarted,
                &actor("croc"),
                "start:2",
                2,
                serde_json::Map::new(),
            )
            .unwrap();
        assert!(matches!(outcome, AppendOutcome::Appended(_)));
    }

    #[test]
    fn croc_job_store_unknown_field_survives_replay_unknown_type_and_version_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let (job_id, _created) = store.create(&actor("croc"), "create:1").unwrap();

        let events_path = store.paths.events_file(&job_id);
        let content = std::fs::read_to_string(&events_path).unwrap();
        let mut value: serde_json::Value = serde_json::from_str(content.trim_end()).unwrap();
        value.as_object_mut().unwrap().insert(
            "future_field".to_string(),
            serde_json::json!("from-a-newer-writer"),
        );
        std::fs::write(
            &events_path,
            format!("{}\n", serde_json::to_string(&value).unwrap()),
        )
        .unwrap();

        let (events, _materialized) = store.replay(&job_id).unwrap();
        assert_eq!(
            events[0].unknown.get("future_field"),
            Some(&serde_json::json!("from-a-newer-writer"))
        );

        let mut unknown_type = value.clone();
        unknown_type.as_object_mut().unwrap().insert(
            "event_type".to_string(),
            serde_json::json!("something_never_seen_before"),
        );
        std::fs::write(
            &events_path,
            format!("{}\n", serde_json::to_string(&unknown_type).unwrap()),
        )
        .unwrap();
        let error = store.replay(&job_id).unwrap_err();
        assert!(
            matches!(error, JobStoreError::CorruptEventLine { .. }),
            "{error}"
        );

        let mut bad_version = value;
        bad_version
            .as_object_mut()
            .unwrap()
            .insert("schema_version".to_string(), serde_json::json!(2));
        std::fs::write(
            &events_path,
            format!("{}\n", serde_json::to_string(&bad_version).unwrap()),
        )
        .unwrap();
        let error = store.replay(&job_id).unwrap_err();
        assert!(
            matches!(
                error,
                JobStoreError::UnsupportedEventSchemaVersion { found: 2 }
            ),
            "{error}"
        );
    }

    #[test]
    fn croc_job_store_invalid_transitions_from_terminal_and_nonterminal_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());

        let (job_id, _created) = store.create(&actor("croc"), "create:1").unwrap();
        store
            .append(
                &job_id,
                JobEventType::JobStarted,
                &actor("croc"),
                "start:1",
                1,
                serde_json::Map::new(),
            )
            .unwrap();
        store
            .append(
                &job_id,
                JobEventType::JobSucceeded,
                &actor("croc"),
                "succeed:1",
                1,
                serde_json::Map::new(),
            )
            .unwrap();
        let error = store
            .append(
                &job_id,
                JobEventType::JobStarted,
                &actor("croc"),
                "start-again:1",
                1,
                serde_json::Map::new(),
            )
            .unwrap_err();
        assert!(
            matches!(error, JobStoreError::InvalidTransition { .. }),
            "{error}"
        );

        let (job_id2, _created2) = store.create(&actor("croc"), "create:2").unwrap();
        store
            .append(
                &job_id2,
                JobEventType::JobStarted,
                &actor("croc"),
                "start:2",
                1,
                serde_json::Map::new(),
            )
            .unwrap();
        let error = store
            .append(
                &job_id2,
                JobEventType::JobResumed,
                &actor("croc"),
                "resume:2",
                1,
                serde_json::Map::new(),
            )
            .unwrap_err();
        assert!(
            matches!(error, JobStoreError::InvalidTransition { .. }),
            "{error}"
        );
    }

    #[test]
    fn croc_job_store_credential_shaped_payload_key_is_rejected_and_nothing_written() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let (job_id, _created) = store.create(&actor("croc"), "create:1").unwrap();

        let events_path = store.paths.events_file(&job_id);
        let bytes_before = std::fs::metadata(&events_path).unwrap().len();

        let mut payload = serde_json::Map::new();
        payload.insert("api_key".to_string(), serde_json::json!("sk-secret"));
        let error = store
            .append(
                &job_id,
                JobEventType::JobStarted,
                &actor("croc"),
                "start:1",
                1,
                payload,
            )
            .unwrap_err();
        assert!(
            matches!(error, JobStoreError::SecretKeyRejected { .. }),
            "{error}"
        );

        let mut nested_payload = serde_json::Map::new();
        nested_payload.insert(
            "nested".to_string(),
            serde_json::json!({"Authorization": "Bearer xyz"}),
        );
        let error = store
            .append(
                &job_id,
                JobEventType::JobStarted,
                &actor("croc"),
                "start:2",
                1,
                nested_payload,
            )
            .unwrap_err();
        assert!(
            matches!(error, JobStoreError::SecretKeyRejected { .. }),
            "{error}"
        );

        let bytes_after = std::fs::metadata(&events_path).unwrap().len();
        assert_eq!(bytes_before, bytes_after);
    }

    #[test]
    fn croc_job_store_data_dir_with_spaces_works_end_to_end() {
        let dir = tempfile::tempdir().unwrap();
        let spaced = dir.path().join("croc data dir with spaces");
        let store = store_in(&spaced);

        let (job_id, _created) = store.create(&actor("croc"), "create:1").unwrap();
        store
            .append(
                &job_id,
                JobEventType::JobStarted,
                &actor("croc"),
                "start:1",
                1,
                serde_json::Map::new(),
            )
            .unwrap();
        let loaded = store.load(&job_id).unwrap();
        assert_eq!(loaded.state, JobState::Running);
        assert!(store.list().unwrap().contains(&job_id));
    }

    #[cfg(unix)]
    #[test]
    fn croc_job_store_symlinked_events_file_and_job_dir_are_rejected() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let (job_id, _created) = store.create(&actor("croc"), "create:1").unwrap();

        let events_path = store.paths.events_file(&job_id);
        let real_target = dir.path().join("elsewhere-events.jsonl");
        std::fs::rename(&events_path, &real_target).unwrap();
        symlink(&real_target, &events_path).unwrap();
        let error = store.replay(&job_id).unwrap_err();
        assert!(matches!(error, JobStoreError::Symlink { .. }), "{error}");

        // Restore, then swap the whole job directory for a symlink.
        std::fs::remove_file(&events_path).unwrap();
        std::fs::rename(&real_target, &events_path).unwrap();

        let (job_id2, _created2) = store.create(&actor("croc"), "create:2").unwrap();
        let job_dir = store.paths.job_dir(&job_id2);
        let real_dir = dir.path().join("elsewhere-job-dir");
        std::fs::rename(&job_dir, &real_dir).unwrap();
        symlink(&real_dir, &job_dir).unwrap();
        let error = store.replay(&job_id2).unwrap_err();
        assert!(matches!(error, JobStoreError::Symlink { .. }), "{error}");
    }

    #[test]
    fn croc_job_store_bounded_lock_timeout_leaves_no_partial_state() {
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path());
        let (job_id, _created) = store.create(&actor("croc"), "create:1").unwrap();

        let lock_path = store.paths.lock_file(&job_id);
        let held = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&lock_path)
            .unwrap();
        fs2::FileExt::lock_exclusive(&held).unwrap();

        let bounded = store_in(dir.path()).with_lock_policy(2, Duration::ZERO);
        let events_path = store.paths.events_file(&job_id);
        let bytes_before = std::fs::metadata(&events_path).unwrap().len();

        let error = bounded
            .append(
                &job_id,
                JobEventType::JobStarted,
                &actor("croc"),
                "start:1",
                1,
                serde_json::Map::new(),
            )
            .unwrap_err();
        assert!(
            matches!(error, JobStoreError::LockTimeout { .. }),
            "{error}"
        );

        let bytes_after = std::fs::metadata(&events_path).unwrap().len();
        assert_eq!(bytes_before, bytes_after);

        fs2::FileExt::unlock(&held).unwrap();
    }

    #[test]
    fn croc_job_store_clock_injection_is_deterministic() {
        fn fixed_clock() -> u64 {
            42
        }
        let dir = tempfile::tempdir().unwrap();
        let store = store_in(dir.path()).with_clock(fixed_clock);
        let (job_id, created) = store.create(&actor("croc"), "create:1").unwrap();
        assert_eq!(created.created_at_ms, 42);
        assert_eq!(created.updated_at_ms, 42);
        let _ = job_id;
    }
}
