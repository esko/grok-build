//! CROC-082 tests: migration registry validation, inspect, apply, backups,
//! rollback markers, integrity verification, and the `croc migrate` CLI
//! stubs. Every test roots its data directory in a `tempfile` temp dir and
//! drives the machinery with synthetic registries (the built-in registry is
//! empty at this slice).

use std::path::Path;
use std::time::Duration;

use serde_json::json;
use xai_grok_config::croc_job_store::{
    Actor, ActorKind, CrocJobPaths, JobEventType, JobId, JobState, JobStore,
};

use crate::croc::job_lifecycle::cli_commands::{
    CliCommandResult, CrocMigrateSubcommand, handle_migrate_subcommand_with,
};
use crate::croc::job_lifecycle::migration::{
    INITIAL_SCHEMA_VERSION, IntegrityIssueKind, MIGRATION_LOCK_REL, Migration, MigrationContext,
    MigrationError, MigrationRecord, MigrationSettings, SCHEMA_MARKER_FILE, SchemaMarker,
    apply_migrations, apply_migrations_with, current_schema_version, inspect_migrations,
    registry_target_version, validate_migration_registry, verify_integrity,
};
use crate::croc::job_lifecycle::types::now_ms;

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

fn actor(id: &str) -> Actor {
    Actor {
        kind: ActorKind::Coordinator,
        id: id.to_string(),
    }
}

fn store_in(dir: &Path) -> JobStore {
    JobStore::new(CrocJobPaths::new(dir.to_path_buf()))
}

/// Seeds a created-then-started job through the real store.
fn seed_job(dir: &Path) -> JobId {
    let store = store_in(dir);
    let (job_id, _created) = store.create(&actor("croc"), "create:1").unwrap();
    store
        .append(
            &job_id,
            JobEventType::JobStarted,
            &actor("croc"),
            "start:1",
            1,
            serde_json::Map::new(),
        )
        .unwrap();
    job_id
}

fn write_marker(dir: &Path, version: u32) {
    let marker = SchemaMarker {
        schema_version: version,
        updated_at_ms: now_ms(),
    };
    let path = dir.join(SCHEMA_MARKER_FILE);
    std::fs::write(&path, serde_json::to_string_pretty(&marker).unwrap() + "\n").unwrap();
}

/// Synthetic migration: writes `<data_dir>/migrated-by-<version>` to prove
/// the transformation ran.
fn apply_writes_evidence(ctx: &MigrationContext<'_>) -> Result<(), MigrationError> {
    let evidence = ctx
        .data
        .data_dir()
        .join(format!("migrated-by-{}", ctx.to_version));
    std::fs::write(&evidence, format!("to {}\n", ctx.to_version)).map_err(|source| {
        MigrationError::Io {
            path: evidence,
            source,
        }
    })
}

/// Synthetic migration that fails on its first attempt and succeeds on
/// retries (counted via a side file), for the crash/retry-safety test.
fn apply_writes_evidence_failing_once(ctx: &MigrationContext<'_>) -> Result<(), MigrationError> {
    let counter = ctx.data.data_dir().join("v2-attempts");
    let attempts = std::fs::read_to_string(&counter)
        .ok()
        .and_then(|text| text.trim().parse::<u32>().ok())
        .unwrap_or(0);
    std::fs::write(&counter, (attempts + 1).to_string()).map_err(|source| MigrationError::Io {
        path: counter,
        source,
    })?;
    if attempts == 0 {
        return Err(MigrationError::ApplyFailed {
            version: ctx.to_version,
            name: "v2-failing-once".to_string(),
            error: "first attempt fails by design".to_string(),
        });
    }
    apply_writes_evidence(ctx)
}

fn registry_v2() -> [Migration; 1] {
    [Migration {
        version: 2,
        name: "v2-evidence",
        summary: "write migration evidence",
        apply: apply_writes_evidence,
    }]
}

fn registry_failing_once() -> [Migration; 1] {
    [Migration {
        version: 2,
        name: "v2-failing-once",
        summary: "fail once then succeed",
        apply: apply_writes_evidence_failing_once,
    }]
}

// ---------------------------------------------------------------------------
// Registry validation
// ---------------------------------------------------------------------------

#[test]
fn registry_validation_rejects_gaps_duplicates_and_below_initial() {
    assert!(validate_migration_registry(&[]).is_ok());
    assert_eq!(registry_target_version(&[]), INITIAL_SCHEMA_VERSION);
    assert_eq!(registry_target_version(&registry_v2()), 2);

    // The first migration must be version 2 (INITIAL + 1): a gap means an
    // operator skipped a step and can never roll back through it.
    let gap = [Migration {
        version: 3,
        name: "gap",
        summary: "",
        apply: apply_writes_evidence,
    }];
    let error = validate_migration_registry(&gap).unwrap_err();
    assert!(
        matches!(
            error,
            MigrationError::NonSequentialMigrations {
                expected: 2,
                previous: 1,
                found: 3
            }
        ),
        "{error}"
    );

    // Duplicates / non-increasing versions are the same hazard.
    let v2 = registry_v2();
    let duplicate = [v2[0], v2[0]];
    let error = validate_migration_registry(&duplicate).unwrap_err();
    assert!(
        matches!(
            error,
            MigrationError::NonSequentialMigrations {
                expected: 3,
                previous: 2,
                found: 2
            }
        ),
        "{error}"
    );
}

// ---------------------------------------------------------------------------
// Inspect
// ---------------------------------------------------------------------------

#[test]
fn inspect_on_fresh_data_dir_reports_version_1_and_a_clean_integrity_report() {
    let dir = tempfile::tempdir().unwrap();
    let data = CrocJobPaths::new(dir.path().to_path_buf());
    let plan = inspect_migrations(&data, &registry_v2()).unwrap();
    // A fresh data directory is at the initial version and clean; it is
    // behind the registry, so the v2 migration is pending.
    assert_eq!(plan.current_version, INITIAL_SCHEMA_VERSION);
    assert_eq!(plan.target_version, 2);
    assert!(plan.marker.is_none());
    assert_eq!(plan.pending.len(), 1);
    assert!(plan.backup_required);
    assert!(plan.integrity.ok);
    assert_eq!(plan.integrity.jobs_checked, 0);
}

#[test]
fn inspect_lists_pending_migration_when_marker_is_behind() {
    let dir = tempfile::tempdir().unwrap();
    write_marker(dir.path(), 1);
    let data = CrocJobPaths::new(dir.path().to_path_buf());
    let plan = inspect_migrations(&data, &registry_v2()).unwrap();
    assert_eq!(plan.current_version, 1);
    assert_eq!(plan.target_version, 2);
    assert_eq!(plan.marker.as_ref().unwrap().schema_version, 1);
    assert_eq!(plan.pending.len(), 1);
    let pending = &plan.pending[0];
    assert_eq!(pending.from_version, 1);
    assert_eq!(pending.to_version, 2);
    assert_eq!(pending.name, "v2-evidence");
    assert!(plan.backup_required);
}

// ---------------------------------------------------------------------------
// Apply: backup, rollback markers, idempotency, crash/retry safety
// ---------------------------------------------------------------------------

#[test]
fn apply_runs_migration_with_backup_rollback_marker_and_verification() {
    let dir = tempfile::tempdir().unwrap();
    let data = CrocJobPaths::new(dir.path().to_path_buf());
    write_marker(dir.path(), 1);
    let job_id = seed_job(dir.path());

    let result = apply_migrations(&data, &registry_v2()).unwrap();
    assert_eq!(result.from_version, 1);
    assert_eq!(result.to_version, 2);
    assert_eq!(result.applied.len(), 1);
    assert!(result.integrity.ok);
    assert_eq!(result.integrity.jobs_checked, 1);

    // The transformation ran.
    assert!(dir.path().join("migrated-by-2").exists());

    // The backup holds the old marker, the authoritative log, and the
    // materialized projection, plus the rollback marker.
    let backup = &result.applied[0].backup_dir;
    assert!(backup.join("schema_version.json").is_file());
    assert!(backup.join(format!("job-{job_id}-events.jsonl")).is_file());
    assert!(backup.join(format!("job-{job_id}-job.json")).is_file());
    assert!(backup.join("migration.json").is_file());

    // The backed-up marker is the pre-migration one: the backup precedes
    // the apply, so a downgrade restores the old schema version.
    let old_marker: SchemaMarker =
        serde_json::from_str(&std::fs::read_to_string(backup.join("schema_version.json")).unwrap())
            .unwrap();
    assert_eq!(old_marker.schema_version, 1);

    // The rollback marker records the span, the exact file mapping, and
    // success; its instructions are the downgrade documentation.
    let record: MigrationRecord =
        serde_json::from_str(&std::fs::read_to_string(backup.join("migration.json")).unwrap())
            .unwrap();
    assert!(record.applied);
    assert_eq!(record.version, 2);
    assert_eq!(record.name, "v2-evidence");
    assert_eq!(record.from_version, 1);
    assert_eq!(record.to_version, 2);
    assert_eq!(record.files.len(), 3);
    assert_eq!(record.files[0].name, "schema_version.json");
    assert_eq!(record.files[0].restore_to, "schema_version.json");
    assert_eq!(
        record.files[1].restore_to,
        format!("jobs/{job_id}/events.jsonl")
    );
    assert!(record.bytes > 0);
    assert!(record.downgrade.contains("restore"));

    // The live marker moved to 2, and the job still loads through a fresh
    // store over the migrated directory.
    let marker: SchemaMarker = serde_json::from_str(
        &std::fs::read_to_string(dir.path().join("schema_version.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(marker.schema_version, 2);
    let loaded = JobStore::new(data.clone()).load(&job_id).unwrap();
    assert_eq!(loaded.state, JobState::Running);
}

#[test]
fn apply_is_idempotent_and_second_run_applies_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let data = CrocJobPaths::new(dir.path().to_path_buf());
    seed_job(dir.path());

    let first = apply_migrations(&data, &registry_v2()).unwrap();
    assert_eq!(first.applied.len(), 1);

    let second = apply_migrations(&data, &registry_v2()).unwrap();
    assert_eq!(second.from_version, 2);
    assert_eq!(second.to_version, 2);
    assert!(second.applied.is_empty());
    assert!(second.backup_dir.is_none());
    assert!(second.integrity.ok);

    // Exactly one backup directory exists: a re-run never duplicates.
    let entries: Vec<_> = std::fs::read_dir(dir.path().join("backups"))
        .unwrap()
        .collect();
    assert_eq!(entries.len(), 1);
    assert!(dir.path().join("migrated-by-2").exists());
}

#[test]
fn failed_apply_leaves_state_consistent_and_retry_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    let data = CrocJobPaths::new(dir.path().to_path_buf());
    seed_job(dir.path());

    let error = apply_migrations(&data, &registry_failing_once()).unwrap_err();
    assert!(
        matches!(&error, MigrationError::ApplyFailed { version: 2, name, .. } if name == "v2-failing-once"),
        "{error}"
    );

    // Nothing durable changed: no marker, no transformation, job intact.
    let (version, marker) = current_schema_version(&data, 2).unwrap();
    assert_eq!(version, INITIAL_SCHEMA_VERSION);
    assert!(marker.is_none());
    assert!(!dir.path().join("migrated-by-2").exists());
    let job_id = store_in(dir.path()).list().unwrap()[0];
    assert!(store_in(dir.path()).load(&job_id).is_ok());

    // The rollback marker of the failed attempt says `applied: false`, so
    // an operator can tell the crash window from a completed migration.
    let backups = dir.path().join("backups").join("2-v2-failing-once");
    let record: MigrationRecord =
        serde_json::from_str(&std::fs::read_to_string(backups.join("migration.json")).unwrap())
            .unwrap();
    assert!(!record.applied);

    // Retry over the same deterministic backup directory succeeds and the
    // rollback marker flips to applied.
    let result = apply_migrations(&data, &registry_failing_once()).unwrap();
    assert_eq!(result.to_version, 2);
    assert_eq!(result.applied.len(), 1);
    assert!(result.integrity.ok);
    assert!(dir.path().join("migrated-by-2").exists());
    let record: MigrationRecord =
        serde_json::from_str(&std::fs::read_to_string(backups.join("migration.json")).unwrap())
            .unwrap();
    assert!(record.applied);
}

#[test]
fn backup_budget_fail_closed_leaves_state_untouched() {
    let dir = tempfile::tempdir().unwrap();
    let data = CrocJobPaths::new(dir.path().to_path_buf());
    let job_id = seed_job(dir.path());

    let settings = MigrationSettings {
        backup_budget_bytes: 1,
        ..MigrationSettings::default()
    };
    let error = apply_migrations_with(&data, &registry_v2(), &settings).unwrap_err();
    assert!(
        matches!(error, MigrationError::BackupBudgetExceeded { .. }),
        "{error}"
    );

    // Nothing applied: no marker, no transformation, job intact.
    let (version, _) = current_schema_version(&data, 2).unwrap();
    assert_eq!(version, 1);
    assert!(!dir.path().join("migrated-by-2").exists());
    assert!(store_in(dir.path()).load(&job_id).is_ok());
}

#[test]
fn migration_lock_contention_times_out_boundedly() {
    let dir = tempfile::tempdir().unwrap();
    let data = CrocJobPaths::new(dir.path().to_path_buf());
    seed_job(dir.path());

    let lock_path = dir.path().join(MIGRATION_LOCK_REL);
    std::fs::create_dir_all(lock_path.parent().unwrap()).unwrap();
    let held = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .open(&lock_path)
        .unwrap();
    fs2::FileExt::lock_exclusive(&held).unwrap();

    let settings = MigrationSettings {
        lock_attempts: 2,
        lock_delay: Duration::ZERO,
        ..MigrationSettings::default()
    };
    let error = apply_migrations_with(&data, &registry_v2(), &settings).unwrap_err();
    assert!(
        matches!(error, MigrationError::LockTimeout { attempts: 2, .. }),
        "{error}"
    );

    fs2::FileExt::unlock(&held).unwrap();
}

// ---------------------------------------------------------------------------
// Integrity verification
// ---------------------------------------------------------------------------

#[test]
fn verify_reports_corrupt_event_log_and_missing_projection() {
    let dir = tempfile::tempdir().unwrap();
    let data = CrocJobPaths::new(dir.path().to_path_buf());
    let job_id = seed_job(dir.path());

    // A terminated malformed line is corruption, not a torn tail.
    let events_path = data.events_file(&job_id);
    let original = std::fs::read_to_string(&events_path).unwrap();
    let mut lines: Vec<&str> = original.lines().collect();
    lines[0] = "not-json-but-terminated";
    let corrupted = lines.join("\n") + "\n";
    std::fs::write(&events_path, &corrupted).unwrap();

    let report = verify_integrity(&data, 2).unwrap();
    assert!(!report.ok);
    assert_eq!(report.jobs_checked, 1);
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue.kind == IntegrityIssueKind::UnreadableEventLog
                && issue.job_id.as_deref() == Some(job_id.to_string().as_str())),
        "{:?}",
        report.issues
    );

    // A missing projection is rebuildable from the log, but reported.
    std::fs::write(&events_path, &original).unwrap();
    std::fs::remove_file(data.state_file(&job_id)).unwrap();
    let report = verify_integrity(&data, 2).unwrap();
    assert!(!report.ok);
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue.kind == IntegrityIssueKind::MissingProjection),
        "{:?}",
        report.issues
    );
}

#[test]
fn verify_reports_stale_projection_and_non_job_entries() {
    let dir = tempfile::tempdir().unwrap();
    let data = CrocJobPaths::new(dir.path().to_path_buf());
    let job_id = seed_job(dir.path());

    // Rewrite job.json with a different updated_at_ms: a stale or foreign
    // materialization must be reported, never silently trusted.
    let state_path = data.state_file(&job_id);
    let mut value: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&state_path).unwrap()).unwrap();
    value
        .as_object_mut()
        .unwrap()
        .insert("updated_at_ms".to_string(), json!(999_999_999));
    std::fs::write(&state_path, serde_json::to_string_pretty(&value).unwrap()).unwrap();

    let report = verify_integrity(&data, 2).unwrap();
    assert!(!report.ok);
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue.kind == IntegrityIssueKind::StaleProjection),
        "{:?}",
        report.issues
    );

    // An entry under jobs/ that is not a job id fails toward human review.
    std::fs::create_dir_all(dir.path().join("jobs").join("not-a-job-id")).unwrap();
    let report = verify_integrity(&data, 2).unwrap();
    assert!(!report.ok);
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue.kind == IntegrityIssueKind::NonJobDirectory),
        "{:?}",
        report.issues
    );
    assert_eq!(report.jobs_checked, 1);
}

#[test]
fn future_marker_version_fails_closed_everywhere() {
    let dir = tempfile::tempdir().unwrap();
    write_marker(dir.path(), 99);
    let data = CrocJobPaths::new(dir.path().to_path_buf());

    // current_schema_version (and therefore inspect/apply) refuse: data
    // written by a newer croc is never touched.
    let error = current_schema_version(&data, 2).unwrap_err();
    assert!(
        matches!(
            error,
            MigrationError::UnsupportedMarkerVersion {
                found: 99,
                supported_max: 2
            }
        ),
        "{error}"
    );

    // verify reports the same fact as an issue with ok = false.
    let report = verify_integrity(&data, 2).unwrap();
    assert!(!report.ok);
    assert!(!report.marker_ok);
    assert!(
        report
            .issues
            .iter()
            .any(|issue| issue.kind == IntegrityIssueKind::UnsupportedMarkerVersion),
        "{:?}",
        report.issues
    );
}

// ---------------------------------------------------------------------------
// CLI surface
// ---------------------------------------------------------------------------

#[test]
fn migrate_cli_subcommands_inspect_and_apply() {
    let dir = tempfile::tempdir().unwrap();
    let data = CrocJobPaths::new(dir.path().to_path_buf());
    seed_job(dir.path());

    let inspected: CliCommandResult =
        handle_migrate_subcommand_with(&data, CrocMigrateSubcommand::Inspect).unwrap();
    assert!(inspected.success);
    assert_eq!(inspected.data["plan"]["current_version"], json!(1));
    assert_eq!(inspected.data["plan"]["integrity"]["ok"], json!(true));

    // The built-in registry is empty at this slice: apply is a no-op that
    // still verifies the state.
    let applied: CliCommandResult =
        handle_migrate_subcommand_with(&data, CrocMigrateSubcommand::Apply).unwrap();
    assert!(applied.success);
    assert_eq!(applied.data["result"]["from_version"], json!(1));
    assert_eq!(applied.data["result"]["to_version"], json!(1));
    assert_eq!(applied.data["result"]["applied"], json!([]));
}
