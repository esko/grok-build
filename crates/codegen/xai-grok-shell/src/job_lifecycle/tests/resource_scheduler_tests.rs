//! Tests for CROC-067 local resource and sandbox scheduler: hard leases,
//! atomic acquisition, priority ordering, and restart recovery.
//!
//! Everything is deterministic: every operation is driven through the
//! injected-clock variants (`acquire_at`, `release_at`, `used_at`,
//! `restore_at`), never through sleeps.

use crate::croc::job_lifecycle::resource_scheduler::{
    LeaseResult, PoolAmount, Priority, ResourceKind, ResourceLease, ResourcePool,
    ResourceRequest, ResourceScheduler, DEFAULT_LEASE_TIMEOUT_MS,
};

fn pool(kind: ResourceKind, capacity: u64) -> ResourcePool {
    ResourcePool {
        kind,
        capacity,
        used: 0,
        default_timeout_ms: DEFAULT_LEASE_TIMEOUT_MS,
    }
}

fn request(requester: &str, pools: Vec<PoolAmount>, priority: Priority) -> ResourceRequest {
    ResourceRequest {
        requester: requester.to_string(),
        pools,
        priority,
        lease_timeout_ms: None,
    }
}

fn request_with_timeout(
    requester: &str,
    pools: Vec<PoolAmount>,
    lease_timeout_ms: u64,
) -> ResourceRequest {
    ResourceRequest {
        requester: requester.to_string(),
        pools,
        priority: Priority::Normal,
        lease_timeout_ms: Some(lease_timeout_ms),
    }
}

fn cpu(amount: u64) -> PoolAmount {
    PoolAmount {
        kind: ResourceKind::Cpu,
        amount,
    }
}

fn mem(amount: u64) -> PoolAmount {
    PoolAmount {
        kind: ResourceKind::MemoryMb,
        amount,
    }
}

fn expect_granted(result: LeaseResult) -> ResourceLease {
    match result {
        LeaseResult::Granted(lease) => lease,
        other => panic!("expected Granted, got {other:?}"),
    }
}

fn expect_queued(result: LeaseResult) -> usize {
    match result {
        LeaseResult::Queued { position, .. } => position,
        other => panic!("expected Queued, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Acquire within limits
// ---------------------------------------------------------------------------

#[test]
fn acquire_within_limits_grants() {
    let mut scheduler = ResourceScheduler::new(vec![
        pool(ResourceKind::Cpu, 4),
        pool(ResourceKind::MemoryMb, 2048),
    ]);
    let lease = expect_granted(scheduler.acquire_at(
        1_000,
        request("unit-1", vec![cpu(2), mem(512)], Priority::Normal),
    ));

    assert_eq!(lease.requester, "unit-1");
    assert_eq!(lease.pools, vec![cpu(2), mem(512)]);
    assert!(!lease.released);
    assert_eq!(
        lease.expires_at_ms,
        lease.granted_at_ms + DEFAULT_LEASE_TIMEOUT_MS
    );
    assert_eq!(scheduler.used_at(1_000, ResourceKind::Cpu), 2);
    assert_eq!(scheduler.used_at(1_000, ResourceKind::MemoryMb), 512);
    assert_eq!(scheduler.active_lease_count_at(1_000), 1);
    assert_eq!(scheduler.pending_count_at(1_000), 0);
}

#[test]
fn acquire_within_limits_when_previous_lease_released() {
    // After a release the capacity is reusable: same pool, full re-acquire.
    let mut scheduler = ResourceScheduler::new(vec![pool(ResourceKind::Cpu, 2)]);
    let first = expect_granted(scheduler.acquire_at(1_000, request("unit-1", vec![cpu(2)], Priority::Normal)));
    assert!(scheduler.release_at(1_000, &first.id));
    let second = expect_granted(scheduler.acquire_at(1_000, request("unit-2", vec![cpu(2)], Priority::Normal)));
    assert_eq!(second.requester, "unit-2");
    assert_eq!(scheduler.used_at(1_000, ResourceKind::Cpu), 2);
}

// ---------------------------------------------------------------------------
// Acquire exceeding limits
// ---------------------------------------------------------------------------

#[test]
fn acquire_exceeding_pool_queues() {
    let mut scheduler = ResourceScheduler::new(vec![pool(ResourceKind::Cpu, 2)]);
    expect_granted(scheduler.acquire_at(1_000, request("unit-1", vec![cpu(2)], Priority::Normal)));
    let position = expect_queued(scheduler.acquire_at(
        1_000,
        request("unit-2", vec![cpu(1)], Priority::Normal),
    ));
    assert_eq!(position, 1);
    // The queued request holds no capacity.
    assert_eq!(scheduler.used_at(1_000, ResourceKind::Cpu), 2);
    assert_eq!(scheduler.pending_count_at(1_000), 1);
    assert_eq!(scheduler.active_lease_count_at(1_000), 1);
}

#[test]
fn acquire_is_atomic_across_pools() {
    // CPU fits but memory does not: the whole request must queue and no pool
    // may be partially granted.
    let mut scheduler = ResourceScheduler::new(vec![
        pool(ResourceKind::Cpu, 4),
        pool(ResourceKind::MemoryMb, 2048),
    ]);
    expect_granted(scheduler.acquire_at(
        1_000,
        request("unit-1", vec![cpu(1), mem(2048)], Priority::Normal),
    ));
    expect_queued(scheduler.acquire_at(
        1_000,
        request("unit-2", vec![cpu(1), mem(1024)], Priority::Normal),
    ));
    assert_eq!(scheduler.used_at(1_000, ResourceKind::Cpu), 1, "no partial CPU grant");
    assert_eq!(scheduler.used_at(1_000, ResourceKind::MemoryMb), 2048, "no partial memory grant");
    assert_eq!(scheduler.active_lease_count_at(1_000), 1);
    assert_eq!(scheduler.pending_count_at(1_000), 1);
}

// ---------------------------------------------------------------------------
// Release frees and promotes
// ---------------------------------------------------------------------------

#[test]
fn release_frees_and_promotes_queue() {
    let mut scheduler = ResourceScheduler::new(vec![pool(ResourceKind::Cpu, 1)]);
    let first = expect_granted(scheduler.acquire_at(1_000, request("unit-1", vec![cpu(1)], Priority::Normal)));
    assert_eq!(
        expect_queued(scheduler.acquire_at(1_000, request("unit-2", vec![cpu(1)], Priority::Normal))),
        1
    );
    assert_eq!(
        expect_queued(scheduler.acquire_at(1_000, request("unit-3", vec![cpu(1)], Priority::Normal))),
        2
    );

    assert!(scheduler.release_at(1_000, &first.id));
    // One slot freed: the queued unit-2 is granted, unit-3 moves to the head
    // of the remaining line.
    assert_eq!(scheduler.used_at(1_000, ResourceKind::Cpu), 1);
    assert_eq!(scheduler.active_lease_count_at(1_000), 1);
    assert_eq!(scheduler.snapshot().active_leases[0].requester, "unit-2");
    assert_eq!(scheduler.pending_count_at(1_000), 1);
    assert_eq!(scheduler.pending_at(1_000)[0].requester, "unit-3");

    // Double release is a no-op failure.
    assert!(!scheduler.release_at(1_000, &first.id));
    assert!(!scheduler.release_at(1_000, "lease-unknown"));
}

#[test]
fn release_does_not_leapfrog_the_head_of_the_line() {
    // Fragmentation: the head (unit-big) needs CPU plus memory, and only CPU
    // frees up. The queued unit-small behind it would fit in the freed CPU,
    // but the head of the line is never leapfrogged.
    let mut scheduler = ResourceScheduler::new(vec![
        pool(ResourceKind::Cpu, 2),
        pool(ResourceKind::MemoryMb, 2048),
    ]);
    expect_granted(scheduler.acquire_at(1_000, request(
        "unit-1",
        vec![cpu(1), mem(2048)],
        Priority::Normal,
    )));
    expect_queued(scheduler.acquire_at(1_000, request(
        "unit-big",
        vec![cpu(1), mem(1024)],
        Priority::High,
    )));
    expect_queued(scheduler.acquire_at(1_000, request(
        "unit-small",
        vec![cpu(1), mem(512)],
        Priority::Low,
    )));

    // A new caller fits in the free CPU (memory is untouched by it) while
    // the head waits.
    let partial = expect_granted(scheduler.acquire_at(2_000, request("unit-2", vec![cpu(1)], Priority::Normal)));

    // Release that CPU: the head still cannot run (memory exhausted), so
    // nothing behind it is promoted — unit-small stays queued even though
    // the freed CPU would fit it.
    scheduler.release_at(2_000, &partial.id);
    assert_eq!(scheduler.used_at(2_000, ResourceKind::Cpu), 1);
    assert_eq!(scheduler.pending_count_at(2_000), 2);
    assert_eq!(scheduler.pending_at(2_000)[0].requester, "unit-big");
    assert_eq!(scheduler.pending_at(2_000)[1].requester, "unit-small");
}

// ---------------------------------------------------------------------------
// Expiry auto-releases
// ---------------------------------------------------------------------------

#[test]
fn expiry_auto_releases() {
    let mut scheduler = ResourceScheduler::new(vec![pool(ResourceKind::Cpu, 1)]);
    let lease = expect_granted(scheduler.acquire_at(
        1_000,
        request("unit-1", vec![cpu(1)], Priority::Normal),
    ));
    assert_eq!(lease.expires_at_ms, 1_000 + DEFAULT_LEASE_TIMEOUT_MS);
    assert_eq!(scheduler.used_at(1_000, ResourceKind::Cpu), 1);

    // Before expiry the lease holds capacity: a second request queues.
    assert_eq!(
        expect_queued(scheduler.acquire_at(
            lease.expires_at_ms - 1,
            request("unit-2", vec![cpu(1)], Priority::Normal),
        )),
        1
    );

    // At the deadline (deadline-exclusive) the expired lease is reaped and
    // the queue promoted: the queued unit-2 wins the freed slot over the new
    // caller, who is queued instead.
    let result = scheduler.acquire_at(
        lease.expires_at_ms,
        request("unit-3", vec![cpu(1)], Priority::Normal),
    );
    assert_eq!(expect_queued(result), 1);
    assert_eq!(scheduler.used_at(lease.expires_at_ms, ResourceKind::Cpu), 1);
    assert_eq!(scheduler.active_lease_count_at(lease.expires_at_ms), 1);
    assert_eq!(scheduler.snapshot().active_leases[0].requester, "unit-2");
    assert_eq!(scheduler.pending_at(lease.expires_at_ms)[0].requester, "unit-3");
    // The expired lease id is no longer releasable (already auto-released).
    assert!(!scheduler.release_at(lease.expires_at_ms, &lease.id));
}

#[test]
fn queued_request_expiry_leaves_the_line() {
    let mut scheduler = ResourceScheduler::new(vec![pool(ResourceKind::Cpu, 1)]);
    let first = expect_granted(scheduler.acquire_at(1_000, request("unit-1", vec![cpu(1)], Priority::Normal)));
    // A stale queued request with a short deadline: expires at 1_500.
    expect_queued(scheduler.acquire_at(1_000, request_with_timeout("unit-stale", vec![cpu(1)], 500)));

    // At 2_000 the stale request has left the line; the granted lease
    // (deadline 301_000) still holds capacity.
    assert_eq!(scheduler.pending_count_at(2_000), 0);
    assert_eq!(scheduler.used_at(2_000, ResourceKind::Cpu), 1);

    // Releasing the granted lease at 2_000 frees capacity and promotes
    // nothing (the line is empty).
    assert!(scheduler.release_at(2_000, &first.id));
    assert_eq!(scheduler.used_at(2_000, ResourceKind::Cpu), 0);
    assert_eq!(scheduler.active_lease_count_at(2_000), 0);
}

// ---------------------------------------------------------------------------
// Restart recovery: reconcile leaked leases
// ---------------------------------------------------------------------------

#[test]
fn restart_reconciles_leaked_leases() {
    // Grant one lease that survives the restart and one that has expired
    // while the process was down. Restore must drop the expired one and
    // rebuild `used` from the surviving leases only.
    let mut scheduler = ResourceScheduler::new(vec![
        pool(ResourceKind::Cpu, 4),
        pool(ResourceKind::MemoryMb, 4096),
    ]);
    let short = expect_granted(scheduler.acquire_at(
        1_000,
        request_with_timeout("unit-short", vec![cpu(1)], 500),
    ));
    let long = expect_granted(scheduler.acquire_at(
        1_000,
        request_with_timeout("unit-long", vec![cpu(2), mem(1024)], 10_000),
    ));
    assert_eq!(short.expires_at_ms, 1_500);
    assert_eq!(long.expires_at_ms, 11_000);

    // The process restarts at t=5_000: the short lease is leaked-expired and
    // must be reconciled away; the long lease survives and its amounts are
    // rebuilt from the lease, not from stale `used` counters.
    let state = scheduler.snapshot();
    let mut restored = ResourceScheduler::restore_at(5_000, state);

    assert_eq!(restored.active_lease_count_at(5_000), 1);
    assert_eq!(restored.used_at(5_000, ResourceKind::Cpu), 2, "expired lease reconciled away");
    assert_eq!(restored.used_at(5_000, ResourceKind::MemoryMb), 1024);
    assert!(!restored.release_at(5_000, &short.id), "expired lease not restorable");
    assert!(restored.release_at(5_000, &long.id));
    assert_eq!(restored.used_at(5_000, ResourceKind::Cpu), 0);
    assert_eq!(restored.used_at(5_000, ResourceKind::MemoryMb), 0);
}

#[test]
fn snapshot_round_trip_restores_state() {
    let mut scheduler = ResourceScheduler::new(vec![pool(ResourceKind::Cpu, 1)]);
    let lease = expect_granted(scheduler.acquire_at(1_000, request("unit-1", vec![cpu(1)], Priority::High)));
    expect_queued(scheduler.acquire_at(1_000, request("unit-2", vec![cpu(1)], Priority::Normal)));

    // The snapshot serializes and round-trips with the state intact.
    let json = serde_json::to_string(&scheduler.snapshot()).unwrap();
    let state: crate::croc::job_lifecycle::resource_scheduler::ResourceSchedulerState =
        serde_json::from_str(&json).unwrap();
    let mut restored = ResourceScheduler::restore_at(500, state.clone());

    assert_eq!(restored.active_lease_count_at(500), 1);
    assert_eq!(restored.used_at(500, ResourceKind::Cpu), 1);
    assert_eq!(restored.pending_count_at(500), 1);
    assert_eq!(restored.pending_at(500)[0].requester, "unit-2");
    // Releasing on the restored scheduler frees capacity and promotes the
    // queued unit-2.
    assert!(restored.release_at(500, &lease.id));
    assert_eq!(restored.used_at(500, ResourceKind::Cpu), 1);
    assert_eq!(restored.pending_count_at(500), 0);
    assert_eq!(restored.snapshot().active_leases[0].requester, "unit-2");

    // A second restore from the same snapshot is an idempotent rebuild that
    // reproduces the original scheduler state exactly.
    let again = ResourceScheduler::restore_at(500, state);
    assert_eq!(again.used_at(500, ResourceKind::Cpu), 1);
    assert_eq!(again.snapshot(), scheduler.snapshot());
}

// ---------------------------------------------------------------------------
// Priority ordering
// ---------------------------------------------------------------------------

#[test]
fn priority_ordering_on_promotion() {
    let mut scheduler = ResourceScheduler::new(vec![pool(ResourceKind::Cpu, 1)]);
    let first = expect_granted(scheduler.acquire_at(1_000, request("unit-low", vec![cpu(1)], Priority::Low)));
    // Normal queues at position 1, then high jumps the line to position 1.
    assert_eq!(
        expect_queued(scheduler.acquire_at(1_000, request("unit-normal", vec![cpu(1)], Priority::Normal))),
        1
    );
    assert_eq!(
        expect_queued(scheduler.acquire_at(1_000, request("unit-high", vec![cpu(1)], Priority::High))),
        1
    );
    assert_eq!(
        expect_queued(scheduler.acquire_at(1_000, request("unit-high-2", vec![cpu(1)], Priority::High))),
        2,
        "FIFO within a priority"
    );
    assert_eq!(
        expect_queued(scheduler.acquire_at(1_000, request("unit-low-2", vec![cpu(1)], Priority::Low))),
        4
    );

    // One slot frees: the high-priority head of the line (unit-high) is
    // promoted before the earlier normal request; unit-high-2 becomes the
    // head of the remaining line.
    scheduler.release_at(1_000, &first.id);
    assert_eq!(scheduler.active_lease_count_at(1_000), 1);
    assert_eq!(scheduler.snapshot().active_leases[0].requester, "unit-high");
    assert_eq!(scheduler.pending_at(1_000)[0].requester, "unit-high-2");
    assert_eq!(scheduler.pending_count_at(1_000), 3);
}

// ---------------------------------------------------------------------------
// Malformed and impossible requests
// ---------------------------------------------------------------------------

#[test]
fn malformed_requests_are_rejected() {
    let mut scheduler = ResourceScheduler::new(vec![pool(ResourceKind::Cpu, 4)]);
    assert!(matches!(
        scheduler.acquire_at(1_000, request("u", vec![], Priority::Normal)),
        LeaseResult::Rejected { .. }
    ));
    assert!(matches!(
        scheduler.acquire_at(1_000, request("u", vec![cpu(0)], Priority::Normal)),
        LeaseResult::Rejected { .. }
    ));
    assert!(matches!(
        scheduler.acquire_at(1_000, request("u", vec![cpu(1), cpu(1)], Priority::Normal)),
        LeaseResult::Rejected { .. }
    ));
    assert!(matches!(
        scheduler.acquire_at(1_000, request("u", vec![mem(1)], Priority::Normal)),
        LeaseResult::Rejected { .. }
    ));
    // Over-capacity is never queued: it could never run and would hold the
    // line forever.
    assert!(matches!(
        scheduler.acquire_at(1_000, request("u", vec![cpu(8)], Priority::Normal)),
        LeaseResult::Rejected { .. }
    ));
    assert_eq!(scheduler.active_lease_count_at(1_000), 0);
    assert_eq!(scheduler.pending_count_at(1_000), 0);
}

#[test]
fn rejected_requests_never_pollute_pools_or_queue() {
    let mut scheduler = ResourceScheduler::new(vec![pool(ResourceKind::Cpu, 4)]);
    let _ = scheduler.acquire_at(1_000, request("u", vec![cpu(0)], Priority::Normal));
    let _ = scheduler.acquire_at(1_000, request("u", vec![cpu(99)], Priority::High));
    assert_eq!(scheduler.used_at(1_000, ResourceKind::Cpu), 0);
    assert_eq!(scheduler.pending_count_at(1_000), 0);
    assert_eq!(scheduler.active_lease_count_at(1_000), 0);
}

// ---------------------------------------------------------------------------
// Pool coverage: every arbitrated resource kind grants and accounts
// ---------------------------------------------------------------------------

#[test]
fn every_resource_kind_grants_and_accounts() {
    let kinds = [
        ResourceKind::Cpu,
        ResourceKind::MemoryMb,
        ResourceKind::DiskMb,
        ResourceKind::Worktrees,
        ResourceKind::Ports,
        ResourceKind::Browsers,
        ResourceKind::AppInstances,
        ResourceKind::AccountPools,
        ResourceKind::Network,
        ResourceKind::Sandboxes,
    ];
    for kind in kinds {
        let mut scheduler = ResourceScheduler::new(vec![pool(kind, 3)]);
        let lease = expect_granted(scheduler.acquire_at(
            1_000,
            request("unit-1", vec![PoolAmount { kind, amount: 2 }], Priority::Normal),
        ));
        assert_eq!(scheduler.used_at(1_000, kind), 2, "{kind:?} must account grants");
        assert!(scheduler.release_at(1_000, &lease.id), "{kind:?} must release");
        assert_eq!(scheduler.used_at(1_000, kind), 0, "{kind:?} must free on release");
    }
}
