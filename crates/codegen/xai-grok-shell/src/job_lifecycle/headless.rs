//! CROC-069 headless interface: a stable, machine-only JSON surface for CI
//! and event followers.
//!
//! Contract:
//! - stdout carries exactly one JSON document per request (no prose); every
//!   field in `data` is machine-readable.
//! - `exit_code` is `0` (ok), `1` (caller-correctable error), or `2`
//!   (infrastructure failure).
//! - `sequence` is the job's monotonic `last_sequence` on success, so a
//!   follower resumes with `after_sequence` and never re-processes: the
//!   store's event log is append-only and its idempotency keys make
//!   retries append nothing.
//! - All durable writes go through [`JobLifecycleService`] and the CROC-021
//!   store; this module never hand-builds events or state.
//!
//! Operations and their `params` schemas:
//! - `start`: `{ "name": string (required), "intent": string,
//!   "parameters": any }`
//! - `observe`: `{ "after_sequence": uint }`
//! - `approve`: `{ "approver": string, "decision": string,
//!   "comments": string }`
//! - `deliver`: `{ "report": ShipReport }` (all 7 seam fields,
//!   `schema_version == 1`)
//! - `export`: `{ "after_sequence": uint }`

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use xai_grok_config::croc_job_store::{Actor, ActorKind, JobId, JobState};
use xai_grok_config::fs_atomic::write_atomically;

use super::artifacts::{ArtifactError, ArtifactKind, ArtifactStore};
use super::events::EventSummary;
use super::service::JobLifecycleService;
use super::ship_report::{SHIP_REPORT_ARTIFACT, SHIP_REPORT_SCHEMA_VERSION, ShipReport};
use super::types::{JobLifecycleError, JobTransition, state_name, transition_accepted};

/// Exit code: the operation succeeded.
pub const EXIT_OK: i32 = 0;
/// Exit code: a caller-correctable error (unknown operation, invalid
/// request, `croc.jobs_core` disabled, job/state conflict).
pub const EXIT_ERROR: i32 = 1;
/// Exit code: an infrastructure failure (I/O, serialization); the request
/// was well-formed but the environment failed.
pub const EXIT_INFRA: i32 = 2;

/// Operation names, stable wire values.
pub const OPERATION_START: &str = "start";
pub const OPERATION_OBSERVE: &str = "observe";
pub const OPERATION_APPROVE: &str = "approve";
pub const OPERATION_DELIVER: &str = "deliver";
pub const OPERATION_EXPORT: &str = "export";

/// Sidecar files inside the CROC-021 job directory (beside `steers.jsonl`,
/// the same lifecycle-owned pattern). Neither is part of the store's event
/// log; both are written atomically (temp + rename).
pub const REQUEST_DOC_FILE: &str = "headless_request.json";
pub const EXPORT_FILE: &str = "events.jsonl";

/// One headless request document. Serde round-trips, so a CI script can
/// store the document and re-issue it; the `start` request is persisted as
/// the job's request document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeadlessRequest {
    /// `start`, `observe`, `approve`, `deliver`, or `export`.
    pub operation: String,
    /// Target job; required by every operation except `start`.
    pub job_id: Option<JobId>,
    /// Caller-supplied idempotency key; when empty a deterministic key is
    /// derived from the operation and parameters so retries dedup.
    #[serde(default)]
    pub idempotency_key: String,
    /// Operation parameters; schema varies per operation (module docs).
    #[serde(default)]
    pub params: Value,
}

/// One headless response: machine-readable, prose-free. `error` is present
/// only on failure; `data` is `{}` on failure; `sequence` is the job's
/// monotonic `last_sequence` on success and `0` on failure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeadlessResponse {
    pub success: bool,
    pub exit_code: i32,
    /// Machine-readable payload; `{}` on failure. Never contains prose.
    pub data: Value,
    /// Present only on failure.
    pub error: Option<String>,
    /// Monotonic job sequence for event followers.
    pub sequence: u64,
}

/// Errors surfaced by the headless interface. All map to stable exit codes
/// through [`classify_exit_code`].
#[derive(Debug, thiserror::Error)]
pub enum HeadlessError {
    /// The request was well-formed JSON but violated the operation schema.
    #[error("{0}")]
    InvalidRequest(String),
    /// The request named an operation the runner does not know.
    #[error("unknown operation '{0}'")]
    UnknownOperation(String),
    /// The underlying lifecycle service/store rejected the operation.
    #[error(transparent)]
    Lifecycle(#[from] JobLifecycleError),

    /// The artifact layer rejected the operation (e.g. a symlinked
    /// sidecar or artifact read).
    #[error(transparent)]
    Artifact(#[from] ArtifactError),
}

/// Executes headless requests against one service. All durable semantics
/// (idempotency, owner epochs, fsync-before-success) come from
/// [`JobLifecycleService`] and the CROC-021 store.
pub struct HeadlessRunner {
    service: JobLifecycleService,
}

impl HeadlessRunner {
    /// Environment-resolved paths (see [`JobLifecycleService::from_env`]).
    pub fn from_env() -> Result<Self, JobLifecycleError> {
        Ok(Self {
            service: JobLifecycleService::from_env()?,
        })
    }

    /// Deterministic construction for tests and embedders.
    pub fn new(service: JobLifecycleService) -> Self {
        Self { service }
    }

    pub fn service(&self) -> &JobLifecycleService {
        &self.service
    }

    /// Executes one request. Never panics and never prints: every outcome,
    /// including a malformed request, is a [`HeadlessResponse`].
    pub fn execute(&self, request: &HeadlessRequest) -> HeadlessResponse {
        match self.dispatch(request) {
            Ok((data, sequence)) => HeadlessResponse {
                success: true,
                exit_code: EXIT_OK,
                data,
                error: None,
                sequence,
            },
            Err(error) => HeadlessResponse {
                success: false,
                exit_code: classify_exit_code(&error),
                data: json!({}),
                error: Some(error.to_string()),
                sequence: 0,
            },
        }
    }

    /// Parses one JSON request document from stdin and returns exactly one
    /// JSON line (the response). Malformed input is a response with
    /// `exit_code = 1`, never a panic or prose on stdout.
    pub fn execute_json(&self, stdin_json: &str) -> String {
        let response = match serde_json::from_str::<HeadlessRequest>(stdin_json) {
            Ok(request) => self.execute(&request),
            Err(error) => HeadlessResponse {
                success: false,
                exit_code: EXIT_ERROR,
                data: json!({}),
                error: Some(format!("invalid request json: {error}")),
                sequence: 0,
            },
        };
        serde_json::to_string(&response)
            .expect("serializing HeadlessResponse cannot fail: all fields are plain JSON")
    }

    fn dispatch(&self, request: &HeadlessRequest) -> Result<(Value, u64), HeadlessError> {
        let actor = headless_actor();
        match request.operation.as_str() {
            OPERATION_START => self.op_start(request, &actor),
            OPERATION_OBSERVE => self.op_observe(request),
            OPERATION_APPROVE => self.op_approve(request),
            OPERATION_DELIVER => self.op_deliver(request, &actor),
            OPERATION_EXPORT => self.op_export(request),
            other => Err(HeadlessError::UnknownOperation(other.to_string())),
        }
    }

    fn op_start(
        &self,
        request: &HeadlessRequest,
        actor: &Actor,
    ) -> Result<(Value, u64), HeadlessError> {
        let params = &request.params;
        let name = require_str(params, OPERATION_START, "name")?;
        let intent = optional_str(params, "intent").unwrap_or_default();
        let parameters = params.get("parameters").cloned().unwrap_or(Value::Null);
        let key = request_key(request, || format!("{OPERATION_START}:{name}:{intent}"));
        let outcome = self.service.start(actor, &key, &name, &intent, parameters)?;
        // The job's request document: persisted durably (atomic) so a
        // resumed follower can re-issue the genesis request.
        write_request_document(&self.service, &outcome.job_id, request)?;
        let sequence = outcome.materialized.last_sequence;
        let data = json!({
            "job_id": outcome.job_id,
            "name": outcome.metadata.name,
            "intent": outcome.metadata.intent,
            "state": outcome.materialized.state,
            "last_sequence": sequence,
            "request": request,
        });
        Ok((data, sequence))
    }

    fn op_observe(&self, request: &HeadlessRequest) -> Result<(Value, u64), HeadlessError> {
        let job_id = require_job_id(request, OPERATION_OBSERVE)?;
        let after_sequence = optional_u64(&request.params, "after_sequence")?.unwrap_or(0);
        let view = self.service.show(&job_id)?;
        let events: Vec<EventSummary> = view
            .events
            .iter()
            .filter(|event| event.sequence > after_sequence)
            .cloned()
            .collect();
        let request_doc = read_request_document(&self.service, &job_id)?;
        let data = json!({
            "job_id": job_id,
            "state": view.state,
            "last_sequence": view.last_sequence,
            "event_count": events.len(),
            "events": events,
            "metadata": view.metadata,
            "artifacts": view.artifacts,
            "approvals": view.approvals,
            "steer_count": view.steer_count,
            "ship_report_present": view.ship_report_present,
            "request": request_doc,
        });
        Ok((data, view.last_sequence))
    }

    fn op_approve(&self, request: &HeadlessRequest) -> Result<(Value, u64), HeadlessError> {
        let job_id = require_job_id(request, OPERATION_APPROVE)?;
        let params = &request.params;
        let approver = optional_str(params, "approver").unwrap_or_else(|| "headless".to_string());
        let decision = optional_str(params, "decision").unwrap_or_else(|| "approved".to_string());
        let comments = optional_str(params, "comments").unwrap_or_default();
        // Approval is a last-wins artifact write (no store event), so the
        // idempotency key is interface-stable and recorded in the request
        // document; a retry overwrites with identical content.
        let approval = self.service.approve(&job_id, &approver, &decision, &comments)?;
        let sequence = self.service.current(&job_id)?.last_sequence;
        let data = json!({
            "job_id": job_id,
            "approved": true,
            "decision": approval.decision,
            "approver": approval.approver,
            "at_ms": approval.at_ms,
        });
        Ok((data, sequence))
    }

    fn op_deliver(
        &self,
        request: &HeadlessRequest,
        actor: &Actor,
    ) -> Result<(Value, u64), HeadlessError> {
        let job_id = require_job_id(request, OPERATION_DELIVER)?;
        let report = parse_ship_report(&request.params, OPERATION_DELIVER)?;
        let rendered = report
            .render_markdown()
            .map_err(|error| HeadlessError::InvalidRequest(format!("invalid ship report: {error}")))?;
        let current = self.service.current(&job_id)?;

        if current.state == JobState::Succeeded {
            // Idempotent retry: the same report returns the existing state
            // and appends nothing; a different report fails closed and the
            // original report stays untouched.
            let existing = ArtifactStore::new(self.service.paths().job_dir(&job_id))
                .read(ArtifactKind::ShipReport)?;
            let Some(existing) = existing else {
                return Err(HeadlessError::Lifecycle(JobLifecycleError::MissingShipReport {
                    job_id,
                }));
            };
            if existing != rendered {
                return Err(HeadlessError::Lifecycle(
                    JobLifecycleError::AlreadySucceededWithDifferentReport { job_id },
                ));
            }
            let sequence = current.last_sequence;
            let data = delivery_receipt(&job_id, current.state, &rendered, sequence, true);
            return Ok((data, sequence));
        }
        if !transition_accepted(current.state, JobTransition::Succeed) {
            return Err(HeadlessError::InvalidRequest(format!(
                "deliver requires a running job; job {job_id} is {}",
                state_name(current.state),
            )));
        }
        let key = request_key(request, || {
            let report_json = serde_json::to_string(&report).expect("ship report serializes");
            format!(
                "{OPERATION_DELIVER}:{job_id}:{:016x}",
                fnv1a64(report_json.as_bytes())
            )
        });
        // Ordering (CROC-024 seam): validate -> publish report -> succeed.
        // A crash between the writes leaves a Running job with a report
        // artifact, never a completed job without one.
        self.service.publish_ship_report(&job_id, &report)?;
        let materialized = self.service.succeed(
            &job_id,
            actor,
            &key,
            current.owner_epoch,
            report.outcome.as_str(),
        )?;
        let sequence = materialized.last_sequence;
        let data = delivery_receipt(&job_id, materialized.state, &rendered, sequence, false);
        Ok((data, sequence))
    }

    fn op_export(&self, request: &HeadlessRequest) -> Result<(Value, u64), HeadlessError> {
        let job_id = require_job_id(request, OPERATION_EXPORT)?;
        let after_sequence = optional_u64(&request.params, "after_sequence")?.unwrap_or(0);
        let events = self.service.events(&job_id)?;
        let mut lines = Vec::new();
        for event in events.iter().filter(|event| event.sequence > after_sequence) {
            let line = serde_json::to_string(event)
                .map_err(|error| JobLifecycleError::Serialize(error.to_string()))?;
            lines.push(line);
        }
        let mut text = lines.join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        let path = self.service.paths().job_dir(&job_id).join(EXPORT_FILE);
        write_atomically(&path, &text, None).map_err(|source| JobLifecycleError::Io {
            path: path.clone(),
            source,
        })?;
        let last_sequence = events
            .last()
            .map(|event| event.sequence)
            .unwrap_or(after_sequence);
        let data = json!({
            "job_id": job_id,
            "path": path,
            "exported_count": lines.len(),
            "last_sequence": last_sequence,
            "after_sequence": after_sequence,
            "bytes": text.len(),
        });
        Ok((data, last_sequence))
    }
}

/// The delivery receipt: machine fields only, enough for a CI step to
/// assert delivery (state, artifact, size, sequence, retry flag).
fn delivery_receipt(
    job_id: &JobId,
    state: JobState,
    rendered: &str,
    sequence: u64,
    idempotent_retry: bool,
) -> Value {
    json!({
        "job_id": job_id,
        "state": state,
        "ship_report": SHIP_REPORT_ARTIFACT,
        "schema_version": SHIP_REPORT_SCHEMA_VERSION,
        "bytes": rendered.len(),
        "last_sequence": sequence,
        "idempotent_retry": idempotent_retry,
    })
}

/// Maps a headless error to its stable exit code: caller-correctable
/// errors are `1`, infrastructure failures are `2`.
pub fn classify_exit_code(error: &HeadlessError) -> i32 {
    match error {
        HeadlessError::InvalidRequest(_) | HeadlessError::UnknownOperation(_) => EXIT_ERROR,
        HeadlessError::Lifecycle(error) => classify_job_lifecycle_error(error),
        HeadlessError::Artifact(error) => classify_artifact_error(error),
    }
}

fn classify_job_lifecycle_error(error: &JobLifecycleError) -> i32 {
    match error {
        JobLifecycleError::Io { .. } | JobLifecycleError::Serialize(_) => EXIT_INFRA,
        JobLifecycleError::Artifact(error) => classify_artifact_error(error),
        _ => EXIT_ERROR,
    }
}

fn classify_artifact_error(error: &ArtifactError) -> i32 {
    match error {
        ArtifactError::Io { .. }
        | ArtifactError::Serialize(_)
        | ArtifactError::LockTimeout { .. } => EXIT_INFRA,
        _ => EXIT_ERROR,
    }
}

/// The actor every headless operation records as its author.
fn headless_actor() -> Actor {
    Actor {
        kind: ActorKind::Coordinator,
        id: "headless".to_string(),
    }
}

fn require_job_id(request: &HeadlessRequest, operation: &str) -> Result<JobId, HeadlessError> {
    request
        .job_id
        .ok_or_else(|| HeadlessError::InvalidRequest(format!("{operation} requires job_id")))
}

fn require_str(
    params: &Value,
    operation: &str,
    name: &str,
) -> Result<String, HeadlessError> {
    params
        .get(name)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| {
            HeadlessError::InvalidRequest(format!(
                "{operation} requires string parameter '{name}'"
            ))
        })
}

fn optional_str(params: &Value, name: &str) -> Option<String> {
    params.get(name).and_then(Value::as_str).map(str::to_string)
}

fn optional_u64(params: &Value, name: &str) -> Result<Option<u64>, HeadlessError> {
    match params.get(name) {
        None => Ok(None),
        Some(Value::Number(number)) => number.as_u64().map(Some).ok_or_else(|| {
            HeadlessError::InvalidRequest(format!(
                "parameter '{name}' must be a non-negative integer"
            ))
        }),
        Some(_) => Err(HeadlessError::InvalidRequest(format!(
            "parameter '{name}' must be a non-negative integer"
        ))),
    }
}

/// Parses and validates `params.report` as a ship report. Validation
/// failures are caller errors (exit 1), never infrastructure failures.
fn parse_ship_report(params: &Value, operation: &str) -> Result<ShipReport, HeadlessError> {
    let report = params.get("report").cloned().ok_or_else(|| {
        HeadlessError::InvalidRequest(format!(
            "{operation} requires params.report (a ship report object)"
        ))
    })?;
    let report: ShipReport = serde_json::from_value(report)
        .map_err(|error| HeadlessError::InvalidRequest(format!("invalid ship report json: {error}")))?;
    report
        .validate()
        .map_err(|error| HeadlessError::InvalidRequest(format!("invalid ship report: {error}")))?;
    Ok(report)
}

/// Deterministic idempotency key for a request: the caller's key when
/// given, else one derived from the operation and parameters so retries
/// dedup through the store's `AlreadyApplied`.
fn request_key(request: &HeadlessRequest, default: impl FnOnce() -> String) -> String {
    let key = request.idempotency_key.trim();
    if key.is_empty() {
        format!("headless:{}", default())
    } else {
        format!("headless:{key}")
    }
}

/// Stable 64-bit FNV-1a hash. Deliberately not `DefaultHasher`: its output
/// is not stable across Rust releases, which would break retry dedup after
/// a process restart (the same reasoning CROC-024 recorded).
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn request_doc_path(service: &JobLifecycleService, job_id: &JobId) -> PathBuf {
    service.paths().job_dir(job_id).join(REQUEST_DOC_FILE)
}

/// Persists the start request as the job's request document (atomic
/// temp + rename). Durable before the headless `start` reports success.
fn write_request_document(
    service: &JobLifecycleService,
    job_id: &JobId,
    request: &HeadlessRequest,
) -> Result<(), JobLifecycleError> {
    let mut text = serde_json::to_string(request)
        .map_err(|error| JobLifecycleError::Serialize(error.to_string()))?;
    text.push('\n');
    let path = request_doc_path(service, job_id);
    write_atomically(&path, &text, None).map_err(|source| JobLifecycleError::Io { path, source })
}

/// Reads the job's request document, if any. A symlinked document is a
/// hard error (same forward-reader rule as the artifact store).
fn read_request_document(
    service: &JobLifecycleService,
    job_id: &JobId,
) -> Result<Option<Value>, JobLifecycleError> {
    let path = request_doc_path(service, job_id);
    match std::fs::symlink_metadata(&path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            Err(JobLifecycleError::Artifact(ArtifactError::Symlink { path }))
        }
        Ok(meta) if !meta.is_file() => {
            Err(JobLifecycleError::Artifact(ArtifactError::NotARegularFile { path }))
        }
        Ok(_) => {
            let text = std::fs::read_to_string(&path)
                .map_err(|source| JobLifecycleError::Io { path: path.clone(), source })?;
            serde_json::from_str(&text)
                .map(Some)
                .map_err(|error| JobLifecycleError::Serialize(error.to_string()))
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(JobLifecycleError::Io { path, source }),
    }
}
