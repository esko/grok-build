//! CROC-055 Herdr status surface: a typed, deterministic view of
//! coordinator, job, population, gate, and approval state.
//!
//! The surface is a read-only consumer exactly like the CROC-025 observer
//! events are, but it renders **durable** state: the CROC-021 job store and
//! the per-job artifact store (the same state the CLI and coordinator tools
//! read), never the transient observer stream. A Herdr pane rendered from
//! [`render_status`] therefore cannot diverge from the durable record.
//!
//! Detail levels: [`DetailLevel::Summary`] (the default) hides leaf-worker
//! noise — jobs started by a worker actor (DEC-1, see the CROC-055 intent
//! doc) and their gate/approval entries are omitted; [`DetailLevel::Full`]
//! drills down and shows every job. The population aggregate is present in
//! both modes: it is the drill-up of worker state, not the noise (DEC-3).
//!
//! The renderer never fails the pane: an unreadable job or artifact is
//! logged and skipped, and a service whose `croc.jobs_core` gate is
//! disabled renders an empty surface (nothing observable) rather than an
//! error (DEC-7).

use serde::{Deserialize, Serialize};
use xai_grok_config::croc_job_store::{ActorKind, JobEventType, JobId, JobState};

use super::artifacts::{Approval, ArtifactKind, ArtifactStore};
use super::dedup::DedupTracker;
use super::events::{actor_kind_name, event_type_name};
use super::findings::GateResult;
use super::observer::gate_outcome_name;
use super::service::{JobLifecycleService, LifecycleView};
use super::types::{now_ms, JobLifecycleError};

/// How much of the status surface to render.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DetailLevel {
    /// Hide leaf-worker noise: coordinator-level jobs and their
    /// gates/approvals only (the population aggregate is still present).
    Summary,
    /// Drill-down: every job, including leaf workers, with their gates and
    /// approvals.
    Full,
}

/// The complete status surface: coordinator aggregate, job rows, the
/// population aggregate, gate results, and approvals.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StatusSurface {
    pub coordinator: CoordinatorStatus,
    pub jobs: Vec<JobStatus>,
    /// `None` when no worker jobs exist (nothing to populate).
    pub population: Option<PopulationStatus>,
    pub gates: Vec<GateStatus>,
    pub approvals: Vec<ApprovalStatus>,
}

impl StatusSurface {
    /// An empty surface: no jobs observable. Returned when the service's
    /// state cannot be read at all (e.g. the `croc.jobs_core` gate is
    /// disabled); a status pane reflects nothing observable rather than
    /// erroring (DEC-7).
    pub fn empty() -> Self {
        Self {
            coordinator: CoordinatorStatus::default(),
            jobs: Vec::new(),
            population: None,
            gates: Vec::new(),
            approvals: Vec::new(),
        }
    }
}

/// Coordinator-level aggregate over every job in the store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CoordinatorStatus {
    /// Non-terminal jobs (`Created`, `Running`, `Paused`).
    pub active_jobs: usize,
    /// Jobs that reached `Succeeded`.
    pub completed_jobs: usize,
    /// Jobs that reached `Failed`.
    pub failed_jobs: usize,
    /// Seconds since the oldest known job was created (`0` with no jobs;
    /// the observable proxy for coordinator uptime, DEC-4).
    pub uptime_seconds: u64,
}

/// One job row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobStatus {
    pub job_id: JobId,
    pub state: JobState,
    /// Start metadata name; empty when the job's history carries none.
    pub name: String,
    /// The job's planned fan-out width (`TopologyPlan::max_parallel_workers`
    /// from CROC-032), `0` when the job has no work packet — nothing is
    /// planned (DEC-5).
    pub unit_count: usize,
    pub health: JobHealth,
}

/// Health of one job, deterministic from durable state only (DEC-6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobHealth {
    /// Nothing failing and nothing awaiting review.
    Healthy,
    /// The canonical gate outcome is `ask_user` or `auto_fix`: human input
    /// or a bounded repair is pending.
    ReviewNeeded,
    /// The job is `Failed`/`Cancelled`, or its canonical gate result is a
    /// `fail`.
    Failing,
}

/// Aggregate over the leaf-worker population (DEC-2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PopulationStatus {
    /// Leaf-worker jobs (started by a worker actor).
    pub total_workers: usize,
    /// Leaf-worker jobs currently in `Running`.
    pub active_workers: usize,
    /// Fraction of worker findings that were genuinely new (0–1), via the
    /// CROC-043 dedup tracker over the workers' canonical gate results.
    pub unique_yield: f64,
    /// Duplicate rate over the same finding stream: how close the
    /// population is to diminishing returns (0–1), per CROC-040's
    /// definition of saturation.
    pub saturation: f64,
}

/// One gate evaluation, surfaced from the job's canonical
/// `gate_result.json` artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GateStatus {
    pub gate_name: String,
    /// Stable wire name: `pass`, `auto_fix`, `ask_user`, `no_op`, or
    /// `fail` (CROC-025 vocabulary).
    pub outcome: String,
    /// Milliseconds since the Unix epoch.
    pub evaluated_at_ms: u64,
}

/// One approval record, surfaced from the job's `approval.json` artifact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ApprovalStatus {
    pub decision: String,
    pub approver: String,
    /// Milliseconds since the Unix epoch.
    pub at_ms: u64,
}

/// Renders the status surface for one service. Infallible by contract
/// (DEC-7): when the job list cannot be read (e.g. the `croc.jobs_core`
/// gate is disabled) the surface is empty; unreadable jobs and artifacts
/// are logged and skipped.
///
/// Ordering is deterministic (DEC-8): jobs (and their gates/approvals) are
/// ordered by job creation time, ties by job id.
pub fn render_status(service: &JobLifecycleService, detail_level: DetailLevel) -> StatusSurface {
    let jobs = match service.list() {
        Ok(jobs) => jobs,
        Err(error) => {
            tracing::warn!(%error, "status surface: job list unreadable; rendering an empty surface");
            return StatusSurface::empty();
        }
    };

    let mut views = Vec::with_capacity(jobs.len());
    for summary in jobs {
        match service.show(&summary.job_id) {
            Ok(view) => views.push(view),
            Err(error) => {
                tracing::warn!(
                    job_id = %summary.job_id,
                    %error,
                    "status surface: skipping unreadable job"
                );
            }
        }
    }
    views.sort_by_key(|view| (view.created_at_ms, view.job_id.to_string()));

    let mut surface = StatusSurface::empty();
    let mut oldest_created_at_ms: Option<u64> = None;
    let mut tracker = DedupTracker::new();
    let mut worker_total = 0usize;
    let mut worker_active = 0usize;
    let show_workers = detail_level == DetailLevel::Full;

    for view in &views {
        oldest_created_at_ms = Some(
            oldest_created_at_ms
                .map_or(view.created_at_ms, |oldest| oldest.min(view.created_at_ms)),
        );
        let is_worker = started_by_worker(view);
        let gate = read_gate_result(service, &view.job_id);

        if is_worker {
            // The population is the leaf workers: every worker counts, in
            // both detail levels (DEC-3), and its findings feed the dedup
            // tracker that yields `unique_yield` / `saturation` (DEC-2).
            worker_total += 1;
            if view.state == JobState::Running {
                worker_active += 1;
            }
            if let Some(gate) = &gate {
                for finding in &gate.findings {
                    tracker.record(finding);
                }
            }
        }
        if is_worker && !show_workers {
            // Summary: leaf-worker noise hidden, drill-down available in
            // Full.
            continue;
        }

        surface.jobs.push(job_status(service, view, gate.as_ref()));
        if let Some(gate) = gate {
            surface.gates.push(gate_status(&gate));
        }
        if let Some(approval) = read_approval(service, &view.job_id) {
            surface.approvals.push(approval_status(&approval));
        }
        // Cancelled is terminal but neither completed nor failed, so it is
        // counted in none of the three counters; the job row still shows
        // its state.
        match view.state {
            JobState::Succeeded => surface.coordinator.completed_jobs += 1,
            JobState::Failed => surface.coordinator.failed_jobs += 1,
            JobState::Created | JobState::Running | JobState::Paused => {
                surface.coordinator.active_jobs += 1
            }
            JobState::Cancelled => {}
        }
    }

    if let Some(oldest) = oldest_created_at_ms {
        surface.coordinator.uptime_seconds = now_ms().saturating_sub(oldest) / 1000;
    }
    if worker_total > 0 {
        let unique_yield = tracker.unique_yield();
        surface.population = Some(PopulationStatus {
            total_workers: worker_total,
            active_workers: worker_active,
            unique_yield,
            saturation: 1.0 - unique_yield,
        });
    }
    surface
}

/// Whether the job was started by a worker actor — the durable leaf-worker
/// signal (DEC-1). Reads the first `JobStarted` event's actor kind (a job
/// resumed from pause carries later `JobStarted` events under the resumer's
/// actor; the first one is the starter).
fn started_by_worker(view: &LifecycleView) -> bool {
    view.events
        .iter()
        .find(|event| event.event_type == event_type_name(JobEventType::JobStarted))
        .map(|event| event.actor_kind == actor_kind_name(ActorKind::Worker))
        .unwrap_or(false)
}

fn job_status(
    service: &JobLifecycleService,
    view: &LifecycleView,
    gate: Option<&GateResult>,
) -> JobStatus {
    JobStatus {
        job_id: view.job_id,
        state: view.state,
        name: view
            .metadata
            .as_ref()
            .map(|metadata| metadata.name.clone())
            .unwrap_or_default(),
        unit_count: unit_count(service, &view.job_id),
        health: health(view, gate),
    }
}

/// The job's planned fan-out width (DEC-5): the CROC-032 topology plan's
/// `max_parallel_workers` when the job carries a CROC-030 work packet, `0`
/// otherwise (nothing planned). A missing packet is the expected absence;
/// any other planning error is logged at debug and surfaces as `0` — the
/// pane never fails on one job's plan.
fn unit_count(service: &JobLifecycleService, job_id: &JobId) -> usize {
    match service.plan_topology(job_id) {
        Ok(plan) => plan.max_parallel_workers,
        Err(JobLifecycleError::MissingWorkPacket { .. }) => 0,
        Err(error) => {
            tracing::debug!(
                job_id = %job_id,
                %error,
                "status surface: topology plan unreadable; unit_count 0"
            );
            0
        }
    }
}

/// Deterministic health from job state and the canonical gate result
/// (DEC-6): terminal failure states and failed gates are `Failing`;
/// `ask_user`/`auto_fix` outcomes are `ReviewNeeded`; everything else is
/// `Healthy`.
fn health(view: &LifecycleView, gate: Option<&GateResult>) -> JobHealth {
    if matches!(view.state, JobState::Failed | JobState::Cancelled) {
        return JobHealth::Failing;
    }
    match gate.map(|result| &result.outcome) {
        Some(super::findings::GateOutcome::Fail(_)) => JobHealth::Failing,
        Some(
            super::findings::GateOutcome::AskUser(_)
            | super::findings::GateOutcome::AutoFix(_),
        ) => JobHealth::ReviewNeeded,
        _ => JobHealth::Healthy,
    }
}

fn gate_status(result: &GateResult) -> GateStatus {
    GateStatus {
        gate_name: result.gate_name.clone(),
        outcome: gate_outcome_name(&result.outcome).to_string(),
        evaluated_at_ms: result.evaluated_at_ms,
    }
}

fn approval_status(approval: &Approval) -> ApprovalStatus {
    ApprovalStatus {
        decision: approval.decision.clone(),
        approver: approval.approver.clone(),
        at_ms: approval.at_ms,
    }
}

/// Reads the job's canonical `gate_result.json`, if present. An unreadable
/// artifact (torn write, symlink) is logged and treated as absent — the
/// pane never fails on one job's artifact (DEC-7).
fn read_gate_result(service: &JobLifecycleService, job_id: &JobId) -> Option<GateResult> {
    match ArtifactStore::new(service.paths().job_dir(job_id)).read_json::<GateResult>(
        ArtifactKind::GateResult,
    ) {
        Ok(result) => result,
        Err(error) => {
            tracing::warn!(
                job_id = %job_id,
                %error,
                "status surface: gate result unreadable; skipping"
            );
            None
        }
    }
}

/// Reads the job's `approval.json`, if present. Same fail-safe rule as
/// [`read_gate_result`].
fn read_approval(service: &JobLifecycleService, job_id: &JobId) -> Option<Approval> {
    match ArtifactStore::new(service.paths().job_dir(job_id)).read_json::<Approval>(
        ArtifactKind::Approval,
    ) {
        Ok(approval) => approval,
        Err(error) => {
            tracing::warn!(
                job_id = %job_id,
                %error,
                "status surface: approval unreadable; skipping"
            );
            None
        }
    }
}
