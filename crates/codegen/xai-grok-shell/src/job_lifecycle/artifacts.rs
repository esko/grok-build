//! Job artifacts: typed artifact schemas, the per-job artifact store, and
//! the coordinator steer log.
//!
//! Artifacts live under `<job-dir>/artifacts/` inside the CROC-021 job tree
//! and are written atomically (temp + rename) so a torn write can never
//! leave a half-written artifact. The CROC-021 event log remains the only
//! source of truth for job *state*; artifacts are durable job *outputs*.
//!
//! The WorkPacket schema is owned by CROC-030
//! ([`xai_grok_config::croc_work_packet`]); the ship report schema is owned
//! by CROC-024 and lives in [`super::ship_report`]. Steers are lifecycle
//! *inputs* with no store event type, so they are persisted in a per-job
//! `steers.jsonl` log beside the event log.

use std::io;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use xai_grok_config::croc_job_store::Actor;
use xai_grok_config::croc_work_packet::WorkPacket;
use xai_grok_config::fs_atomic::write_atomically;

use super::delivery::DeliveryReceipt;
use super::delivery_pr::PrReceipt;
use super::ship_report::ShipReport;
use super::types::now_ms;

/// Directory name for artifacts inside a job directory.
pub const ARTIFACTS_DIR_NAME: &str = "artifacts";

/// Canonical artifact kinds. File names are stable so the CLI, tools, and
/// consumers (CROC-024, CROC-034) address artifacts by one name. The
/// finding and gate-result schemas are owned by CROC-034
/// ([`super::findings`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    Intent,
    WorkPacket,
    Diff,
    TestEvidence,
    Finding,
    Approval,
    ShipReport,
    GateResult,
    /// CROC-060: the durable git delivery receipt (`git_receipt.json`).
    DeliveryReceipt,
    /// CROC-062: the durable PR receipt (`pr_receipt.json`), the
    /// idempotency marker for PR create/update and merge.
    PrReceipt,
    /// CROC-066: the job's per-evaluator calibration state
    /// (`calibration.json`, a `Vec<EvaluatorCalibration>`).
    Calibration,
    /// CROC-066: the job's fixed selection protocol (`selection_protocol.json`,
    /// recorded before any evaluation results are observed).
    SelectionProtocol,
}

impl ArtifactKind {
    pub const ALL: [ArtifactKind; 12] = [
        ArtifactKind::Intent,
        ArtifactKind::WorkPacket,
        ArtifactKind::Diff,
        ArtifactKind::TestEvidence,
        ArtifactKind::Finding,
        ArtifactKind::Approval,
        ArtifactKind::ShipReport,
        ArtifactKind::GateResult,
        ArtifactKind::DeliveryReceipt,
        ArtifactKind::PrReceipt,
        ArtifactKind::Calibration,
        ArtifactKind::SelectionProtocol,
    ];

    /// Canonical file name inside the artifacts directory.
    pub fn file_name(self) -> &'static str {
        match self {
            ArtifactKind::Intent => "intent.json",
            ArtifactKind::WorkPacket => "work_packet.json",
            ArtifactKind::Diff => "diff.patch",
            ArtifactKind::TestEvidence => "test_evidence.json",
            ArtifactKind::Finding => "finding.json",
            ArtifactKind::Approval => "approval.json",
            ArtifactKind::ShipReport => "ship_report.md",
            ArtifactKind::GateResult => "gate_result.json",
            ArtifactKind::DeliveryReceipt => "git_receipt.json",
            ArtifactKind::PrReceipt => "pr_receipt.json",
            ArtifactKind::Calibration => "calibration.json",
            ArtifactKind::SelectionProtocol => "selection_protocol.json",
        }
    }

    /// Parses a kind from either its snake_case name ("intent") or its
    /// canonical file name ("intent.json").
    pub fn parse(value: &str) -> Result<Self, ArtifactError> {
        match value {
            "intent" | "intent.json" => Ok(ArtifactKind::Intent),
            "work_packet" | "work_packet.json" => Ok(ArtifactKind::WorkPacket),
            "diff" | "diff.patch" => Ok(ArtifactKind::Diff),
            "test_evidence" | "test_evidence.json" => Ok(ArtifactKind::TestEvidence),
            "finding" | "finding.json" => Ok(ArtifactKind::Finding),
            "approval" | "approval.json" => Ok(ArtifactKind::Approval),
            "ship_report" | "ship_report.md" => Ok(ArtifactKind::ShipReport),
            "gate_result" | "gate_result.json" => Ok(ArtifactKind::GateResult),
            "delivery_receipt" | "git_receipt" | "git_receipt.json" => Ok(ArtifactKind::DeliveryReceipt),
            "pr_receipt" | "pr_receipt.json" => Ok(ArtifactKind::PrReceipt),
            "calibration" | "calibration.json" => Ok(ArtifactKind::Calibration),
            "selection_protocol" | "selection_protocol.json" => Ok(ArtifactKind::SelectionProtocol),
            _ => Err(ArtifactError::UnknownKind(value.to_string())),
        }
    }
}

/// The intent artifact: objective, criteria, constraints, exclusions,
/// decisions, and open questions. CROC-030 refines this schema when it
/// lands coordinator grounding output; the field vocabulary matches
/// AGENTS.md's intent definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IntentArtifact {
    pub objective: String,
    pub acceptance_criteria: Vec<String>,
    pub constraints: Vec<String>,
    pub explicit_exclusions: Vec<String>,
    pub decisions: Vec<String>,
    pub open_questions: Vec<String>,
}

impl IntentArtifact {
    pub fn validate(&self) -> Result<(), ArtifactError> {
        if self.objective.trim().is_empty() {
            return Err(ArtifactError::Invalid(
                "intent objective must not be empty".to_string(),
            ));
        }
        if self.acceptance_criteria.is_empty()
            || self
                .acceptance_criteria
                .iter()
                .any(|criterion| criterion.trim().is_empty())
        {
            return Err(ArtifactError::Invalid(
                "intent acceptance_criteria must contain at least one non-empty criterion"
                    .to_string(),
            ));
        }
        Ok(())
    }
}

/// The diff artifact: the patch a worker produced, plus a summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiffArtifact {
    pub git_patch: String,
    pub changed_files: Vec<String>,
    pub additions: usize,
    pub deletions: usize,
}

/// Test evidence: how a verification command ran and what it reported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestEvidence {
    pub command: String,
    pub passed: bool,
    pub total_tests: u32,
    pub passed_tests: u32,
    pub failed_tests: u32,
    pub ignored_tests: u32,
    pub raw_output: String,
}

impl TestEvidence {
    pub fn validate(&self) -> Result<(), ArtifactError> {
        if self.command.trim().is_empty() {
            return Err(ArtifactError::Invalid(
                "test evidence command must not be empty".to_string(),
            ));
        }
        if self.total_tests != self.passed_tests + self.failed_tests + self.ignored_tests {
            return Err(ArtifactError::Invalid(
                "test evidence counts must sum to total_tests".to_string(),
            ));
        }
        if self.passed && self.failed_tests > 0 {
            return Err(ArtifactError::Invalid(
                "test evidence marked passed with failing tests".to_string(),
            ));
        }
        if !self.passed && self.failed_tests == 0 {
            return Err(ArtifactError::Invalid(
                "test evidence marked failed with no failing tests".to_string(),
            ));
        }
        Ok(())
    }
}

/// The typed finding schema is owned by CROC-034 and lives in
/// [`super::findings`]; re-exported here so the artifact surface stays one
/// import path (`Finding` was the CROC-022 string-fields stub).
pub use super::findings::{Finding, GateResult};

/// A durable approval record for a job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Approval {
    pub approver: String,
    /// Milliseconds since the Unix epoch.
    pub at_ms: u64,
    pub decision: String,
    pub comments: String,
}

impl Approval {
    pub fn validate(&self) -> Result<(), ArtifactError> {
        if self.approver.trim().is_empty() {
            return Err(ArtifactError::Invalid(
                "approval approver must not be empty".to_string(),
            ));
        }
        if self.decision.trim().is_empty() {
            return Err(ArtifactError::Invalid(
                "approval decision must not be empty".to_string(),
            ));
        }
        Ok(())
    }
}

/// Typed view of any artifact, for round-trips and tool responses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum JobArtifact {
    Intent(IntentArtifact),
    WorkPacket(WorkPacket),
    Diff(DiffArtifact),
    TestEvidence(TestEvidence),
    Finding(Finding),
    Approval(Approval),
    ShipReport(ShipReport),
    GateResult(GateResult),
    DeliveryReceipt(DeliveryReceipt),
    PrReceipt(PrReceipt),
}

impl JobArtifact {
    pub fn kind(&self) -> ArtifactKind {
        match self {
            JobArtifact::Intent(_) => ArtifactKind::Intent,
            JobArtifact::WorkPacket(_) => ArtifactKind::WorkPacket,
            JobArtifact::Diff(_) => ArtifactKind::Diff,
            JobArtifact::TestEvidence(_) => ArtifactKind::TestEvidence,
            JobArtifact::Finding(_) => ArtifactKind::Finding,
            JobArtifact::Approval(_) => ArtifactKind::Approval,
            JobArtifact::ShipReport(_) => ArtifactKind::ShipReport,
            JobArtifact::GateResult(_) => ArtifactKind::GateResult,
            JobArtifact::DeliveryReceipt(_) => ArtifactKind::DeliveryReceipt,
            JobArtifact::PrReceipt(_) => ArtifactKind::PrReceipt,
        }
    }
}

/// One artifact present in a job's artifact directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactSummary {
    pub kind: ArtifactKind,
    pub file_name: String,
    pub bytes: u64,
    pub modified_at_ms: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum ArtifactError {
    #[error("unknown artifact kind: {0}")]
    UnknownKind(String),
    #[error("invalid artifact: {0}")]
    Invalid(String),
    #[error("refusing to follow symlink at {path}")]
    Symlink { path: PathBuf },
    #[error("expected a directory at {path}")]
    NotADirectory { path: PathBuf },
    #[error("expected a regular file at {path}")]
    NotARegularFile { path: PathBuf },
    #[error("timed out acquiring steer log lock at {path} after {attempts} attempts")]
    LockTimeout { path: PathBuf, attempts: u32 },
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("failed to serialize artifact: {0}")]
    Serialize(String),
    #[error("invalid artifact json at {path}: {error}")]
    InvalidJson { path: PathBuf, error: String },
}

/// Per-job artifact storage rooted at the job's CROC-021 directory.
#[derive(Debug, Clone)]
pub struct ArtifactStore {
    job_dir: PathBuf,
}

impl ArtifactStore {
    /// Builds a store for the job at `job_dir` (see
    /// [`CrocJobPaths::job_dir`]). The directory is not created until the
    /// first write.
    pub fn new(job_dir: PathBuf) -> Self {
        Self { job_dir }
    }

    pub fn artifacts_dir(&self) -> PathBuf {
        self.job_dir.join(ARTIFACTS_DIR_NAME)
    }

    pub fn path_for(&self, kind: ArtifactKind) -> PathBuf {
        self.artifacts_dir().join(kind.file_name())
    }

    fn ensure_dir_safe(&self) -> Result<(), ArtifactError> {
        let dir = self.artifacts_dir();
        match std::fs::symlink_metadata(&dir) {
            Ok(meta) if meta.file_type().is_symlink() => Err(ArtifactError::Symlink { path: dir }),
            Ok(meta) if !meta.is_dir() => Err(ArtifactError::NotADirectory { path: dir }),
            Ok(_) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => std::fs::create_dir_all(&dir)
                .map_err(|source| ArtifactError::Io { path: dir, source }),
            Err(source) => Err(ArtifactError::Io { path: dir, source }),
        }
    }

    /// Writes `contents` atomically as `kind`'s canonical file.
    pub fn write(&self, kind: ArtifactKind, contents: &str) -> Result<(), ArtifactError> {
        self.ensure_dir_safe()?;
        let path = self.path_for(kind);
        write_atomically(&path, contents, None).map_err(|source| ArtifactError::Io { path, source })
    }

    /// Serializes `value` as pretty JSON and writes it atomically.
    pub fn write_json<T: Serialize>(
        &self,
        kind: ArtifactKind,
        value: &T,
    ) -> Result<(), ArtifactError> {
        let json = serde_json::to_string_pretty(value)
            .map_err(|error| ArtifactError::Serialize(error.to_string()))?;
        self.write(kind, &format!("{json}\n"))
    }

    /// Reads `kind`'s canonical file, if present.
    pub fn read(&self, kind: ArtifactKind) -> Result<Option<String>, ArtifactError> {
        let path = self.path_for(kind);
        match std::fs::symlink_metadata(&path) {
            Ok(meta) if meta.file_type().is_symlink() => Err(ArtifactError::Symlink { path }),
            Ok(meta) if !meta.is_file() => Err(ArtifactError::NotARegularFile { path }),
            Ok(_) => std::fs::read_to_string(&path)
                .map(Some)
                .map_err(|source| ArtifactError::Io { path, source }),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(source) => Err(ArtifactError::Io { path, source }),
        }
    }

    /// Reads and deserializes `kind`'s canonical file, if present.
    pub fn read_json<T: serde::de::DeserializeOwned>(
        &self,
        kind: ArtifactKind,
    ) -> Result<Option<T>, ArtifactError> {
        match self.read(kind)? {
            None => Ok(None),
            Some(text) => {
                serde_json::from_str(&text)
                    .map(Some)
                    .map_err(|error| ArtifactError::InvalidJson {
                        path: self.path_for(kind),
                        error: error.to_string(),
                    })
            }
        }
    }

    /// Lists known artifacts. Unknown files are preserved on disk but not
    /// listed (a forward reader must not corrupt what it does not know);
    /// a symlinked entry is a hard error.
    pub fn list(&self) -> Result<Vec<ArtifactSummary>, ArtifactError> {
        let dir = self.artifacts_dir();
        let entries = match std::fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => return Err(ArtifactError::Io { path: dir, source }),
        };
        let mut out = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|source| ArtifactError::Io {
                path: dir.clone(),
                source,
            })?;
            let path = entry.path();
            let Some(name) = entry.file_name().to_str().map(|s| s.to_string()) else {
                continue;
            };
            let Ok(kind) = ArtifactKind::parse(&name) else {
                continue;
            };
            let meta = std::fs::symlink_metadata(&path).map_err(|source| ArtifactError::Io {
                path: path.clone(),
                source,
            })?;
            if meta.file_type().is_symlink() {
                return Err(ArtifactError::Symlink { path });
            }
            if !meta.is_file() {
                continue;
            }
            out.push(ArtifactSummary {
                kind,
                file_name: name,
                bytes: meta.len(),
                modified_at_ms: meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(0),
            });
        }
        out.sort_by_key(|summary| summary.file_name.clone());
        Ok(out)
    }
}

// ---------------------------------------------------------------------------
// Coordinator steer log
// ---------------------------------------------------------------------------

/// A steer instruction recorded by the coordinator. Steers are lifecycle
/// *inputs*, persisted in a per-job `steers.jsonl` log beside the CROC-021
/// event log (which has no steer event type). Durable before the tool
/// reports success.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SteerRecord {
    pub sequence: u64,
    /// Milliseconds since the Unix epoch.
    pub steered_at_ms: u64,
    pub actor: Actor,
    pub instruction: String,
}

const STEERS_LOG_NAME: &str = "steers.jsonl";
const STEER_LOCK_ATTEMPTS: u32 = 50;
const STEER_LOCK_RETRY_DELAY: std::time::Duration = std::time::Duration::from_millis(20);

/// Path of a job's steer log.
pub fn steer_log_path(job_dir: &Path) -> PathBuf {
    job_dir.join(STEERS_LOG_NAME)
}

fn check_steer_path_safe(path: &Path) -> Result<(), ArtifactError> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => Err(ArtifactError::Symlink {
            path: path.to_path_buf(),
        }),
        Ok(meta) if !meta.is_file() => Err(ArtifactError::NotARegularFile {
            path: path.to_path_buf(),
        }),
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(ArtifactError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// Reads a job's steer records, oldest first.
pub fn read_steer_records(job_dir: &Path) -> Result<Vec<SteerRecord>, ArtifactError> {
    let path = steer_log_path(job_dir);
    check_steer_path_safe(&path)?;
    match std::fs::read_to_string(&path) {
        Ok(text) => {
            let mut records = Vec::new();
            for (index, line) in text.lines().enumerate() {
                if line.trim().is_empty() {
                    continue;
                }
                let record: SteerRecord =
                    serde_json::from_str(line).map_err(|error| ArtifactError::InvalidJson {
                        path: path.clone(),
                        error: format!("line {}: {error}", index + 1),
                    })?;
                records.push(record);
            }
            Ok(records)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(source) => Err(ArtifactError::Io { path, source }),
    }
}

/// Appends one steer record durably (fsync before returning). The sequence
/// is computed under an exclusive file lock so concurrent writers cannot
/// produce duplicate sequences.
pub fn steer_log_append(
    job_dir: &Path,
    actor: &Actor,
    instruction: &str,
) -> Result<SteerRecord, ArtifactError> {
    if instruction.trim().is_empty() {
        return Err(ArtifactError::Invalid(
            "steer instruction must not be empty".to_string(),
        ));
    }
    let path = steer_log_path(job_dir);
    check_steer_path_safe(&path)?;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|source| ArtifactError::Io {
            path: path.clone(),
            source,
        })?;
    lock_steer_log(&file, &path)?;
    let existing = read_steer_records(job_dir)?;
    let record = SteerRecord {
        sequence: existing.len() as u64 + 1,
        steered_at_ms: now_ms(),
        actor: actor.clone(),
        instruction: instruction.to_string(),
    };
    let mut line = serde_json::to_string(&record)
        .map_err(|error| ArtifactError::Serialize(error.to_string()))?;
    line.push('\n');
    use std::io::Write as _;
    file.write_all(line.as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|source| ArtifactError::Io {
            path: path.clone(),
            source,
        })?;
    file.unlock().map_err(|source| ArtifactError::Io {
        path: path.clone(),
        source,
    })?;
    Ok(record)
}

/// Bounded, observable lock acquisition: `STEER_LOCK_ATTEMPTS` tries of
/// `STEER_LOCK_RETRY_DELAY` apart, then a typed timeout.
fn lock_steer_log(file: &std::fs::File, path: &Path) -> Result<(), ArtifactError> {
    use fs2::FileExt as _;
    for attempt in 1..=STEER_LOCK_ATTEMPTS {
        match file.try_lock_exclusive() {
            Ok(()) => return Ok(()),
            Err(_) if attempt < STEER_LOCK_ATTEMPTS => {
                std::thread::sleep(STEER_LOCK_RETRY_DELAY);
            }
            Err(_) => {
                return Err(ArtifactError::LockTimeout {
                    path: path.to_path_buf(),
                    attempts: STEER_LOCK_ATTEMPTS,
                });
            }
        }
    }
    unreachable!("the loop always returns")
}
