//! The shared job lifecycle service: one implementation behind both the CLI
//! command stubs and the coordinator tools (CROC-022 acceptance: "CLI and
//! coordinator tools share one implementation and schemas").
//!
//! Every operation:
//! 1. checks the `croc.jobs_core` gate (CROC-020),
//! 2. reads or writes the same CROC-021 materialized state, and
//! 3. reports success only after the store has made the transition durable
//!    (the store fsyncs every event append before returning).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use xai_fast_worktree::remove_worktree;
use xai_grok_config::croc_job_store::{
    Actor, AppendOutcome, CrocJobPaths, JobEvent, JobEventType, JobId, JobState, JobStore,
    MaterializedJob,
};
use xai_grok_config::croc_project_registry::{
    CrocPaths, JobsCoreGate, ProjectRegistry, ProjectRisk,
};
use xai_grok_config::croc_work_packet::WorkPacket;

use super::approval_policy::{ApprovalDecision, ApprovalPolicy, evaluate};
use super::artifacts::{
    Approval, ArtifactKind, ArtifactStore, ArtifactSummary, SteerRecord, read_steer_records,
    steer_log_append,
};
use super::budget::{BudgetEnforcement, BudgetError, BudgetStatus, BudgetTracker};
use super::capability_profile::CapabilityProfile;
use super::delivery::{
    DELIVERY_WORKTREE_PREFIX, DELIVERY_WORKTREES_DIR, DeliveryReceipt, DeliveryState,
};
use super::delivery_pr::{PrRemoteRunner, ProcessRunner};
use super::evaluator_calibration::{
    CalibrationError, CalibrationExpectation, CalibrationRun, EvaluatorCalibration,
    SelectionProtocol,
};
use super::evaluator_registry::{EvaluatorRegistry, EvaluatorSpec};
use super::events::{self, EventSummary, JobMetadata, Payload};
use super::executor::{EvaluationRun, ExecutorError, RepairRun};
use super::findings::{Finding, GateResult, InfrastructureFailure};
use super::hotspot::{
    ArchitectureHealth, FileMetrics, HotspotAction, HotspotThresholds, evaluate_hotspots,
};
use super::observer::{LifecycleEvent, LifecycleObserver};
use super::project_policy::{
    PolicyError, PolicyEvaluation, ProjectPolicy, evaluate_provider_policy,
};
use super::ship_report::ShipReport;
use super::topology::{TopologyPlan, TopologyPlanner};
use super::types::{JobLifecycleError, JobTransition, now_ms, transition_accepted};

/// Shared implementation behind the `croc job ...` CLI stubs and the
/// coordinator tools.
pub struct JobLifecycleService {
    config: CrocPaths,
    data: CrocJobPaths,
    cwd: PathBuf,
    store: JobStore,
    /// CROC-025: transient lifecycle observers. Absence or failure (even a
    /// panic) never affects job correctness; see [`Self::notify_observers`].
    observers: Vec<Arc<dyn LifecycleObserver>>,
    /// CROC-062: the remote boundary for PR operations (gh/git). Injectable
    /// so the shell logic is unit-testable without a network; see
    /// [`super::delivery_pr::PrRemoteRunner`].
    pr_runner: Box<dyn PrRemoteRunner>,
    /// CROC-065: the typed evaluator registry the coordinator discovers
    /// gates and dispatch targets from. Constructed with the built-in
    /// evaluators; custom registrations are a later step.
    evaluators: EvaluatorRegistry,
    /// CROC-032: the topology planner deciding what to run for a job
    /// (evaluators, fan-out width, partition strategy) from its work
    /// packet, project risk, and inherited budget. Constructed with the
    /// fail-safe defaults; embedders can replace it through the
    /// `with_planner` constructor.
    planner: TopologyPlanner,
}

/// Result of [`JobLifecycleService::start`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartOutcome {
    pub job_id: JobId,
    pub materialized: MaterializedJob,
    pub metadata: JobMetadata,
}

/// Result of [`JobLifecycleService::complete`]: the post-completion state
/// and the persisted report markdown (CROC-024).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompleteOutcome {
    pub job_id: JobId,
    pub state: JobState,
    pub ship_report_markdown: String,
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
    /// The rendered ship report markdown (CROC-024), when present.
    pub ship_report_markdown: Option<String>,
}

/// One row of a `list` response.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobSummary {
    pub job_id: JobId,
    pub state: JobState,
    pub owner_epoch: u64,
    pub updated_at_ms: u64,
}

/// Result of [`JobLifecycleService::reconcile`] (CROC-023): what the startup
/// reconciliation found and what it did. Best-effort by design — a failure
/// to clean up any single item is recorded here, never fatal.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReconcileReport {
    /// Abandoned deliveries (CROC-060): jobs whose `DeliveryProgress`
    /// events named a worktree path but never reached the `committed`
    /// stage (and carry no receipt). Each listed worktree existed at scan
    /// time and was removed, or its removal failed (see
    /// [`Self::cleanup_failures`]).
    pub cleaned_deliveries: Vec<CleanedDelivery>,
    /// Delivery-named directories under the delivery worktrees dir that no
    /// job's progress events or receipt reference. Each listed path
    /// existed at scan time and was removed, or its removal failed.
    pub removed_orphans: Vec<PathBuf>,
    /// Worktree paths this run actually removed from disk.
    pub removed_worktrees: Vec<PathBuf>,
    /// Cleanup attempts that failed; the paths are left in place for the
    /// next start, never fatal.
    pub cleanup_failures: Vec<ReconcileFailure>,
    /// Jobs whose event log could not be replayed (e.g. corruption). Their
    /// delivery worktrees are left alone, failing toward human review.
    pub unreadable_jobs: Vec<JobId>,
}

impl ReconcileReport {
    /// True when the run found nothing to report (nothing cleaned, nothing
    /// failed, nothing unreadable) — an idempotent re-run is a no-op.
    pub fn is_empty(&self) -> bool {
        self.cleaned_deliveries.is_empty()
            && self.removed_orphans.is_empty()
            && self.removed_worktrees.is_empty()
            && self.cleanup_failures.is_empty()
            && self.unreadable_jobs.is_empty()
    }
}

/// One abandoned delivery cleaned up by [`JobLifecycleService::reconcile`].
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CleanedDelivery {
    pub job_id: JobId,
    pub worktree_path: PathBuf,
    /// The last recorded pre-commit stage (`worktree_created`,
    /// `branch_created`, `staged`, or `failed`), as recorded in the
    /// `DeliveryProgress` payload.
    pub last_stage: String,
}

/// One failed cleanup attempt during reconciliation (CROC-023).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReconcileFailure {
    pub path: PathBuf,
    pub error: String,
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
    ///
    /// Runs CROC-023 startup reconciliation (see [`Self::reconcile`]) before
    /// returning, so a crash mid-delivery leaves no abandoned worktrees
    /// behind on the next start. Reconciliation is strictly best-effort: a
    /// failure to clean up is logged and never prevents construction.
    pub fn new(config: CrocPaths, data: CrocJobPaths, cwd: PathBuf) -> Self {
        Self::with_pr_runner(config, data, cwd, Box::new(ProcessRunner))
    }

    /// Construction with an explicit CROC-062 remote runner (gh/git).
    /// Tests and embedders inject a scripted [`PrRemoteRunner`] so the PR
    /// shell logic runs without a network; production uses the real
    /// [`ProcessRunner`]. Same startup reconciliation as [`Self::new`].
    pub fn with_pr_runner(
        config: CrocPaths,
        data: CrocJobPaths,
        cwd: PathBuf,
        pr_runner: Box<dyn PrRemoteRunner>,
    ) -> Self {
        Self::with_planner_and_pr_runner(
            config,
            data,
            cwd,
            TopologyPlanner::default(),
            pr_runner,
        )
    }

    /// Construction with an explicit CROC-032 topology planner and CROC-062
    /// remote runner. Tests and embedders inject a scripted
    /// [`PrRemoteRunner`] (PR shell logic without a network) and a
    /// configured [`TopologyPlanner`] (topology policy without touching the
    /// service internals); production uses both defaults. Same startup
    /// reconciliation as [`Self::new`].
    pub fn with_planner_and_pr_runner(
        config: CrocPaths,
        data: CrocJobPaths,
        cwd: PathBuf,
        planner: TopologyPlanner,
        pr_runner: Box<dyn PrRemoteRunner>,
    ) -> Self {
        let service = Self {
            // Evaluated before `data` moves into the struct field.
            store: JobStore::new(data.clone()),
            config,
            data,
            cwd,
            observers: Vec::new(),
            pr_runner,
            evaluators: EvaluatorRegistry::default_registry(),
            planner,
        };
        match service.reconcile() {
            Ok(report) => {
                if !report.is_empty() {
                    tracing::warn!(
                        cleaned = report.cleaned_deliveries.len(),
                        orphans = report.removed_orphans.len(),
                        removed = report.removed_worktrees.len(),
                        failures = report.cleanup_failures.len(),
                        "startup reconciliation (CROC-023) cleaned up abandoned delivery state"
                    );
                }
            }
            Err(JobLifecycleError::JobsCoreDisabled) => {
                // A machine without `croc.jobs_core` configured must not
                // warn on every start; there is nothing to reconcile anyway.
                tracing::debug!("startup reconciliation skipped: croc.jobs_core is disabled");
            }
            Err(error) => {
                tracing::warn!(%error, "startup reconciliation failed; continuing without cleanup");
            }
        }
        service
    }

    pub fn paths(&self) -> &CrocJobPaths {
        &self.data
    }

    /// Read-only event replay for export (CROC-069): same gate-checked
    /// durable record the CLI and tools read, so export never diverges.
    pub fn events(&self, job_id: &JobId) -> Result<Vec<JobEvent>, JobLifecycleError> {
        self.require_gate()?;
        Ok(self.store.replay(job_id)?.0)
    }

    /// Registers a lifecycle observer (CROC-025). Registration takes `&mut
    /// self` so it happens at construction time, before the service is
    /// shared; the transition methods only ever read the observer list.
    pub fn register_observer(&mut self, observer: Arc<dyn LifecycleObserver>) {
        self.observers.push(observer);
    }

    /// Emits one transient lifecycle event to every registered observer
    /// (CROC-025). Infallible and fire-and-forget:
    /// - with zero observers the event is never constructed (the `build`
    ///   closure is not called), so an observerless job has zero allocation
    ///   and dispatch overhead;
    /// - each observer runs inside `catch_unwind`; a panicking observer is
    ///   logged and skipped while the remaining observers and the job
    ///   transition proceed.
    ///
    /// `pub(crate)`: sibling modules (delivery, repair loop) notify through
    /// the same channel.
    pub(crate) fn notify_observers(&self, build: impl FnOnce() -> LifecycleEvent) {
        if self.observers.is_empty() {
            return;
        }
        let event = build();
        for observer in &self.observers {
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                observer.on_event(&event)
            }));
            if let Err(panic) = outcome {
                let message = panic
                    .downcast_ref::<&str>()
                    .copied()
                    .or_else(|| panic.downcast_ref::<String>().map(String::as_str))
                    .unwrap_or("(non-string panic payload)");
                tracing::warn!(
                    event = ?event,
                    %message,
                    "lifecycle observer panicked; skipping it (observer failure never affects job correctness)"
                );
            }
        }
    }

    /// Delivery (CROC-060) is a sibling module, so the service's private
    /// fields need explicit accessors instead of module privacy.
    pub(crate) fn config_paths(&self) -> &CrocPaths {
        &self.config
    }

    pub(crate) fn cwd_dir(&self) -> &std::path::Path {
        &self.cwd
    }

    pub(crate) fn job_store(&self) -> &JobStore {
        &self.store
    }

    /// CROC-062: the PR remote runner (gh/git boundary).
    pub(crate) fn pr_runner(&self) -> &dyn PrRemoteRunner {
        &*self.pr_runner
    }

    /// CROC-036: the registered project's risk level drives the approval
    /// policy. An unresolvable project (cwd outside a registered
    /// repository) falls back to the registry default (`Medium`), which
    /// with the default policy does not by itself require approval;
    /// findings and gate outcomes still gate.
    fn resolve_project_risk(&self) -> ProjectRisk {
        ProjectRegistry::new(self.config_paths().clone())
            .resolve_registered_cwd(&self.cwd)
            .map(|resolved| resolved.project.risk)
            .unwrap_or_default()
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

    /// The shared fail-closed budget gate (CROC-038): job operations call
    /// this before proceeding with delegated work. The tracker carries the
    /// inherited limits and the live usage recorded by the delegation loop;
    /// an exhausted status (`TokenBudgetExhausted`, `CostBudgetExhausted`,
    /// `WallClockExhausted`, `AgentLimitReached`) rejects the operation with
    /// [`JobLifecycleError::Budget`] — a worker that exceeds its inherited
    /// budget never silently continues. Gated on `croc.jobs_core` like every
    /// other service operation, so the CLI and the coordinator tools share
    /// one gate (CROC-022).
    pub fn assert_within_budget(
        &self,
        tracker: &BudgetTracker,
    ) -> Result<(), JobLifecycleError> {
        self.require_gate()?;
        if let Some(error) = BudgetError::from_status(tracker.can_continue()) {
            return Err(JobLifecycleError::Budget(error));
        }
        Ok(())
    }

    /// The shared fail-closed project-policy gate (CROC-070): filters a
    /// routing request — the requested provider plus the capability
    /// profile that would serve it — before dispatch. A non-passing
    /// evaluation rejects the operation with [`JobLifecycleError::Policy`]
    /// (`PolicyError::Blocked` carries the typed evaluation), so a denied
    /// provider can never be selected, including as a fallback capability.
    ///
    /// `dry_run: true` explains instead of blocking: the operation returns
    /// `Ok` with the same evaluation, and `evaluation.dry_run_explanation`
    /// names the controlling policy and the violations. The explanation
    /// contains policy names, counts, and violation details only — never
    /// source content, log content, or secret values — so a dry run can
    /// explain the controlling policy without sending anything.
    ///
    /// Gated on `croc.jobs_core` like every other service operation, so
    /// the CLI and the coordinator tools share one gate (CROC-022).
    pub fn enforce_project_policy(
        &self,
        policy: &ProjectPolicy,
        requested_provider: &str,
        capability: &CapabilityProfile,
        dry_run: bool,
    ) -> Result<PolicyEvaluation, JobLifecycleError> {
        self.require_gate()?;
        let evaluation = evaluate_provider_policy(policy, requested_provider, capability);
        if !dry_run && !evaluation.passed {
            return Err(JobLifecycleError::Policy(PolicyError::Blocked {
                evaluation,
            }));
        }
        Ok(evaluation)
    }

    /// The shared architecture-health seam (CROC-045): evaluates the run's
    /// file-level metrics against the hotspot thresholds and returns the
    /// health report — every hotspot detected plus the reduced
    /// [`HotspotAction`] (megafiles pause new writes, high-churn files
    /// request refactoring, contested files and proliferation warn).
    ///
    /// The action is a *report*, never a side effect: like the CROC-070
    /// `PolicyEvaluation` convention, the caller (coordinator or executor)
    /// decides how to enforce `PauseNewWrites`/`RequestRefactoring`/`Warn`
    /// — this seam never silently blocks a write on its own. File metrics
    /// come from the caller (the write-ledger collector is a later slice),
    /// exactly like [`Self::assert_within_budget`] takes its tracker.
    ///
    /// Gated on `croc.jobs_core` like every other service operation. Pure
    /// query: no durable state is written.
    pub fn evaluate_architecture_health(
        &self,
        file_metrics: &[FileMetrics],
        thresholds: &HotspotThresholds,
    ) -> Result<ArchitectureHealth, JobLifecycleError> {
        self.require_gate()?;
        let health = evaluate_hotspots(file_metrics, thresholds);
        if health.policy_action != HotspotAction::Allow {
            tracing::debug!(
                action = ?health.policy_action,
                hotspots = health.hotspots.len(),
                "architecture health hotspot detected (CROC-045); caller enforces the policy action"
            );
        }
        Ok(health)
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
        let outcome = self.store.append(
            &job_id,
            JobEventType::JobStarted,
            actor,
            idempotency_key,
            created.owner_epoch,
            payload,
        )?;
        if matches!(outcome, AppendOutcome::Appended(_)) {
            self.notify_observers(|| LifecycleEvent::JobStarted {
                job_id,
                name: name.to_string(),
                intent: intent.to_string(),
            });
        }
        let materialized = match outcome {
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
        let ship_report = artifact_store.read(ArtifactKind::ShipReport)?;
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
            ship_report_present: ship_report.is_some(),
            ship_report_markdown: ship_report,
        })
    }

    /// Applies one domain transition through the store. The store validates
    /// the transition, the owner epoch, and the idempotency key, and fsyncs
    /// the append before returning. Returns the raw [`AppendOutcome`] so
    /// callers can distinguish an applied transition from an idempotent
    /// retry (CROC-025: observer events are emitted only when applied).
    fn transition(
        &self,
        job_id: &JobId,
        transition: JobTransition,
        actor: &Actor,
        idempotency_key: &str,
        expected_owner_epoch: u64,
        payload: Payload,
    ) -> Result<AppendOutcome, JobLifecycleError> {
        self.require_gate()?;
        Ok(self.store.append(
            job_id,
            transition.store_event_type(),
            actor,
            idempotency_key,
            expected_owner_epoch,
            payload,
        )?)
    }

    /// Applies a transition and emits its observer event exactly when the
    /// store reports the transition as applied (an idempotent retry —
    /// `AlreadyApplied` — never re-emits).
    fn transition_notifying(
        &self,
        job_id: &JobId,
        transition: JobTransition,
        actor: &Actor,
        idempotency_key: &str,
        expected_owner_epoch: u64,
        payload: Payload,
        event: impl FnOnce() -> LifecycleEvent,
    ) -> Result<MaterializedJob, JobLifecycleError> {
        let outcome = self.transition(
            job_id,
            transition,
            actor,
            idempotency_key,
            expected_owner_epoch,
            payload,
        )?;
        if matches!(outcome, AppendOutcome::Appended(_)) {
            self.notify_observers(event);
        }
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
        let reason = reason.to_string();
        self.transition_notifying(
            job_id,
            JobTransition::Pause,
            actor,
            idempotency_key,
            expected_owner_epoch,
            events::pause_payload(&reason),
            || LifecycleEvent::JobPaused {
                job_id: *job_id,
                reason: reason.clone(),
            },
        )
    }

    pub fn resume(
        &self,
        job_id: &JobId,
        actor: &Actor,
        idempotency_key: &str,
        expected_owner_epoch: u64,
    ) -> Result<MaterializedJob, JobLifecycleError> {
        self.transition_notifying(
            job_id,
            JobTransition::Resume,
            actor,
            idempotency_key,
            expected_owner_epoch,
            events::resume_payload(),
            || LifecycleEvent::JobResumed {
                job_id: *job_id,
            },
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
        let reason = reason.to_string();
        self.transition_notifying(
            job_id,
            JobTransition::Cancel,
            actor,
            idempotency_key,
            expected_owner_epoch,
            events::cancel_payload(&reason),
            || LifecycleEvent::JobCancelled {
                job_id: *job_id,
                reason: reason.clone(),
            },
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
        self.transition_notifying(
            job_id,
            JobTransition::Succeed,
            actor,
            idempotency_key,
            expected_owner_epoch,
            events::succeed_payload(result_summary),
            || LifecycleEvent::JobSucceeded {
                job_id: *job_id,
            },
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
        let error = error.to_string();
        self.transition_notifying(
            job_id,
            JobTransition::Fail,
            actor,
            idempotency_key,
            expected_owner_epoch,
            events::fail_payload(&error, exit_code),
            || LifecycleEvent::JobFailed {
                job_id: *job_id,
                error: error.clone(),
            },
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

    /// Startup reconciliation (CROC-023): recovers from a process crash
    /// mid-delivery (CROC-060). Runs at construction via [`Self::new`];
    /// also callable directly for tests and operators.
    ///
    /// Two discovery passes over Croc-owned state only:
    ///
    /// 1. **Abandoned deliveries** — every job's `DeliveryProgress` events
    ///    are the durable-observable trace (CROC-060 records each
    ///    side-effect boundary). A job is `delivered` iff any of those
    ///    events reached the `committed` stage or a [`DeliveryReceipt`]
    ///    artifact exists (a receipt is written only after the ref transfer
    ///    succeeds, so it always implies delivered). Every worktree path a
    ///    non-delivered job's events name is removed via
    ///    [`xai_fast_worktree::remove_worktree`]. No ref cleanup is needed:
    ///    the receipt — and therefore any transferred ref — never exists for
    ///    an abandoned delivery.
    /// 2. **Orphaned worktrees** — directories under
    ///    `<data>/worktrees/` whose names start with the delivery prefix
    ///    (`deliver-`, shared with `delivery::create_worktree`) and that no
    ///    job's progress events or receipt reference are removed. The name
    ///    prefix is what keeps CROC-031 targeting worktrees
    ///    (`<project-id>-<uuid>`) — which share the same base directory —
    ///    safe from this pass.
    ///
    /// Best-effort by design: a failure to clean up any single item is
    /// recorded in the returned report (and logged), never fatal. Jobs
    /// whose event log cannot be replayed are listed in
    /// [`ReconcileReport::unreadable_jobs`] and left alone — unknown state
    /// fails toward human review, never toward silent deletion.
    ///
    /// Gated on `croc.jobs_core` like every other service operation.
    pub fn reconcile(&self) -> Result<ReconcileReport, JobLifecycleError> {
        self.require_gate()?;
        let mut report = ReconcileReport::default();

        // Pass 1: abandoned deliveries. Collect every worktree path any
        // job's progress events or receipt reference, so pass 2 can
        // recognize ownership.
        let jobs = self.store.list()?;
        let mut referenced: Vec<PathBuf> = Vec::new();
        for job_id in &jobs {
            let events = match self.store.replay(job_id) {
                Ok((events, _)) => events,
                Err(error) => {
                    tracing::warn!(
                        job_id = %job_id,
                        %error,
                        "reconcile: job event log unreadable; delivery worktrees left for review"
                    );
                    report.unreadable_jobs.push(*job_id);
                    continue;
                }
            };
            let mut delivered = false;
            match ArtifactStore::new(self.data.job_dir(job_id))
                .read_json::<DeliveryReceipt>(ArtifactKind::DeliveryReceipt)
            {
                Ok(Some(receipt)) => {
                    delivered = true;
                    referenced.push(receipt.worktree_path);
                }
                Ok(None) => {}
                Err(error) => {
                    // A corrupt receipt fails toward leaving the worktree
                    // alone: destroying a delivered worktree would lose the
                    // delivery, whereas leaving an abandoned one is only a
                    // disk leak until the next run.
                    tracing::warn!(
                        job_id = %job_id,
                        %error,
                        "reconcile: unreadable delivery receipt; delivery worktrees left alone"
                    );
                    delivered = true;
                }
            }
            let progress: Vec<(String, Option<PathBuf>)> = events
                .iter()
                .filter(|event| event.event_type == JobEventType::DeliveryProgress)
                .map(|event| {
                    let stage = event
                        .payload
                        .get(events::FIELD_DELIVERY_STAGE)
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .to_string();
                    let path = event
                        .payload
                        .get(events::FIELD_DELIVERY_WORKTREE_PATH)
                        .and_then(serde_json::Value::as_str)
                        .map(PathBuf::from);
                    (stage, path)
                })
                .collect();
            // The committed boundary decides abandonment before any entry
            // is reported: a job that eventually delivered keeps every
            // worktree it ever created (CROC-060 C1 leaves committed
            // worktrees in place).
            if progress
                .iter()
                .any(|(stage, _)| stage == DeliveryState::Committed.stage_name())
            {
                delivered = true;
            }
            // One report entry per distinct worktree path (several stage
            // events name the same path), tagged with the last stage
            // recorded for that path.
            let mut distinct: Vec<PathBuf> = Vec::new();
            for (_, path) in &progress {
                let Some(path) = path else { continue };
                if !distinct.contains(path) {
                    distinct.push(path.clone());
                }
                referenced.push(path.clone());
            }
            for path in distinct {
                if delivered {
                    continue;
                }
                let last_stage = progress
                    .iter()
                    .rev()
                    .find(|(_, p)| p.as_ref() == Some(&path))
                    .map(|(stage, _)| stage.clone())
                    .unwrap_or_default();
                if is_dir_or_symlink(&path) {
                    report.cleaned_deliveries.push(CleanedDelivery {
                        job_id: *job_id,
                        worktree_path: path,
                        last_stage,
                    });
                }
            }
        }

        // Pass 2: orphaned delivery worktrees.
        let worktrees_dir = self.data.data_dir().join(DELIVERY_WORKTREES_DIR);
        let entries = match std::fs::read_dir(&worktrees_dir) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(report),
            Err(source) => {
                return Err(JobLifecycleError::Io {
                    path: worktrees_dir,
                    source,
                });
            }
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !is_delivery_worktree_dir(&path) {
                continue;
            }
            if referenced.iter().any(|known| known == &path) {
                continue;
            }
            report.removed_orphans.push(path);
        }

        // Cleanup: strictly best-effort, per-item failures recorded. The
        // paths are collected first so removal (which mutates `report`)
        // never races the immutable iteration.
        let cleaned_paths: Vec<PathBuf> = report
            .cleaned_deliveries
            .iter()
            .map(|cleaned| cleaned.worktree_path.clone())
            .collect();
        let orphan_paths: Vec<PathBuf> = report.removed_orphans.clone();
        for path in &cleaned_paths {
            remove_delivery_worktree(path, &mut report);
        }
        for path in &orphan_paths {
            remove_delivery_worktree(path, &mut report);
        }

        if !report.is_empty() {
            tracing::warn!(
                abandoned = report.cleaned_deliveries.len(),
                orphans = report.removed_orphans.len(),
                removed = report.removed_worktrees.len(),
                failures = report.cleanup_failures.len(),
                unreadable = report.unreadable_jobs.len(),
                "reconcile (CROC-023): found abandoned delivery state"
            );
        }
        Ok(report)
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

    /// Reads a job's persisted ship report markdown, if present. The job
    /// must exist; a torn or unreadable artifact fails closed.
    pub fn read_ship_report_markdown(
        &self,
        job_id: &JobId,
    ) -> Result<Option<String>, JobLifecycleError> {
        self.require_gate()?;
        self.store.load(job_id)?;
        Ok(ArtifactStore::new(self.data.job_dir(job_id)).read(ArtifactKind::ShipReport)?)
    }

    /// Completes a running job with a validated ship report (CROC-024):
    /// one idempotent step bundling the report publication and the
    /// `JobSucceeded` transition.
    ///
    /// Ordering guarantees:
    /// - An invalid report (empty seam field or wrong schema version) is
    ///   rejected before any artifact is written or any event appended
    ///   (fail-closed; the job stays Running).
    /// - The CROC-036 approval policy is evaluated before any durable
    ///   write: a `RequiresApproval` decision without an existing
    ///   `approval.json` artifact returns `ApprovalRequired` and the job
    ///   stays Running with no report (high-risk ambiguity never silently
    ///   completes). An existing approval artifact satisfies the decision.
    /// - The report is persisted *before* the `JobSucceeded` event, so a
    ///   crash between the two writes leaves a Running job with a report
    ///   artifact — never a completed job without one.
    ///
    /// Delivery pointer (CROC-060): when the caller leaves
    /// `delivery_pointer` empty and the job already carries a
    /// [`DeliveryReceipt`], the pointer is filled with the receipt's commit
    /// SHA, so a delivered job's report always points at the commit. An
    /// explicit pointer always wins; an empty pointer without a receipt is
    /// still rejected by the seam validation (fail-closed).
    ///
    /// Idempotency: the idempotency key is derived from the report content
    /// (a stable FNV-1a hash, see [`fnv1a_hex`]), so retrying the same
    /// completion — even after a process restart — dedups to the existing
    /// state instead of appending a second `JobSucceeded` event. A
    /// *different* report for an already-succeeded job is rejected by the
    /// store's transition table (Succeeded is terminal) and never replaces
    /// the original report.
    pub fn complete(
        &self,
        job_id: &JobId,
        actor: &Actor,
        report: &ShipReport,
    ) -> Result<CompleteOutcome, JobLifecycleError> {
        self.require_gate()?;
        // CROC-060: resolve the delivery pointer from the receipt before
        // validation, so the persisted report (and the idempotency hash)
        // always reflect the resolved value.
        let mut report = report.clone();
        if report.delivery_pointer.trim().is_empty()
            && let Some(receipt) = ArtifactStore::new(self.data.job_dir(job_id))
                .read_json::<DeliveryReceipt>(ArtifactKind::DeliveryReceipt)?
        {
            report.delivery_pointer = receipt.commit_sha.clone();
        }
        // Fail-closed before any durable write: `to_json` validates the
        // schema version and all 7 seam fields.
        let canonical = report
            .to_json()
            .map_err(|error| JobLifecycleError::Serialize(error.to_string()))?;
        let current = self.current(job_id)?;
        let key = format!("complete:{job_id}:{}", fnv1a_hex(canonical.as_bytes()));
        if current.state == JobState::Succeeded {
            // Idempotent retry: the content-derived key dedups to the
            // existing state; a different report errors and the original
            // report is left untouched.
            self.succeed(job_id, actor, &key, current.owner_epoch, &report.outcome)?;
            let markdown = self
                .read_ship_report_markdown(job_id)?
                .ok_or(JobLifecycleError::MissingShipReport { job_id: *job_id })?;
            return Ok(CompleteOutcome {
                job_id: *job_id,
                state: JobState::Succeeded,
                ship_report_markdown: markdown,
            });
        }
        if !transition_accepted(current.state, JobTransition::Succeed) {
            return Err(JobLifecycleError::InvalidCompletionState {
                job_id: *job_id,
                state: current.state,
            });
        }
        // CROC-036 approval policy: high-risk ambiguity cannot silently
        // complete. Evaluate the job's risk, recorded gate results, and
        // findings; a `RequiresApproval` decision is satisfied only by an
        // existing approval artifact, otherwise the job fails closed
        // before any durable write (no report, no state transition).
        let artifact_store = ArtifactStore::new(self.paths().job_dir(job_id));
        let gate_results = artifact_store.read_json::<GateResult>(ArtifactKind::GateResult)?;
        let findings = artifact_store.read_json::<Finding>(ArtifactKind::Finding)?;
        let decision = evaluate(
            &ApprovalPolicy::default(),
            self.resolve_project_risk(),
            gate_results.as_ref().map_or(&[], std::slice::from_ref),
            findings.as_ref().map_or(&[], std::slice::from_ref),
        );
        if let ApprovalDecision::RequiresApproval { reasons } = decision {
            let approved = artifact_store
                .read_json::<Approval>(ArtifactKind::Approval)?
                .is_some();
            if !approved {
                return Err(JobLifecycleError::ApprovalRequired {
                    job_id: *job_id,
                    reasons: reasons.join("; "),
                });
            }
        }
        // Persist the report before the state transition (see the
        // ordering guarantee above), then succeed.
        let rendered = self.publish_ship_report(job_id, &report)?;
        let job = self.succeed(job_id, actor, &key, current.owner_epoch, &report.outcome)?;
        Ok(CompleteOutcome {
            job_id: *job_id,
            state: job.state,
            ship_report_markdown: rendered,
        })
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

    /// Lists the registered evaluators (CROC-065): the coordinator's
    /// discovery surface for which gates exist and how to dispatch an
    /// evaluation for each gate.
    pub fn list_evaluators(&self) -> Result<&[EvaluatorSpec], JobLifecycleError> {
        self.require_gate()?;
        Ok(self.evaluators.list())
    }

    /// Finds the evaluators registered for one gate (CROC-065). Zero, one,
    /// or several: multiple evaluators per gate are supported, and an
    /// unknown gate is an empty list, not an error — the registry defines
    /// the gate set.
    pub fn find_evaluator(
        &self,
        gate_name: &str,
    ) -> Result<Vec<&EvaluatorSpec>, JobLifecycleError> {
        self.require_gate()?;
        Ok(self.evaluators.find(gate_name))
    }

    /// Records one evaluator calibration run (CROC-066) against the job's
    /// durable `calibration.json` artifact. `evaluator_name` names the
    /// evaluator (matching its [`EvaluatorSpec::name`]); `expectation`
    /// declares which baseline the run evaluated — the known-good bucket
    /// or the known-bad bucket — and `run` carries the observed outcome, so
    /// a known-good run that failed raises the noise estimate instead of
    /// being re-bucketed. Re-estimates noise and reliability, persists
    /// atomically, and returns the updated calibration.
    ///
    /// Recording is the repeated measurement the noise model is built on;
    /// duplicate runs are measurements, not errors (bounded by the
    /// caller). A job whose fixed selection protocol was already recorded
    /// stays within that protocol: recording a calibration run never
    /// changes it.
    pub fn record_calibration_run(
        &self,
        job_id: &JobId,
        evaluator_name: &str,
        run: CalibrationRun,
        expectation: CalibrationExpectation,
    ) -> Result<EvaluatorCalibration, JobLifecycleError> {
        self.require_gate()?;
        self.store.load(job_id)?;
        if evaluator_name.trim().is_empty() {
            return Err(CalibrationError::EmptyEvaluatorName.into());
        }
        let store = ArtifactStore::new(self.data.job_dir(job_id));
        let mut calibrations = store
            .read_json::<Vec<EvaluatorCalibration>>(ArtifactKind::Calibration)?
            .unwrap_or_default();
        // The mutable borrow of `calibrations` is scoped to this block so
        // the atomic persist below can borrow the vector immutably.
        let calibration = {
            let mut existing = calibrations
                .iter_mut()
                .find(|calibration| calibration.evaluator_name == evaluator_name);
            if existing.is_none() {
                calibrations.push(EvaluatorCalibration::new(evaluator_name));
                existing = calibrations.last_mut();
            }
            let calibration = existing.expect("a calibration exists after push");
            calibration.record_run(run, expectation);
            calibration.clone()
        };
        store.write_json(ArtifactKind::Calibration, &calibrations)?;
        Ok(calibration)
    }

    /// The job's durable calibration for one evaluator (CROC-066). An
    /// evaluator with no recorded runs returns an uncalibrated default
    /// (unknown noise, not reliable) rather than an error: absence is a
    /// decision input — widening is refused until calibration proves
    /// otherwise — not a defect.
    pub fn calibration(
        &self,
        job_id: &JobId,
        evaluator_name: &str,
    ) -> Result<EvaluatorCalibration, JobLifecycleError> {
        self.require_gate()?;
        self.store.load(job_id)?;
        let store = ArtifactStore::new(self.data.job_dir(job_id));
        let calibrations = store
            .read_json::<Vec<EvaluatorCalibration>>(ArtifactKind::Calibration)?
            .unwrap_or_default();
        Ok(calibrations
            .into_iter()
            .find(|calibration| calibration.evaluator_name == evaluator_name)
            .unwrap_or_else(|| EvaluatorCalibration::new(evaluator_name)))
    }

    /// Whether automatic widening is allowed for `evaluator_name` on this
    /// job (CROC-066): false when the job's calibration for the evaluator
    /// is absent, under-sampled, or too noisy. The coordinator must
    /// consult this before any widening decision — uncalibrated or noisy
    /// evaluators fail toward human review, never silent widening.
    pub fn widening_allowed(
        &self,
        job_id: &JobId,
        evaluator_name: &str,
    ) -> Result<bool, JobLifecycleError> {
        Ok(!self.calibration(job_id, evaluator_name)?.refuse_automatic_widening())
    }

    /// Records the job's fixed selection protocol (CROC-066), persisted as
    /// `selection_protocol.json` *before any evaluation results are
    /// observed*. Enforcement is durable, not conventional:
    /// - the protocol validates (non-empty order, unique names,
    ///   `recorded_at_ms > 0`, held-out evaluators disjoint from the
    ///   order);
    /// - a second protocol for the same job is refused
    ///   ([`CalibrationError::SelectionProtocolAlreadyRecorded`]) — the
    ///   protocol is fixed, not amendable;
    /// - a protocol recorded after any calibration run exists is refused
    ///   ([`CalibrationError::SelectionProtocolAfterResults`]) — the
    ///   protocol must precede results.
    pub fn record_selection_protocol(
        &self,
        job_id: &JobId,
        protocol: &SelectionProtocol,
    ) -> Result<(), JobLifecycleError> {
        self.require_gate()?;
        self.store.load(job_id)?;
        protocol.validate()?;
        let store = ArtifactStore::new(self.data.job_dir(job_id));
        if store.read(ArtifactKind::SelectionProtocol)?.is_some() {
            return Err(CalibrationError::SelectionProtocolAlreadyRecorded {
                job_id: job_id.to_string(),
            }
            .into());
        }
        if store
            .read_json::<Vec<EvaluatorCalibration>>(ArtifactKind::Calibration)?
            .is_some_and(|calibrations| {
                calibrations
                    .iter()
                    .any(|calibration| !calibration.known_good_results.is_empty() || !calibration.known_bad_results.is_empty())
            })
        {
            return Err(CalibrationError::SelectionProtocolAfterResults {
                job_id: job_id.to_string(),
            }
            .into());
        }
        store.write_json(ArtifactKind::SelectionProtocol, protocol)?;
        Ok(())
    }

    /// The job's recorded selection protocol, if any (CROC-066). `None`
    /// means no protocol has been fixed yet — no evaluation results may
    /// have been recorded for the job either (a protocol must precede
    /// results).
    pub fn selection_protocol(
        &self,
        job_id: &JobId,
    ) -> Result<Option<SelectionProtocol>, JobLifecycleError> {
        self.require_gate()?;
        self.store.load(job_id)?;
        Ok(ArtifactStore::new(self.data.job_dir(job_id))
            .read_json::<SelectionProtocol>(ArtifactKind::SelectionProtocol)?)
    }

    /// Plans the execution topology for a job (CROC-032): which evaluators
    /// to run, how many parallel workers, and the partition strategy.
    ///
    /// The inputs are resolved exactly like the coordinator would:
    /// - the job's `work_packet.json` artifact (CROC-030/034 artifact
    ///   store) supplies the execution hints and packet risk — a missing
    ///   packet fails closed with [`JobLifecycleError::MissingWorkPacket`],
    ///   never a silent default plan;
    /// - the registered project risk via the same
    ///   [`Self::resolve_project_risk`] view the CROC-036 approval policy
    ///   uses, so topology and approval decisions cannot disagree on risk;
    /// - the inherited budget via [`BudgetEnforcement::from_budgets`]
    ///   (CROC-038 full inheritance: the worker inherits the packet's
    ///   budgets unchanged), which caps the fan-out width.
    ///
    /// Gated on `croc.jobs_core` and job-existence checked like every
    /// other service operation. Pure query: no durable state is written.
    pub fn plan_topology(&self, job_id: &JobId) -> Result<TopologyPlan, JobLifecycleError> {
        self.require_gate()?;
        self.store.load(job_id)?;
        let packet = ArtifactStore::new(self.data.job_dir(job_id))
            .read_json::<WorkPacket>(ArtifactKind::WorkPacket)?;
        let packet = packet.ok_or(JobLifecycleError::MissingWorkPacket { job_id: *job_id })?;
        let budget = BudgetEnforcement::from_budgets(&packet.budgets);
        Ok(self
            .planner
            .plan(&packet, self.resolve_project_risk(), &budget))
    }

    /// Classifies the job's persisted gate result's `fail` outcome
    /// (CROC-037): `Unknown` when the job has no `gate_result.json`
    /// artifact or the outcome is not a classified infrastructure failure.
    ///
    /// The CROC-034 artifact store keeps one canonical gate result per job
    /// (one writer per artifact), so "all gate results" for a job is the
    /// single artifact; the pure classifier
    /// [`super::findings::classify_gate_failure`] composes over any future
    /// set of results.
    pub fn classify_gate_failure(
        &self,
        job_id: &JobId,
    ) -> Result<InfrastructureFailure, JobLifecycleError> {
        self.require_gate()?;
        self.store.load(job_id)?;
        let result = ArtifactStore::new(self.data.job_dir(job_id))
            .read_json::<GateResult>(ArtifactKind::GateResult)?;
        let classification = match result {
            Some(result) => super::findings::classify_gate_failure(&result),
            None => InfrastructureFailure::Unknown,
        };
        if classification != InfrastructureFailure::Unknown {
            tracing::debug!(
                job_id = %job_id,
                ?classification,
                "gate failure classified as infrastructure; no repair worker dispatched"
            );
        }
        Ok(classification)
    }

    /// Whether any persisted gate failure of the job classifies as an
    /// infrastructure failure (CROC-037). A job with no gate result is not
    /// an infrastructure failure. The coordinator checks this before
    /// dispatching a repair worker.
    pub fn has_infrastructure_failure(&self, job_id: &JobId) -> Result<bool, JobLifecycleError> {
        Ok(self.classify_gate_failure(job_id)? != InfrastructureFailure::Unknown)
    }

    /// Persists a validated gate result as the job's canonical
    /// `gate_result.json` artifact and emits `GateEvaluated` (CROC-025).
    /// The coordinator's seam for recording gate evaluations — including
    /// `run_repair_loop` reruns — so every persisted evaluation is
    /// observable. An invalid result fails closed before any write or
    /// notification.
    pub fn record_gate_result(
        &self,
        job_id: &JobId,
        result: &GateResult,
    ) -> Result<(), JobLifecycleError> {
        self.require_gate()?;
        self.store.load(job_id)?;
        result
            .validate()
            .map_err(|error| JobLifecycleError::Serialize(error.to_string()))?;
        ArtifactStore::new(self.data.job_dir(job_id)).write_json(ArtifactKind::GateResult, result)?;
        self.notify_observers(|| LifecycleEvent::GateEvaluated {
            job_id: *job_id,
            gate_name: result.gate_name.clone(),
            outcome: super::observer::gate_outcome_name(&result.outcome).to_string(),
        });
        Ok(())
    }

    /// Runs one evaluator command (CROC-033) in the service's cwd and
    /// returns the typed run with the produced [`GateResult`]: exit 0 →
    /// pass, nonzero → fail carrying the CROC-034 blocker finding with the
    /// CROC-037 infrastructure classification applied. Gated on
    /// `croc.jobs_core` and job-existence checked like every other service
    /// operation. Persistence stays the caller's seam
    /// ([`Self::record_gate_result`]); this method only runs.
    pub fn run_evaluator(
        &self,
        job_id: &JobId,
        command: &[String],
        gate_name: &str,
        evaluator_version: &str,
    ) -> Result<EvaluationRun, JobLifecycleError> {
        self.require_gate()?;
        self.job_store().load(job_id)?;
        Ok(super::executor::run_evaluator(
            job_id,
            self.cwd_dir(),
            command,
            gate_name,
            evaluator_version,
        )?)
    }

    /// Runs one repair command (CROC-033) in the service's cwd, detects
    /// the changed working-tree paths, and enforces the permitted repair
    /// scope — an out-of-scope change is a hard rejection, never a silent
    /// trim (CROC-035 convention). An empty permitted scope is rejected
    /// before the command runs. Gated on `croc.jobs_core` and
    /// job-existence checked like every other service operation.
    pub fn run_repair(
        &self,
        job_id: &JobId,
        command: &[String],
        permitted_scope: &[String],
    ) -> Result<RepairRun, JobLifecycleError> {
        self.require_gate()?;
        self.job_store().load(job_id)?;
        Ok(super::executor::run_repair(
            job_id,
            self.cwd_dir(),
            command,
            permitted_scope,
        )?)
    }
}

/// Stable 64-bit FNV-1a hash of `bytes`, hex-encoded. Deterministic across
/// Rust releases and platforms (unlike `DefaultHasher`), so a retried
/// completion derives the same idempotency key after a process restart.
/// `pub(crate)`: the CROC-033 executor reuses the primitive for
/// working-tree content hashing.
pub(crate) fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// True when `path` currently exists as a directory or a symlink (delivery
/// worktrees are directories; btrfs-exposed ones may be symlinks). A path
/// already gone is nothing to do, so it is never reported as cleaned.
fn is_dir_or_symlink(path: &Path) -> bool {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => meta.file_type().is_dir() || meta.file_type().is_symlink(),
        Err(_) => false,
    }
}

/// True when `path` looks like a delivery worktree directory: its name
/// starts with the delivery prefix and it currently exists as a directory
/// or symlink. The prefix is what excludes CROC-031 targeting worktrees,
/// which share the `<data>/worktrees/` base directory.
fn is_delivery_worktree_dir(path: &Path) -> bool {
    if !path
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with(DELIVERY_WORKTREE_PREFIX))
    {
        return false;
    }
    is_dir_or_symlink(path)
}

/// Removes one abandoned or orphaned delivery worktree via the shared
/// `xai-fast-worktree` cleanup primitive and records the outcome in the
/// report. Never fatal: a failure leaves the path in place (and listed in
/// [`ReconcileReport::cleanup_failures`]) for the next start.
fn remove_delivery_worktree(path: &Path, report: &mut ReconcileReport) {
    match remove_worktree(path) {
        Ok(_) => {
            report.removed_worktrees.push(path.to_path_buf());
            tracing::warn!(
                worktree = %path.display(),
                "reconcile: removed abandoned delivery worktree (CROC-023)"
            );
        }
        Err(error) => {
            report.cleanup_failures.push(ReconcileFailure {
                path: path.to_path_buf(),
                error: error.to_string(),
            });
            tracing::warn!(
                worktree = %path.display(),
                %error,
                "reconcile: failed to remove abandoned delivery worktree"
            );
        }
    }
}
