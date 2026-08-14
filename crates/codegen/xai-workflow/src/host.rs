use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use tokio::sync::oneshot;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AgentOpts {
    #[serde(default)]
    pub prompt: String,
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub max_output_tokens: Option<u64>,
    #[serde(default)]
    pub agent_type: Option<String>,
    #[serde(default)]
    pub capability_mode: Option<String>,
    #[serde(default)]
    pub isolation_worktree: bool,
    #[serde(default)]
    pub fork_context: bool,
    #[serde(default)]
    pub resume_from: Option<String>,
    #[serde(default)]
    pub output_schema: Option<serde_json::Value>,
    #[serde(default)]
    pub phase: Option<String>,
    /// CROC-031: target a registered project. At the spawn boundary the host
    /// resolves the project through the Croc project registry and runs the
    /// agent in an isolated worktree of that project. `None` keeps the
    /// upstream direct mode.
    #[serde(default)]
    pub project_id: Option<String>,
    /// CROC-031: explicit working directory, validated against the project
    /// registry at the spawn boundary. When targeting is active the agent
    /// runs at the corresponding location inside the isolated worktree.
    #[serde(default)]
    pub cwd: Option<PathBuf>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentResult {
    pub agent_id: String,
    pub success: bool,
    pub output: serde_json::Value,
    pub cancelled: bool,
    pub tokens_used: u64,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct BudgetState {
    pub total: Option<u64>,
    pub spent: u64,
    pub reserved: u64,
    pub remaining: Option<u64>,
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum HostError {
    #[error("workflow agent-call quota exceeded: requested {requested}, maximum {maximum}")]
    AgentCallQuotaExceeded { requested: u64, maximum: u64 },
    #[error("workflow token budget exceeded")]
    BudgetExceeded,
    #[error("workflow cancelled")]
    Cancelled,
    #[error("unsupported in this context: {0}")]
    Unsupported(String),
    #[error("host failure: {0}")]
    Failed(String),
}

#[derive(Debug)]
pub enum WorkflowHostRequest {
    ReserveAgentCalls {
        count: u64,
        reply: oneshot::Sender<Result<(), HostError>>,
    },
    ReleaseAgentCalls {
        count: u64,
        reply: oneshot::Sender<Result<(), HostError>>,
    },
    SpawnAgent {
        opts: AgentOpts,
        reply: oneshot::Sender<Result<AgentResult, HostError>>,
    },
    Phase {
        title: String,
        replayed: bool,
    },
    Log {
        message: String,
        replayed: bool,
    },
    Telemetry {
        name: String,
        fields: serde_json::Value,
        replayed: bool,
    },
    BudgetQuery {
        reply: oneshot::Sender<Result<BudgetState, HostError>>,
    },
    RenderTemplate {
        name: String,
        vars: serde_json::Value,
        reply: oneshot::Sender<Result<String, HostError>>,
    },
    WriteScratchFile {
        name: String,
        content: String,
        reply: oneshot::Sender<Result<String, HostError>>,
    },
    ReadScratchFile {
        name: String,
        reply: oneshot::Sender<Result<String, HostError>>,
    },
    GitDiffSince {
        commit: String,
        reply: oneshot::Sender<Result<String, HostError>>,
    },
}

impl WorkflowHostRequest {
    pub fn kind(&self) -> &'static str {
        match self {
            Self::ReserveAgentCalls { .. } => "reserve_agent_calls",
            Self::ReleaseAgentCalls { .. } => "release_agent_calls",
            Self::SpawnAgent { .. } => "spawn_agent",
            Self::Phase { .. } => "phase",
            Self::Log { .. } => "log",
            Self::Telemetry { .. } => "telemetry",
            Self::BudgetQuery { .. } => "budget",
            Self::RenderTemplate { .. } => "render_template",
            Self::WriteScratchFile { .. } => "write_scratch_file",
            Self::ReadScratchFile { .. } => "read_scratch_file",
            Self::GitDiffSince { .. } => "git_diff_since",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_opts_legacy_json_deserializes_with_targeting_defaults_none() {
        // CROC-031 backward compatibility: JSON produced before the
        // project_id/cwd fields were added must keep deserializing, with
        // both targeting fields defaulting to None (direct mode).
        let legacy: AgentOpts = serde_json::from_str(r#"{"prompt":"work"}"#).unwrap();
        assert_eq!(legacy.prompt, "work");
        assert!(legacy.project_id.is_none());
        assert!(legacy.cwd.is_none());
        assert_eq!(AgentOpts::default().project_id, None);
        assert_eq!(AgentOpts::default().cwd, None);
    }

    #[test]
    fn agent_opts_targeting_fields_round_trip() {
        let targeted = AgentOpts {
            prompt: "work".into(),
            project_id: Some("api".into()),
            cwd: Some(PathBuf::from("/repos/api")),
            ..Default::default()
        };
        let json = serde_json::to_string(&targeted).unwrap();
        assert!(json.contains("\"project_id\":\"api\""), "json: {json}");
        assert!(json.contains("\"cwd\":\"/repos/api\""), "json: {json}");
        let restored: AgentOpts = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.project_id.as_deref(), Some("api"));
        assert_eq!(restored.cwd.as_deref(), Some(std::path::Path::new("/repos/api")));
        assert_eq!(restored.prompt, "work");
    }
}
