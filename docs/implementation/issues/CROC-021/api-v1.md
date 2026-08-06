# CROC-021 job store — public API v1

Extracted verbatim from `crates/codegen/xai-grok-config/src/croc_job_store.rs` at commit `40c39f4`
and cross-checked against the source: all public methods, constants, and error variants match.

This is the contract CROC-022 builds on. Do not reimplement the event log, replay, idempotency, or
owner-epoch logic — call this module. Job state lives under `$XDG_DATA_HOME/croc/jobs/<job-id>/`.

The module is not yet re-exported through `crates/codegen/xai-grok-shell/src/croc/mod.rs`; whoever
needs it from the shell adds that one line.

# Section 1: Public types

## pub struct CrocJobPaths
- `data_dir: PathBuf` (private field)

## pub struct JobId
- `JobId(uuid::Uuid)` (transparent newtype, private field)

## pub enum JobState
- `Created`
- `Running`
- `Paused`
- `Cancelled`
- `Succeeded`
- `Failed`

## pub enum ActorKind
- `Coordinator`
- `Worker`
- `User`
- `System`

## pub struct Actor
- `pub kind: ActorKind`
- `pub id: String`

## pub enum JobEventType
- `JobCreated`
- `OwnershipAcquired`
- `JobStarted`
- `JobPaused`
- `JobResumed`
- `JobCancelled`
- `JobSucceeded`
- `JobFailed`

## pub struct JobEvent
- `pub schema_version: u32`
- `pub job_id: JobId`
- `pub sequence: u64`
- `pub recorded_at_ms: u64`
- `pub event_type: JobEventType`
- `pub actor: Actor`
- `pub idempotency_key: String`
- `pub owner_epoch: u64`
- `pub payload: serde_json::Map<String, Value>`
- `pub unknown: BTreeMap<String, Value>`

## pub struct MaterializedJob
- `pub schema_version: u32`
- `pub job_id: JobId`
- `pub state: JobState`
- `pub last_sequence: u64`
- `pub owner_epoch: u64`
- `pub created_at_ms: u64`
- `pub updated_at_ms: u64`

## pub enum AppendOutcome
- `Appended(MaterializedJob)`
- `AlreadyApplied { sequence: u64, job: MaterializedJob }`

## pub struct JobStore
- `paths: CrocJobPaths` (private field)
- `now_ms: fn() -> u64` (private field)
- `lock_policy: LockPolicy` (private field)

# Section 2: Public constants

- `pub const JOB_EVENT_SCHEMA_VERSION: u32 = 1`
- `pub const JOB_STATE_SCHEMA_VERSION: u32 = 1`
- `pub const MAX_EVENTS_PER_JOB: usize = 100_000`
- `pub const MAX_EVENTS_BYTES: u64 = 64 * 1024 * 1024`

# Section 3: Public methods

## impl CrocJobPaths

- `pub fn new(data_dir: PathBuf) -> Self`
- `pub fn from_env() -> Result<Self, JobStoreError>`
- `pub fn data_dir(&self) -> &Path`
- `pub fn jobs_dir(&self) -> PathBuf`
- `pub fn job_dir(&self, id: &JobId) -> PathBuf`
- `pub fn events_file(&self, id: &JobId) -> PathBuf`
- `pub fn state_file(&self, id: &JobId) -> PathBuf`
- `pub fn lock_file(&self, id: &JobId) -> PathBuf`

## impl JobStore

- `pub fn new(paths: CrocJobPaths) -> Self`
- `pub fn create(&self, actor: &Actor, idempotency_key: &str) -> Result<(JobId, MaterializedJob), JobStoreError>`
- `pub fn append(&self, job_id: &JobId, event_type: JobEventType, actor: &Actor, idempotency_key: &str, expected_owner_epoch: u64, payload: serde_json::Map<String, Value>) -> Result<AppendOutcome, JobStoreError>`
- `pub fn acquire_ownership(&self, job_id: &JobId, actor: &Actor, idempotency_key: &str) -> Result<(u64, MaterializedJob), JobStoreError>`
- `pub fn load(&self, job_id: &JobId) -> Result<MaterializedJob, JobStoreError>`
- `pub fn replay(&self, job_id: &JobId) -> Result<(Vec<JobEvent>, MaterializedJob), JobStoreError>`
- `pub fn list(&self) -> Result<Vec<JobId>, JobStoreError>`

# Section 4: Error variants

- `RelativeDataDir { path: PathBuf }` — "XDG_DATA_HOME must be an absolute path, got {path:?}"
- `NoPlatformDataDir` — "could not resolve a platform data directory"
- `NonUtf8Path { path: PathBuf }` — "path is not valid UTF-8: {path:?}"
- `Symlink { path: PathBuf }` — "refusing to follow symlink at {path}"
- `NotADirectory { path: PathBuf }` — "expected a directory at {path}"
- `NotARegularFile { path: PathBuf }` — "expected a regular file at {path}"
- `InvalidJobId { value: String }` — "invalid job id: {value:?}"
- `JobNotFound { job_id: JobId }` — "job not found: {job_id}"
- `EmptyActorId` — "actor id must not be empty"
- `ActorIdTooLong { len: usize }` — "actor id too long ({len} chars, max {MAX_ACTOR_ID_CHARS})"
- `EmptyIdempotencyKey` — "idempotency key must not be empty"
- `IdempotencyKeyTooLong { len: usize }` — "idempotency key too long ({len} chars, max {MAX_IDEMPOTENCY_KEY_CHARS})"
- `SequenceGap { job_id: JobId, expected: u64, actual: u64 }` — "sequence gap for job {job_id}: expected {expected}, found {actual}"
- `CorruptEventLine { path: PathBuf, line: usize, error: String }` — "corrupt event line in {path} at line {line}: {error}"
- `UnsupportedEventSchemaVersion { found: u32 }` — "unsupported job event schema version: {found}"
- `InvalidTransition { from: Option<JobState>, event: JobEventType }` — "invalid transition: {event:?} from {from:?}"
- `StaleOwner { expected: u64, current: u64 }` — "stale owner epoch: expected {expected}, current {current}"
- `SecretKeyRejected { key: String }` — "payload contains a credential-shaped key: {key}"
- `TooManyEvents { job_id: JobId, limit: usize }` — "job {job_id} exceeds the maximum of {limit} events"
- `EventsTooLarge { path: PathBuf, limit: u64 }` — "events file at {path} exceeds {limit} bytes"
- `LockTimeout { path: PathBuf, attempts: u32 }` — "timed out acquiring lock at {path} after {attempts} attempts"
- `Io { path: PathBuf, source: std::io::Error }` — "io error at {path}: {source}"
- `Serialize { job_id: JobId, error: String }` — "failed to serialize job {job_id}: {error}"
