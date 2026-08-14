//! CROC-083 storage lifecycle tests: exact dry-run, delivered jobs never
//! pruned, retention policy respected, complete exports, fail-closed
//! symlinks and unclassifiable state.
//!
//! Every test builds a `tempfile` temp directory and drives the real
//! `JobStore` (CROC-021); ages are controlled by rewriting `recorded_at_ms`
//! in the authoritative `events.jsonl`, the same file the store replays.

use std::path::{Path, PathBuf};

use xai_grok_config::croc_job_store::{Actor, ActorKind, CrocJobPaths, JobEventType, JobId, JobStore};

use crate::croc::job_lifecycle::artifacts::{ArtifactKind, ArtifactStore, steer_log_append};
use crate::croc::job_lifecycle::delivery::DeliveryReceipt;
use crate::croc::job_lifecycle::storage_lifecycle::{
    DEFAULT_RETENTION_DAYS, StorageError, StorageReport, execute_prune, export_job, plan_prune,
    storage_report,
};
use crate::croc::job_lifecycle::types::now_ms;

const MS_PER_DAY: u64 = 86_400_000;

fn actor() -> Actor {
    Actor {
        kind: ActorKind::Coordinator,
        id: "croc".to_string(),
    }
}

fn paths_in(dir: &Path) -> CrocJobPaths {
    CrocJobPaths::new(dir.to_path_buf())
}

/// Creates a job, appends `transitions` in order, then — when `age_days` is
/// given — rewrites every event's `recorded_at_ms` so the job's replayed
/// `created_at_ms` is exactly `age_days` days before now. The materialized
/// `job.json` is intentionally left stale: the storage lifecycle reads only
/// the store's replay, never the projection.
fn make_job(dir: &Path, transitions: &[JobEventType], age_days: Option<u64>) -> JobId {
    let store = JobStore::new(paths_in(dir));
    let (job_id, _created) = store
        .create(&actor(), &format!("create:{}", uuid::Uuid::new_v4()))
        .unwrap();
    for (index, transition) in transitions.iter().enumerate() {
        store
            .append(
                &job_id,
                *transition,
                &actor(),
                &format!("evt:{index}:{}", uuid::Uuid::new_v4()),
                1,
                serde_json::Map::new(),
            )
            .unwrap();
    }
    if let Some(days) = age_days {
        let events_path = paths_in(dir).events_file(&job_id);
        let text = std::fs::read_to_string(&events_path).unwrap();
        let old = now_ms() - days * MS_PER_DAY;
        let mut out = String::new();
        for line in text.lines() {
            let mut value: serde_json::Value = serde_json::from_str(line).unwrap();
            value["recorded_at_ms"] = serde_json::json!(old);
            out.push_str(&serde_json::to_string(&value).unwrap());
            out.push('\n');
        }
        std::fs::write(&events_path, out).unwrap();
    }
    job_id
}

/// Writes the durable CROC-060 delivery receipt artifact (`git_receipt.json`)
/// for a job, the storage lifecycle's proof that `refs/croc/<job-id>/commit`
/// exists in the user's project repo.
fn mark_delivered(dir: &Path, job_id: &JobId) {
    let store = ArtifactStore::new(paths_in(dir).job_dir(job_id));
    let receipt = DeliveryReceipt {
        job_id: *job_id,
        unit_id: job_id.to_string(),
        branch: format!("croc/{job_id}"),
        base_revision: "a1b2c3d4".to_string(),
        commit_sha: "deadbeefdeadbeefdeadbeefdeadbeefdeadbeef".to_string(),
        worktree_path: PathBuf::from("/unused/worktree"),
        created_at_ms: now_ms(),
    };
    store
        .write_json(ArtifactKind::DeliveryReceipt, &receipt)
        .unwrap();
}

/// Recursive regular-file byte sum, the same measure the storage lifecycle
/// reports and prunes with.
fn tree_bytes(dir: &Path) -> u64 {
    let mut total = 0u64;
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let meta = std::fs::symlink_metadata(entry.path()).unwrap();
        if meta.is_file() {
            total += meta.len();
        } else if meta.is_dir() {
            total += tree_bytes(&entry.path());
        }
    }
    total
}

fn job_dirs(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(paths_in(dir).jobs_dir())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn report_of(dir: &Path) -> StorageReport {
    storage_report(&paths_in(dir)).unwrap()
}

// ---------------------------------------------------------------------------
// Dry-run exactness and execution
// ---------------------------------------------------------------------------

#[test]
fn storage_lifecycle_dry_run_plan_is_identical_and_executes_as_noop() {
    let dir = tempfile::tempdir().unwrap();
    let old_terminal = make_job(dir.path(), &[JobEventType::JobStarted, JobEventType::JobSucceeded], Some(40));
    let young_terminal = make_job(dir.path(), &[JobEventType::JobStarted, JobEventType::JobSucceeded], Some(5));
    let old_running = make_job(dir.path(), &[JobEventType::JobStarted], Some(40));

    let dry = plan_prune(&paths_in(dir.path()), 30, true).unwrap();
    let real = plan_prune(&paths_in(dir.path()), 30, false).unwrap();

    // The dry-run flag never changes the plan: identical selection and cost.
    assert!(dry.dry_run);
    assert!(!real.dry_run);
    assert_eq!(dry.jobs_to_prune, real.jobs_to_prune);
    assert_eq!(dry.bytes_to_free, real.bytes_to_free);
    assert!(dry.jobs_to_prune.contains(&old_terminal));
    assert!(!dry.jobs_to_prune.contains(&young_terminal));
    assert!(!dry.jobs_to_prune.contains(&old_running));

    // Executing a dry-run plan is a verified no-op.
    let before = tree_bytes(dir.path());
    let result = execute_prune(&paths_in(dir.path()), &dry);
    assert!(result.pruned_jobs.is_empty());
    assert_eq!(result.bytes_freed, 0);
    assert!(result.errors.is_empty());
    assert_eq!(tree_bytes(dir.path()), before);
    assert!(paths_in(dir.path()).job_dir(&old_terminal).exists());
    assert!(paths_in(dir.path()).job_dir(&young_terminal).exists());
    assert!(paths_in(dir.path()).job_dir(&old_running).exists());
}

#[test]
fn storage_lifecycle_prune_frees_exactly_the_planned_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let old_a = make_job(dir.path(), &[JobEventType::JobStarted, JobEventType::JobSucceeded], Some(40));
    let old_b = make_job(dir.path(), &[JobEventType::JobStarted, JobEventType::JobFailed], Some(50));
    let young = make_job(dir.path(), &[JobEventType::JobStarted, JobEventType::JobCancelled], Some(5));
    let running = make_job(dir.path(), &[JobEventType::JobStarted], Some(40));

    let plan = plan_prune(&paths_in(dir.path()), 30, false).unwrap();
    let expected_bytes = tree_bytes(&paths_in(dir.path()).job_dir(&old_a))
        + tree_bytes(&paths_in(dir.path()).job_dir(&old_b));
    assert_eq!(plan.jobs_to_prune.len(), 2);
    assert!(plan.jobs_to_prune.contains(&old_a));
    assert!(plan.jobs_to_prune.contains(&old_b));
    assert_eq!(plan.bytes_to_free, expected_bytes);

    let data_before = tree_bytes(dir.path());
    let result = execute_prune(&paths_in(dir.path()), &plan);
    assert_eq!(result.pruned_jobs.len(), 2);
    assert!(result.pruned_jobs.contains(&old_a));
    assert!(result.pruned_jobs.contains(&old_b));
    assert_eq!(result.bytes_freed, plan.bytes_to_free);
    assert!(result.errors.is_empty());

    // The data directory shrank by exactly the planned bytes, and the
    // non-selected jobs are untouched.
    assert_eq!(tree_bytes(dir.path()), data_before - plan.bytes_to_free);
    assert!(!paths_in(dir.path()).job_dir(&old_a).exists());
    assert!(!paths_in(dir.path()).job_dir(&old_b).exists());
    assert!(paths_in(dir.path()).job_dir(&young).exists());
    assert!(paths_in(dir.path()).job_dir(&running).exists());
}

// ---------------------------------------------------------------------------
// Delivered jobs are never disposable
// ---------------------------------------------------------------------------

#[test]
fn storage_lifecycle_delivered_jobs_are_never_pruned_and_are_reported() {
    let dir = tempfile::tempdir().unwrap();
    let delivered = make_job(
        dir.path(),
        &[JobEventType::JobStarted, JobEventType::JobSucceeded],
        Some(100),
    );
    let undelivered = make_job(
        dir.path(),
        &[JobEventType::JobStarted, JobEventType::JobFailed],
        Some(100),
    );
    mark_delivered(dir.path(), &delivered);

    // Never pruned, no matter the age.
    let plan = plan_prune(&paths_in(dir.path()), 30, false).unwrap();
    assert_eq!(plan.jobs_to_prune, vec![undelivered]);
    assert_eq!(plan.bytes_to_free, tree_bytes(&paths_in(dir.path()).job_dir(&undelivered)));

    // The report names the delivery ref as never disposable, marks the job
    // delivered, and calls out the retention violation.
    let report = report_of(dir.path());
    assert_eq!(
        report.delivery_refs,
        vec![format!("refs/croc/{delivered}/commit")]
    );
    let delivered_info = report
        .jobs
        .iter()
        .find(|info| info.job_id == delivered)
        .expect("delivered job is listed");
    assert!(delivered_info.has_delivery);
    assert!(delivered_info.age_days >= 100);
    let undelivered_info = report
        .jobs
        .iter()
        .find(|info| info.job_id == undelivered)
        .expect("undelivered job is listed");
    assert!(!undelivered_info.has_delivery);
    assert_eq!(
        report.disposable_bytes,
        tree_bytes(&paths_in(dir.path()).job_dir(&undelivered))
    );
    assert!(report.retention_violations.iter().any(|violation| {
        violation.contains(&format!("refs/croc/{delivered}/commit"))
    }));

    // Executing the plan leaves the delivered job and its receipt intact.
    let result = execute_prune(&paths_in(dir.path()), &plan);
    assert_eq!(result.pruned_jobs, vec![undelivered]);
    assert_eq!(result.bytes_freed, plan.bytes_to_free);
    let artifacts = ArtifactStore::new(paths_in(dir.path()).job_dir(&delivered));
    assert!(
        artifacts
            .read_json::<DeliveryReceipt>(ArtifactKind::DeliveryReceipt)
            .unwrap()
            .is_some()
    );
}

#[test]
fn storage_lifecycle_non_terminal_jobs_are_never_pruned_and_past_horizon_active_jobs_are_violations() {
    let dir = tempfile::tempdir().unwrap();
    let created = make_job(dir.path(), &[], Some(100));
    let running = make_job(dir.path(), &[JobEventType::JobStarted], Some(100));
    let paused = make_job(
        dir.path(),
        &[JobEventType::JobStarted, JobEventType::JobPaused],
        Some(100),
    );
    let succeeded = make_job(
        dir.path(),
        &[JobEventType::JobStarted, JobEventType::JobSucceeded],
        Some(100),
    );

    let plan = plan_prune(&paths_in(dir.path()), 30, false).unwrap();
    assert_eq!(plan.jobs_to_prune, vec![succeeded]);

    let report = report_of(dir.path());
    assert_eq!(report.jobs.len(), 4);
    for info in &report.jobs {
        assert_eq!(info.age_days, 100);
    }
    // Every active job past the horizon is a retention violation: the
    // policy cannot free it.
    for (job_id, state) in [
        (created, "created"),
        (running, "running"),
        (paused, "paused"),
    ] {
        assert!(
            report.retention_violations.iter().any(|violation| {
                violation.contains(&job_id.to_string()) && violation.contains(state)
            }),
            "expected a violation naming {job_id} ({state}): {:?}",
            report.retention_violations
        );
    }

    let result = execute_prune(&paths_in(dir.path()), &plan);
    assert_eq!(result.pruned_jobs, vec![succeeded]);
    assert!(result.errors.is_empty());
    assert!(paths_in(dir.path()).job_dir(&created).exists());
    assert!(paths_in(dir.path()).job_dir(&running).exists());
    assert!(paths_in(dir.path()).job_dir(&paused).exists());
}

// ---------------------------------------------------------------------------
// Retention policy
// ---------------------------------------------------------------------------

#[test]
fn storage_lifecycle_retention_boundary_is_inclusive() {
    let dir = tempfile::tempdir().unwrap();
    let exactly = make_job(
        dir.path(),
        &[JobEventType::JobStarted, JobEventType::JobSucceeded],
        Some(30),
    );
    let younger = make_job(
        dir.path(),
        &[JobEventType::JobStarted, JobEventType::JobSucceeded],
        Some(29),
    );

    let plan = plan_prune(&paths_in(dir.path()), 30, false).unwrap();
    assert_eq!(plan.jobs_to_prune, vec![exactly]);

    execute_prune(&paths_in(dir.path()), &plan);
    assert!(!paths_in(dir.path()).job_dir(&exactly).exists());
    assert!(paths_in(dir.path()).job_dir(&younger).exists());
}

#[test]
fn storage_lifecycle_empty_data_dir_reports_zeros_and_plans_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let report = report_of(dir.path());
    assert_eq!(report.total_bytes, 0);
    assert_eq!(report.job_count, 0);
    assert!(report.jobs.is_empty());
    assert!(report.delivery_refs.is_empty());
    assert_eq!(report.disposable_bytes, 0);
    assert!(report.retention_violations.is_empty());

    let plan = plan_prune(&paths_in(dir.path()), 30, false).unwrap();
    assert!(plan.jobs_to_prune.is_empty());
    assert_eq!(plan.bytes_to_free, 0);
}

// ---------------------------------------------------------------------------
// Export
// ---------------------------------------------------------------------------

fn populate_job(dir: &Path, job_id: &JobId) {
    let artifacts = ArtifactStore::new(paths_in(dir).job_dir(job_id));
    artifacts
        .write_json(
            ArtifactKind::Intent,
            &crate::croc::job_lifecycle::artifacts::IntentArtifact {
                objective: "export me".to_string(),
                acceptance_criteria: vec!["complete copy".to_string()],
                constraints: Vec::new(),
                explicit_exclusions: Vec::new(),
                decisions: Vec::new(),
                open_questions: Vec::new(),
            },
        )
        .unwrap();
    artifacts.write(ArtifactKind::Diff, "diff --git a/x b/x\n").unwrap();
    steer_log_append(&paths_in(dir).job_dir(job_id), &actor(), "proceed").unwrap();
}

fn collect_tree(root: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&dir).unwrap().collect();
        entries.sort_by_key(|entry| entry.as_ref().unwrap().file_name());
        for entry in entries {
            let entry = entry.unwrap();
            let path = entry.path();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                stack.push(path);
            } else if meta.is_file() {
                let relative = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .into_owned();
                out.push((relative, std::fs::read(&path).unwrap()));
            }
        }
    }
    out.sort();
    out
}

#[test]
fn storage_lifecycle_export_produces_a_complete_byte_identical_copy() {
    let dir = tempfile::tempdir().unwrap();
    let exports = dir.path().join("exports");
    let job_id = make_job(
        dir.path(),
        &[JobEventType::JobStarted, JobEventType::JobSucceeded],
        None,
    );
    populate_job(dir.path(), &job_id);
    let source_bytes_before = tree_bytes(&paths_in(dir.path()).job_dir(&job_id));

    export_job(&paths_in(dir.path()), &job_id, &exports).unwrap();

    // Complete: the export tree is byte-identical to the job directory,
    // relative paths and contents both.
    let source = paths_in(dir.path()).job_dir(&job_id);
    let target = exports.join(job_id.to_string());
    let source_tree = collect_tree(&source);
    let target_tree = collect_tree(&target);
    assert_eq!(target_tree, source_tree, "export must be a byte-identical complete copy");
    assert!(target.join("events.jsonl").exists());
    assert!(target.join("job.json").exists());
    assert!(target.join("steers.jsonl").exists());
    assert!(target.join("artifacts").join("intent.json").exists());
    assert!(target.join("artifacts").join("diff.patch").exists());

    // The source is untouched and the export's byte total matches.
    assert_eq!(tree_bytes(&source), source_bytes_before);
    assert_eq!(tree_bytes(&target), source_bytes_before);
}

#[test]
fn storage_lifecycle_export_refuses_existing_targets_and_missing_jobs() {
    let dir = tempfile::tempdir().unwrap();
    let exports = dir.path().join("exports");
    let job_id = make_job(
        dir.path(),
        &[JobEventType::JobStarted, JobEventType::JobSucceeded],
        None,
    );

    export_job(&paths_in(dir.path()), &job_id, &exports).unwrap();
    let error = export_job(&paths_in(dir.path()), &job_id, &exports).unwrap_err();
    assert!(
        matches!(error, StorageError::ExportTargetExists { .. }),
        "{error}"
    );

    let missing: JobId = "00000000-0000-7000-8000-000000000000".parse().unwrap();
    let error = export_job(&paths_in(dir.path()), &missing, &exports).unwrap_err();
    assert!(matches!(error, StorageError::JobNotFound { .. }), "{error}");
}

// ---------------------------------------------------------------------------
// Fail-closed posture
// ---------------------------------------------------------------------------

#[cfg(unix)]
#[test]
fn storage_lifecycle_symlinks_fail_closed_in_report_and_export() {
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().unwrap();
    let job_id = make_job(
        dir.path(),
        &[JobEventType::JobStarted, JobEventType::JobSucceeded],
        None,
    );
    let artifacts = ArtifactStore::new(paths_in(dir.path()).job_dir(&job_id));
    artifacts.write(ArtifactKind::Intent, "{}").unwrap();
    let intent_path = artifacts.path_for(ArtifactKind::Intent);
    let real_target = dir.path().join("elsewhere-intent.json");
    std::fs::rename(&intent_path, &real_target).unwrap();
    symlink(&real_target, &intent_path).unwrap();

    // A symlinked artifact makes the whole report fail closed.
    let error = storage_report(&paths_in(dir.path())).unwrap_err();
    assert!(matches!(error, StorageError::Symlink { .. }), "{error}");

    // Export fails closed too, and the partial export is cleaned up so a
    // retry is not blocked.
    let exports = dir.path().join("exports");
    let error = export_job(&paths_in(dir.path()), &job_id, &exports).unwrap_err();
    assert!(matches!(error, StorageError::Symlink { .. }), "{error}");
    assert!(!exports.join(job_id.to_string()).exists());

    // A symlinked job directory is rejected the same way.
    std::fs::remove_file(&intent_path).unwrap();
    std::fs::rename(&real_target, &intent_path).unwrap();
    let job_dir = paths_in(dir.path()).job_dir(&job_id);
    let real_dir = dir.path().join("elsewhere-job-dir");
    std::fs::rename(&job_dir, &real_dir).unwrap();
    symlink(&real_dir, &job_dir).unwrap();
    let error = storage_report(&paths_in(dir.path())).unwrap_err();
    assert!(matches!(error, StorageError::Symlink { .. }), "{error}");
}

#[test]
fn storage_lifecycle_non_replayable_job_is_reported_and_never_pruned() {
    let dir = tempfile::tempdir().unwrap();
    let corrupt = make_job(
        dir.path(),
        &[JobEventType::JobStarted, JobEventType::JobSucceeded],
        Some(100),
    );
    let healthy = make_job(
        dir.path(),
        &[JobEventType::JobStarted, JobEventType::JobSucceeded],
        Some(100),
    );

    // Terminated malformed line in the middle of the log: the store's
    // replay treats this as corruption, never a silent drop.
    let events_path = paths_in(dir.path()).events_file(&corrupt);
    let mut content = std::fs::read_to_string(&events_path).unwrap();
    let mut lines: Vec<&str> = content.lines().collect();
    lines[0] = "not-json-but-terminated";
    content = lines.join("\n");
    content.push('\n');
    std::fs::write(&events_path, content).unwrap();

    // The report surfaces the unclassifiable job for human review and does
    // not count it as a job.
    let report = report_of(dir.path());
    assert_eq!(report.job_count, 1);
    assert!(report.jobs.iter().all(|info| info.job_id == healthy));
    assert!(
        report
            .retention_violations
            .iter()
            .any(|violation| violation.contains(&corrupt.to_string())),
        "{:?}",
        report.retention_violations
    );

    // Prune never selects it, and it survives execution untouched.
    let plan = plan_prune(&paths_in(dir.path()), 30, false).unwrap();
    assert_eq!(plan.jobs_to_prune, vec![healthy]);
    let result = execute_prune(&paths_in(dir.path()), &plan);
    assert_eq!(result.pruned_jobs, vec![healthy]);
    assert!(result.errors.is_empty());
    assert!(paths_in(dir.path()).job_dir(&corrupt).exists());
}

#[test]
fn storage_lifecycle_prune_skips_jobs_whose_conditions_changed_since_planning() {
    let dir = tempfile::tempdir().unwrap();
    let stays_prunable = make_job(
        dir.path(),
        &[JobEventType::JobStarted, JobEventType::JobSucceeded],
        Some(40),
    );
    let becomes_delivered = make_job(
        dir.path(),
        &[JobEventType::JobStarted, JobEventType::JobSucceeded],
        Some(40),
    );

    let plan = plan_prune(&paths_in(dir.path()), 30, false).unwrap();
    assert_eq!(plan.jobs_to_prune.len(), 2);
    assert!(plan.jobs_to_prune.contains(&stays_prunable));
    assert!(plan.jobs_to_prune.contains(&becomes_delivered));
    let stays_bytes = tree_bytes(&paths_in(dir.path()).job_dir(&stays_prunable));

    // Delivery completes between plan and execution.
    mark_delivered(dir.path(), &becomes_delivered);

    let result = execute_prune(&paths_in(dir.path()), &plan);
    assert_eq!(result.pruned_jobs, vec![stays_prunable]);
    // Only the unchanged job is freed: the delivered job's directory grew by
    // the receipt bytes after planning, so its plan-time share is not freed.
    assert_eq!(result.bytes_freed, stays_bytes);
    assert_eq!(result.errors.len(), 1);
    assert!(result.errors[0].contains(&becomes_delivered.to_string()));
    assert!(paths_in(dir.path()).job_dir(&becomes_delivered).exists());
}

// ---------------------------------------------------------------------------
// Report totals
// ---------------------------------------------------------------------------

#[test]
fn storage_lifecycle_report_totals_match_the_tree_and_default_horizon() {
    let dir = tempfile::tempdir().unwrap();
    let delivered = make_job(
        dir.path(),
        &[JobEventType::JobStarted, JobEventType::JobSucceeded],
        Some(100),
    );
    let disposable = make_job(
        dir.path(),
        &[JobEventType::JobStarted, JobEventType::JobFailed],
        Some(100),
    );
    mark_delivered(dir.path(), &delivered);

    // Croc-owned state outside `jobs/`: a CROC-060 delivery worktree, a
    // CROC-082 backup, and the schema marker. The report counts them in
    // `total_bytes`; prune never touches them.
    let data = paths_in(dir.path());
    let worktree_file = data.data_dir().join("worktrees/deliver-x/.git/HEAD");
    std::fs::create_dir_all(worktree_file.parent().unwrap()).unwrap();
    std::fs::write(&worktree_file, "ref: refs/heads/croc\n").unwrap();
    let backup_file = data.data_dir().join("backups/1-test/job-events.jsonl");
    std::fs::create_dir_all(backup_file.parent().unwrap()).unwrap();
    std::fs::write(&backup_file, "backup-bytes\n").unwrap();
    std::fs::write(data.data_dir().join("schema_version.json"), "{\"schema_version\":1}\n").unwrap();

    let report = report_of(dir.path());
    assert_eq!(report.total_bytes, tree_bytes(data.data_dir()));
    assert_eq!(report.job_count, 2);
    assert_eq!(
        report.disposable_bytes,
        tree_bytes(&data.job_dir(&disposable))
    );
    assert_eq!(
        report.disposable_bytes,
        plan_prune(&data, DEFAULT_RETENTION_DAYS, true)
            .unwrap()
            .bytes_to_free
    );
    assert_eq!(
        report.delivery_refs,
        vec![format!("refs/croc/{delivered}/commit")]
    );

    // Nothing in the report ever points at the delivery worktree or the
    // backup as disposable.
    assert!(report.retention_violations.iter().all(|violation| {
        !violation.contains("worktrees") && !violation.contains("backups")
    }));
}

#[test]
fn storage_lifecycle_prune_never_touches_worktrees_or_backups() {
    let dir = tempfile::tempdir().unwrap();
    let job_id = make_job(
        dir.path(),
        &[JobEventType::JobStarted, JobEventType::JobSucceeded],
        Some(40),
    );
    let data = paths_in(dir.path());
    let worktree_file = data.data_dir().join("worktrees/deliver-y/.git/HEAD");
    std::fs::create_dir_all(worktree_file.parent().unwrap()).unwrap();
    std::fs::write(&worktree_file, "ref: refs/heads/croc\n").unwrap();

    let plan = plan_prune(&data, 30, false).unwrap();
    assert_eq!(plan.jobs_to_prune, vec![job_id]);
    execute_prune(&data, &plan);
    assert!(!data.job_dir(&job_id).exists());
    assert!(worktree_file.exists(), "prune must never touch delivery worktrees");
}
