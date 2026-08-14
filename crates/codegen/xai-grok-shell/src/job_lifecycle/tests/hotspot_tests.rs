//! Tests for CROC-045 hotspot and architecture-health controls: the pure
//! classifier decisions (megafile, contested, high churn, proliferation,
//! clean file, custom thresholds, precedence, strongest action, stable
//! order, JSON round trip) and the service seam
//! (`evaluate_architecture_health` gated on `croc.jobs_core`).
//!
//! Everything is deterministic: `evaluate_hotspots` is a pure function.

use crate::croc::job_lifecycle::hotspot::{
    ArchitectureHealth, FileMetrics, HotspotAction, HotspotClass, HotspotThresholds,
    PROLIFERATION_MARKER_PATH, evaluate_hotspots,
};
use crate::croc::job_lifecycle::types::JobLifecycleError;

use super::TestEnv;

/// A clean file: small, one writer, a couple of changes.
fn clean_file(path: &str) -> FileMetrics {
    FileMetrics {
        path: path.to_string(),
        line_count: 120,
        change_count: 2,
        writer_count: 1,
        finding_count: 0,
    }
}

/// A file with explicit metrics (findings default to zero).
fn file(path: &str, line_count: usize, change_count: usize, writer_count: usize) -> FileMetrics {
    FileMetrics {
        path: path.to_string(),
        line_count,
        change_count,
        writer_count,
        finding_count: 0,
    }
}

fn default_thresholds() -> HotspotThresholds {
    HotspotThresholds::default()
}

// ---------------------------------------------------------------------------
// Pure classifier: clean files and class boundaries
// ---------------------------------------------------------------------------

#[test]
fn clean_file_allows() {
    let health = evaluate_hotspots(&[clean_file("src/lib.rs")], &default_thresholds());
    assert_eq!(health.policy_action, HotspotAction::Allow);
    assert!(health.hotspots.is_empty());
}

#[test]
fn empty_metrics_allow() {
    let health = evaluate_hotspots(&[], &default_thresholds());
    assert_eq!(health.policy_action, HotspotAction::Allow);
    assert!(health.hotspots.is_empty());
}

#[test]
fn megafile_over_1000_lines_pauses_new_writes() {
    // Exactly 1000 lines is not a megafile; 1001 is.
    let boundary = evaluate_hotspots(&[file("src/lib.rs", 1000, 1, 1)], &default_thresholds());
    assert_eq!(boundary.policy_action, HotspotAction::Allow);

    let health = evaluate_hotspots(&[file("src/lib.rs", 1001, 1, 1)], &default_thresholds());
    assert_eq!(health.policy_action, HotspotAction::PauseNewWrites);
    assert_eq!(health.hotspots.len(), 1);
    assert_eq!(health.hotspots[0].0, "src/lib.rs");
    assert_eq!(health.hotspots[0].1, HotspotClass::Megafile);
    assert_eq!(health.hotspots[0].2.line_count, 1001);
}

#[test]
fn contested_file_with_three_writers_warns() {
    let health = evaluate_hotspots(
        &[file("crates/api/src/lib.rs", 300, 1, 3)],
        &default_thresholds(),
    );
    assert_eq!(health.policy_action, HotspotAction::Warn);
    assert_eq!(health.hotspots.len(), 1);
    assert_eq!(health.hotspots[0].1, HotspotClass::Contested);
}

#[test]
fn high_churn_over_five_changes_requests_refactoring() {
    let health = evaluate_hotspots(
        &[file("crates/api/src/lib.rs", 300, 6, 1)],
        &default_thresholds(),
    );
    assert_eq!(health.policy_action, HotspotAction::RequestRefactoring);
    assert_eq!(health.hotspots.len(), 1);
    assert_eq!(health.hotspots[0].1, HotspotClass::HighChurn);
}

#[test]
fn proliferation_over_ten_files_warns() {
    // Exactly 10 clean files is not proliferation; 11 is.
    let ten: Vec<FileMetrics> = (0..10).map(|i| clean_file(&format!("src/m{i:02}.rs"))).collect();
    let boundary = evaluate_hotspots(&ten, &default_thresholds());
    assert_eq!(boundary.policy_action, HotspotAction::Allow);
    assert!(boundary.hotspots.is_empty());

    let eleven: Vec<FileMetrics> = (0..11).map(|i| clean_file(&format!("src/m{i:02}.rs"))).collect();
    let health = evaluate_hotspots(&eleven, &default_thresholds());
    assert_eq!(health.policy_action, HotspotAction::Warn);
    assert_eq!(health.hotspots.len(), 1);
    assert_eq!(health.hotspots[0].0, PROLIFERATION_MARKER_PATH);
    assert_eq!(health.hotspots[0].1, HotspotClass::Proliferating);
}

#[test]
fn custom_thresholds_are_respected() {
    // The custom megafile cut is 50 lines, so every non-megafile fixture
    // stays below it (small files) — otherwise the megafile rule would
    // fire first and mask the threshold under test.
    let thresholds = HotspotThresholds {
        megafile_lines: 50,
        contested_min_writers: 4,
        high_churn_min_changes: 10,
        proliferation_new_files: 3,
    };
    let small_file = |path: &str| file(path, 30, 1, 1);

    // Megafile cut moves: 60 lines is a megafile, 40 is not.
    let megafile = evaluate_hotspots(&[file("src/big.rs", 60, 1, 1)], &thresholds);
    assert_eq!(megafile.policy_action, HotspotAction::PauseNewWrites);
    let small = evaluate_hotspots(&[file("src/big.rs", 40, 1, 1)], &thresholds);
    assert_eq!(small.policy_action, HotspotAction::Allow);

    // Three writers no longer contested under a min of 4.
    let writers = evaluate_hotspots(&[file("src/team.rs", 30, 1, 3)], &thresholds);
    assert_eq!(writers.policy_action, HotspotAction::Allow);

    // Six changes no longer churn under a min of 10.
    let churn = evaluate_hotspots(&[file("src/rewrite.rs", 30, 6, 1)], &thresholds);
    assert_eq!(churn.policy_action, HotspotAction::Allow);

    // Four files proliferate under a limit of 3; three do not.
    let four: Vec<FileMetrics> = (0..4).map(|i| small_file(&format!("src/n{i}.rs"))).collect();
    let proliferating = evaluate_hotspots(&four, &thresholds);
    assert_eq!(proliferating.policy_action, HotspotAction::Warn);
    assert_eq!(proliferating.hotspots[0].1, HotspotClass::Proliferating);
    let three = evaluate_hotspots(&four[..3], &thresholds);
    assert_eq!(three.policy_action, HotspotAction::Allow);
}

#[test]
fn defaults_are_the_documented_values() {
    let thresholds = HotspotThresholds::default();
    assert_eq!(thresholds.megafile_lines, 1000);
    assert_eq!(thresholds.contested_min_writers, 2);
    assert_eq!(thresholds.high_churn_min_changes, 5);
    assert_eq!(thresholds.proliferation_new_files, 10);
}

// ---------------------------------------------------------------------------
// Pure classifier: precedence, strongest action, stable order
// ---------------------------------------------------------------------------

#[test]
fn megafile_beats_contested_and_high_churn() {
    // A 1001-line file with 3 writers and 6 changes is a single Megafile
    // entry (strongest class wins) driving PauseNewWrites.
    let health = evaluate_hotspots(
        &[file("src/lib.rs", 1001, 6, 3)],
        &default_thresholds(),
    );
    assert_eq!(health.policy_action, HotspotAction::PauseNewWrites);
    assert_eq!(health.hotspots.len(), 1);
    assert_eq!(health.hotspots[0].1, HotspotClass::Megafile);
}

#[test]
fn high_churn_beats_contested() {
    // 6 changes and 3 writers: HighChurn (RequestRefactoring) wins.
    let health = evaluate_hotspots(
        &[file("crates/api/src/lib.rs", 300, 6, 3)],
        &default_thresholds(),
    );
    assert_eq!(health.policy_action, HotspotAction::RequestRefactoring);
    assert_eq!(health.hotspots.len(), 1);
    assert_eq!(health.hotspots[0].1, HotspotClass::HighChurn);
}

#[test]
fn strongest_action_wins_across_files() {
    // One megafile among healthy files still pauses new writes.
    let metrics = vec![
        clean_file("src/ok.rs"),
        file("src/huge.rs", 2000, 1, 1),
        clean_file("src/also_ok.rs"),
    ];
    let health = evaluate_hotspots(&metrics, &default_thresholds());
    assert_eq!(health.policy_action, HotspotAction::PauseNewWrites);
    assert_eq!(health.hotspots.len(), 1);
}

#[test]
fn hotspots_are_sorted_by_path_regardless_of_input_order() {
    let metrics = vec![
        file("zebra.rs", 1001, 1, 1),
        file("alpha.rs", 1001, 1, 1),
        file("mike.rs", 1001, 1, 1),
    ];
    let health = evaluate_hotspots(&metrics, &default_thresholds());
    let paths: Vec<&str> = health.hotspots.iter().map(|entry| entry.0.as_str()).collect();
    assert_eq!(paths, vec!["alpha.rs", "mike.rs", "zebra.rs"]);
    assert_eq!(health.policy_action, HotspotAction::PauseNewWrites);
}

#[test]
fn proliferation_entry_is_appended_after_file_entries() {
    // 11 files where one is also a megafile: the megafile entry comes
    // first (sorted paths), the proliferation summary last, and the
    // strongest action (PauseNewWrites) wins.
    let mut metrics: Vec<FileMetrics> = (0..10)
        .map(|i| clean_file(&format!("src/m{i:02}.rs")))
        .collect();
    metrics.push(file("src/huge.rs", 1001, 1, 1));
    let health = evaluate_hotspots(&metrics, &default_thresholds());
    assert_eq!(health.hotspots.len(), 2);
    assert_eq!(health.hotspots[0].0, "src/huge.rs");
    assert_eq!(health.hotspots[0].1, HotspotClass::Megafile);
    assert_eq!(health.hotspots[1].0, PROLIFERATION_MARKER_PATH);
    assert_eq!(health.hotspots[1].1, HotspotClass::Proliferating);
    assert_eq!(health.policy_action, HotspotAction::PauseNewWrites);
}

// ---------------------------------------------------------------------------
// Serde surface
// ---------------------------------------------------------------------------

#[test]
fn architecture_health_round_trips_through_json() {
    let health = evaluate_hotspots(
        &[file("src/lib.rs", 1001, 1, 1)],
        &default_thresholds(),
    );
    let json = serde_json::to_string(&health).unwrap();
    let restored: ArchitectureHealth = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, health);
}

#[test]
fn thresholds_round_trip_through_json() {
    let json = serde_json::to_string(&default_thresholds()).unwrap();
    let restored: HotspotThresholds = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, default_thresholds());
}

#[test]
fn unknown_fields_are_rejected() {
    let mut json = serde_json::to_string(&evaluate_hotspots(
        &[clean_file("src/lib.rs")],
        &default_thresholds(),
    ))
    .unwrap();
    json.insert_str(json.len() - 1, r#","bogus":true"#);
    assert!(serde_json::from_str::<ArchitectureHealth>(&json).is_err());
}

// ---------------------------------------------------------------------------
// Service seam
// ---------------------------------------------------------------------------

#[test]
fn service_seam_returns_health_when_gate_enabled() {
    let env = TestEnv::enabled();
    let health = env
        .service
        .evaluate_architecture_health(&[clean_file("src/lib.rs")], &default_thresholds())
        .unwrap();
    assert_eq!(health.policy_action, HotspotAction::Allow);
    assert!(health.hotspots.is_empty());

    let health = env
        .service
        .evaluate_architecture_health(&[file("src/lib.rs", 1001, 1, 1)], &default_thresholds())
        .unwrap();
    assert_eq!(health.policy_action, HotspotAction::PauseNewWrites);
}

#[test]
fn service_seam_fails_closed_when_gate_disabled() {
    let env = TestEnv::disabled();
    let error = env
        .service
        .evaluate_architecture_health(&[clean_file("src/lib.rs")], &default_thresholds())
        .unwrap_err();
    assert!(matches!(error, JobLifecycleError::JobsCoreDisabled));
}
