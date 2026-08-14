//! Unit tests for the pure population policy engine (CROC-040).
//!
//! The engine is pure, so every test is a deterministic synthetic metric
//! stream: no I/O, no clock, no randomness. The six acceptance scenarios are
//! pinned first, followed by the edge conditions the check order guarantees.

use crate::croc::job_lifecycle::population_policy::{
    PopulationDecision, PopulationMetrics, PopulationPolicy,
};

/// Metrics that are clearly healthy: nothing fires on its own.
fn healthy() -> PopulationMetrics {
    PopulationMetrics {
        unique_yield: 0.5,
        saturation: 0.6,
        contention: 0.2,
        budget_remaining: 0.5,
        elapsed_fraction: 0.4,
    }
}

#[test]
fn high_saturation_stops_even_with_high_yield() {
    let policy = PopulationPolicy::default();
    let metrics = PopulationMetrics {
        saturation: 0.95,
        unique_yield: 0.9,
        ..healthy()
    };
    match policy.evaluate(&metrics, 3) {
        PopulationDecision::Stop { reason } => assert!(reason.contains("saturation")),
        other => panic!("expected Stop, got {other:?}"),
    }
}

#[test]
fn low_saturation_with_budget_remaining_widens() {
    let policy = PopulationPolicy::default();
    let metrics = PopulationMetrics {
        unique_yield: 0.8,
        saturation: 0.1,
        contention: 0.1,
        budget_remaining: 0.8,
        elapsed_fraction: 0.2,
    };
    match policy.evaluate(&metrics, 3) {
        PopulationDecision::Widen { new_width, reason } => {
            assert!(new_width > 3, "widen must grow the width, got {new_width}");
            assert!(
                new_width <= policy.max_width,
                "widen must respect max_width, got {new_width}"
            );
            assert!(!reason.is_empty());
        }
        other => panic!("expected Widen, got {other:?}"),
    }
}

#[test]
fn high_contention_narrows() {
    let policy = PopulationPolicy::default();
    let metrics = PopulationMetrics {
        contention: 0.9,
        ..healthy()
    };
    match policy.evaluate(&metrics, 4) {
        PopulationDecision::Narrow { new_width, reason } => {
            assert_eq!(new_width, 2, "width 4 must halve to 2");
            assert!(reason.contains("contention"));
        }
        other => panic!("expected Narrow, got {other:?}"),
    }
}

#[test]
fn low_unique_yield_stops() {
    let policy = PopulationPolicy::default();
    let metrics = PopulationMetrics {
        unique_yield: 0.05,
        ..healthy()
    };
    match policy.evaluate(&metrics, 3) {
        PopulationDecision::Stop { reason } => assert!(reason.contains("unique yield")),
        other => panic!("expected Stop, got {other:?}"),
    }
}

#[test]
fn budget_exhausted_stops() {
    let policy = PopulationPolicy::default();
    let metrics = PopulationMetrics {
        budget_remaining: 0.0,
        ..healthy()
    };
    match policy.evaluate(&metrics, 3) {
        PopulationDecision::Stop { reason } => assert!(reason.contains("budget")),
        other => panic!("expected Stop, got {other:?}"),
    }
}

#[test]
fn wall_clock_exhausted_stops() {
    let policy = PopulationPolicy::default();
    let metrics = PopulationMetrics {
        elapsed_fraction: 1.0,
        ..healthy()
    };
    match policy.evaluate(&metrics, 3) {
        PopulationDecision::Stop { reason } => assert!(reason.contains("wall-clock")),
        other => panic!("expected Stop, got {other:?}"),
    }
}

#[test]
fn normal_metrics_maintain() {
    let policy = PopulationPolicy::default();
    assert_eq!(
        policy.evaluate(&healthy(), 3),
        PopulationDecision::Maintain { width: 3 }
    );
}

#[test]
fn widen_respects_max_width_cap() {
    let policy = PopulationPolicy::default();
    let metrics = PopulationMetrics {
        unique_yield: 0.8,
        saturation: 0.1,
        contention: 0.1,
        budget_remaining: 0.8,
        elapsed_fraction: 0.2,
    };
    // 5 doubles to 10, still under the default cap of 9? No: capped at 9.
    match policy.evaluate(&metrics, 5) {
        PopulationDecision::Widen { new_width, .. } => assert_eq!(new_width, 9),
        other => panic!("expected Widen, got {other:?}"),
    }
    // At the cap there is no room: maintain.
    assert_eq!(
        policy.evaluate(&metrics, 9),
        PopulationDecision::Maintain { width: 9 }
    );
}

#[test]
fn narrow_never_goes_below_one() {
    let policy = PopulationPolicy::default();
    let metrics = PopulationMetrics {
        contention: 0.9,
        ..healthy()
    };
    match policy.evaluate(&metrics, 3) {
        PopulationDecision::Narrow { new_width, .. } => assert_eq!(new_width, 1),
        other => panic!("expected Narrow, got {other:?}"),
    }
}

#[test]
fn high_contention_at_width_one_maintains_not_widens() {
    let policy = PopulationPolicy::default();
    let metrics = PopulationMetrics {
        unique_yield: 0.8,
        saturation: 0.1,
        contention: 0.9,
        budget_remaining: 0.8,
        elapsed_fraction: 0.2,
    };
    assert_eq!(
        policy.evaluate(&metrics, 1),
        PopulationDecision::Maintain { width: 1 }
    );
}

#[test]
fn widen_requires_room_and_early_budget() {
    let policy = PopulationPolicy::default();
    // Saturation at the widen ceiling: not "low" anymore, so maintain.
    let metrics = PopulationMetrics {
        unique_yield: 0.8,
        saturation: 0.5,
        contention: 0.1,
        budget_remaining: 0.8,
        elapsed_fraction: 0.2,
    };
    assert_eq!(
        policy.evaluate(&metrics, 3),
        PopulationDecision::Maintain { width: 3 }
    );
    // Budget too spent to repay new workers.
    let metrics = PopulationMetrics {
        unique_yield: 0.8,
        saturation: 0.1,
        contention: 0.1,
        budget_remaining: 0.4,
        elapsed_fraction: 0.2,
    };
    assert_eq!(
        policy.evaluate(&metrics, 3),
        PopulationDecision::Maintain { width: 3 }
    );
    // Wall clock too far along.
    let metrics = PopulationMetrics {
        unique_yield: 0.8,
        saturation: 0.1,
        contention: 0.1,
        budget_remaining: 0.8,
        elapsed_fraction: 0.6,
    };
    assert_eq!(
        policy.evaluate(&metrics, 3),
        PopulationDecision::Maintain { width: 3 }
    );
}

#[test]
fn non_finite_metrics_maintain_instead_of_stopping_or_resizing() {
    let policy = PopulationPolicy::default();
    let metrics = PopulationMetrics {
        saturation: f64::NAN,
        ..healthy()
    };
    assert_eq!(
        policy.evaluate(&metrics, 3),
        PopulationDecision::Maintain { width: 3 }
    );
}

#[test]
fn zero_width_stops() {
    let policy = PopulationPolicy::default();
    match policy.evaluate(&healthy(), 0) {
        PopulationDecision::Stop { reason } => assert!(reason.contains("zero")),
        other => panic!("expected Stop, got {other:?}"),
    }
}

#[test]
fn defaults_match_the_issue_contract() {
    let policy = PopulationPolicy::default();
    assert_eq!(policy.initial_width, 3);
    assert_eq!(policy.saturation_threshold, 0.9);
    assert_eq!(policy.contention_threshold, 0.7);
    assert_eq!(policy.min_unique_yield, 0.1);
}

#[test]
fn saturation_exactly_at_threshold_is_not_a_stop() {
    let policy = PopulationPolicy::default();
    let metrics = PopulationMetrics {
        saturation: 0.9,
        ..healthy()
    };
    assert_eq!(
        policy.evaluate(&metrics, 3),
        PopulationDecision::Maintain { width: 3 }
    );
}

#[test]
fn identical_inputs_yield_identical_decisions() {
    // The engine is pure: no I/O, no clock, no randomness. Two evaluations of
    // the same vector must produce bit-identical decisions.
    let policy = PopulationPolicy::default();
    let metrics = PopulationMetrics {
        unique_yield: 0.7,
        saturation: 0.2,
        contention: 0.3,
        budget_remaining: 0.9,
        elapsed_fraction: 0.1,
    };
    assert_eq!(policy.evaluate(&metrics, 3), policy.evaluate(&metrics, 3));
}
