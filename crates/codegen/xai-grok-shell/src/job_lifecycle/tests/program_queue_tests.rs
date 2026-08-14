//! Tests for CROC-054 program job unit queue: enqueue/dequeue ordering,
//! attempt recording, premise invalidation, restart resume, the
//! concurrency frontier, and amended-deliverable handling.
//!
//! Everything is deterministic: the queue reads no clock, no I/O, no
//! randomness; timestamps are caller-supplied literals.

use xai_grok_config::croc_job_store::JobId;

use crate::croc::job_lifecycle::program_queue::{
    AttemptOutcome, ProgramQueue, Unit, UnitAttempt, UnitStatus,
};
use crate::croc::job_lifecycle::resource_scheduler::{PoolAmount, ResourceKind, ResourceLease};

/// A valid UUID v7, as minted by `JobId::new()`.
const JOB_ID: &str = "019fd86d-a7f3-7402-82f2-c9df62698cfa";

fn job_id() -> JobId {
    JOB_ID.parse().expect("valid uuid")
}

/// A queued unit with the given id, priority, and premise hash.
fn unit(unit_id: &str, priority: u8, premise_hash: &str) -> Unit {
    Unit {
        unit_id: unit_id.to_string(),
        job_id: job_id(),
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

fn cancelled(attempt_number: usize, started_at_ms: u64) -> UnitAttempt {
    UnitAttempt {
        attempt_number,
        started_at_ms,
        outcome: AttemptOutcome::Cancelled,
    }
}

#[test]
fn enqueue_and_dequeue_preserves_priority_then_fifo_order() {
    let mut queue = ProgramQueue::new(8);
    // Insertion order: low, high, mid, low — priority must win, then FIFO.
    queue.enqueue(unit("a-low", 3, "p"));
    queue.enqueue(unit("b-hi", 1, "p"));
    queue.enqueue(unit("c-mid", 2, "p"));
    queue.enqueue(unit("d-hi2", 1, "p"));

    let granted = queue.dequeue(2);
    let ids: Vec<&str> = granted.iter().map(|u| u.unit_id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["b-hi", "d-hi2"],
        "priority first, FIFO within priority"
    );

    let granted = queue.dequeue(8);
    let ids: Vec<&str> = granted.iter().map(|u| u.unit_id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["c-mid", "a-low"],
        "remaining units in priority order"
    );
}

#[test]
fn dequeue_marks_units_running_and_skips_non_queued() {
    let mut queue = ProgramQueue::new(8);
    queue.enqueue(unit("u1", 1, "p"));
    queue.enqueue(unit("u2", 1, "p"));

    let granted = queue.dequeue(1);
    assert_eq!(granted.len(), 1);
    assert_eq!(granted[0].status, UnitStatus::Running);
    drop(granted);
    assert_eq!(queue.running_count(), 1);
    assert_eq!(queue.queued_count(), 1);

    // A second dequeue does not re-grant the already-running unit.
    let granted = queue.dequeue(8);
    assert_eq!(granted.len(), 1);
    assert_eq!(granted[0].unit_id, "u2");
    drop(granted);
    assert_eq!(queue.running_count(), 2);
    assert_eq!(queue.queued_count(), 0);
}

#[test]
fn record_attempt_updates_unit_status_and_preserves_ledger() {
    let mut queue = ProgramQueue::new(8);
    queue.enqueue(unit("u1", 1, "p"));
    queue.enqueue(unit("u2", 1, "p"));
    queue.enqueue(unit("u3", 1, "p"));
    queue.dequeue(3);

    queue.record_attempt("u1", succeeded(1, 1000, Some("abc123")));
    queue.record_attempt("u2", failed(1, 1000, "provider timeout"));
    queue.record_attempt("u3", cancelled(1, 1000));

    assert_eq!(queue.unit("u1").unwrap().status, UnitStatus::Completed);
    assert_eq!(queue.unit("u2").unwrap().status, UnitStatus::Failed);
    assert_eq!(
        queue.unit("u3").unwrap().status,
        UnitStatus::Queued,
        "a cancelled attempt lands nothing and returns the unit to the queue"
    );

    // The ledger is append-only evidence.
    assert_eq!(queue.unit("u1").unwrap().attempts.len(), 1);
    assert_eq!(
        queue.unit("u1").unwrap().attempts[0].outcome,
        AttemptOutcome::Succeeded {
            delivery_sha: Some("abc123".to_string())
        }
    );
    assert_eq!(
        queue.unit("u2").unwrap().attempts[0].outcome,
        AttemptOutcome::Failed {
            error: "provider timeout".to_string()
        }
    );
    assert_eq!(
        queue.unit("u3").unwrap().attempts[0].outcome,
        AttemptOutcome::Cancelled
    );

    // The freed slots roll forward: u3 (cancelled, requeued) and u4 (new)
    // can now run.
    queue.enqueue(unit("u4", 1, "p"));
    let granted = queue.dequeue(8);
    let ids: Vec<&str> = granted.iter().map(|u| u.unit_id.as_str()).collect();
    assert_eq!(
        ids,
        vec!["u3", "u4"],
        "cancelled unit is eligible again, FIFO first"
    );
    drop(granted);
    assert_eq!(queue.running_count(), 2, "u3 and u4 running");
}

#[test]
fn record_attempt_on_unknown_unit_is_a_noop() {
    let mut queue = ProgramQueue::new(8);
    queue.enqueue(unit("u1", 1, "p"));
    queue.record_attempt("ghost", succeeded(1, 1000, None));
    assert_eq!(queue.units().len(), 1);
    assert_eq!(queue.unit("u1").unwrap().status, UnitStatus::Queued);
}

#[test]
fn premise_change_invalidates_matching_units_and_keeps_evidence() {
    let mut queue = ProgramQueue::new(8);
    queue.enqueue(unit("u1", 1, "premise-v1"));
    queue.enqueue(unit("u2", 2, "premise-v1"));
    queue.enqueue(unit("u3", 3, "premise-v2"));

    // u1 already ran against v1 inputs.
    queue.dequeue(1);
    queue.record_attempt("u1", succeeded(1, 1000, Some("sha1")));

    let invalidated = queue.invalidate("premise-v1");
    assert_eq!(invalidated, vec!["u1".to_string(), "u2".to_string()]);
    assert_eq!(queue.unit("u1").unwrap().status, UnitStatus::Invalidated);
    assert_eq!(queue.unit("u2").unwrap().status, UnitStatus::Invalidated);
    assert_eq!(queue.unit("u3").unwrap().status, UnitStatus::Queued);

    // Evidence is not deleted by invalidation.
    assert_eq!(queue.unit("u1").unwrap().attempts.len(), 1);
    assert_eq!(
        queue.unit("u1").unwrap().attempts[0].outcome,
        AttemptOutcome::Succeeded {
            delivery_sha: Some("sha1".to_string())
        }
    );

    // Invalidation is idempotent and terminal.
    let again = queue.invalidate("premise-v1");
    assert_eq!(again, vec!["u1".to_string(), "u2".to_string()]);
    assert_eq!(queue.unit("u1").unwrap().status, UnitStatus::Invalidated);

    // Invalidated units never dequeue; only u3 (fresh premise) remains
    // eligible.
    let granted = queue.dequeue(8);
    assert_eq!(granted.len(), 1);
    assert_eq!(granted[0].unit_id, "u3");
    drop(granted);
    assert_eq!(queue.running_count(), 1);
}

#[test]
fn resume_after_restart_preserves_state_and_requeues_interrupted() {
    let mut u_running = unit("r", 1, "p");
    u_running.status = UnitStatus::Running; // interrupted mid-run, no outcome
    let mut u_done = unit("d", 2, "p");
    u_done.status = UnitStatus::Running;
    u_done.attempts.push(succeeded(1, 1000, Some("sha9"))); // outcome recorded
    let mut u_failed = unit("f", 3, "p");
    u_failed.status = UnitStatus::Running;
    u_failed.attempts.push(failed(1, 1000, "killed by restart"));
    let mut u_invalid = unit("i", 4, "premise-v1");
    u_invalid.status = UnitStatus::Invalidated;
    let persisted = vec![
        u_running.clone(),
        u_done.clone(),
        u_failed.clone(),
        u_invalid.clone(),
    ];

    let mut queue = ProgramQueue::new(2);
    queue.resume_after_restart(&persisted);

    // Explicit marks survive; outcomes are recomputed from the ledger.
    assert_eq!(queue.unit("r").unwrap().status, UnitStatus::Queued);
    assert_eq!(queue.unit("d").unwrap().status, UnitStatus::Completed);
    assert_eq!(queue.unit("f").unwrap().status, UnitStatus::Failed);
    assert_eq!(queue.unit("i").unwrap().status, UnitStatus::Invalidated);

    // The interrupted unit's attempt history is preserved.
    assert!(queue.unit("r").unwrap().attempts.is_empty());
    assert_eq!(queue.unit("d").unwrap().attempts.len(), 1);

    // The frontier is recomputed from the restored set: only the requeued
    // unit can run, and at most max_concurrent_units at once.
    assert_eq!(queue.running_count(), 0);
    let granted = queue.dequeue(8);
    assert_eq!(granted.len(), 1);
    assert_eq!(granted[0].unit_id, "r");
    drop(granted);
    assert_eq!(queue.running_count(), 1);
}

#[test]
fn max_concurrent_units_is_never_exceeded() {
    let mut queue = ProgramQueue::new(2);
    for n in 0..6 {
        queue.enqueue(unit(&format!("u{n}"), 1, "p"));
    }

    // First wave: frontier of 2.
    let wave1 = queue.dequeue(6);
    assert_eq!(wave1.len(), 2);
    drop(wave1);
    assert_eq!(queue.running_count(), 2);

    // Frontier full: no further grants, even though 4 units are queued.
    let blocked = queue.dequeue(6);
    assert_eq!(blocked.len(), 0);
    drop(blocked);
    assert_eq!(queue.running_count(), 2);

    // Rolling: finishing a unit frees its slot, the next queued unit takes
    // it, and the frontier never exceeds 2.
    let mut landed = Vec::new();
    for wave in 0..4 {
        queue.record_attempt(&format!("u{wave}"), succeeded(1, 1000, None));
        assert!(
            queue.running_count() <= 2,
            "frontier enforced after completion"
        );
        let next = queue.dequeue(6);
        let ids: Vec<String> = next.iter().map(|u| u.unit_id.clone()).collect();
        drop(next);
        assert!(
            queue.running_count() <= 2,
            "frontier enforced after dequeue"
        );
        landed.extend(ids);
    }
    assert_eq!(landed, vec!["u2", "u3", "u4", "u5"]);
    assert_eq!(queue.running_count(), 2, "u4 and u5 still running");
    assert_eq!(queue.queued_count(), 0);

    // Finish the last two; nothing is left to run.
    queue.record_attempt("u4", succeeded(1, 1000, None));
    queue.record_attempt("u5", succeeded(1, 1000, None));
    assert_eq!(queue.dequeue(6).len(), 0);
    assert_eq!(queue.running_count(), 0);
    assert_eq!(queue.queued_count(), 0);
}

#[test]
fn partial_delivery_with_amended_deliverable() {
    let mut queue = ProgramQueue::new(2);
    queue.enqueue(unit("import", 1, "premise-v1"));
    queue.enqueue(unit("transform", 2, "premise-v1"));

    // Import lands with a delivery commit; transform is interrupted and
    // cancelled (partial delivery: only part of the migration landed).
    queue.dequeue(2);
    queue.record_attempt("import", succeeded(1, 1000, Some("sha-import-1")));
    queue.record_attempt("transform", cancelled(1, 1000));

    // The source premise changed (amended deliverable): the v1 units are
    // invalidated, and an amended v2 transform is enqueued.
    let invalidated = queue.invalidate("premise-v1");
    assert!(invalidated.contains(&"transform".to_string()));
    assert!(invalidated.contains(&"import".to_string()));
    let mut amended = unit("transform", 2, "premise-v2");
    amended.attempts.push(cancelled(1, 1000));
    queue.enqueue(amended);

    // The amended transform runs against the new premise and lands.
    let granted = queue.dequeue(8);
    assert_eq!(granted.len(), 1);
    assert_eq!(granted[0].unit_id, "transform");
    drop(granted);
    queue.record_attempt("transform", succeeded(2, 2000, Some("sha-transform-2")));

    // Both units carry their full evidence; the amended one kept the
    // cancelled v1 attempt in its ledger.
    let transform = queue.unit("transform").unwrap();
    assert_eq!(transform.status, UnitStatus::Completed);
    assert_eq!(transform.premise_hash, "premise-v2");
    assert_eq!(transform.attempts.len(), 2);
    assert_eq!(transform.attempts[0].outcome, AttemptOutcome::Cancelled);
    assert_eq!(
        transform.attempts[1].outcome,
        AttemptOutcome::Succeeded {
            delivery_sha: Some("sha-transform-2".to_string())
        }
    );
    let import = queue.unit("import").unwrap();
    assert_eq!(import.status, UnitStatus::Invalidated);
    assert_eq!(
        import.attempts[0].outcome,
        AttemptOutcome::Succeeded {
            delivery_sha: Some("sha-import-1".to_string())
        }
    );
}

#[test]
fn leases_are_stored_until_a_later_slice_enforces_them() {
    let mut queue = ProgramQueue::new(2);
    queue.enqueue(unit("u1", 1, "p"));
    queue.dequeue(1);

    let lease = ResourceLease {
        id: "lease-1".to_string(),
        requester: "u1".to_string(),
        pools: vec![PoolAmount {
            kind: ResourceKind::Worktrees,
            amount: 1,
        }],
        granted_at_ms: 1000,
        expires_at_ms: 4000,
        released: false,
    };
    queue.attach_lease(lease.clone());
    assert_eq!(queue.leases().len(), 1);
    assert_eq!(queue.leases()[0], lease);
}
