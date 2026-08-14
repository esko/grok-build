//! Tests for CROC-064 unit operations: listing, inspection, priority,
//! retry, skip, invalidation, integration, and partial delivery.
//!
//! Everything is deterministic: no I/O, no randomness, no clock reads;
//! timestamps are caller-supplied literals, matching CROC-054.

use xai_grok_config::croc_job_store::JobId;
use xai_grok_config::croc_work_packet::{
    Budgets, EvaluatorStrength, ExecutionHints, Partitionability, Risk, RiskLevel,
    SequentialDependency, VerificationKind, VerificationStep, WorkPacket,
};

use crate::croc::job_lifecycle::program_queue::{AttemptOutcome, Unit, UnitAttempt, UnitStatus};
use crate::croc::job_lifecycle::unit_operations::{
    UnitFilter, UnitOp, UnitOpEvent, UnitOperations,
};

/// A valid UUID v7, as minted by `JobId::new()`.
const JOB_ID: &str = "019fd86d-a7f3-7402-82f2-c9df62698cfa";
const OTHER_JOB_ID: &str = "019fd86d-a7f3-7402-82f2-c9df62698cfb";

fn job_id() -> JobId {
    JOB_ID.parse().expect("valid uuid")
}

fn other_job_id() -> JobId {
    OTHER_JOB_ID.parse().expect("valid uuid")
}

/// A queued unit with the given id, priority, and premise hash.
fn unit(unit_id: &str, priority: u8, premise_hash: &str, job: JobId) -> Unit {
    Unit {
        unit_id: unit_id.to_string(),
        job_id: job,
        priority,
        status: UnitStatus::Queued,
        premise_hash: premise_hash.to_string(),
        attempts: Vec::new(),
    }
}

fn succeeded(attempt_number: usize, started_at_ms: u64, delivery_sha: Option<&str>) -> UnitAttempt {
    UnitAttempt {
        attempt_number,
        started_at_ms,
        outcome: AttemptOutcome::Succeeded {
            delivery_sha: delivery_sha.map(|sha| sha.to_string()),
        },
    }
}

fn failed(attempt_number: usize, started_at_ms: u64, error: &str) -> UnitAttempt {
    UnitAttempt {
        attempt_number,
        started_at_ms,
        outcome: AttemptOutcome::Failed {
            error: error.to_string(),
        },
    }
}

/// A unit whose last attempt succeeded: gate passed, work landed.
fn completed_unit(unit_id: &str, priority: u8, job: JobId, premise: &str) -> Unit {
    Unit {
        unit_id: unit_id.to_string(),
        job_id: job,
        priority,
        status: UnitStatus::Completed,
        premise_hash: premise.to_string(),
        attempts: vec![succeeded(1, 1000, Some("sha-1"))],
    }
}

/// A unit whose last attempt failed.
fn failed_unit(unit_id: &str, priority: u8, job: JobId, premise: &str) -> Unit {
    Unit {
        unit_id: unit_id.to_string(),
        job_id: job,
        priority,
        status: UnitStatus::Failed,
        premise_hash: premise.to_string(),
        attempts: vec![failed(1, 1000, "gate failed")],
    }
}

/// A minimal CROC-030 work packet for the job.
fn packet(job: JobId, objective: &str) -> WorkPacket {
    WorkPacket {
        schema_version: 1,
        job_id: job.to_string(),
        objective: objective.to_string(),
        acceptance_criteria: vec!["works".to_string()],
        constraints: Vec::new(),
        explicit_exclusions: Vec::new(),
        decisions: Vec::new(),
        open_product_questions: Vec::new(),
        projects: Vec::new(),
        risk: Risk {
            level: RiskLevel::Low,
            rationale: "test".to_string(),
            blast_radius: Vec::new(),
        },
        verification: vec![VerificationStep {
            kind: VerificationKind::Check,
            value: "unit tests".to_string(),
        }],
        execution_hints: ExecutionHints {
            partitionability: Partitionability::High,
            sequential_dependency: SequentialDependency::Low,
            evaluator_strength: EvaluatorStrength::Strong,
            suggested_roles: vec!["worker".to_string()],
        },
        budgets: Budgets {
            max_cost_usd: 3.0,
            max_agents: 1,
            max_wall_seconds: 1800,
        },
    }
}

fn ids(units: Vec<&Unit>) -> Vec<&str> {
    units
        .iter()
        .map(|unit| unit.unit_id.as_str())
        .collect::<Vec<_>>()
}

#[test]
fn list_filters_by_status_and_job_and_limit() {
    let mut ops = UnitOperations::new(2);
    ops.enqueue(unit("u1", 1, "p1", job_id()));
    ops.enqueue(failed_unit("u2", 2, job_id(), "p1"));
    ops.enqueue(completed_unit("u3", 3, other_job_id(), "p2"));
    ops.enqueue(completed_unit("u4", 4, job_id(), "p2"));

    let queued = ops.list(UnitFilter {
        status: Some(UnitStatus::Queued),
        ..Default::default()
    });
    assert_eq!(ids(queued), ["u1"]);

    let completed = ops.list(UnitFilter {
        status: Some(UnitStatus::Completed),
        ..Default::default()
    });
    assert_eq!(ids(completed), ["u3", "u4"]);

    let other_job = ops.list(UnitFilter {
        job_id: Some(other_job_id()),
        ..Default::default()
    });
    assert_eq!(ids(other_job), ["u3"]);

    let limited = ops.list(UnitFilter {
        limit: Some(2),
        ..Default::default()
    });
    assert_eq!(ids(limited), ["u1", "u2"]);

    let all = ops.list(UnitFilter::default());
    assert_eq!(ids(all), ["u1", "u2", "u3", "u4"]);

    let running = ops.list(UnitFilter {
        status: Some(UnitStatus::Running),
        ..Default::default()
    });
    assert!(running.is_empty());
}

#[test]
fn list_and_inspect_ops_are_reads_without_events() {
    let mut ops = UnitOperations::new(2);
    ops.enqueue(failed_unit("u1", 1, job_id(), "p1"));

    let listed = ops.execute(UnitOp::List {
        filter: UnitFilter::default(),
    });
    assert!(listed.success);
    assert_eq!(listed.affected_units, ["u1"]);

    let shown = ops.execute(UnitOp::Inspect {
        unit_id: "u1".to_string(),
    });
    assert!(shown.success);
    assert_eq!(shown.affected_units, ["u1"]);
    assert!(shown.detail.contains("u1"));
    assert!(
        shown.detail.contains("Failed"),
        "detail shows the unit status"
    );
    assert!(
        shown.detail.contains("1 attempt(s)"),
        "detail shows the ledger size"
    );

    let missing = ops.execute(UnitOp::Inspect {
        unit_id: "nope".to_string(),
    });
    assert!(!missing.success);
    assert!(ops.op_log().is_empty(), "reads never append events");
}

#[test]
fn set_priority_reorders_queue() {
    let mut ops = UnitOperations::new(1);
    ops.enqueue(unit("u1", 5, "p1", job_id()));
    ops.enqueue(unit("u2", 3, "p1", job_id()));

    // Lower priority runs first (CROC-054 ordering).
    let first = ops.queue_mut().dequeue(1);
    assert_eq!(first[0].unit_id, "u2");

    let result = ops.execute(UnitOp::SetPriority {
        unit_id: "u1".to_string(),
        priority: 1,
    });
    assert!(result.success);
    assert_eq!(result.affected_units, ["u1"]);
    assert_eq!(
        ops.op_log(),
        &[UnitOpEvent::PrioritySet {
            unit_id: "u1".to_string(),
            priority: 1,
        }]
    );

    // Setting the same priority again is a no-op without a duplicate event.
    let again = ops.execute(UnitOp::SetPriority {
        unit_id: "u1".to_string(),
        priority: 1,
    });
    assert!(again.success);
    assert_eq!(ops.op_log().len(), 1);

    // Free the frontier slot; the reordered unit now wins the grant.
    ops.queue_mut()
        .record_attempt("u2", succeeded(1, 2000, Some("sha-2")));
    let next = ops.queue_mut().dequeue(1);
    assert_eq!(next[0].unit_id, "u1");

    // Unknown units fail.
    let missing = ops.execute(UnitOp::SetPriority {
        unit_id: "nope".to_string(),
        priority: 9,
    });
    assert!(!missing.success);
}

#[test]
fn retry_resets_failed_unit_to_queued_and_preserves_attempts() {
    let mut ops = UnitOperations::new(1);
    ops.enqueue(failed_unit("u1", 1, job_id(), "p1"));

    let result = ops.execute(UnitOp::Retry {
        unit_id: "u1".to_string(),
    });
    assert!(result.success);
    assert_eq!(result.affected_units, ["u1"]);

    let unit = ops.inspect("u1").expect("unit present");
    assert_eq!(unit.status, UnitStatus::Queued);
    assert_eq!(
        unit.attempts.len(),
        1,
        "evidence is preserved, not rewritten"
    );
    assert_eq!(
        unit.attempts[0].outcome,
        AttemptOutcome::Failed {
            error: "gate failed".to_string()
        }
    );
    assert_eq!(
        ops.op_log(),
        &[UnitOpEvent::Retried {
            unit_id: "u1".to_string()
        }]
    );

    // The retried unit is dequeueable again.
    let grant = ops.queue_mut().dequeue(1);
    assert_eq!(grant[0].unit_id, "u1");
}

#[test]
fn retry_refuses_completed_running_and_terminal_units() {
    let mut ops = UnitOperations::new(2);
    ops.enqueue(completed_unit("done", 1, job_id(), "p1"));
    ops.enqueue(unit("running", 2, "p1", job_id())); // queued, no attempts
    ops.enqueue(failed_unit("gave-up", 3, job_id(), "p1"));
    ops.queue_mut().dequeue(1); // 'running' becomes Running (dequeue only grants Queued)

    assert!(
        !ops.execute(UnitOp::Retry {
            unit_id: "done".to_string()
        })
        .success
    );
    assert!(
        !ops.execute(UnitOp::Retry {
            unit_id: "running".to_string()
        })
        .success
    );
    assert!(
        !ops.execute(UnitOp::Retry {
            unit_id: "nope".to_string()
        })
        .success
    );
    assert!(ops.op_log().is_empty(), "refused retries are not recorded");

    let skipped = ops.execute(UnitOp::Skip {
        unit_id: "gave-up".to_string(),
        reason: "out of scope".to_string(),
    });
    assert!(skipped.success);
    assert!(
        !ops.execute(UnitOp::Retry {
            unit_id: "gave-up".to_string()
        })
        .success
    );
    assert_eq!(ops.op_log().len(), 1, "only the skip was recorded");
}

#[test]
fn skip_marks_unit_skipped_with_reason_and_preserves_evidence() {
    let mut ops = UnitOperations::new(2);
    ops.enqueue(failed_unit("u1", 1, job_id(), "p1"));

    let result = ops.execute(UnitOp::Skip {
        unit_id: "u1".to_string(),
        reason: "superseded by CROC-065".to_string(),
    });
    assert!(result.success);
    assert_eq!(result.affected_units, ["u1"]);
    assert_eq!(
        ops.inspect("u1").expect("unit present").status,
        UnitStatus::Skipped
    );
    assert_eq!(ops.inspect("u1").expect("unit present").attempts.len(), 1);
    assert_eq!(
        ops.op_log(),
        &[UnitOpEvent::Skipped {
            unit_id: "u1".to_string(),
            reason: "superseded by CROC-065".to_string(),
        }]
    );

    // Skipped units never dequeue.
    assert!(ops.queue_mut().dequeue(2).is_empty());

    // Idempotent re-skip: no duplicate event.
    let again = ops.execute(UnitOp::Skip {
        unit_id: "u1".to_string(),
        reason: "superseded by CROC-065".to_string(),
    });
    assert!(again.success);
    assert_eq!(ops.op_log().len(), 1);
}

#[test]
fn skip_refuses_completed_units_and_empty_reasons() {
    let mut ops = UnitOperations::new(2);
    ops.enqueue(completed_unit("done", 1, job_id(), "p1"));

    let completed = ops.execute(UnitOp::Skip {
        unit_id: "done".to_string(),
        reason: "why".to_string(),
    });
    assert!(!completed.success);
    assert!(completed.detail.contains("delivered evidence"));

    let blank = ops.execute(UnitOp::Skip {
        unit_id: "done".to_string(),
        reason: "  ".to_string(),
    });
    assert!(!blank.success);

    let missing = ops.execute(UnitOp::Skip {
        unit_id: "nope".to_string(),
        reason: "why".to_string(),
    });
    assert!(!missing.success);
    assert!(ops.op_log().is_empty(), "no failed skip is recorded");
}

#[test]
fn invalidate_by_premise_hash_marks_units_without_deleting_evidence() {
    let mut ops = UnitOperations::new(2);
    ops.enqueue(failed_unit("u1", 1, job_id(), "p1"));
    ops.enqueue(unit("u2", 2, "p1", job_id()));
    ops.enqueue(completed_unit("u3", 3, job_id(), "p2"));

    let result = ops.execute(UnitOp::Invalidate {
        premise_hash: "p1".to_string(),
    });
    assert!(result.success);
    assert_eq!(result.affected_units, ["u1", "u2"]);

    let invalidated = ops.list(UnitFilter {
        status: Some(UnitStatus::Invalidated),
        ..Default::default()
    });
    assert_eq!(ids(invalidated), ["u1", "u2"]);
    assert_eq!(ops.inspect("u1").expect("unit present").attempts.len(), 1);
    assert!(
        ops.queue_mut().dequeue(2).is_empty(),
        "invalidated units never dequeue"
    );
    assert_eq!(
        ops.op_log(),
        &[UnitOpEvent::Invalidated {
            premise_hash: "p1".to_string(),
            affected: vec!["u1".to_string(), "u2".to_string()],
        }]
    );

    // Unknown premise hash fails.
    let unknown = ops.execute(UnitOp::Invalidate {
        premise_hash: "nope".to_string(),
    });
    assert!(!unknown.success);

    // Re-invalidation of an applied invalidation is a no-op with no event.
    let again = ops.execute(UnitOp::Invalidate {
        premise_hash: "p1".to_string(),
    });
    assert!(again.success);
    assert_eq!(ops.op_log().len(), 1);
}

#[test]
fn integrate_merges_completed_units() {
    let mut ops = UnitOperations::new(2);
    ops.enqueue(completed_unit("u1", 1, job_id(), "p1"));
    ops.enqueue(completed_unit("u2", 2, job_id(), "p1"));
    ops.enqueue(unit("u3", 3, "p1", job_id()));

    let result = ops.execute(UnitOp::Integrate {
        unit_ids: vec!["u1".to_string(), "u2".to_string()],
    });
    assert!(result.success);
    assert_eq!(result.affected_units, ["u1", "u2"]);
    assert_eq!(
        ops.op_log(),
        &[UnitOpEvent::Integrated {
            unit_ids: vec!["u1".to_string(), "u2".to_string()],
        }]
    );

    // A not-completed unit blocks the merge; no event is appended.
    let blocked = ops.execute(UnitOp::Integrate {
        unit_ids: vec!["u1".to_string(), "u3".to_string()],
    });
    assert!(!blocked.success);
    assert!(blocked.detail.contains("u3"));

    let missing = ops.execute(UnitOp::Integrate {
        unit_ids: vec!["nope".to_string()],
    });
    assert!(!missing.success);

    let empty = ops.execute(UnitOp::Integrate {
        unit_ids: Vec::new(),
    });
    assert!(!empty.success);
    assert_eq!(ops.op_log().len(), 1);
}

#[test]
fn partial_delivery_preserves_evidence_and_requires_an_amended_deliverable() {
    let mut ops = UnitOperations::new(2);
    ops.enqueue(completed_unit("u1", 1, job_id(), "p1"));
    ops.enqueue(unit("u2", 2, "p1", job_id()));
    ops.enqueue(completed_unit("u3", 3, other_job_id(), "p2"));

    // No deliverable on record: nothing to amend.
    let early = ops.execute(UnitOp::PartialDelivery {
        unit_id: "u1".to_string(),
        amended_packet: packet(job_id(), "full deliverable"),
    });
    assert!(!early.success);
    assert!(early.detail.contains("amended deliverable"));

    ops.set_deliverable(packet(job_id(), "full deliverable"));

    // The same packet again is not an amendment.
    let unamended = ops.execute(UnitOp::PartialDelivery {
        unit_id: "u1".to_string(),
        amended_packet: packet(job_id(), "full deliverable"),
    });
    assert!(!unamended.success);
    assert!(unamended.detail.contains("unchanged"));

    // The amended packet must target the unit's job.
    let wrong_job = ops.execute(UnitOp::PartialDelivery {
        unit_id: "u1".to_string(),
        amended_packet: packet(other_job_id(), "amended subset"),
    });
    assert!(!wrong_job.success);

    // The unit must have passed the normal gates (be Completed).
    let not_completed = ops.execute(UnitOp::PartialDelivery {
        unit_id: "u2".to_string(),
        amended_packet: packet(job_id(), "amended subset: u1 only"),
    });
    assert!(!not_completed.success);
    assert!(not_completed.detail.contains("not Completed"));

    // The real partial delivery.
    let result = ops.execute(UnitOp::PartialDelivery {
        unit_id: "u1".to_string(),
        amended_packet: packet(job_id(), "amended subset: u1 only"),
    });
    assert!(result.success);
    assert_eq!(result.affected_units, ["u1"]);
    assert!(result.detail.contains("omitted"));

    // Evidence preserved: the unit is still Completed with its ledger.
    let unit = ops.inspect("u1").expect("unit present");
    assert_eq!(unit.status, UnitStatus::Completed);
    assert_eq!(unit.attempts.len(), 1);

    // The event records the amended packet and the omitted units of the
    // job (u2; u3 belongs to another job).
    assert_eq!(ops.op_log().len(), 1);
    let UnitOpEvent::PartialDelivered {
        unit_id,
        amended_packet,
        omitted,
    } = &ops.op_log()[0]
    else {
        panic!("expected a PartialDelivered event");
    };
    assert_eq!(unit_id, "u1");
    assert_eq!(amended_packet.objective, "amended subset: u1 only");
    assert_eq!(omitted, &["u2"]);

    // The amended packet became the deliverable on record: delivering the
    // same subset again is no longer an amendment, so no duplicate event.
    let stale = ops.execute(UnitOp::PartialDelivery {
        unit_id: "u1".to_string(),
        amended_packet: packet(job_id(), "amended subset: u1 only"),
    });
    assert!(!stale.success);
    assert_eq!(ops.op_log().len(), 1);
}

#[test]
fn mutations_preserve_leases_across_rebuilds() {
    use crate::croc::job_lifecycle::resource_scheduler::{PoolAmount, ResourceKind, ResourceLease};

    let mut ops = UnitOperations::new(2);
    ops.enqueue(failed_unit("u1", 1, job_id(), "p1"));
    ops.queue_mut().attach_lease(ResourceLease {
        id: "lease-1".to_string(),
        requester: "coordinator".to_string(),
        pools: vec![PoolAmount {
            kind: ResourceKind::Cpu,
            amount: 1,
        }],
        granted_at_ms: 1000,
        expires_at_ms: 4000,
        released: false,
    });

    let result = ops.execute(UnitOp::SetPriority {
        unit_id: "u1".to_string(),
        priority: 7,
    });
    assert!(result.success);
    assert_eq!(ops.queue().leases().len(), 1, "leases survive the rebuild");
    assert_eq!(ops.queue().leases()[0].id, "lease-1");
    assert_eq!(ops.queue().unit("u1").expect("unit present").priority, 7);
}
