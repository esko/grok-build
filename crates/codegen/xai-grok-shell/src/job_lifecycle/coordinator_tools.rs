//! Coordinator tools: the native tool surface (CROC-022 "coordinator
//! tools"). One implementation, shared with the CLI stubs through
//! [`JobLifecycleService`]; tools never hand-build events or state.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use xai_grok_config::croc_job_store::{Actor, ActorKind, JobId};

use super::artifacts::ArtifactKind;
use super::service::JobLifecycleService;
use super::types::JobLifecycleError;

#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error("unknown tool '{0}'")]
    UnknownTool(String),
    #[error("invalid parameters for tool '{0}': {1}")]
    InvalidParameters(String, String),
    #[error(transparent)]
    Lifecycle(#[from] JobLifecycleError),
}

/// Description of one native coordinator tool.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolSpec {
    pub name: String,
    pub description: String,
    pub required_params: Vec<String>,
}

fn spec(name: &str, description: &str, required: &[&str]) -> ToolSpec {
    ToolSpec {
        name: name.to_string(),
        description: description.to_string(),
        required_params: required.iter().map(|s| s.to_string()).collect(),
    }
}

fn require_str(params: &Value, tool: &str, name: &str) -> Result<String, ToolError> {
    params
        .get(name)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| {
            ToolError::InvalidParameters(
                tool.to_string(),
                format!("missing string parameter '{name}'"),
            )
        })
}

fn optional_str(params: &Value, name: &str) -> Option<String> {
    params.get(name).and_then(Value::as_str).map(str::to_string)
}

fn require_job_id(params: &Value, tool: &str) -> Result<JobId, ToolError> {
    let raw = require_str(params, tool, "job_id")?;
    raw.parse::<JobId>().map_err(|error| {
        ToolError::InvalidParameters(tool.to_string(), format!("invalid job id '{raw}': {error}"))
    })
}

/// Executes coordinator tools against an explicit service (tests and
/// embedders).
pub struct CoordinatorTools<'a> {
    service: &'a JobLifecycleService,
}

impl<'a> CoordinatorTools<'a> {
    pub fn new(service: &'a JobLifecycleService) -> Self {
        Self { service }
    }

    /// The tool registry: names, descriptions, and required parameters.
    pub fn list_tools(&self) -> Vec<ToolSpec> {
        vec![
            spec(
                "job_start",
                "Create and start a Croc job; durable acceptance precedes success.",
                &["name", "intent"],
            ),
            spec(
                "job_show",
                "Show a job's materialized state and lifecycle views.",
                &["job_id"],
            ),
            spec("job_pause", "Pause a running job.", &["job_id"]),
            spec("job_resume", "Resume a paused job.", &["job_id"]),
            spec(
                "job_cancel",
                "Cancel a job from any non-terminal state.",
                &["job_id"],
            ),
            spec("job_artifacts", "List a job's artifacts.", &["job_id"]),
            spec(
                "job_steer",
                "Record a coordinator steer instruction durably.",
                &["job_id", "instruction"],
            ),
            spec(
                "job_approve",
                "Record an approval artifact for a job.",
                &["job_id"],
            ),
            spec("job_list", "List all jobs with current state.", &[]),
        ]
    }

    /// Executes one tool. Every tool gates on `croc.jobs_core`, reads or
    /// writes the same materialized state, and returns JSON for the caller.
    pub fn execute(&self, tool_name: &str, params: Value) -> Result<Value, ToolError> {
        let coordinator = Actor {
            kind: ActorKind::Coordinator,
            id: "croc".to_string(),
        };
        match tool_name {
            "job_start" => {
                let name = require_str(&params, "job_start", "name")?;
                let intent = optional_str(&params, "intent").unwrap_or_default();
                let parameters = params.get("parameters").cloned().unwrap_or(Value::Null);
                let key = format!("tool:job_start:{}", uuid::Uuid::new_v4());
                let outcome = self
                    .service
                    .start(&coordinator, &key, &name, &intent, parameters)?;
                Ok(json!({
                    "job_id": outcome.job_id,
                    "state": outcome.materialized.state,
                    "name": outcome.metadata.name,
                    "intent": outcome.metadata.intent,
                }))
            }
            "job_show" => {
                let job_id = require_job_id(&params, "job_show")?;
                let view = self.service.show(&job_id)?;
                Ok(json!({
                    "job_id": view.job_id,
                    "state": view.state,
                    "owner_epoch": view.owner_epoch,
                    "last_sequence": view.last_sequence,
                    "event_count": view.event_count,
                    "metadata": view.metadata,
                    "artifacts": view.artifacts,
                    "approvals": view.approvals,
                    "steer_count": view.steer_count,
                    "last_steer": view.last_steer,
                    "ship_report_present": view.ship_report_present,
                }))
            }
            "job_pause" => {
                let job_id = require_job_id(&params, "job_pause")?;
                let reason = optional_str(&params, "reason").unwrap_or_default();
                let key = format!("tool:job_pause:{job_id}:{reason}");
                let epoch = self.service.current(&job_id)?.owner_epoch;
                let job = self
                    .service
                    .pause(&job_id, &coordinator, &key, epoch, &reason)?;
                Ok(json!({ "job_id": job_id, "state": job.state, "reason": reason }))
            }
            "job_resume" => {
                let job_id = require_job_id(&params, "job_resume")?;
                let key = format!("tool:job_resume:{job_id}");
                let epoch = self.service.current(&job_id)?.owner_epoch;
                let job = self.service.resume(&job_id, &coordinator, &key, epoch)?;
                Ok(json!({ "job_id": job_id, "state": job.state }))
            }
            "job_cancel" => {
                let job_id = require_job_id(&params, "job_cancel")?;
                let reason = optional_str(&params, "reason").unwrap_or_default();
                let key = format!("tool:job_cancel:{job_id}:{reason}");
                let epoch = self.service.current(&job_id)?.owner_epoch;
                let job = self
                    .service
                    .cancel(&job_id, &coordinator, &key, epoch, &reason)?;
                Ok(json!({ "job_id": job_id, "state": job.state, "reason": reason }))
            }
            "job_artifacts" => {
                let job_id = require_job_id(&params, "job_artifacts")?;
                let mut artifacts = self.service.artifacts(&job_id)?;
                if let Some(kind) = optional_str(&params, "kind") {
                    let kind = ArtifactKind::parse(&kind).map_err(|error| {
                        ToolError::InvalidParameters("job_artifacts".to_string(), error.to_string())
                    })?;
                    artifacts.retain(|summary| summary.kind == kind);
                }
                Ok(json!({ "job_id": job_id, "artifacts": artifacts }))
            }
            "job_steer" => {
                let job_id = require_job_id(&params, "job_steer")?;
                let instruction = require_str(&params, "job_steer", "instruction")?;
                let record = self.service.steer(&job_id, &coordinator, &instruction)?;
                Ok(json!({
                    "job_id": job_id,
                    "steer_sequence": record.sequence,
                    "instruction": record.instruction,
                }))
            }
            "job_approve" => {
                let job_id = require_job_id(&params, "job_approve")?;
                let approver =
                    optional_str(&params, "approver").unwrap_or_else(|| "croc".to_string());
                let decision =
                    optional_str(&params, "decision").unwrap_or_else(|| "approved".to_string());
                let comments = optional_str(&params, "comments").unwrap_or_default();
                let approval = self
                    .service
                    .approve(&job_id, &approver, &decision, &comments)?;
                Ok(json!({
                    "job_id": job_id,
                    "approved": true,
                    "decision": approval.decision,
                }))
            }
            "job_list" => {
                let jobs = self.service.list()?;
                Ok(json!({ "jobs": jobs }))
            }
            _ => Err(ToolError::UnknownTool(tool_name.to_string())),
        }
    }
}

/// Executes one coordinator tool against environment-resolved paths.
pub fn execute_coordinator_tool(tool_name: &str, params: Value) -> Result<Value, ToolError> {
    let service = JobLifecycleService::from_env()?;
    CoordinatorTools::new(&service).execute(tool_name, params)
}
