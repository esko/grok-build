//! Tests for CROC-061 neutral integration and writer admission control:
//! the deterministic `Integrator::evaluate` decisions — compatible edits
//! proceed, active hotspots pause (and high churn decomposes), writer
//! capacity pauses, semantic/textual/structural conflicts reject with the
//! evidence packet, an evidence gap rejects, and a clean run proceeds.
//!
//! Hotspot fixtures are built through the CROC-045 `evaluate_hotspots`
//! classifier so the tests also pin the integrator's consumption of a real
//! `ArchitectureHealth` report. Everything is deterministic; no I/O.

use crate::croc::job_lifecycle::hotspot::{
    ArchitectureHealth, FileMetrics, HotspotThresholds, PROLIFERATION_MARKER_PATH,
    evaluate_hotspots,
};
use crate::croc::job_lifecycle::integrator::{
    ConflictEvidence, ConflictType, Integrator, IntegrationDecision,
};

/// A clean health report: no hotspots, `Allow`.
fn allow_health() -> ArchitectureHealth {
    ArchitectureHealth {
        hotspots: Vec::new(),
        policy_action: crate::croc::job_lifecycle::hotspot::HotspotAction::Allow,
    }
}

/// A small, single-writer, low-churn file that classifies as healthy.
fn clean_file(path: &str) -> FileMetrics {
    FileMetrics {
        path: path.to_string(),
        line_count: 120,
        change_count: 1,
        writer_count: 1,
        finding_count: 0,
    }
}

/// A fully evidenced conflict packet: both sides carry change summaries.
fn evidence(path: &str, conflict_type: ConflictType) -> ConflictEvidence {
    ConflictEvidence {
        path: path.to_string(),
        base_sha: "base-abc123".to_string(),
        our_changes: vec!["-/+:10 guard is empty".to_string()],
        their_changes: vec!["-/+:12 early return added".to_string()],
        conflict_type,
    }
}

/// A one-sided packet: the concurrent side carries no changes (an evidence
/// gap the integrator must not guess).
fn gapped_evidence(path: &str, conflict_type: ConflictType) -> ConflictEvidence {
    ConflictEvidence {
        path: path.to_string(),
        base_sha: "base-abc123".to_string(),
        our_changes: vec!["-/+:10 guard is empty".to_string()],
        their_changes: Vec::new(),
        conflict_type,
    }
}

/// The default fail-closed integrator (hotspots pause, evidence required,
/// one writer at a time).
fn default_integrator() -> Integrator {
    Integrator::default()
}

// ---------------------------------------------------------------------------
// Required fixtures: compatible edits, semantic conflicts, human branch
// changes (backlog acceptance: "Fixtures cover compatible edits, semantic
// conflicts, and human branch changes").
// ---------------------------------------------------------------------------

#[test]
fn compatible_edits_proceed() {
    let conflicts = vec![
        evidence("src/lib.rs", ConflictType::Compatible),
        evidence("src/pricing.rs", ConflictType::Compatible),
    ];
    let decision = default_integrator().evaluate(&allow_health(), &conflicts, 0);
    assert_eq!(decision, IntegrationDecision::Proceed);
}

#[test]
fn semantic_conflict_rejects() {
    let conflict = evidence("src/pricing.rs", ConflictType::Semantic);
    let decision = default_integrator().evaluate(&allow_health(), &[conflict.clone()], 0);
    assert_eq!(
        decision,
        IntegrationDecision::Reject {
            evidence: conflict
        }
    );
}

#[test]
fn textual_conflict_rejects() {
    let conflict = evidence("src/types.rs", ConflictType::Textual);
    let decision = default_integrator().evaluate(&allow_health(), &[conflict.clone()], 0);
    assert_eq!(
        decision,
        IntegrationDecision::Reject {
            evidence: conflict
        }
    );
}

#[test]
fn structural_human_branch_change_rejects() {
    // A human branch change moved the file; the leaf worker's edits to the
    // old path cannot be integrated without review.
    let conflict = evidence("src/inventory.rs", ConflictType::Structural);
    let decision = default_integrator().evaluate(&allow_health(), &[conflict.clone()], 0);
    assert_eq!(
        decision,
        IntegrationDecision::Reject {
            evidence: conflict
        }
    );
}

// ---------------------------------------------------------------------------
// Required fixtures: hotspots and capacity stop new writers.
// ---------------------------------------------------------------------------

#[test]
fn no_conflicts_no_hotspots_proceeds() {
    let decision = default_integrator().evaluate(&allow_health(), &[], 0);
    assert_eq!(decision, IntegrationDecision::Proceed);
}

#[test]
fn hotspot_active_pauses() {
    // A megafile drives `PauseNewWrites` (CROC-045); the integrator pauses
    // and names the megafile path.
    let health = evaluate_hotspots(
        &[FileMetrics {
            path: "src/lib.rs".to_string(),
            line_count: 2001,
            change_count: 1,
            writer_count: 1,
            finding_count: 0,
        }],
        &HotspotThresholds::default(),
    );
    let decision = default_integrator().evaluate(&health, &[], 0);
    match decision {
        IntegrationDecision::Pause {
            reason,
            hotspot_paths,
        } => {
            assert!(!reason.is_empty());
            assert_eq!(hotspot_paths, vec!["src/lib.rs".to_string()]);
        }
        other => panic!("expected Pause for an active megafile hotspot, got {other:?}"),
    }
}

#[test]
fn contested_hotspot_pauses_naming_each_writer_path() {
    // Two files written by two agents each: `Contested` drives `Warn`
    // (CROC-045), which still pauses new writers here, naming every
    // contested path in sorted order.
    let health = evaluate_hotspots(
        &[
            FileMetrics {
                path: "b.rs".to_string(),
                line_count: 100,
                change_count: 2,
                writer_count: 2,
                finding_count: 0,
            },
            FileMetrics {
                path: "a.rs".to_string(),
                line_count: 100,
                change_count: 2,
                writer_count: 2,
                finding_count: 0,
            },
        ],
        &HotspotThresholds::default(),
    );
    let decision = default_integrator().evaluate(&health, &[], 0);
    match decision {
        IntegrationDecision::Pause {
            reason,
            hotspot_paths,
        } => {
            assert!(!reason.is_empty());
            assert_eq!(hotspot_paths, vec!["a.rs".to_string(), "b.rs".to_string()]);
        }
        other => panic!("expected Pause for contested files, got {other:?}"),
    }
}

#[test]
fn proliferating_hotspot_pauses_with_file_set_marker() {
    // More than the default 10 files: `Proliferating` drives `Warn`; the
    // pause names the set-level marker so the caller knows the whole file
    // set is gated, not one path.
    let metrics: Vec<FileMetrics> = (0..11)
        .map(|index| clean_file(&format!("file-{index:02}.rs")))
        .collect();
    let health = evaluate_hotspots(&metrics, &HotspotThresholds::default());
    let decision = default_integrator().evaluate(&health, &[], 0);
    match decision {
        IntegrationDecision::Pause {
            reason,
            hotspot_paths,
        } => {
            assert!(!reason.is_empty());
            assert_eq!(hotspot_paths, vec![PROLIFERATION_MARKER_PATH.to_string()]);
        }
        other => panic!("expected Pause for a proliferating file set, got {other:?}"),
    }
}

#[test]
fn high_churn_hotspot_decomposes() {
    // `HighChurn` drives `RequestRefactoring` (CROC-045): the integrator
    // asks for decomposition instead of another rewrite.
    let health = evaluate_hotspots(
        &[FileMetrics {
            path: "src/lib.rs".to_string(),
            line_count: 120,
            change_count: 5,
            writer_count: 1,
            finding_count: 0,
        }],
        &HotspotThresholds::default(),
    );
    let decision = default_integrator().evaluate(&health, &[], 0);
    match decision {
        IntegrationDecision::Decompose { reason } => assert!(!reason.is_empty()),
        other => panic!("expected Decompose for a high-churn file, got {other:?}"),
    }
}

#[test]
fn writer_capacity_full_pauses() {
    // Admission at the ceiling is refused: 2 of 2 writers active pauses.
    let integrator = Integrator::new(2);
    let decision = integrator.evaluate(&allow_health(), &[], 2);
    match decision {
        IntegrationDecision::Pause {
            reason,
            hotspot_paths,
        } => {
            assert!(reason.contains("writer capacity"), "reason: {reason}");
            assert!(hotspot_paths.is_empty());
        }
        other => panic!("expected Pause for full writer capacity, got {other:?}"),
    }
}

#[test]
fn capacity_boundary_proceeds_below_ceiling() {
    let integrator = Integrator::new(2);
    let decision = integrator.evaluate(&allow_health(), &[], 1);
    assert_eq!(decision, IntegrationDecision::Proceed);
}

#[test]
fn hotspot_precedes_capacity_in_the_reason() {
    // Both blockers present: the hotspot policy names the files, capacity
    // only reasons about counts — the policy reason is surfaced (DEC-7).
    let health = evaluate_hotspots(
        &[FileMetrics {
            path: "src/lib.rs".to_string(),
            line_count: 2001,
            change_count: 1,
            writer_count: 1,
            finding_count: 0,
        }],
        &HotspotThresholds::default(),
    );
    let decision = default_integrator().evaluate(&health, &[], 1);
    match decision {
        IntegrationDecision::Pause { reason, .. } => {
            assert!(reason.contains("hotspot"), "reason: {reason}");
        }
        other => panic!("expected hotspot Pause, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Evidence requirements and policy toggles.
// ---------------------------------------------------------------------------

#[test]
fn evidence_gap_rejects_when_evidence_required() {
    // A `Compatible` claim with no concurrent-side evidence cannot be
    // proven safe: it rejects toward human review (DEC-3).
    let conflict = gapped_evidence("src/lib.rs", ConflictType::Compatible);
    let decision = default_integrator().evaluate(&allow_health(), &[conflict.clone()], 0);
    assert_eq!(
        decision,
        IntegrationDecision::Reject { evidence: conflict }
    );
}

#[test]
fn evidence_gap_proceeds_when_evidence_not_required() {
    // Future relaxation path: with `require_evidence` off, a fully typed
    // `Compatible` claim passes even without change summaries.
    let integrator = Integrator {
        require_evidence: false,
        ..Integrator::default()
    };
    let conflict = gapped_evidence("src/lib.rs", ConflictType::Compatible);
    let decision = integrator.evaluate(&allow_health(), &[conflict], 0);
    assert_eq!(decision, IntegrationDecision::Proceed);
}

#[test]
fn pause_on_hotspots_disabled_makes_hotspots_advisory() {
    let integrator = Integrator {
        pause_on_hotspots: false,
        ..Integrator::default()
    };
    let health = evaluate_hotspots(
        &[FileMetrics {
            path: "src/lib.rs".to_string(),
            line_count: 2001,
            change_count: 1,
            writer_count: 1,
            finding_count: 0,
        }],
        &HotspotThresholds::default(),
    );
    // A megafile exists but hotspot pausing is disabled: only conflicts
    // and capacity can block.
    let decision = integrator.evaluate(&health, &[], 0);
    assert_eq!(decision, IntegrationDecision::Proceed);
}

#[test]
fn conflicts_reject_before_any_pause() {
    // A semantic conflict while a megafile hotspot is active and capacity
    // is full: the evidence still goes to review — `Reject` is the
    // strongest, most consequential decision (DEC-7).
    let health = evaluate_hotspots(
        &[FileMetrics {
            path: "src/lib.rs".to_string(),
            line_count: 2001,
            change_count: 1,
            writer_count: 1,
            finding_count: 0,
        }],
        &HotspotThresholds::default(),
    );
    let conflict = evidence("src/pricing.rs", ConflictType::Semantic);
    let decision = default_integrator().evaluate(&health, &[conflict.clone()], 1);
    assert_eq!(
        decision,
        IntegrationDecision::Reject { evidence: conflict }
    );
}

#[test]
fn first_blocking_conflict_wins_by_sorted_path() {
    // Input order is irrelevant: the textual conflict at `a.rs` is
    // reported (sorted path), not the semantic one at `b.rs`.
    let conflicts = vec![
        evidence("b.rs", ConflictType::Semantic),
        evidence("a.rs", ConflictType::Textual),
    ];
    let decision = default_integrator().evaluate(&allow_health(), &conflicts, 0);
    match decision {
        IntegrationDecision::Reject { evidence } => assert_eq!(evidence.path, "a.rs"),
        other => panic!("expected Reject with the first conflict by path, got {other:?}"),
    }
}

// ---------------------------------------------------------------------------
// Schema conventions.
// ---------------------------------------------------------------------------

#[test]
fn conflict_evidence_round_trips_through_json() {
    let packet = evidence("src/lib.rs", ConflictType::Semantic);
    let json = serde_json::to_string(&packet).unwrap();
    let back: ConflictEvidence = serde_json::from_str(&json).unwrap();
    assert_eq!(back, packet);
}

#[test]
fn integration_decision_round_trips_through_json() {
    let decisions = vec![
        IntegrationDecision::Proceed,
        IntegrationDecision::Pause {
            reason: "hotspot policy pauses new writes: megafile present".to_string(),
            hotspot_paths: vec!["src/lib.rs".to_string()],
        },
        IntegrationDecision::Decompose {
            reason: "hotspot policy requests decomposition: high-churn file".to_string(),
        },
        IntegrationDecision::Reject {
            evidence: evidence("src/lib.rs", ConflictType::Structural),
        },
    ];
    for decision in decisions {
        let json = serde_json::to_string(&decision).unwrap();
        let back: IntegrationDecision = serde_json::from_str(&json).unwrap();
        assert_eq!(back, decision);
    }
}

#[test]
fn unknown_fields_are_rejected() {
    let packet = evidence("src/lib.rs", ConflictType::Compatible);
    let mut value: serde_json::Value = serde_json::to_value(&packet).unwrap();
    value["sneaky"] = serde_json::json!(true);
    let injected = serde_json::to_string(&value).unwrap();
    assert!(serde_json::from_str::<ConflictEvidence>(&injected).is_err());
}
