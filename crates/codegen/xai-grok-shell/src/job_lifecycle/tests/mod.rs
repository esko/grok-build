//! Unit tests for the job lifecycle domain (CROC-022).
//!
//! Every test builds an explicit [`TestEnv`] rooted in a `tempfile` temp
//! directory; nothing here touches the real XDG directories or makes a
//! network/provider call.

mod approval_policy_tests;
mod artifacts_tests;
mod baseline_tests;
mod budget_tests;
mod capability_profile_tests;
mod cli_commands_tests;
mod coordinator_tools_tests;
mod dedup_tests;
mod delivery_pr_tests;
mod delivery_tests;
mod dispatcher_tests;
mod doc_traceability_tests;
mod evaluator_calibration_tests;
mod evaluator_registry_tests;
mod events_tests;
mod executor_tests;
mod extension_surface_tests;
mod findings_tests;
mod first_job_fixture_tests;
mod headless_tests;
mod hotspot_tests;
mod integrator_tests;
mod migration_tests;
mod observer_tests;
mod population_policy_tests;
mod program_queue_tests;
mod project_policy_tests;
mod reconciliation_tests;
mod reduction_tests;
mod release_verify_tests;
mod repair_loop_tests;
mod resource_scheduler_tests;
mod security_tests;
mod service_tests;
mod setup_diagnostics_tests;
mod ship_report_tests;
mod status_surface_tests;
mod storage_lifecycle_tests;
mod supervisor_tests;
mod topology_tests;
mod types_tests;
mod unit_operations_tests;

use std::path::{Path, PathBuf};

use xai_grok_config::croc_job_store::{Actor, ActorKind, CrocJobPaths, JobId};
use xai_grok_config::croc_project_registry::CrocPaths;

use crate::croc::job_lifecycle::service::JobLifecycleService;

/// A deterministic job lifecycle environment: gate config, job data dir,
/// and cwd all inside one temp directory.
pub(crate) struct TestEnv {
    pub _dir: tempfile::TempDir,
    pub config: CrocPaths,
    pub data: CrocJobPaths,
    pub cwd: PathBuf,
    pub service: JobLifecycleService,
}

impl TestEnv {
    /// Gate enabled via user config (`config.toml`).
    pub fn enabled() -> Self {
        Self::new(true, "plain")
    }

    /// Gate disabled: no `croc.jobs_core` setting anywhere.
    pub fn disabled() -> Self {
        Self::new(false, "plain")
    }

    /// Gate enabled with "with spaces" in every resolved path.
    pub fn enabled_with_spaces() -> Self {
        Self::new(true, "with spaces")
    }

    pub fn new(gate_enabled: bool, flavor: &str) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let config = CrocPaths::new(dir.path().join(flavor).join("config").join("croc"));
        let data = CrocJobPaths::new(dir.path().join(flavor).join("data").join("croc"));
        let cwd = dir.path().join(flavor).join("work");
        std::fs::create_dir_all(&cwd).unwrap();
        if gate_enabled {
            let config_file = config.user_config_file();
            std::fs::create_dir_all(config_file.parent().unwrap()).unwrap();
            std::fs::write(config_file, "[croc]\njobs_core = true\n").unwrap();
        }
        let service = JobLifecycleService::new(config.clone(), data.clone(), cwd.clone());
        Self {
            _dir: dir,
            config,
            data,
            cwd,
            service,
        }
    }

    /// A fresh service over the same directories, proving durability
    /// survives process-equivalent reopens.
    pub fn reopen(&self) -> JobLifecycleService {
        JobLifecycleService::new(self.config.clone(), self.data.clone(), self.cwd.clone())
    }

    pub fn user(&self) -> Actor {
        Actor {
            kind: ActorKind::User,
            id: "test-user".to_string(),
        }
    }

    pub fn coordinator(&self) -> Actor {
        Actor {
            kind: ActorKind::Coordinator,
            id: "test-coordinator".to_string(),
        }
    }

    /// Creates and starts a job through the service.
    pub fn start_job(&self, name: &str) -> JobId {
        let key = format!("test:start:{}", crate::croc::job_lifecycle::types::now_ms());
        self.service
            .start(
                &self.user(),
                &key,
                name,
                &format!("intent for {name}"),
                serde_json::json!({}),
            )
            .unwrap()
            .job_id
    }

    pub fn job_dir(&self, job_id: &JobId) -> PathBuf {
        self.data.job_dir(job_id)
    }

    pub fn config_file(&self) -> PathBuf {
        self.config.user_config_file()
    }

    pub fn work_dir(&self) -> &Path {
        &self.cwd
    }
}
