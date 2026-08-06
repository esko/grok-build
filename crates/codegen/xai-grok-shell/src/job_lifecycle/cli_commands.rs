//! CLI command stubs for `croc job ...` (CROC-022). The clap wiring for the
//! command surface lives in the pager (owned by CROC-020); this module is
//! the domain command schema and handler the CLI and the coordinator tools
//! build on. Every stub reads the same materialized state through
//! [`JobLifecycleService`] and enforces the `croc.jobs_core` gate.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use xai_grok_config::croc_job_store::{Actor, ActorKind, JobId};

use super::artifacts::ArtifactKind;
use super::service::{JobLifecycleService, LifecycleView};
use super::types::{JobLifecycleError, now_ms, state_name};

/// One `croc job ...` subcommand. Serde round-trips so a future pager can
/// serialize commands for replay or tests.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum CrocJobSubcommand {
    Start {
        name: String,
        intent: String,
        #[serde(default)]
        parameters: Value,
    },
    Show {
        job_id: JobId,
    },
    Pause {
        job_id: JobId,
        reason: Option<String>,
    },
    Resume {
        job_id: JobId,
    },
    Cancel {
        job_id: JobId,
        reason: Option<String>,
    },
    Artifacts {
        job_id: JobId,
        kind: Option<ArtifactKind>,
    },
    List,
}

/// The CLI-facing result of one subcommand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CliCommandResult {
    pub success: bool,
    pub message: String,
    pub job_id: Option<String>,
    pub data: Value,
}

impl CliCommandResult {
    fn ok(message: String, job_id: Option<JobId>, data: Value) -> Self {
        Self {
            success: true,
            message,
            job_id: job_id.map(|id| id.to_string()),
            data,
        }
    }
}

/// Handles a `croc job ...` subcommand using environment-resolved paths.
pub fn handle_cli_subcommand(
    cmd: CrocJobSubcommand,
) -> Result<CliCommandResult, JobLifecycleError> {
    let service = JobLifecycleService::from_env()?;
    handle_cli_subcommand_with(&service, cmd)
}

/// Handles a `croc job ...` subcommand against an explicit service (tests
/// and embedders).
pub fn handle_cli_subcommand_with(
    service: &JobLifecycleService,
    cmd: CrocJobSubcommand,
) -> Result<CliCommandResult, JobLifecycleError> {
    let user = Actor {
        kind: ActorKind::User,
        id: "croc-cli".to_string(),
    };
    match cmd {
        CrocJobSubcommand::Start {
            name,
            intent,
            parameters,
        } => {
            let key = format!("cli:start:{}:{}", std::process::id(), now_ms());
            let outcome = service.start(&user, &key, &name, &intent, parameters)?;
            Ok(CliCommandResult::ok(
                format!("Created and started job {}", outcome.job_id),
                Some(outcome.job_id),
                json!({
                    "job_id": outcome.job_id,
                    "name": outcome.metadata.name,
                    "intent": outcome.metadata.intent,
                    "state": outcome.materialized.state,
                }),
            ))
        }
        CrocJobSubcommand::Show { job_id } => {
            let view: LifecycleView = service.show(&job_id)?;
            Ok(CliCommandResult::ok(
                format!("Job {} is {}", job_id, state_name(view.state)),
                Some(job_id),
                json!({ "job": view }),
            ))
        }
        CrocJobSubcommand::Pause { job_id, reason } => {
            let reason = reason.unwrap_or_default();
            let key = format!("cli:pause:{job_id}:{reason}");
            let epoch = service.current(&job_id)?.owner_epoch;
            let job = service.pause(&job_id, &user, &key, epoch, &reason)?;
            Ok(CliCommandResult::ok(
                format!("Paused job {}", job_id),
                Some(job_id),
                json!({ "job_id": job_id, "state": job.state, "reason": reason }),
            ))
        }
        CrocJobSubcommand::Resume { job_id } => {
            let key = format!("cli:resume:{job_id}");
            let epoch = service.current(&job_id)?.owner_epoch;
            let job = service.resume(&job_id, &user, &key, epoch)?;
            Ok(CliCommandResult::ok(
                format!("Resumed job {}", job_id),
                Some(job_id),
                json!({ "job_id": job_id, "state": job.state }),
            ))
        }
        CrocJobSubcommand::Cancel { job_id, reason } => {
            let reason = reason.unwrap_or_default();
            let key = format!("cli:cancel:{job_id}:{reason}");
            let epoch = service.current(&job_id)?.owner_epoch;
            let job = service.cancel(&job_id, &user, &key, epoch, &reason)?;
            Ok(CliCommandResult::ok(
                format!("Cancelled job {}", job_id),
                Some(job_id),
                json!({ "job_id": job_id, "state": job.state, "reason": reason }),
            ))
        }
        CrocJobSubcommand::Artifacts { job_id, kind } => {
            let mut artifacts = service.artifacts(&job_id)?;
            if let Some(kind) = kind {
                artifacts.retain(|summary| summary.kind == kind);
            }
            Ok(CliCommandResult::ok(
                format!("Artifacts for job {}", job_id),
                Some(job_id),
                json!({ "job_id": job_id, "artifacts": artifacts }),
            ))
        }
        CrocJobSubcommand::List => {
            let jobs = service.list()?;
            Ok(CliCommandResult::ok(
                format!("{} job(s)", jobs.len()),
                None,
                json!({ "jobs": jobs }),
            ))
        }
    }
}
