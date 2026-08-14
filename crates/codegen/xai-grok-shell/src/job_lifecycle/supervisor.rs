//! CROC-063 foreground and detached supervisor modes.
//!
//! The supervisor is the long-running process that owns the job lifecycle:
//! it fences ownership of the jobs it manages (CROC-021 owner epochs),
//! dispatches evaluators, drives the CROC-035 repair loop, waits for
//! approval, applies delivery, and transitions jobs to their terminal
//! states. It reuses [`JobLifecycleService`], the CROC-025 observer events,
//! and the CROC-035 repair loop — it introduces no second event log,
//! scheduler, or execution engine.
//!
//! Two modes ([`SupervisorMode`]):
//! - **Foreground**: attached to the terminal. [`Supervisor::run`] blocks,
//!   ticking until every attached job reaches a terminal state, and prints
//!   progress to stdout and failures to stderr.
//! - **Detached**: background daemon. [`Supervisor::run`] returns
//!   immediately and the caller drives [`Supervisor::tick`] on its own
//!   schedule ([`Supervisor::poll_interval`] is the recommended cadence).
//!   Each tick journals its events to the mode's `log_file`.
//!
//! Ownership fencing: [`Supervisor::attach_job`] acquires ownership through
//! the store, which bumps the job's owner epoch. Every transition the
//! supervisor applies carries the fenced epoch; if another supervisor
//! acquires the job in between, the store rejects the stale-epoch write
//! ([`JobStoreError::StaleOwner`]) and the job is quarantined: a
//! [`SupervisorEvent::JobFailed`] event names the ownership loss and the
//! supervisor stops managing the job. Two supervisors can never both
//! dispatch the same job.

use std::collections::HashMap;
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use xai_grok_config::croc_job_store::{
    Actor, ActorKind, JobEventType, JobId, JobState, JobStoreError,
};

use super::artifacts::{Approval, ArtifactKind, ArtifactStore};
use super::events::{FIELD_ERROR, FIELD_REASON};
use super::evaluator_registry::EvaluatorRegistry;
use super::executor;
use super::findings::{Finding, GateResult};
use super::observer::gate_outcome_name;
use super::repair_loop::{RepairLoopConfig, RepairLoopResult, RepairOutcome};
use super::service::JobLifecycleService;
use super::types::{is_terminal_state, now_ms, JobLifecycleError};

/// The actor identity every supervisor transition is recorded under, so
/// supervisor writes are distinguishable from coordinator-tool and user
/// writes in the event log.
pub fn supervisor_actor() -> Actor {
    Actor {
        kind: ActorKind::Coordinator,
        id: "croc-supervisor".to_string(),
    }
}

/// How the supervisor runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum SupervisorMode {
    /// Attached to terminal; outputs progress to stdout/stderr.
    Foreground,
    /// Background daemon; logs to file, no terminal.
    Detached { log_file: PathBuf },
}

/// Policy knobs for the supervisor pipeline. Every knob defaults to the
/// fail-safe value: approval is required before delivery, and the repair
/// loop's own fail-safe defaults are inherited (CROC-035/036).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SupervisorConfig {
    /// Repair-loop policy for auto-fix gate outcomes (CROC-035). Defaults:
    /// `max_attempts = 3`, approval required between attempts.
    pub repair: RepairLoopConfig,
    /// When true (default), delivery requires an `approval.json` artifact
    /// (CROC-036); without one the supervisor emits a progress event and
    /// the job stays Running.
    pub require_approval_before_delivery: bool,
}

impl Default for SupervisorConfig {
    fn default() -> Self {
        Self {
            repair: RepairLoopConfig::default(),
            require_approval_before_delivery: true,
        }
    }
}

/// The evaluation/dispatch seam of the supervisor (CROC-063). One method per
/// pipeline stage; every method returns a deterministic result so the
/// supervisor's state machine is testable without provider calls.
///
/// - [`SupervisorDriver::evaluate`] runs one gate evaluation and returns its
///   [`GateResult`]. An `Err` fails the job toward human review (the job is
///   transitioned to `Failed` with the error).
/// - [`SupervisorDriver::repair`] applies one bounded repair for the
///   auto-fix findings and returns the changed repo-relative paths (the
///   repair loop enforces the findings' permitted scope). The default is a
///   no-op (nothing changed); the loop then reruns the evaluation.
/// - [`SupervisorDriver::deliver`] applies the delivery side-effect for an
///   approved, passing job. The default is a no-op: CROC-060 delivery stays
///   on the `job_deliver` tool; the seam is where a delivery runner plugs in.
pub trait SupervisorDriver: Send {
    /// Runs one gate evaluation for `job_id` and returns its result.
    fn evaluate(&mut self, job_id: &JobId) -> Result<GateResult, String>;

    /// Applies one bounded repair for `findings`; returns the changed
    /// repo-relative paths (scope-enforced by the repair loop).
    fn repair(&mut self, job_id: &JobId, findings: &[Finding]) -> Result<Vec<String>, String> {
        let _ = (job_id, findings);
        Ok(Vec::new())
    }

    /// Applies the delivery side-effect for an approved, passing job.
    fn deliver(&mut self, job_id: &JobId) -> Result<(), String> {
        let _ = job_id;
        Ok(())
    }
}

/// The default driver: dispatches the first registered evaluator (CROC-065
/// default registry: `tests`, `build`, `lint`) through the CROC-033 executor
/// in the service's cwd, repairs nothing (no repair commands are registered
/// yet), and no-ops delivery (the CROC-060 `job_deliver` tool owns delivery).
///
/// The pipeline is single-gate for this slice: one `gate_result.json` is the
/// canonical gate result, so the first registered evaluator is the gate that
/// runs. Multi-gate sequencing is an open product question (see the
/// CROC-063 intent doc).
pub struct DefaultDriver {
    cwd: PathBuf,
    evaluators: EvaluatorRegistry,
}

impl DefaultDriver {
    pub fn new(cwd: PathBuf) -> Self {
        Self {
            cwd,
            evaluators: EvaluatorRegistry::default_registry(),
        }
    }
}

impl SupervisorDriver for DefaultDriver {
    fn evaluate(&mut self, job_id: &JobId) -> Result<GateResult, String> {
        let Some(spec) = self.evaluators.list().first() else {
            return Err(format!("no evaluator registered to dispatch for job {job_id}"));
        };
        let run = executor::run_evaluator(
            job_id,
            &self.cwd,
            &spec.command,
            &spec.gate_name,
            &spec.version,
        )
        .map_err(|error| error.to_string())?;
        Ok(run.gate_result)
    }
}

/// One observable event produced by a supervisor tick. The vocabulary is
/// stable for consumers: every variant is tagged (`"type"`), fields are
/// `deny_unknown_fields`, and each job emits at most one terminal event
/// (`JobCompleted`/`JobFailed`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum SupervisorEvent {
    /// A pipeline step produced a message (gate evaluated, repair result,
    /// approval required, escalation).
    JobProgress { job_id: JobId, message: String },
    /// The job reached `Succeeded`.
    JobCompleted { job_id: JobId },
    /// The job reached `Failed`/`Cancelled`, the supervisor lost ownership
    /// (stale-epoch quarantine), or a per-job error occurred.
    JobFailed { job_id: JobId, error: String },
}

impl SupervisorEvent {
    /// Stable one-line rendering for the terminal (foreground) and the
    /// detached log file.
    fn render_line(&self) -> String {
        match self {
            SupervisorEvent::JobProgress { job_id, message } => {
                format!("[croc-supervisor] job {job_id}: {message}")
            }
            SupervisorEvent::JobCompleted { job_id } => {
                format!("[croc-supervisor] job {job_id} completed")
            }
            SupervisorEvent::JobFailed { job_id, error } => {
                format!("[croc-supervisor] job {job_id} failed: {error}")
            }
        }
    }
}

/// Supervisor failures. Per-job failures are surfaced as
/// [`SupervisorEvent::JobFailed`] events by [`Supervisor::tick`], never as
/// tick errors; this type carries the failures that concern the supervisor
/// as a whole (the CROC-020 gate) or a caller's own misuse.
#[derive(Debug, thiserror::Error)]
pub enum SupervisorError {
    /// The `croc.jobs_core` gate (CROC-020) rejected the operation.
    #[error("Croc jobs core is disabled; set `croc.jobs_core = true` in Croc configuration")]
    JobsCoreDisabled,

    /// The underlying job lifecycle layer rejected the operation.
    #[error(transparent)]
    Lifecycle(#[from] JobLifecycleError),

    /// The job is not attached to this supervisor (only reachable through a
    /// defensive check; a managed job always has a fenced epoch).
    #[error("job {job_id} is not attached to this supervisor")]
    NotAttached { job_id: JobId },
}

/// Process-local counter making each supervisor instance's attach key
/// unique (paired with the process id, so restarts and concurrent
/// supervisors never share an attach key).
static NEXT_SUPERVISOR_INSTANCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn new_instance_id() -> String {
    let counter = NEXT_SUPERVISOR_INSTANCE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    format!("{}:{}", std::process::id(), counter)
}

/// The supervisor owns the job lifecycle and drives it through
/// evaluation → repair → approval → delivery.
pub struct Supervisor {
    service: JobLifecycleService,
    mode: SupervisorMode,
    /// Jobs the supervisor is actively managing.
    active_jobs: Vec<JobId>,
    /// The fenced owner epoch of every managed job, from
    /// [`JobLifecycleService::acquire_ownership`] at attach time.
    owner_epochs: HashMap<JobId, u64>,
    /// Instance-unique attach key component (pid:counter).
    instance_id: String,
    /// Poll interval for detached mode (default 5s). Foreground `run()`
    /// sleeps this long between ticks; detached callers should poll `tick()`
    /// at roughly this cadence.
    pub poll_interval: Duration,
    /// The evaluation/dispatch seam (injectable for tests).
    driver: Box<dyn SupervisorDriver>,
    config: SupervisorConfig,
}

impl Supervisor {
    /// Constructs a supervisor with the default driver (dispatches the
    /// first registered evaluator in the service's cwd) and the default
    /// config (approval required before delivery).
    pub fn new(service: JobLifecycleService, mode: SupervisorMode) -> Self {
        let cwd = service.cwd_dir().to_path_buf();
        Self::with_driver_and_config(
            service,
            mode,
            Box::new(DefaultDriver::new(cwd)),
            SupervisorConfig::default(),
        )
    }

    /// Constructs a supervisor with an explicit driver (tests and embedders
    /// inject scripted drivers for deterministic outcomes).
    pub fn with_driver(
        service: JobLifecycleService,
        mode: SupervisorMode,
        driver: Box<dyn SupervisorDriver>,
    ) -> Self {
        Self::with_driver_and_config(service, mode, driver, SupervisorConfig::default())
    }

    /// Full construction: explicit driver and policy config.
    pub fn with_driver_and_config(
        service: JobLifecycleService,
        mode: SupervisorMode,
        driver: Box<dyn SupervisorDriver>,
        config: SupervisorConfig,
    ) -> Self {
        Self {
            service,
            mode,
            active_jobs: Vec::new(),
            owner_epochs: HashMap::new(),
            instance_id: new_instance_id(),
            poll_interval: Duration::from_secs(5),
            driver,
            config,
        }
    }

    /// The jobs this supervisor is currently managing.
    pub fn managed_jobs(&self) -> &[JobId] {
        &self.active_jobs
    }

    /// Fences ownership of `job_id` (CROC-021): the store appends an
    /// `OwnershipAcquired` event and bumps the owner epoch, and every
    /// transition this supervisor later applies carries the returned epoch.
    /// Idempotent per instance: a retried attach of the same job dedups to
    /// the same epoch. Another supervisor attaching afterwards acquires a
    /// fresh epoch and fences this one out.
    pub fn attach_job(&mut self, job_id: JobId) -> Result<(), SupervisorError> {
        self.require_gate()?;
        let key = format!("supervisor:acquire:{job_id}:{}", self.instance_id);
        let (epoch, _) = self.service.acquire_ownership(&job_id, &supervisor_actor(), &key)?;
        self.owner_epochs.insert(job_id, epoch);
        if !self.active_jobs.contains(&job_id) {
            self.active_jobs.push(job_id);
        }
        Ok(())
    }

    /// Stops managing `job_id`: no further dispatch, no further transitions.
    /// A no-op for unknown jobs. Ownership is not released (the store has no
    /// release event); a later attach re-fences.
    pub fn detach_job(&mut self, job_id: JobId) {
        self.active_jobs.retain(|id| *id != job_id);
        self.owner_epochs.remove(&job_id);
    }

    /// Runs one tick: checks active jobs, dispatches evaluators, handles
    /// repair loop outcomes, and advances the pipeline for every managed
    /// job. Terminal jobs emit their event exactly once and leave the
    /// managed set; per-job failures are events, never tick errors. In
    /// detached mode each tick journals its events to the log file. The
    /// only tick-level failure is the CROC-020 gate check.
    pub fn tick(&mut self) -> Result<Vec<SupervisorEvent>, SupervisorError> {
        self.require_gate()?;
        let mut events = Vec::new();
        let mut remaining = Vec::with_capacity(self.active_jobs.len());
        for job_id in std::mem::take(&mut self.active_jobs) {
            let mut job_events = self.process_job(&job_id);
            events.append(&mut job_events);
            if self.owner_epochs.contains_key(&job_id) {
                remaining.push(job_id);
            }
        }
        self.active_jobs = remaining;
        if matches!(self.mode, SupervisorMode::Detached { .. }) {
            self.journal(&events);
        }
        Ok(events)
    }

    /// Runs the supervisor. In foreground mode this blocks until every
    /// attached job reaches a terminal state, printing events to
    /// stdout/stderr between ticks. In detached mode it returns immediately:
    /// the caller owns the schedule and drives [`Self::tick`] (at roughly
    /// `poll_interval`).
    pub fn run(&mut self) -> Result<(), SupervisorError> {
        if matches!(self.mode, SupervisorMode::Detached { .. }) {
            return Ok(());
        }
        loop {
            let events = self.tick()?;
            for event in &events {
                match event {
                    SupervisorEvent::JobCompleted { .. } => println!("{}", event.render_line()),
                    _ => eprintln!("{}", event.render_line()),
                }
            }
            if self.active_jobs.is_empty() {
                return Ok(());
            }
            std::thread::sleep(self.poll_interval);
        }
    }

    /// Drives one managed job one step through the pipeline:
    /// evaluation → repair → approval → delivery → completion.
    /// Removes the job from management when it reaches a terminal state.
    /// A per-job failure becomes a `JobFailed` event appended after any
    /// accumulated progress events (observability is never dropped) and the
    /// job is detached/quarantined; this method itself never fails.
    fn process_job(&mut self, job_id: &JobId) -> Vec<SupervisorEvent> {
        let mut events = Vec::new();
        if let Err(error) = self.process_job_inner(job_id, &mut events) {
            // Quarantine: ownership lost, store/artifact error, invalid gate
            // result — observable, never a silent drop, never a tick abort.
            events.push(SupervisorEvent::JobFailed {
                job_id: *job_id,
                error: error.to_string(),
            });
            self.owner_epochs.remove(job_id);
        }
        events
    }

    /// The pipeline body of [`Self::process_job`]; the caller owns the event
    /// list so accumulated observability survives a later failure.
    fn process_job_inner(
        &mut self,
        job_id: &JobId,
        events: &mut Vec<SupervisorEvent>,
    ) -> Result<(), SupervisorError> {
        let materialized = self.service.current(job_id)?;
        if is_terminal_state(materialized.state) {
            // A job that finished between ticks (or was attached already
            // terminal) emits its event exactly once and leaves the set.
            events.push(match materialized.state {
                JobState::Succeeded => SupervisorEvent::JobCompleted { job_id: *job_id },
                JobState::Failed | JobState::Cancelled => SupervisorEvent::JobFailed {
                    job_id: *job_id,
                    error: self.terminal_message(job_id)?,
                },
                JobState::Created | JobState::Running | JobState::Paused => {
                    unreachable!("terminal check above")
                }
            });
            self.owner_epochs.remove(job_id);
            return Ok(());
        }
        if materialized.state != JobState::Running {
            // Created/Paused: durable but not executing; the supervisor must
            // not fight a pause. Nothing to dispatch.
            return Ok(());
        }

        // Stage 1 — evaluation: only when no canonical gate result exists.
        if self.read_gate_result(job_id)?.is_none() {
            let result = match self.driver.evaluate(job_id) {
                Ok(result) => result,
                Err(error) => {
                    // An evaluator dispatch failure fails the job toward
                    // human review: decisive, observable, reviewable.
                    let message = format!("evaluator dispatch failed: {error}");
                    self.fail_job(job_id, &message)?;
                    events.push(SupervisorEvent::JobFailed {
                        job_id: *job_id,
                        error: message,
                    });
                    self.owner_epochs.remove(job_id);
                    return Ok(());
                }
            };
            // `record_gate_result` validates the result before persisting.
            self.service.record_gate_result(job_id, &result)?;
            events.push(SupervisorEvent::JobProgress {
                job_id: *job_id,
                message: format!(
                    "gate '{}' evaluated: {}",
                    result.gate_name,
                    gate_outcome_name(&result.outcome)
                ),
            });
        }

        // Stage 2 — repair loop classification (CROC-035). The loop reads
        // the canonical gate result itself; pass/no_op → NotNeeded,
        // ask_user/fail → Escalated, auto_fix → bounded repair iterations.
        let loop_result = self.service.run_repair_loop(job_id, &self.config.repair, |findings| {
            let changed = self.driver.repair(job_id, findings).map_err(|error| error.to_string())?;
            let rerun = self.driver.evaluate(job_id).map_err(|error| error.to_string())?;
            Ok((changed, rerun))
        })?;
        match loop_result {
            RepairLoopResult::NotNeeded => {}
            RepairLoopResult::Escalated { reasons } => {
                events.push(SupervisorEvent::JobProgress {
                    job_id: *job_id,
                    message: format!("human review required: {}", reasons.join("; ")),
                });
                return Ok(());
            }
            RepairLoopResult::Repaired { outcome, attempts } => {
                match outcome {
                    RepairOutcome::Fixed => {
                        events.push(SupervisorEvent::JobProgress {
                            job_id: *job_id,
                            message: format!("repair loop fixed in {} attempt(s)", attempts.len()),
                        });
                    }
                    RepairOutcome::Retry => {
                        events.push(SupervisorEvent::JobProgress {
                            job_id: *job_id,
                            message: format!(
                                "repair attempt {} needs another iteration",
                                attempts.len()
                            ),
                        });
                        return Ok(());
                    }
                    RepairOutcome::Exhausted | RepairOutcome::Escalated => {
                        events.push(SupervisorEvent::JobProgress {
                            job_id: *job_id,
                            message: format!("repair outcome {outcome:?}: human review required"),
                        });
                        return Ok(());
                    }
                }
            }
        }

        // Stage 3 — approval (CROC-036), when configured.
        if self.config.require_approval_before_delivery && !self.approval_present(job_id)? {
            events.push(SupervisorEvent::JobProgress {
                job_id: *job_id,
                message: "approval required before delivery; job waiting for approval.json"
                    .to_string(),
            });
            return Ok(());
        }

        // Stage 4 — delivery seam, then completion. Ownership is verified
        // before the unguarded delivery side-effect: if another supervisor
        // fenced this one out, the job is quarantined now instead of after
        // doing delivery work for a job we no longer own. The succeed below
        // remains the durable guard (the store re-verifies the epoch).
        self.verify_ownership(job_id)?;
        if let Err(error) = self.driver.deliver(job_id) {
            let message = format!("delivery failed: {error}");
            self.fail_job(job_id, &message)?;
            events.push(SupervisorEvent::JobFailed {
                job_id: *job_id,
                error: message,
            });
            self.owner_epochs.remove(job_id);
            return Ok(());
        }
        let epoch = self.fenced_epoch(job_id)?;
        self.service.succeed(
            job_id,
            &supervisor_actor(),
            &format!("supervisor:succeed:{job_id}"),
            epoch,
            "gate passed and approval recorded",
        )?;
        events.push(SupervisorEvent::JobCompleted { job_id: *job_id });
        self.owner_epochs.remove(job_id);
        Ok(())
    }

    /// Verifies this supervisor still owns `job_id` before unguarded
    /// side-effects: the store's current epoch is the authority, and a
    /// mismatch reuses the store's `StaleOwner` vocabulary for the
    /// quarantine event.
    fn verify_ownership(&self, job_id: &JobId) -> Result<(), SupervisorError> {
        let expected = self.fenced_epoch(job_id)?;
        let current = self.service.current(job_id)?.owner_epoch;
        if current != expected {
            return Err(SupervisorError::Lifecycle(JobLifecycleError::JobStore(
                JobStoreError::StaleOwner { expected, current },
            )));
        }
        Ok(())
    }

    /// Fails the job through the store with the fenced epoch. The key
    /// carries a timestamp because a failed job is terminal: the key only
    /// separates retries after a transient store error.
    fn fail_job(&self, job_id: &JobId, error: &str) -> Result<(), SupervisorError> {
        let epoch = self.fenced_epoch(job_id)?;
        self.service.fail(
            job_id,
            &supervisor_actor(),
            &format!("supervisor:fail:{job_id}:{}", now_ms()),
            epoch,
            error,
            None,
        )?;
        Ok(())
    }

    fn fenced_epoch(&self, job_id: &JobId) -> Result<u64, SupervisorError> {
        self.owner_epochs
            .get(job_id)
            .copied()
            .ok_or(SupervisorError::NotAttached { job_id: *job_id })
    }

    /// The durable error/reason text of a terminal job, read back from the
    /// event log (last `JobFailed`/`JobCancelled` payload).
    fn terminal_message(&self, job_id: &JobId) -> Result<String, JobLifecycleError> {
        let (events, _) = self.service.job_store().replay(job_id)?;
        for event in events.iter().rev() {
            match event.event_type {
                JobEventType::JobFailed => {
                    return Ok(event
                        .payload
                        .get(FIELD_ERROR)
                        .and_then(|value| value.as_str())
                        .unwrap_or("job failed")
                        .to_string());
                }
                JobEventType::JobCancelled => {
                    let reason = event
                        .payload
                        .get(FIELD_REASON)
                        .and_then(|value| value.as_str())
                        .unwrap_or("");
                    return Ok(format!("job cancelled: {reason}"));
                }
                _ => {}
            }
        }
        Ok("job reached a terminal state".to_string())
    }

    fn read_gate_result(&self, job_id: &JobId) -> Result<Option<GateResult>, JobLifecycleError> {
        Ok(ArtifactStore::new(self.service.paths().job_dir(job_id))
            .read_json(ArtifactKind::GateResult)?)
    }

    fn approval_present(&self, job_id: &JobId) -> Result<bool, JobLifecycleError> {
        Ok(ArtifactStore::new(self.service.paths().job_dir(job_id))
            .read_json::<Approval>(ArtifactKind::Approval)?
            .is_some())
    }

    fn require_gate(&self) -> Result<(), SupervisorError> {
        self.service.require_gate().map_err(|error| match error {
            JobLifecycleError::JobsCoreDisabled => SupervisorError::JobsCoreDisabled,
            error => SupervisorError::Lifecycle(error),
        })
    }

    /// Appends every event to the detached mode's log file (create/append).
    /// A journal write failure is non-fatal: the returned event vector and
    /// the durable job state remain the observability authorities (CROC-025:
    /// an auxiliary consumer never affects job correctness).
    fn journal(&self, events: &[SupervisorEvent]) {
        let SupervisorMode::Detached { log_file } = &self.mode else {
            return;
        };
        use std::io::Write;
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(log_file)
        {
            for event in events {
                let _ = writeln!(file, "{}", event.render_line());
            }
        }
    }
}
