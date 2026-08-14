//! CROC-054 program job unit queue: a durable frontier for large migration
//! jobs.
//!
//! A [`ProgramQueue`] holds the unit decomposition of a program job (a
//! large migration broken into ordered [`Unit`]s). It enforces a concurrency
//! frontier — at most `max_concurrent_units` units are `Running` at once —
//! and records every [`UnitAttempt`], so a job that dies mid-run can be
//! resumed from its persisted units ([`ProgramQueue::resume_after_restart`])
//! and keeps landing units continuously. When a unit's input premise changes
//! ([`Unit::premise_hash`]), [`ProgramQueue::invalidate`] marks the stale
//! units `Invalidated` without deleting their attempt evidence, so premise
//! drift fails toward human review instead of silent re-execution.
//!
//! The queue is deliberately inert, like the CROC-041 dispatcher and the
//! CROC-067 resource scheduler: no I/O, no randomness, no sleeps. Restart
//! recovery is expressed as the deterministic [`ProgramQueue::resume_after_restart`]
//! entry point that takes persisted state; the event-sourced binding that
//! produces that state is the CROC-063 slice. The `leases` field mirrors the
//! issue contract — a later slice attaches CROC-067 [`ResourceLease`]s to
//! running units and enforces their expiry through the scheduler, which owns
//! reap/release semantics; this slice only stores them.

use serde::{Deserialize, Serialize};

use xai_grok_config::croc_job_store::JobId;

use super::resource_scheduler::ResourceLease;

/// One unit of a program job: a bounded piece of the migration with its own
/// inputs (summarized by `premise_hash`), priority, and attempt ledger.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unit {
    pub unit_id: String,
    /// The program job this unit belongs to (CROC-022 `JobId`).
    pub job_id: JobId,
    /// Lower numbers run first; FIFO within equal priority (CROC-067
    /// queue convention).
    pub priority: u8,
    pub status: UnitStatus,
    /// Hash of the unit's inputs. When the inputs change, the coordinator
    /// invalidates every unit with the stale hash; `dequeue` never returns
    /// an invalidated unit.
    pub premise_hash: String,
    /// Append-only ledger of every attempt; evidence is never overwritten.
    pub attempts: Vec<UnitAttempt>,
}

/// The lifecycle state of one unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UnitStatus {
    /// Waiting for a frontier slot.
    Queued,
    /// Holds a frontier slot; produced by `dequeue`.
    Running,
    /// Last attempt succeeded (with an optional delivery pointer).
    Completed,
    /// Last attempt failed; the error is in the attempt ledger.
    Failed,
    /// Premise drift: the unit's inputs changed. Terminal; evidence kept.
    Invalidated,
    /// Explicitly skipped by the coordinator. Terminal; evidence kept.
    Skipped,
}

/// One recorded execution of a unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitAttempt {
    /// 1-based attempt count; the coordinator numbers attempts.
    pub attempt_number: usize,
    /// Milliseconds since the Unix epoch, as read by the coordinator.
    pub started_at_ms: u64,
    pub outcome: AttemptOutcome,
}

/// What happened on one attempt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttemptOutcome {
    /// The unit landed. `delivery_sha` is the CROC-060 delivery pointer
    /// (`DeliveryReceipt.commit_sha`) when the output was committed; `None`
    /// means the unit produced output that was not delivered as a commit.
    Succeeded { delivery_sha: Option<String> },
    /// The attempt failed; `error` is the reason for the failure.
    Failed { error: String },
    /// The attempt was cancelled before a terminal result (interrupt,
    /// budget stop, coordinator cancel).
    Cancelled,
}

/// The durable unit frontier of one program job.
pub struct ProgramQueue {
    /// All units, in insertion order; insertion order is the FIFO tiebreak.
    units: Vec<Unit>,
    /// CROC-067 leases attached to running units. Stored here per the issue
    /// contract; expiry and reaping are the resource scheduler's job.
    leases: Vec<ResourceLease>,
    /// The concurrency frontier: at most this many units are `Running`.
    max_concurrent_units: usize,
}

impl ProgramQueue {
    /// A queue enforcing a frontier of `max_concurrent_units` running units.
    pub fn new(max_concurrent_units: usize) -> Self {
        Self {
            units: Vec::new(),
            leases: Vec::new(),
            max_concurrent_units,
        }
    }

    /// Appends a unit to the back of the queue. A fresh unit (no attempts)
    /// joins as `Queued`; a unit with attempt history keeps its status, so a
    /// re-enqueued unit cannot silently re-run completed evidence.
    pub fn enqueue(&mut self, mut unit: Unit) {
        if unit.attempts.is_empty() {
            unit.status = UnitStatus::Queued;
        }
        self.units.push(unit);
    }

    /// Grants up to `count` frontier slots: marks the `count`
    /// highest-priority `Queued` units (priority ascending, FIFO within
    /// equal priority) as `Running` and returns them in that order. Never
    /// grants more units than `max_concurrent_units` total `Running` units
    /// allow, and never returns a unit that is not `Queued`.
    ///
    /// To hand out `&mut` to a contiguous grant, `dequeue` stably reorders
    /// the internal storage so the granted units sit at the front (in grant
    /// order); queued units always keep insertion order among themselves,
    /// so FIFO is preserved across calls.
    pub fn dequeue(&mut self, count: usize) -> Vec<&mut Unit> {
        let slots = self
            .max_concurrent_units
            .saturating_sub(self.running_count());
        let grant = count.min(slots).min(self.queued_count());
        if grant == 0 {
            return Vec::new();
        }
        // Stable partition: queued units first (by priority, FIFO within
        // equal priority), everything else after in insertion order.
        // `sort_by_key` is stable, so equal keys keep their original order.
        self.units.sort_by_key(|unit| {
            let queued = unit.status == UnitStatus::Queued;
            (
                if queued { 0u8 } else { 1u8 },
                if queued { unit.priority } else { 0u8 },
            )
        });
        // Indices 0..grant now hold the grant, in order.
        for unit in self.units.iter_mut().take(grant) {
            unit.status = UnitStatus::Running;
        }
        self.units[..grant].iter_mut().collect()
    }

    /// Appends an attempt to the unit's ledger and moves the unit to the
    /// outcome's status: `Succeeded` → `Completed`, `Failed` → `Failed`,
    /// `Cancelled` → `Queued` (the unit landed nothing and did not fail —
    /// it is eligible to be dequeued again).
    ///
    /// The attempt is always appended — evidence is never overwritten — but
    /// a terminal explicit mark (`Invalidated`, `Skipped`) wins over the
    /// outcome: invalidation is terminal, and a stale attempt cannot
    /// resurrect invalidated evidence. Because the frontier is derived from
    /// the `Running` count, recording an attempt on a non-running unit can
    /// never free a slot it does not hold.
    pub fn record_attempt(&mut self, unit_id: &str, attempt: UnitAttempt) {
        let Some(unit) = self.units.iter_mut().find(|unit| unit.unit_id == unit_id) else {
            return;
        };
        unit.attempts.push(attempt);
        match unit.status {
            UnitStatus::Invalidated | UnitStatus::Skipped => {}
            _ => {
                unit.status = match unit.attempts.last().expect("attempt just pushed").outcome {
                    AttemptOutcome::Succeeded { .. } => UnitStatus::Completed,
                    AttemptOutcome::Failed { .. } => UnitStatus::Failed,
                    AttemptOutcome::Cancelled => UnitStatus::Queued,
                };
            }
        }
    }

    /// Marks every unit whose `premise_hash` matches as `Invalidated` and
    /// returns their unit ids. Idempotent: a second call with the same hash
    /// returns the same ids and changes nothing. Running units are
    /// invalidated too — their slots free as their status leaves `Running`.
    /// Evidence (attempts) is preserved.
    pub fn invalidate(&mut self, premise_hash: &str) -> Vec<String> {
        let mut invalidated = Vec::new();
        for unit in &mut self.units {
            if unit.premise_hash == premise_hash {
                unit.status = UnitStatus::Invalidated;
                invalidated.push(unit.unit_id.clone());
            }
        }
        invalidated
    }

    /// Rebuilds the queue from persisted units after a restart.
    ///
    /// Explicit terminal marks (`Invalidated`, `Skipped`) are preserved, so
    /// a premise invalidation survives the restart. Every other status is
    /// recomputed from the attempt ledger rather than trusted from the
    /// snapshot, so a half-written snapshot cannot strand a unit `Running`
    /// forever: a unit with a terminal attempt takes the attempt's outcome,
    /// and a `Running` unit with no terminal attempt was interrupted and
    /// returns to `Queued`, where it is eligible to be dequeued again
    /// (rolling resume). The frontier is then derived, so it can never
    /// exceed `max_concurrent_units` after restore. Attached leases are
    /// kept; lease expiry reconciliation is the resource scheduler's job.
    pub fn resume_after_restart(&mut self, persisted_state: &[Unit]) {
        self.units.clear();
        self.units.extend(persisted_state.iter().cloned());
        for unit in &mut self.units {
            match unit.status {
                UnitStatus::Invalidated | UnitStatus::Skipped => {}
                _ => match unit.attempts.last() {
                    Some(attempt) => {
                        unit.status = match attempt.outcome {
                            AttemptOutcome::Succeeded { .. } => UnitStatus::Completed,
                            AttemptOutcome::Failed { .. } => UnitStatus::Failed,
                            AttemptOutcome::Cancelled => UnitStatus::Queued,
                        };
                    }
                    None => {
                        if unit.status == UnitStatus::Running {
                            // Interrupted mid-run with no recorded outcome:
                            // back to the queue, attempt history preserved.
                            unit.status = UnitStatus::Queued;
                        }
                    }
                },
            }
        }
    }

    /// Attaches a CROC-067 lease; the queue stores it until a later slice
    /// enforces expiry through the scheduler.
    pub fn attach_lease(&mut self, lease: ResourceLease) {
        self.leases.push(lease);
    }

    /// Units currently holding a frontier slot.
    pub fn running_count(&self) -> usize {
        self.units
            .iter()
            .filter(|unit| unit.status == UnitStatus::Running)
            .count()
    }

    /// Units waiting for a frontier slot.
    pub fn queued_count(&self) -> usize {
        self.units
            .iter()
            .filter(|unit| unit.status == UnitStatus::Queued)
            .count()
    }

    /// The unit with the given id, if present.
    pub fn unit(&self, unit_id: &str) -> Option<&Unit> {
        self.units.iter().find(|unit| unit.unit_id == unit_id)
    }

    /// All units. `dequeue` stably partitions the storage (queued first, by
    /// priority, FIFO within equal priority), so queued units always keep
    /// insertion order among themselves; non-queued units keep their
    /// relative order as well.
    pub fn units(&self) -> &[Unit] {
        &self.units
    }

    /// The CROC-067 leases attached to running units.
    pub fn leases(&self) -> &[ResourceLease] {
        &self.leases
    }
}
