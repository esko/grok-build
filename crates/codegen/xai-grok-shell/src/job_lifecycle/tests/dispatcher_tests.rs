//! Tests for CROC-041 rolling dispatcher: reservations, FIFO queueing,
//! cancellation, expiry, and the CROC-038 budget gates.
//!
//! Everything is deterministic: expiry and wall-clock budget checks use the
//! injected clock (`reserve_at`), never sleeps.

use crate::croc::job_lifecycle::budget::{BudgetEnforcement, BudgetTracker};
use crate::croc::job_lifecycle::capability_profile::{
    CapabilityProfile, CapabilityProfileRegistry, CapabilityRole,
};
use crate::croc::job_lifecycle::dispatcher::{
    DispatchResult, Dispatcher, Reservation, DEFAULT_RESERVATION_TIMEOUT_MS,
};
use crate::croc::job_lifecycle::types::now_ms;

/// The built-in worker profile: provider `xai`, model `grok-3`.
fn worker_profile() -> CapabilityProfile {
    CapabilityProfileRegistry::default_profiles()
        .resolve(CapabilityRole::Worker)
        .expect("default registry resolves worker")
        .clone()
}

/// A tracker with no limits at all: it never constrains a reservation.
fn unconstrained_budget() -> BudgetTracker {
    BudgetTracker::new(
        BudgetEnforcement {
            max_tokens: None,
            max_cost_usd: None,
            max_wall_seconds: None,
            max_agents: None,
        },
        0,
    )
}

/// Extracts the reservation from a `Reserved` result; panics otherwise.
fn expect_reserved(result: DispatchResult) -> Reservation {
    match result {
        DispatchResult::Reserved(reservation) => reservation,
        other => panic!("expected Reserved, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Reserve within budget
// ---------------------------------------------------------------------------

#[test]
fn reserve_within_budget_returns_reserved() {
    let mut dispatcher = Dispatcher::new(4);
    let profile = worker_profile();
    let budget = unconstrained_budget();
    let before = now_ms();

    let reservation = expect_reserved(dispatcher.reserve(1, &profile, &budget));

    assert_eq!(reservation.agent_count, 1);
    assert_eq!(reservation.provider, "xai");
    assert_eq!(reservation.model_id, "grok-3");
    assert!(reservation.reserved_at_ms >= before);
    assert_eq!(
        reservation.expires_at_ms,
        reservation.reserved_at_ms + DEFAULT_RESERVATION_TIMEOUT_MS
    );
    assert!(!reservation.released);
    assert_eq!(dispatcher.active_count(), 1);
    assert_eq!(dispatcher.pending_count(), 0);
}

#[test]
fn reserved_reservation_does_not_overspend_agent_budget() {
    // Inherited agent limit 2, one agent already spawned: one more is
    // affordable, a reservation of two is refused before capacity is even
    // consulted.
    let budget = BudgetTracker::new(
        BudgetEnforcement {
            max_tokens: None,
            max_cost_usd: None,
            max_wall_seconds: None,
            max_agents: Some(2),
        },
        now_ms(),
    );
    let mut tracker = budget;
    tracker.record_agent_spawned().unwrap();

    let mut dispatcher = Dispatcher::new(8);
    let profile = worker_profile();

    let rejected = dispatcher.reserve(2, &profile, &tracker);
    assert!(matches!(
        rejected,
        DispatchResult::Rejected { ref reason }
            if reason.contains("inherited agent limit 2") && reason.contains("used 1")
    ));
    assert_eq!(dispatcher.active_count(), 0);

    let reserved = dispatcher.reserve(1, &profile, &tracker);
    assert!(matches!(reserved, DispatchResult::Reserved(_)));
    assert_eq!(dispatcher.active_count(), 1);
}

#[test]
fn reserve_zero_agents_is_rejected() {
    let mut dispatcher = Dispatcher::new(4);
    let profile = worker_profile();
    let budget = unconstrained_budget();

    let result = dispatcher.reserve(0, &profile, &budget);
    assert!(matches!(
        result,
        DispatchResult::Rejected { ref reason } if reason == "cannot reserve zero agents"
    ));
    assert_eq!(dispatcher.active_count(), 0);
}

// ---------------------------------------------------------------------------
// Capacity and the FIFO queue
// ---------------------------------------------------------------------------

#[test]
fn reserve_exceeding_max_agents_is_queued() {
    let mut dispatcher = Dispatcher::new(1);
    let profile = worker_profile();
    let budget = unconstrained_budget();

    let first = expect_reserved(dispatcher.reserve(1, &profile, &budget));
    assert_eq!(dispatcher.active_count(), 1);

    let second = dispatcher.reserve(1, &profile, &budget);
    match second {
        DispatchResult::Queued { position, reason } => {
            assert_eq!(position, 1);
            assert!(reason.contains("capacity exhausted"), "reason: {reason}");
        }
        other => panic!("expected Queued, got {other:?}"),
    }
    assert_eq!(dispatcher.active_count(), 1);
    assert_eq!(dispatcher.pending_count(), 1);
    assert_eq!(
        first.expires_at_ms,
        first.reserved_at_ms + DEFAULT_RESERVATION_TIMEOUT_MS
    );
}

#[test]
fn queued_positions_are_fifo() {
    let mut dispatcher = Dispatcher::new(1);
    let profile = worker_profile();
    let budget = unconstrained_budget();

    let first = expect_reserved(dispatcher.reserve(1, &profile, &budget));
    assert!(matches!(
        dispatcher.reserve(1, &profile, &budget),
        DispatchResult::Queued { position: 1, .. }
    ));
    assert!(matches!(
        dispatcher.reserve(1, &profile, &budget),
        DispatchResult::Queued { position: 2, .. }
    ));
    assert_eq!(dispatcher.pending_count(), 2);

    // The head of the line is promoted first when capacity frees.
    assert!(dispatcher.release(&first.id));
    assert_eq!(dispatcher.active_count(), 1);
    assert_eq!(dispatcher.pending_count(), 1);
}

#[test]
fn release_frees_capacity_and_promotes_the_queue() {
    let mut dispatcher = Dispatcher::new(2);
    let profile = worker_profile();
    let budget = unconstrained_budget();

    let first = expect_reserved(dispatcher.reserve(2, &profile, &budget));
    let second = dispatcher.reserve(1, &profile, &budget);
    assert!(matches!(second, DispatchResult::Queued { position: 1, .. }));
    assert_eq!(dispatcher.pending_count(), 1);

    // Releasing the grant frees capacity and rolls it forward to the
    // queued request (rolling dispatch).
    assert!(dispatcher.release(&first.id));
    assert_eq!(dispatcher.active_count(), 1);
    assert_eq!(dispatcher.pending_count(), 0);

    // A new request fits in the remaining capacity.
    let third = dispatcher.reserve(1, &profile, &budget);
    assert!(matches!(third, DispatchResult::Reserved(_)));
    assert_eq!(dispatcher.active_count(), 2);
}

#[test]
fn cancellation_releases_the_reservation() {
    let mut dispatcher = Dispatcher::new(1);
    let profile = worker_profile();
    let budget = unconstrained_budget();

    let reservation = expect_reserved(dispatcher.reserve(1, &profile, &budget));
    assert_eq!(dispatcher.active_count(), 1);

    // Cancellation returns the capacity.
    assert!(dispatcher.release(&reservation.id));
    assert_eq!(dispatcher.active_count(), 0);

    // Double release and unknown ids are no-op failures.
    assert!(!dispatcher.release(&reservation.id));
    assert!(!dispatcher.release("rsv-does-not-exist"));

    // Capacity is usable again.
    let again = dispatcher.reserve(1, &profile, &budget);
    assert!(matches!(again, DispatchResult::Reserved(_)));
}

// ---------------------------------------------------------------------------
// Expiry
// ---------------------------------------------------------------------------

#[test]
fn expired_reservation_is_auto_released() {
    let mut dispatcher = Dispatcher::with_timeout(1, 100);
    let profile = worker_profile();
    let budget = unconstrained_budget();

    let first = expect_reserved(dispatcher.reserve_at(1_000, 1, &profile, &budget));
    assert_eq!(first.expires_at_ms, 1_100);
    assert_eq!(
        dispatcher.active_count(),
        0,
        "expired against the live clock"
    );

    // At 1_200 the first reservation is past its 1_100 deadline; reaping
    // frees its capacity for the next request.
    let second = dispatcher.reserve_at(1_200, 1, &profile, &budget);
    assert!(matches!(second, DispatchResult::Reserved(_)));

    // The expired reservation no longer exists: releasing it is a no-op.
    assert!(!dispatcher.release(&first.id));
}

#[test]
fn expired_queued_request_leaves_the_line() {
    let mut dispatcher = Dispatcher::with_timeout(1, 100);
    let profile = worker_profile();
    let budget = unconstrained_budget();

    expect_reserved(dispatcher.reserve_at(1_000, 1, &profile, &budget));
    let queued = dispatcher.reserve_at(1_000, 1, &profile, &budget);
    assert!(matches!(queued, DispatchResult::Queued { position: 1, .. }));

    // Both the grant and the queued request expired at 1_100; a reserve at
    // 1_200 finds full capacity and an empty line.
    let after = dispatcher.reserve_at(1_200, 1, &profile, &budget);
    assert!(matches!(after, DispatchResult::Reserved(_)));
    assert_eq!(dispatcher.pending_count(), 0);
}

// ---------------------------------------------------------------------------
// Budget gates (CROC-038)
// ---------------------------------------------------------------------------

#[test]
fn budget_exhausted_is_rejected() {
    let mut dispatcher = Dispatcher::new(4);
    let profile = worker_profile();

    // Cost budget exhausted: any reservation is refused.
    let mut cost_budget = BudgetTracker::new(
        BudgetEnforcement {
            max_tokens: None,
            max_cost_usd: Some(5.0),
            max_wall_seconds: None,
            max_agents: None,
        },
        now_ms(),
    );
    cost_budget.record_cost(6.0);
    let rejected = dispatcher.reserve(1, &profile, &cost_budget);
    assert!(matches!(
        rejected,
        DispatchResult::Rejected { ref reason } if reason.contains("budget exhausted")
    ));
    assert_eq!(dispatcher.active_count(), 0);

    // Wall-clock budget exhausted at the injected clock (deadline-inclusive
    // per CROC-038: elapsed 60s >= limit 60s).
    let wall_budget = BudgetTracker::new(
        BudgetEnforcement {
            max_tokens: None,
            max_cost_usd: None,
            max_wall_seconds: Some(60),
            max_agents: None,
        },
        1_000,
    );
    let rejected = dispatcher.reserve_at(61_000, 1, &profile, &wall_budget);
    assert!(matches!(
        rejected,
        DispatchResult::Rejected { ref reason } if reason.contains("budget exhausted")
    ));

    // Agent limit reached in the tracker (spawned >= limit): refused.
    let mut agent_budget = BudgetTracker::new(
        BudgetEnforcement {
            max_tokens: None,
            max_cost_usd: None,
            max_wall_seconds: None,
            max_agents: Some(1),
        },
        now_ms(),
    );
    agent_budget.record_agent_spawned().unwrap();
    let rejected = dispatcher.reserve(1, &profile, &agent_budget);
    assert!(matches!(
        rejected,
        DispatchResult::Rejected { ref reason } if reason.contains("budget exhausted")
    ));
}

#[test]
fn budget_gate_runs_before_capacity_is_consulted() {
    // Even a dispatcher with plenty of capacity refuses a reservation on an
    // exhausted budget: the budget gate precedes the capacity check.
    let mut dispatcher = Dispatcher::new(16);
    let profile = worker_profile();
    let mut budget = BudgetTracker::new(
        BudgetEnforcement {
            max_tokens: None,
            max_cost_usd: Some(1.0),
            max_wall_seconds: None,
            max_agents: None,
        },
        now_ms(),
    );
    budget.record_cost(2.0);

    let result = dispatcher.reserve(1, &profile, &budget);
    assert!(matches!(result, DispatchResult::Rejected { .. }));
    assert_eq!(dispatcher.active_count(), 0);
    assert_eq!(dispatcher.pending_count(), 0);
}
