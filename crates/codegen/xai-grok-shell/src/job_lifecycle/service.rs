//! The shared job lifecycle service: one implementation behind both the CLI
//! command stubs and the coordinator tools (CROC-022 acceptance: "CLI and
//! coordinator tools share one implementation and schemas").
//!
//! Every operation:
//! 1. checks the `croc.jobs_core` gate (CROC-020),
//! 2. reads or writes the same CROC-021 materialized state, and
//! 3. reports success only after the store has made the transition durable
//!    (the store fsyncs every event append before returning).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use xai_grok_config::croc_job_store::{
    Actor, AppendOutcome, CrocJobPaths, JobEventType, JobId, JobState, JobStore, MaterializedJob,
};
use xai_grok_config::croc_project_registry::{CrocPaths, JobsCoreGate};

use super::artifacts::{
    Approval, ArtifactKind, ArtifactStore, ArtifactSummary, SteerRecord, read_steer_records,
    steer_log_append,
};
use super::events::{self, EventSummary, JobMetadata, Payload};
use super::ship_report::ShipReport;
use super::types::{JobLifecycleError, JobTransition, now_ms};

/// Shared implementation behind the `croc job ...` CLI stubs and the
/// coordinator tools.
pub struct JobLifecycleService {
    config: CrocPaths,
    data: CrocJobPaths,
    cwd: PathBuf,
    store: JobStore,
}

/// Result of [`JobLifecycleService::start`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartOutcome {
    pub job_id: JobId,
    pub materialized: MaterializedJob,
    pub metadata: JobMetadata,
}

/// The full materialized view a `show`/`status` command returns: the
/// CROC-021 state plus lifecycle-owned views (metadata, artifacts,
/// approvals, steers, ship report presence).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LifecycleView {
    pub job_id: JobId,
    pub state: JobState,
    pub owner_epoch: u64,
    pub last_sequence: u64,
    pub created_at_ms: u64,
    pub updated_at_ms: u64,
    pub event_count: usize,
    pub events: Vec<EventSummary>,
    pub metadata: Option<JobMetadata>,
    pub artifacts: Vec<ArtifactSummary>,
    pub approvals: Vec<Approval>,
    pub steer_count: usize,
    pub last_steer: Option<SteerRecord>,
    pub ship_report_present: bool,
}

/// One row of a `list` response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobSummary {
    pub job_id: JobId,
    pub state: JobState,
    pub owner_epoch: u64,
    pub updated_at_ms: u64,
}

impl JobLifecycleService {
    /// Resolves configuration (`$XDG_CONFIG_HOME/croc`), data
    /// (`$XDG_DATA_HOME/croc/jobs`), and the current directory from the
    /// environment.
    pub fn from_env() -> Result<Self, JobLifecycleError> {
        let config = CrocPaths::from_env()?;
        let data = CrocJobPaths::from_env()?;
        let cwd = std::env::current_dir().map_err(|source| JobLifecycleError::Io {
            path: PathBuf::from("."),
            source,
        })?;
        Ok(Self::new(config, data, cwd))
    }

    /// Deterministic construction for tests and embedders. `config` and
    /// `data` must be rooted at explicit directories; `cwd` is the
    /// directory the `croc.jobs_core` gate resolves project config from.
    pub fn new(config: CrocPaths, data: CrocJobPaths, cwd: PathBuf) -> Self {
        let store = JobStore::new(data.clone());
        Self {
            config,
            data,
            cwd,
            store,
        }
    }

    pub fn paths(&self) -> &CrocJobPaths {
        &self.data
    }

    /// Checks the CROC-020 `croc.jobs_core` gate for the service's cwd.
    pub fn require_gate(&self) -> Result<(), JobLifecycleError> {
        let gate = JobsCoreGate::load(&self.config, &self.cwd)?;
        if gate.enabled {
            Ok(())
        } else {
            Err(JobLifecycleError::JobsCoreDisabled)
        }
    }

    /// Current durable state of a job (the store's materialization, which
    /// is regenerated from the event log when stale).
    pub fn current(&self, job_id: &JobId) -> Result<MaterializedJob, JobLifecycleError> {
        self.require_gate()?;
        Ok(self.store.load(job_id)?)
    }

    /// Creates a job and starts it in one durable sequence: the `JobCreated`
    /// event is fsynced, then the `JobStarted` event (carrying name, intent,
    /// and parameters) is fsynced, before this returns. A retry after a
    /// crash may mint a fresh job (the store's `create` has no cross-job
    /// idempotency), so callers must treat `start` retries as new jobs.
    pub fn start(
        &self,
        actor: &Actor,
        idempotency_key: &str,
        name: &str,
        intent: &str,
        parameters: serde_json::Value,
    ) -> Result<StartOutcome, JobLifecycleError> {
        self.require_gate()?;
        let metadata = JobMetadata {
            name: name.to_string(),
            intent: intent.to_string(),
            parameters: parameters.clone(),
        };
        let (job_id, created) = self
            .store
            .create(actor, &format!("create:{idempotency_key}"))?;
        let payload = events::start_payload(name, intent, parameters);
        let materialized = match self.store.append(
            &job_id,
            JobEventType::JobStarted,
            actor,
            idempotency_key,
            created.owner_epoch,
            payload,
        )? {
            AppendOutcome::Appended(job) => job,
            AppendOutcome::AlreadyApplied { job, .. } => job,
        };
        Ok(StartOutcome {
            job_id,
            materialized,
            metadata,
        })
    }

    /// Full materialized view for `show`/`status`: same state the store
    /// reports, plus lifecycle-owned views.
    pub fn show(&self, job_id: &JobId) -> Result<LifecycleView, JobLifecycleError> {
        self.require_gate()?;
        let (events, materialized) = self.store.replay(job_id)?;
        let artifact_store = ArtifactStore::new(self.data.job_dir(job_id));
        let approvals = artifact_store
            .read_json::<Approval>(ArtifactKind::Approval)?
            .into_iter()
            .collect::<Vec<_>>();
        let steers = read_steer_records(&self.data.job_dir(job_id))?;
        let ship_report_present = artifact_store.read(ArtifactKind::ShipReport)?.is_some();
        Ok(LifecycleView {
            job_id: *job_id,
            state: materialized.state,
            owner_epoch: materialized.owner_epoch,
            last_sequence: materialized.last_sequence,
            created_at_ms: materialized.created_at_ms,
            updated_at_ms: materialized.updated_at_ms,
            event_count: events.len(),
            events: events::event_summaries(&events),
            metadata: events::metadata_from_events(&events),
            artifacts: artifact_store.list()?,
            approvals,
            steer_count: steers.len(),
            last_steer: steers.last().cloned(),
            ship_report_present,
        })
    }

    /// Applies one domain transition through the store. The store validates
    /// the transition, the owner epoch, and the idempotency key, and fsyncs
    /// the append before returning.
    fn transition(
        &self,
        job_id: &JobId,
        transition: JobTransition,
        actor: &Actor,
        idempotency_key: &str,
        expected_owner_epoch: u64,
        payload: Payload,
    ) -> Result<MaterializedJob, JobLifecycleError> {
        self.require_gate()?;
        let outcome = self.store.append(
            job_id,
            transition.store_event_type(),
            actor,
            idempotency_key,
            expected_owner_epoch,
            payload,
        )?;
        Ok(match outcome {
            AppendOutcome::Appended(job) => job,
            AppendOutcome::AlreadyApplied { job, .. } => job,
        })
    }

    pub fn pause(
        &self,
        job_id: &JobId,
        actor: &Actor,
        idempotency_key: &str,
        expected_owner_epoch: u64,
        reason: &str,
    ) -> Result<MaterializedJob, JobLifecycleError> {
        self.transition(
            job_id,
            JobTransition::Pause,
            actor,
            idempotency_key,
            expected_owner_epoch,
            events::pause_payload(reason),
        )
    }

    pub fn resume(
        &self,
        job_id: &JobId,
        actor: &Actor,
        idempotency_key: &str,
        expected_owner_epoch: u64,
    ) -> Result<MaterializedJob, JobLifecycleError> {
        self.transition(
            job_id,
            JobTransition::Resume,
            actor,
            idempotency_key,
            expected_owner_epoch,
            events::resume_payload(),
        )
    }

    pub fn cancel(
        &self,
        job_id: &JobId,
        actor: &Actor,
        idempotency_key: &str,
        expected_owner_epoch: u64,
        reason: &str,
    ) -> Result<MaterializedJob, JobLifecycleError> {
        self.transition(
            job_id,
            JobTransition::Cancel,
            actor,
            idempotency_key,
            expected_owner_epoch,
            events::cancel_payload(reason),
        )
    }

    pub fn succeed(
        &self,
        job_id: &JobId,
        actor: &Actor,
        idempotency_key: &str,
        expected_owner_epoch: u64,
        result_summary: &str,
    ) -> Result<MaterializedJob, JobLifecycleError> {
        self.transition(
            job_id,
            JobTransition::Succeed,
            actor,
            idempotency_key,
            expected_owner_epoch,
            events::succeed_payload(result_summary),
        )
    }

    pub fn fail(
        &self,
        job_id: &JobId,
        actor: &Actor,
        idempotency_key: &str,
        expected_owner_epoch: u64,
        error: &str,
        exit_code: Option<i32>,
    ) -> Result<MaterializedJob, JobLifecycleError> {
        self.transition(
            job_id,
            JobTransition::Fail,
            actor,
            idempotency_key,
            expected_owner_epoch,
            events::fail_payload(error, exit_code),
        )
    }

    /// Fences ownership: appends an `OwnershipAcquired` event and bumps the
    /// owner epoch. Subsequent appends must carry the returned epoch.
    pub fn acquire_ownership(
        &self,
        job_id: &JobId,
        actor: &Actor,
        idempotency_key: &str,
    ) -> Result<(u64, MaterializedJob), JobLifecycleError> {
        self.require_gate()?;
        Ok(self
            .store
            .acquire_ownership(job_id, actor, idempotency_key)?)
    }

    /// Lists a job's artifacts. The job must exist.
    pub fn artifacts(&self, job_id: &JobId) -> Result<Vec<ArtifactSummary>, JobLifecycleError> {
        self.require_gate()?;
        self.store.load(job_id)?;
        Ok(ArtifactStore::new(self.data.job_dir(job_id)).list()?)
    }

    /// Lists all jobs with their current durable state.
    pub fn list(&self) -> Result<Vec<JobSummary>, JobLifecycleError> {
        self.require_gate()?;
        let mut jobs = Vec::new();
        for job_id in self.store.list()? {
            let job = self.store.load(&job_id)?;
            jobs.push(JobSummary {
                job_id,
                state: job.state,
                owner_epoch: job.owner_epoch,
                updated_at_ms: job.updated_at_ms,
            });
        }
        Ok(jobs)
    }

    /// Records a coordinator steer instruction durably (fsync before
    /// returning). The job must exist and the gate must be enabled.
    pub fn steer(
        &self,
        job_id: &JobId,
        actor: &Actor,
        instruction: &str,
    ) -> Result<SteerRecord, JobLifecycleError> {
        self.require_gate()?;
        self.store.load(job_id)?;
        Ok(steer_log_append(
            &self.data.job_dir(job_id),
            actor,
            instruction,
        )?)
    }

    /// Records an approval artifact (last-wins overwrite of
    /// `artifacts/approval.json`).
    pub fn approve(
        &self,
        job_id: &JobId,
        approver: &str,
        decision: &str,
        comments: &str,
    ) -> Result<Approval, JobLifecycleError> {
        self.require_gate()?;
        self.store.load(job_id)?;
        let approval = Approval {
            approver: approver.to_string(),
            at_ms: now_ms(),
            decision: decision.to_string(),
            comments: comments.to_string(),
        };
        approval.validate()?;
        ArtifactStore::new(self.data.job_dir(job_id))
            .write_json(ArtifactKind::Approval, &approval)?;
        Ok(approval)
    }

    /// Persists a validated ship report as the job's `ship_report.md`
    /// artifact (CROC-024 seam). Returns the rendered markdown.
    pub fn publish_ship_report(
        &self,
        job_id: &JobId,
        report: &ShipReport,
    ) -> Result<String, JobLifecycleError> {
        self.require_gate()?;
        self.store.load(job_id)?;
        let rendered = report
            .render_markdown()
            .map_err(|error| JobLifecycleError::Serialize(error.to_string()))?;
        ArtifactStore::new(self.data.job_dir(job_id)).write(ArtifactKind::ShipReport, &rendered)?;
        Ok(rendered)
    }

    /// Writes an arbitrary artifact payload atomically (e.g. a diff or test
    /// evidence produced later in the lifecycle).
    pub fn write_artifact(
        &self,
        job_id: &JobId,
        kind: ArtifactKind,
        contents: &str,
    ) -> Result<(), JobLifecycleError> {
        self.require_gate()?;
        self.store.load(job_id)?;
        Ok(ArtifactStore::new(self.data.job_dir(job_id)).write(kind, contents)?)
    }

    /// Serializes and writes a typed artifact (e.g. intent, diff, test
    /// evidence, finding) atomically.
    pub fn write_artifact_json<T: Serialize>(
        &self,
        job_id: &JobId,
        kind: ArtifactKind,
        value: &T,
    ) -> Result<(), JobLifecycleError> {
        self.require_gate()?;
        self.store.load(job_id)?;
        Ok(ArtifactStore::new(self.data.job_dir(job_id)).write_json(kind, value)?)
    }
}
