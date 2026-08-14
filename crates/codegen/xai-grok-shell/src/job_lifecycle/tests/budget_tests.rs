//! Tests for CROC-038 bounded delegation: the budget tracker, inherited
//! WorkPacket budgets, and the service fail-closed gate.
//!
//! Everything is deterministic: usage is synthetic and wall-clock checks use
//! the injected clock (`can_continue_at`), never sleeps.

use crate::croc::job_lifecycle::budget::{
    BudgetEnforcement, BudgetError, BudgetStatus, BudgetTracker,
};
use crate::croc::job_lifecycle::types::{JobLifecycleError, now_ms};
use xai_grok_config::croc_work_packet::Budgets;

use super::TestEnv;

/// The limits shared by the limited trackers below.
fn limits() -> BudgetEnforcement {
    BudgetEnforcement {
        max_tokens: Some(100),
        max_cost_usd: Some(5.0),
        max_wall_seconds: Some(60),
        max_agents: Some(4),
    }
}

/// A tracker with every limit set, fresh usage, anchored at the live clock:
/// `can_continue()` sees a wall-clock elapsed of ~0 and never trips the
/// wall limit by itself.
fn limited_tracker() -> BudgetTracker {
    BudgetTracker::new(limits(), now_ms())
}

/// The same limits anchored at a fixed past instant, for deterministic
/// wall-clock tests driven through `can_continue_at`.
fn fixed_anchor_limited_tracker() -> BudgetTracker {
    BudgetTracker::new(limits(), 1_000_000)
}

/// A tracker with no limits at all: nothing constrains it.
fn unconstrained_tracker() -> BudgetTracker {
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

// ---------------------------------------------------------------------------
// Within budget
// ---------------------------------------------------------------------------

#[test]
fn tracker_within_budget_is_within_budget() {
    let tracker = limited_tracker();
    assert_eq!(tracker.can_continue(), BudgetStatus::WithinBudget);
    let anchored = fixed_anchor_limited_tracker();
    assert_eq!(
        anchored.can_continue_at(1_059_999),
        BudgetStatus::WithinBudget
    );
}

#[test]
fn tracker_exactly_at_token_and_cost_limits_is_within_budget() {
    // Token and cost budgets are strict: used == limit is still within.
    let mut tracker = limited_tracker();
    tracker.record_tokens(100);
    tracker.record_cost(5.0);
    assert_eq!(tracker.can_continue(), BudgetStatus::WithinBudget);
    assert_eq!(tracker.cost_usd(), 5.0);
}

#[test]
fn unconstrained_tracker_is_always_within_budget() {
    let mut tracker = unconstrained_tracker();
    tracker.record_tokens(u64::MAX);
    tracker.record_cost(f64::MAX / 2.0);
    for _ in 0..1_000 {
        tracker.record_agent_spawned().unwrap();
    }
    assert_eq!(tracker.can_continue(), BudgetStatus::WithinBudget);
    assert_eq!(tracker.can_continue_at(u64::MAX), BudgetStatus::WithinBudget);
}

// ---------------------------------------------------------------------------
// Token budget
// ---------------------------------------------------------------------------

#[test]
fn token_budget_exhausted_reported() {
    let mut tracker = limited_tracker();
    tracker.record_tokens(100);
    assert_eq!(tracker.can_continue(), BudgetStatus::WithinBudget);
    tracker.record_tokens(1);
    assert_eq!(
        tracker.can_continue(),
        BudgetStatus::TokenBudgetExhausted { used: 101, limit: 100 }
    );
}

#[test]
fn token_recording_saturates_and_cannot_reset_the_budget() {
    let mut tracker = limited_tracker();
    tracker.record_tokens(u64::MAX);
    tracker.record_tokens(1); // would wrap without saturating arithmetic
    assert_eq!(
        tracker.can_continue(),
        BudgetStatus::TokenBudgetExhausted {
            used: u64::MAX,
            limit: 100,
        }
    );
}

// ---------------------------------------------------------------------------
// Cost budget
// ---------------------------------------------------------------------------

#[test]
fn cost_budget_exhausted_reported() {
    let mut tracker = limited_tracker();
    tracker.record_cost(4.99);
    assert_eq!(tracker.can_continue(), BudgetStatus::WithinBudget);
    tracker.record_cost(0.02);
    assert_eq!(
        tracker.can_continue(),
        BudgetStatus::CostBudgetExhausted { used: 5.01, limit: 5.0 }
    );
}

// ---------------------------------------------------------------------------
// Wall-clock budget
// ---------------------------------------------------------------------------

#[test]
fn wall_clock_budget_exhausted_reported() {
    // started_at_ms = 1_000_000, limit 60s, clock injected.
    let tracker = fixed_anchor_limited_tracker();
    assert_eq!(
        tracker.can_continue_at(1_059_999),
        BudgetStatus::WithinBudget
    );
    // Deadline-inclusive: at exactly `limit` seconds no time remains.
    assert_eq!(
        tracker.can_continue_at(1_060_000),
        BudgetStatus::WallClockExhausted {
            elapsed_secs: 60,
            limit: 60,
        }
    );
    assert_eq!(
        tracker.can_continue_at(1_120_000),
        BudgetStatus::WallClockExhausted {
            elapsed_secs: 120,
            limit: 60,
        }
    );
}

#[test]
fn wall_clock_without_start_drift_uses_elapsed_since_start() {
    let mut tracker = fixed_anchor_limited_tracker();
    // Usage so far is irrelevant to the wall-clock budget; only the start
    // anchor and the injected clock matter.
    tracker.record_tokens(50);
    assert_eq!(
        tracker.can_continue_at(2_060_000),
        BudgetStatus::WallClockExhausted {
            elapsed_secs: 1060,
            limit: 60,
        }
    );
}

// ---------------------------------------------------------------------------
// Agent limit
// ---------------------------------------------------------------------------

#[test]
fn agent_limit_reached_reported_and_spawn_refused() {
    let mut tracker = limited_tracker(); // max_agents = 4
    for expected in 1..=4 {
        tracker.record_agent_spawned().unwrap();
        assert_eq!(tracker.agents_spawned(), expected);
    }
    // At the limit no further spawn is allowed and the count is not bumped.
    assert_eq!(
        tracker.record_agent_spawned(),
        Err(BudgetError::AgentLimitReached { used: 4, limit: 4 })
    );
    assert_eq!(tracker.agents_spawned(), 4);
    assert_eq!(
        tracker.can_continue(),
        BudgetStatus::AgentLimitReached { used: 4, limit: 4 }
    );
}

// ---------------------------------------------------------------------------
// Deterministic status priority
// ---------------------------------------------------------------------------

#[test]
fn exhausted_statuses_are_reported_in_fixed_limit_order() {
    let mut tracker = limited_tracker();
    tracker.record_tokens(200);
    tracker.record_cost(9.0);
    // Token is evaluated before cost, so the token exhaustion wins.
    assert_eq!(
        tracker.can_continue(),
        BudgetStatus::TokenBudgetExhausted { used: 200, limit: 100 }
    );

    let mut cost_only = limited_tracker();
    cost_only.record_cost(9.0);
    assert_eq!(
        cost_only.can_continue(),
        BudgetStatus::CostBudgetExhausted { used: 9.0, limit: 5.0 }
    );
}

// ---------------------------------------------------------------------------
// Inheritance from the WorkPacket budgets (CROC-030)
// ---------------------------------------------------------------------------

#[test]
fn enforcement_inherits_work_packet_budgets_unchanged() {
    let budgets = Budgets {
        max_cost_usd: 5.0,
        max_agents: 8,
        max_wall_seconds: 7200,
    };
    let enforcement = BudgetEnforcement::from_budgets(&budgets);
    assert_eq!(enforcement.max_cost_usd, Some(5.0));
    assert_eq!(enforcement.max_wall_seconds, Some(7200));
    assert_eq!(enforcement.max_agents, Some(8));
    // The CROC-030 schema has no token budget field; full inheritance
    // therefore carries no token limit.
    assert_eq!(enforcement.max_tokens, None);

    let mut tracker = BudgetTracker::new(enforcement, now_ms());
    assert_eq!(tracker.can_continue(), BudgetStatus::WithinBudget);
    tracker.record_cost(5.01);
    assert_eq!(
        tracker.can_continue(),
        BudgetStatus::CostBudgetExhausted { used: 5.01, limit: 5.0 }
    );
}

// ---------------------------------------------------------------------------
// Serialization
// ---------------------------------------------------------------------------

#[test]
fn enforcement_round_trips_and_denies_unknown_fields() {
    let enforcement = BudgetEnforcement {
        max_tokens: Some(10_000),
        max_cost_usd: Some(2.5),
        max_wall_seconds: Some(3600),
        max_agents: Some(2),
    };
    let json = serde_json::to_string(&enforcement).unwrap();
    let restored: BudgetEnforcement = serde_json::from_str(&json).unwrap();
    assert_eq!(enforcement, restored);

    let err = serde_json::from_str::<BudgetEnforcement>(
        r#"{"max_tokens":1,"max_cost_usd":1.0,"max_wall_seconds":1,"max_agents":1,"extra":true}"#,
    )
    .unwrap_err();
    assert!(err.to_string().contains("unknown field"));
}

#[test]
fn budget_error_from_status_maps_within_budget_to_none() {
    assert_eq!(BudgetError::from_status(BudgetStatus::WithinBudget), None);
    assert_eq!(
        BudgetError::from_status(BudgetStatus::TokenBudgetExhausted {
            used: 5,
            limit: 4,
        }),
        Some(BudgetError::TokenBudgetExhausted { used: 5, limit: 4 })
    );
    assert_eq!(
        BudgetError::from_status(BudgetStatus::CostBudgetExhausted {
            used: 6.0,
            limit: 5.0,
        }),
        Some(BudgetError::CostBudgetExhausted { used: 6.0, limit: 5.0 })
    );
    assert_eq!(
        BudgetError::from_status(BudgetStatus::WallClockExhausted {
            elapsed_secs: 61,
            limit: 60,
        }),
        Some(BudgetError::WallClockExhausted {
            elapsed_secs: 61,
            limit: 60,
        })
    );
    assert_eq!(
        BudgetError::from_status(BudgetStatus::AgentLimitReached { used: 4, limit: 4 }),
        Some(BudgetError::AgentLimitReached { used: 4, limit: 4 })
    );
}

// ---------------------------------------------------------------------------
// Service wiring (CROC-022: one shared gate)
// ---------------------------------------------------------------------------

#[test]
fn service_gate_allows_within_budget_tracker() {
    let env = TestEnv::enabled();
    let mut tracker = limited_tracker();
    tracker.record_tokens(50);
    tracker.record_cost(2.0);
    tracker.record_agent_spawned().unwrap();
    assert!(env.service.assert_within_budget(&tracker).is_ok());
}

#[test]
fn service_gate_fails_closed_on_exhausted_budget() {
    let env = TestEnv::enabled();
    let mut tracker = limited_tracker();
    tracker.record_tokens(101);
    assert!(matches!(
        env.service.assert_within_budget(&tracker),
        Err(JobLifecycleError::Budget(BudgetError::TokenBudgetExhausted {
            used: 101,
            limit: 100,
        }))
    ));

    let mut cost_tracker = limited_tracker();
    cost_tracker.record_cost(5.01);
    assert!(matches!(
        env.service.assert_within_budget(&cost_tracker),
        Err(JobLifecycleError::Budget(BudgetError::CostBudgetExhausted {
            used: 5.01,
            limit: 5.0,
        }))
    ));

    let mut agent_tracker = limited_tracker();
    for _ in 0..4 {
        agent_tracker.record_agent_spawned().unwrap();
    }
    assert!(matches!(
        env.service.assert_within_budget(&agent_tracker),
        Err(JobLifecycleError::Budget(BudgetError::AgentLimitReached {
            used: 4,
            limit: 4,
        }))
    ));
}

#[test]
fn service_gate_fails_closed_when_gate_disabled() {
    let env = TestEnv::disabled();
    let tracker = unconstrained_tracker();
    assert!(matches!(
        env.service.assert_within_budget(&tracker),
        Err(JobLifecycleError::JobsCoreDisabled)
    ));
}

#[test]
fn service_gate_with_live_clock_allows_fresh_job() {
    // Sanity: a freshly started delegation with the live clock passes the
    // shared gate (no sleeps; the wall budget is generous).
    let env = TestEnv::enabled();
    let tracker = BudgetTracker::new(
        BudgetEnforcement {
            max_tokens: Some(100_000),
            max_cost_usd: Some(10.0),
            max_wall_seconds: Some(3600),
            max_agents: Some(2),
        },
        now_ms(),
    );
    assert!(env.service.assert_within_budget(&tracker).is_ok());
}
