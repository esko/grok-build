//! CROC-064 program unit operations: the coordinator-facing surface over
//! the CROC-054 unit frontier.
//!
//! A program job's units are independently inspectable and steerable:
//! [`UnitOperations`] lists and inspects them, changes priorities, retries
//! failed units, skips units with a rationale, invalidates units whose
//! input premise changed, records integrations of completed units, and
//! ships a completed unit as a partial delivery under an amended
//! deliverable. The [`ProgramQueue`] (CROC-054) remains the single source
//! of unit truth — its unit set, statuses, priorities, and attempt ledgers
//! — and every mutation here goes through the queue's pinned public API.
//!
//! Event sourcing: every state-changing operation appends exactly one
//! [`UnitOpEvent`] to an append-only log ([`UnitOperations::op_log`]) and
//! never overwrites or deletes a unit's attempt ledger. An operation that
//! changes nothing (unit already skipped, priority already equal,
//! invalidation already applied) succeeds without appending a duplicate
//! event, so retried coordinator calls cannot duplicate evidence.
//! Operations that cannot apply — unknown unit, unknown premise hash,
//! retry of delivered evidence, skip of a completed unit, a partial
//! delivery without an amended deliverable — fail toward review
//! (`success: false` with a reason in `detail`), never silently accept.
//!
//! This module is deliberately inert, like the queue it wraps: no I/O, no
//! randomness, no sleeps, no clock reads. The durable store binding for
//! the operation log and the coordinator-tool/CLI surface (`croc job
//! units ...`) are later slices; the supervisor (CROC-063) drives jobs
//! through the gate/approval stages that `Completed` status stands for
//! here.

use serde::{Deserialize, Serialize};

use xai_grok_config::croc_job_store::JobId;
use xai_grok_config::croc_work_packet::WorkPacket;

use super::program_queue::{ProgramQueue, Unit, UnitStatus};

/// One user-facing unit operation. Mutations append exactly one
/// [`UnitOpEvent`] when they change state; reads (`List`, `Inspect`)
/// never append events.
#[derive(Debug, Clone, PartialEq)]
pub enum UnitOp {
    /// Read: list units matching a filter, in queue insertion order.
    List { filter: UnitFilter },
    /// Read: show one unit's record (status, priority, premise, attempts).
    Inspect { unit_id: String },
    /// Change the unit's priority; lower numbers run first (CROC-054
    /// ordering), FIFO within equal priority.
    SetPriority { unit_id: String, priority: u8 },
    /// Reset a `Failed` unit to `Queued`; the attempt ledger is preserved.
    Retry { unit_id: String },
    /// Mark a unit `Skipped` with a rationale; evidence is preserved.
    /// Requires a non-empty reason.
    Skip { unit_id: String, reason: String },
    /// Mark every unit carrying the premise hash `Invalidated`, preserving
    /// evidence (CROC-054 flat, idempotent invalidation).
    Invalidate { premise_hash: String },
    /// Record the integration of a set of `Completed` units. Succeeds only
    /// when every named unit exists and is `Completed`.
    Integrate { unit_ids: Vec<String> },
    /// Ship one `Completed` unit as a partial delivery under an amended
    /// deliverable. Requires the unit to have passed the normal gates
    /// (`Completed`), an amended packet for the unit's job, and a recorded
    /// deliverable the packet differs from; every other unit of the same
    /// job is recorded as omitted.
    PartialDelivery {
        unit_id: String,
        amended_packet: WorkPacket,
    },
}

/// Filter for [`UnitOp::List`] and [`UnitOperations::list`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct UnitFilter {
    /// Only units in this status.
    pub status: Option<UnitStatus>,
    /// Only units of this program job.
    pub job_id: Option<JobId>,
    /// At most this many units (queue insertion order).
    pub limit: Option<usize>,
}

/// The outcome of one executed operation: whether it applied, which units
/// it affected (in queue order), and a one-line reason for the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitOpResult {
    pub success: bool,
    pub affected_units: Vec<String>,
    pub detail: String,
}

/// One entry of the append-only operation log. Every state-changing
/// mutation appends exactly one event before the log moves on; the queue
/// is the projection of this log plus the initial unit set and
/// deliverable. The vocabulary is stable for consumers: every variant is
/// tagged (`"type"`) and fields are `deny_unknown_fields`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum UnitOpEvent {
    /// A unit's priority changed.
    PrioritySet { unit_id: String, priority: u8 },
    /// A failed unit was reset to `Queued`; attempts preserved.
    Retried { unit_id: String },
    /// A unit was skipped with the coordinator's rationale.
    Skipped { unit_id: String, reason: String },
    /// Every unit carrying the premise hash was invalidated; the affected
    /// ids are the "needs review" signal for premise drift.
    Invalidated {
        premise_hash: String,
        affected: Vec<String>,
    },
    /// A set of completed units was integrated into the deliverable.
    Integrated { unit_ids: Vec<String> },
    /// One completed unit shipped as a partial delivery under the amended
    /// deliverable; `omitted` records every other unit of the same job.
    PartialDelivered {
        unit_id: String,
        amended_packet: WorkPacket,
        omitted: Vec<String>,
    },
}

/// The coordinator-facing operations over one program job's unit frontier.
pub struct UnitOperations {
    /// The CROC-054 queue: the single source of unit truth.
    queue: ProgramQueue,
    /// The concurrency frontier, preserved across every rebuild (`dequeue`
    /// bounds `Running` units by it and `ProgramQueue` has no getter).
    max_concurrent_units: usize,
    /// The job's deliverable on record (CROC-030). `PartialDelivery`
    /// requires an amended deliverable: a packet that differs from this.
    deliverable: Option<WorkPacket>,
    /// Append-only operation log; every state-changing mutation appends
    /// exactly one event.
    op_log: Vec<UnitOpEvent>,
}

impl UnitOperations {
    /// An empty operations layer over a queue enforcing a frontier of
    /// `max_concurrent_units` running units.
    pub fn new(max_concurrent_units: usize) -> Self {
        Self {
            queue: ProgramQueue::new(max_concurrent_units),
            max_concurrent_units,
            deliverable: None,
            op_log: Vec::new(),
        }
    }

    /// Appends a unit to the frontier with CROC-054 semantics: a fresh
    /// unit joins `Queued`; a unit with attempt history keeps its status.
    pub fn enqueue(&mut self, unit: Unit) {
        self.queue.enqueue(unit);
    }

    /// Records the job's current deliverable. `PartialDelivery` refuses
    /// unless the amended packet differs from this record.
    pub fn set_deliverable(&mut self, packet: WorkPacket) {
        self.deliverable = Some(packet);
    }

    /// The append-only operation log, oldest first.
    pub fn op_log(&self) -> &[UnitOpEvent] {
        &self.op_log
    }

    /// The underlying queue (read view: units, leases, frontier counts).
    pub fn queue(&self) -> &ProgramQueue {
        &self.queue
    }

    /// The underlying queue for the execution flow (CROC-054 `dequeue`,
    /// `record_attempt`, lease attach). Mutations through this handle are
    /// the coordinator loop's, not user-facing operations, and do not
    /// append operation events; route unit operations through
    /// [`Self::execute`].
    pub fn queue_mut(&mut self) -> &mut ProgramQueue {
        &mut self.queue
    }

    /// Executes one operation against the frontier and returns its
    /// outcome. State-changing operations append exactly one
    /// [`UnitOpEvent`] when they change state, and none when they do not.
    pub fn execute(&mut self, op: UnitOp) -> UnitOpResult {
        match op {
            UnitOp::List { filter } => {
                let units = self.list(filter);
                let affected_units = units
                    .iter()
                    .map(|unit| unit.unit_id.clone())
                    .collect::<Vec<_>>();
                UnitOpResult {
                    success: true,
                    affected_units: affected_units.clone(),
                    detail: format!("{} unit(s)", affected_units.len()),
                }
            }
            UnitOp::Inspect { unit_id } => match self.inspect(&unit_id) {
                Some(unit) => UnitOpResult {
                    success: true,
                    affected_units: vec![unit_id.clone()],
                    detail: format!(
                        "unit '{}' (job {}, {:?}, priority {}, premise '{}', {} attempt(s))",
                        unit.unit_id,
                        unit.job_id,
                        unit.status,
                        unit.priority,
                        unit.premise_hash,
                        unit.attempts.len()
                    ),
                },
                None => not_found(&unit_id),
            },
            UnitOp::SetPriority { unit_id, priority } => self.set_priority(&unit_id, priority),
            UnitOp::Retry { unit_id } => self.retry(&unit_id),
            UnitOp::Skip { unit_id, reason } => self.skip(&unit_id, &reason),
            UnitOp::Invalidate { premise_hash } => self.invalidate(&premise_hash),
            UnitOp::Integrate { unit_ids } => self.integrate(&unit_ids),
            UnitOp::PartialDelivery {
                unit_id,
                amended_packet,
            } => self.partial_delivery(&unit_id, amended_packet),
        }
    }

    /// Units matching the filter, in queue insertion order (priority
    /// ordering materializes at `dequeue`, CROC-054).
    pub fn list(&self, filter: UnitFilter) -> Vec<&Unit> {
        self.queue
            .units()
            .iter()
            .filter(|unit| {
                filter.status.map_or(true, |status| unit.status == status)
                    && filter.job_id.map_or(true, |job_id| unit.job_id == job_id)
            })
            .take(filter.limit.unwrap_or(usize::MAX))
            .collect()
    }

    /// The unit with the given id, if present.
    pub fn inspect(&self, unit_id: &str) -> Option<&Unit> {
        self.queue.unit(unit_id)
    }

    fn set_priority(&mut self, unit_id: &str, priority: u8) -> UnitOpResult {
        let Some(unit) = self.queue.unit(unit_id) else {
            return not_found(unit_id);
        };
        if unit.priority == priority {
            return ok(
                vec![unit_id.to_string()],
                format!("priority of unit '{unit_id}' is already {priority}"),
            );
        }
        self.mutate_units(|units| {
            for unit in units {
                if unit.unit_id == unit_id {
                    unit.priority = priority;
                }
            }
        });
        self.op_log.push(UnitOpEvent::PrioritySet {
            unit_id: unit_id.to_string(),
            priority,
        });
        ok(
            vec![unit_id.to_string()],
            format!("set priority of unit '{unit_id}' to {priority}"),
        )
    }

    fn retry(&mut self, unit_id: &str) -> UnitOpResult {
        let Some(unit) = self.queue.unit(unit_id) else {
            return not_found(unit_id);
        };
        match unit.status {
            UnitStatus::Failed => {}
            UnitStatus::Completed => {
                return refuse(format!(
                    "unit '{unit_id}' is Completed; retrying would re-run delivered evidence"
                ));
            }
            UnitStatus::Running => {
                return refuse(format!(
                    "unit '{unit_id}' is Running; interrupt it before retrying"
                ));
            }
            UnitStatus::Queued => {
                return refuse(format!("unit '{unit_id}' is not Failed (Queued)"));
            }
            UnitStatus::Invalidated => {
                return refuse(format!(
                    "unit '{unit_id}' is Invalidated; a premise change made it stale"
                ));
            }
            UnitStatus::Skipped => {
                return refuse(format!(
                    "unit '{unit_id}' is Skipped; un-skip is not supported"
                ));
            }
        }
        self.mutate_units(|units| {
            for unit in units {
                if unit.unit_id == unit_id {
                    // Reset the status only; the attempt ledger is the
                    // evidence and is never rewritten.
                    unit.status = UnitStatus::Queued;
                }
            }
        });
        self.op_log.push(UnitOpEvent::Retried {
            unit_id: unit_id.to_string(),
        });
        ok(
            vec![unit_id.to_string()],
            format!("retried unit '{unit_id}' (attempt history preserved)"),
        )
    }

    fn skip(&mut self, unit_id: &str, reason: &str) -> UnitOpResult {
        if reason.trim().is_empty() {
            return refuse(format!(
                "skip of unit '{unit_id}' requires a non-empty reason"
            ));
        }
        let Some(unit) = self.queue.unit(unit_id) else {
            return not_found(unit_id);
        };
        match unit.status {
            UnitStatus::Skipped => {
                // Idempotent: the desired state already holds.
                return ok(
                    vec![unit_id.to_string()],
                    format!("unit '{unit_id}' is already skipped"),
                );
            }
            UnitStatus::Completed => {
                return refuse(format!(
                    "unit '{unit_id}' is Completed; delivered evidence cannot be skipped"
                ));
            }
            UnitStatus::Invalidated => {
                return refuse(format!(
                    "unit '{unit_id}' is Invalidated; skip is unnecessary"
                ));
            }
            UnitStatus::Queued | UnitStatus::Running | UnitStatus::Failed => {}
        }
        self.mutate_units(|units| {
            for unit in units {
                if unit.unit_id == unit_id {
                    unit.status = UnitStatus::Skipped;
                }
            }
        });
        self.op_log.push(UnitOpEvent::Skipped {
            unit_id: unit_id.to_string(),
            reason: reason.to_string(),
        });
        ok(
            vec![unit_id.to_string()],
            format!("skipped unit '{unit_id}': {reason}"),
        )
    }

    fn invalidate(&mut self, premise_hash: &str) -> UnitOpResult {
        // Units already invalidated before this call, so "no state
        // change" is distinguishable from "no match" for the event log.
        let already = self
            .queue
            .units()
            .iter()
            .filter(|unit| {
                unit.premise_hash == premise_hash && unit.status == UnitStatus::Invalidated
            })
            .map(|unit| unit.unit_id.clone())
            .collect::<Vec<_>>();
        // CROC-054 idempotent invalidation: marks every match `Invalidated`
        // and returns their ids; evidence is preserved.
        let affected = self.queue.invalidate(premise_hash);
        if affected.is_empty() {
            return refuse(format!("no unit carries premise hash '{premise_hash}'"));
        }
        if affected.len() == already.len() {
            // Every match was already invalidated: nothing changed.
            return ok(
                affected,
                format!("premise hash '{premise_hash}' already invalidated; no state change"),
            );
        }
        let count = affected.len();
        self.op_log.push(UnitOpEvent::Invalidated {
            premise_hash: premise_hash.to_string(),
            affected: affected.clone(),
        });
        ok(
            affected,
            format!(
                "invalidated {count} unit(s) with premise hash '{premise_hash}'; evidence preserved"
            ),
        )
    }

    fn integrate(&mut self, unit_ids: &[String]) -> UnitOpResult {
        if unit_ids.is_empty() {
            return refuse("integrate requires at least one unit".to_string());
        }
        let mut missing = Vec::new();
        let mut not_completed = Vec::new();
        for unit_id in unit_ids {
            match self.queue.unit(unit_id) {
                None => missing.push(unit_id.clone()),
                Some(unit) if unit.status != UnitStatus::Completed => {
                    not_completed.push(unit_id.clone());
                }
                Some(_) => {}
            }
        }
        if !missing.is_empty() {
            return refuse(format!(
                "integrate: unit(s) not found: {}",
                missing.join(", ")
            ));
        }
        if !not_completed.is_empty() {
            return refuse(format!(
                "integrate: unit(s) not Completed: {}",
                not_completed.join(", ")
            ));
        }
        self.op_log.push(UnitOpEvent::Integrated {
            unit_ids: unit_ids.to_vec(),
        });
        ok(
            unit_ids.to_vec(),
            format!("integrated {} completed unit(s)", unit_ids.len()),
        )
    }

    fn partial_delivery(&mut self, unit_id: &str, amended_packet: WorkPacket) -> UnitOpResult {
        let Some(unit) = self.queue.unit(unit_id) else {
            return not_found(unit_id);
        };
        if unit.status != UnitStatus::Completed {
            return refuse(format!(
                "unit '{unit_id}' is not Completed ({:?}); partial delivery requires the normal gates to have passed",
                unit.status
            ));
        }
        let unit_job = unit.job_id.to_string();
        if amended_packet.job_id != unit_job {
            return refuse(format!(
                "amended deliverable targets job '{}' but unit '{unit_id}' belongs to job '{unit_job}'",
                amended_packet.job_id
            ));
        }
        let Some(current) = &self.deliverable else {
            return refuse(format!(
                "no deliverable on record for job '{unit_job}'; partial delivery requires an amended deliverable"
            ));
        };
        if amended_packet == *current {
            return refuse(format!(
                "partial delivery requires an amended deliverable; the packet for job '{unit_job}' is unchanged"
            ));
        }
        // The delivery subset is this unit; every other unit of the same
        // job is outside it and must be recorded ("omitted units are
        // recorded").
        let omitted = self
            .queue
            .units()
            .iter()
            .filter(|other| other.job_id == unit.job_id && other.unit_id != unit_id)
            .map(|other| other.unit_id.clone())
            .collect::<Vec<_>>();
        // The amended packet becomes the deliverable on record, so a
        // repeat delivery of the same subset is no longer an amendment.
        self.deliverable = Some(amended_packet.clone());
        self.op_log.push(UnitOpEvent::PartialDelivered {
            unit_id: unit_id.to_string(),
            amended_packet,
            omitted: omitted.clone(),
        });
        ok(
            vec![unit_id.to_string()],
            format!(
                "partial delivery of unit '{unit_id}'; {} unit(s) recorded as omitted",
                omitted.len()
            ),
        )
    }

    /// Applies `mutate` to the unit set and rebuilds the queue through the
    /// pinned CROC-054 API, preserving the frontier bound and attached
    /// leases. `enqueue` keeps the status of units with attempt history,
    /// so explicit status/priority edits survive the rebuild exactly.
    fn mutate_units(&mut self, mutate: impl FnOnce(&mut [Unit])) {
        let mut units = self.queue.units().to_vec();
        mutate(&mut units);
        let mut rebuilt = ProgramQueue::new(self.max_concurrent_units);
        for unit in units {
            rebuilt.enqueue(unit);
        }
        for lease in self.queue.leases() {
            rebuilt.attach_lease(lease.clone());
        }
        self.queue = rebuilt;
    }
}

fn ok(affected_units: Vec<String>, detail: String) -> UnitOpResult {
    UnitOpResult {
        success: true,
        affected_units,
        detail,
    }
}

fn refuse(detail: String) -> UnitOpResult {
    UnitOpResult {
        success: false,
        affected_units: Vec::new(),
        detail,
    }
}

fn not_found(unit_id: &str) -> UnitOpResult {
    refuse(format!("unit '{unit_id}' not found"))
}
