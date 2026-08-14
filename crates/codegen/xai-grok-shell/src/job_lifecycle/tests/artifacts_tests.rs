//! Tests for the artifact store, artifact schemas, and the steer log.

use crate::croc::job_lifecycle::artifacts::{
    Approval, ArtifactError, ArtifactKind, ArtifactStore, DiffArtifact, Finding, IntentArtifact,
    SteerRecord, TestEvidence, read_steer_records, steer_log_append,
};
use crate::croc::job_lifecycle::findings::{
    FindingAction, FindingCategory, FindingSeverity, FindingStatus,
};
use crate::croc::job_lifecycle::types::now_ms;
use xai_grok_config::croc_job_store::{Actor, ActorKind};

fn actor() -> Actor {
    Actor {
        kind: ActorKind::Coordinator,
        id: "artifacts-test".to_string(),
    }
}

#[test]
fn artifact_kind_parse_accepts_names_and_file_names() {
    for kind in ArtifactKind::ALL {
        assert_eq!(ArtifactKind::parse(kind.file_name()).unwrap(), kind);
        let name = kind
            .file_name()
            .strip_suffix(".json")
            .or_else(|| kind.file_name().strip_suffix(".patch"))
            .or_else(|| kind.file_name().strip_suffix(".md"))
            .unwrap();
        assert_eq!(ArtifactKind::parse(name).unwrap(), kind);
    }
    assert!(matches!(
        ArtifactKind::parse("notes.txt"),
        Err(ArtifactError::UnknownKind(_))
    ));
}

#[test]
fn artifact_store_write_read_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let store = ArtifactStore::new(dir.path().to_path_buf());
    store
        .write(ArtifactKind::Diff, "diff --git a/x b/x\n")
        .unwrap();
    assert_eq!(
        store.read(ArtifactKind::Diff).unwrap().unwrap(),
        "diff --git a/x b/x\n"
    );
    assert!(store.read(ArtifactKind::Approval).unwrap().is_none());
}

#[test]
fn artifact_store_write_json_read_json_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let store = ArtifactStore::new(dir.path().to_path_buf());
    let approval = Approval {
        approver: "reviewer".to_string(),
        at_ms: now_ms(),
        decision: "approved".to_string(),
        comments: "".to_string(),
    };
    store.write_json(ArtifactKind::Approval, &approval).unwrap();
    let stored: Approval = store.read_json(ArtifactKind::Approval).unwrap().unwrap();
    assert_eq!(stored, approval);
}

#[test]
fn artifact_store_overwrite_is_last_wins_and_leaves_no_tmp_files() {
    let dir = tempfile::tempdir().unwrap();
    let store = ArtifactStore::new(dir.path().to_path_buf());
    store.write(ArtifactKind::Finding, "first").unwrap();
    store.write(ArtifactKind::Finding, "second").unwrap();
    assert_eq!(
        store.read(ArtifactKind::Finding).unwrap().unwrap(),
        "second"
    );
    let leftovers: Vec<_> = std::fs::read_dir(store.artifacts_dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(leftovers, vec!["finding.json".to_string()]);
}

#[test]
fn artifact_store_list_lists_known_kinds_and_ignores_unknown() {
    let dir = tempfile::tempdir().unwrap();
    let store = ArtifactStore::new(dir.path().to_path_buf());
    store.write(ArtifactKind::Intent, "{}").unwrap();
    store
        .write(ArtifactKind::ShipReport, "# Ship Report\n")
        .unwrap();
    // Unknown files are preserved but not listed.
    std::fs::create_dir_all(store.artifacts_dir()).unwrap();
    std::fs::write(store.artifacts_dir().join("notes.txt"), "future").unwrap();

    let list = store.list().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].file_name, "intent.json");
    assert_eq!(list[1].file_name, "ship_report.md");
    assert!(list.iter().all(|summary| summary.bytes > 0));
}

#[cfg(unix)]
#[test]
fn artifact_store_rejects_symlinked_directory() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("real-artifacts");
    std::fs::create_dir_all(&real).unwrap();
    let store = ArtifactStore::new(dir.path().to_path_buf());
    let link = store.artifacts_dir();
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let error = store.write(ArtifactKind::Intent, "{}").unwrap_err();
    assert!(
        matches!(error, ArtifactError::Symlink { .. }),
        "unexpected: {error:?}"
    );
}

#[test]
fn steer_log_appends_sequences_and_reads_back() {
    let dir = tempfile::tempdir().unwrap();
    let job_dir = dir.path().join("jobs").join("job-1");
    std::fs::create_dir_all(&job_dir).unwrap();

    let first = steer_log_append(&job_dir, &actor(), "retry").unwrap();
    assert_eq!(first.sequence, 1);
    assert_eq!(first.instruction, "retry");
    assert_eq!(first.actor.id, "artifacts-test");
    let second = steer_log_append(&job_dir, &actor(), "then verify").unwrap();
    assert_eq!(second.sequence, 2);

    let records = read_steer_records(&job_dir).unwrap();
    assert_eq!(records.len(), 2);
    assert_eq!(records[0].sequence, 1);
    assert_eq!(records[1].sequence, 2);
    assert_eq!(records[1].instruction, "then verify");
    assert!(records[1].steered_at_ms > 0);
}

#[test]
fn steer_log_rejects_empty_instruction_and_absent_dir_read_is_empty() {
    let dir = tempfile::tempdir().unwrap();
    let job_dir = dir.path().join("jobs").join("job-2");
    let error = steer_log_append(&job_dir, &actor(), "   ").unwrap_err();
    assert!(matches!(error, ArtifactError::Invalid(_)));
    assert!(read_steer_records(&job_dir).unwrap().is_empty());
}

#[test]
fn steer_record_round_trips_through_json() {
    let record = SteerRecord {
        sequence: 7,
        steered_at_ms: 1234,
        actor: actor(),
        instruction: "run the fixture".to_string(),
    };
    let json = serde_json::to_string(&record).unwrap();
    let back: SteerRecord = serde_json::from_str(&json).unwrap();
    assert_eq!(back, record);
}

#[test]
fn intent_artifact_validation_rejects_empty_fields() {
    let valid = IntentArtifact {
        objective: "ship".to_string(),
        acceptance_criteria: vec!["tests pass".to_string()],
        constraints: vec![],
        explicit_exclusions: vec![],
        decisions: vec![],
        open_questions: vec![],
    };
    valid.validate().unwrap();
    let mut empty_objective = valid.clone();
    empty_objective.objective = "  ".to_string();
    assert!(empty_objective.validate().is_err());
    let mut no_criteria = valid;
    no_criteria.acceptance_criteria = vec![];
    assert!(no_criteria.validate().is_err());
}

#[test]
fn test_evidence_validation_enforces_counts_and_passed_consistency() {
    let valid = TestEvidence {
        command: "cargo test".to_string(),
        passed: true,
        total_tests: 3,
        passed_tests: 3,
        failed_tests: 0,
        ignored_tests: 0,
        raw_output: "ok".to_string(),
    };
    valid.validate().unwrap();

    let mut miscount = valid.clone();
    miscount.total_tests = 4;
    assert!(miscount.validate().is_err());

    let mut inconsistent = valid.clone();
    inconsistent.passed = true;
    inconsistent.failed_tests = 1;
    assert!(inconsistent.validate().is_err());

    let mut false_fail = valid;
    false_fail.passed = false;
    assert!(false_fail.validate().is_err());
}

#[test]
fn finding_and_diff_artifacts_round_trip() {
    // CROC-034 typed finding: an auto-fix finding with a declared repair
    // scope round-trips through JSON unchanged.
    let finding = Finding {
        id: "f-1".to_string(),
        severity: FindingSeverity::Medium,
        action: FindingAction::AutoFix,
        category: FindingCategory::TestCoverage,
        description: "flaky assertion".to_string(),
        evidence: "crates/api/tests/unit.rs:12".to_string(),
        affected_location: Some("crates/api/tests/unit.rs:12".to_string()),
        violated_criterion: Some("verification passes deterministically".to_string()),
        permitted_repair_scope: vec!["crates/api/tests/unit.rs".to_string()],
        status: FindingStatus::Open,
    };
    finding.validate().unwrap();
    let json = serde_json::to_string(&finding).unwrap();
    assert_eq!(serde_json::from_str::<Finding>(&json).unwrap(), finding);

    let diff = DiffArtifact {
        git_patch: "".to_string(),
        changed_files: vec!["a.rs".to_string()],
        additions: 1,
        deletions: 0,
    };
    let json = serde_json::to_string(&diff).unwrap();
    assert_eq!(serde_json::from_str::<DiffArtifact>(&json).unwrap(), diff);
}
