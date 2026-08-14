//! Tests for CROC-023 startup reconciliation: abandoned delivery worktrees
//! (a crash mid-delivery leaves the `worktree_created` boundary durable but
//! never reaches `committed`) and orphaned delivery worktree directories
//! are discovered and removed idempotently at `JobLifecycleService`
//! construction and on explicit `reconcile()` calls.
//!
//! The crash fixture is synthetic: the store's `append` is used to record a
//! `DeliveryProgress(worktree_created)` event and a worktree directory is
//! created under the delivery worktrees dir, mirroring exactly what
//! `deliver_to_repo` has durably done at that boundary.

use std::path::PathBuf;
use std::process::Command;

use serial_test::serial;
use xai_grok_config::croc_job_store::{JobEventType, JobId};

use crate::croc::job_lifecycle::artifacts::{ArtifactKind, ArtifactStore};
use crate::croc::job_lifecycle::delivery::{
    DELIVERY_REF_PREFIX, DELIVERY_WORKTREES_DIR, DELIVERY_WORKTREE_PREFIX, DeliveryReceipt,
};
use crate::croc::job_lifecycle::events;
use crate::croc::job_lifecycle::service::ReconcileReport;
use crate::croc::job_lifecycle::tests::delivery_tests::{
    grok_home_guard, init_git_repo, register_project, write_diff_patch,
};
use crate::croc::job_lifecycle::tests::TestEnv;
use crate::croc::job_lifecycle::types::JobLifecycleError;

/// The delivery worktrees directory under the Croc data root, mirroring
/// `delivery::create_worktree`'s base.
fn delivery_worktrees_dir(env: &TestEnv) -> PathBuf {
    env.data.data_dir().join(DELIVERY_WORKTREES_DIR)
}

/// Simulates a crash mid-delivery: creates a worktree directory under the
/// delivery worktrees dir and records the durable `worktree_created`
/// boundary with that path, exactly as `deliver_to_repo` would have done
/// before dying. Returns the worktree path.
fn simulate_interrupted_delivery(env: &TestEnv, job_id: &JobId) -> PathBuf {
    let base = delivery_worktrees_dir(env);
    std::fs::create_dir_all(&base).unwrap();
    let worktree = base.join(format!("{DELIVERY_WORKTREE_PREFIX}{job_id}-abc12345-000000000000"));
    std::fs::create_dir_all(worktree.join(".git")).unwrap();
    let epoch = env.service.current(job_id).unwrap().owner_epoch;
    let payload = events::delivery_progress_payload(
        "worktree_created",
        None,
        None,
        Some(&worktree.display().to_string()),
        None,
    );
    env.service
        .job_store()
        .append(
            job_id,
            JobEventType::DeliveryProgress,
            &env.coordinator(),
            "deliver:crash:worktree",
            epoch,
            payload,
        )
        .unwrap();
    worktree
}

// ---------------------------------------------------------------------------
// Abandoned deliveries
// ---------------------------------------------------------------------------

#[test]
#[serial]
fn reconcile_removes_abandoned_worktree_after_crash_mid_delivery() {
    let env = TestEnv::enabled();
    let _grok_home = grok_home_guard(&env);
    let job_id = env.start_job("reconcile-abandoned");
    let worktree = simulate_interrupted_delivery(&env, &job_id);
    assert!(worktree.exists());

    let report = env.service.reconcile().unwrap();
    assert_eq!(report.cleaned_deliveries.len(), 1);
    assert_eq!(report.cleaned_deliveries[0].job_id, job_id);
    assert_eq!(report.cleaned_deliveries[0].worktree_path, worktree);
    assert_eq!(report.cleaned_deliveries[0].last_stage, "worktree_created");
    assert!(
        report.removed_worktrees.contains(&worktree),
        "report must record the removal: {report:?}"
    );
    assert!(!worktree.exists(), "abandoned worktree must be removed");
    assert!(report.removed_orphans.is_empty());
    assert!(report.cleanup_failures.is_empty());

    // Idempotent: a second reconcile (as at the next start) finds nothing.
    let report = env.service.reconcile().unwrap();
    assert!(report.is_empty(), "second reconcile must be a no-op: {report:?}");
}

#[test]
#[serial]
fn reconcile_cleans_worktree_after_failed_delivery() {
    let env = TestEnv::enabled();
    let _grok_home = grok_home_guard(&env);
    let job_id = env.start_job("reconcile-failed");
    let worktree = simulate_interrupted_delivery(&env, &job_id);
    // The `failed` escape is durable-observable too; the worktree is still
    // abandoned and must be cleaned.
    let epoch = env.service.current(&job_id).unwrap().owner_epoch;
    let payload = events::delivery_progress_payload(
        "failed",
        None,
        None,
        Some(&worktree.display().to_string()),
        Some("git exploded"),
    );
    env.service
        .job_store()
        .append(
            &job_id,
            JobEventType::DeliveryProgress,
            &env.coordinator(),
            "deliver:crash:failed",
            epoch,
            payload,
        )
        .unwrap();

    let report = env.service.reconcile().unwrap();
    assert_eq!(report.cleaned_deliveries.len(), 1, "{report:?}");
    assert_eq!(report.cleaned_deliveries[0].last_stage, "failed");
    assert!(!worktree.exists());
}

#[test]
#[serial]
fn reconcile_leaves_delivered_worktree_alone() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("reconcile-delivered");
    let base = delivery_worktrees_dir(&env);
    std::fs::create_dir_all(&base).unwrap();
    let worktree = base.join(format!("{DELIVERY_WORKTREE_PREFIX}{job_id}-abc12345-000000000001"));
    std::fs::create_dir_all(worktree.join(".git")).unwrap();

    // The full progress trace up to and including `committed`, each naming
    // the same worktree path.
    let epoch = env.service.current(&job_id).unwrap().owner_epoch;
    for (i, stage) in ["worktree_created", "branch_created", "staged", "committed"]
        .iter()
        .enumerate()
    {
        let payload = events::delivery_progress_payload(
            stage,
            Some("croc/reconcile-delivered"),
            if *stage == "committed" {
                Some("0123456789abcdef0123456789abcdef01234567")
            } else {
                None
            },
            Some(&worktree.display().to_string()),
            None,
        );
        env.service
            .job_store()
            .append(
                &job_id,
                JobEventType::DeliveryProgress,
                &env.coordinator(),
                &format!("deliver:ok:{i}"),
                epoch,
                payload,
            )
            .unwrap();
    }
    // The receipt artifact: written only after the ref transfer succeeds,
    // so its presence is the strongest proof of a delivered commit.
    let receipt = DeliveryReceipt {
        job_id,
        unit_id: job_id.to_string(),
        branch: "croc/reconcile-delivered".to_string(),
        base_revision: "0123456789abcdef".to_string(),
        commit_sha: "0123456789abcdef0123456789abcdef01234567".to_string(),
        worktree_path: worktree.clone(),
        created_at_ms: 1_700_000_000_000,
    };
    ArtifactStore::new(env.job_dir(&job_id))
        .write_json(ArtifactKind::DeliveryReceipt, &receipt)
        .unwrap();

    let report = env.service.reconcile().unwrap();
    assert!(
        report.is_empty(),
        "a delivered job's worktree must be left alone: {report:?}"
    );
    assert!(worktree.exists(), "delivered worktree must survive reconcile");
}

// ---------------------------------------------------------------------------
// Orphaned worktree directories
// ---------------------------------------------------------------------------

#[test]
#[serial]
fn reconcile_removes_orphaned_worktree_directories() {
    let env = TestEnv::enabled();
    let _grok_home = grok_home_guard(&env);
    // A directory whose embedded job id names no job at all.
    let base = delivery_worktrees_dir(&env);
    std::fs::create_dir_all(&base).unwrap();
    let no_job_orphan =
        base.join(format!("{DELIVERY_WORKTREE_PREFIX}019fd86d-a7f3-7402-82f2-c9df62698cfa-aaaa1111-000000000002"));
    std::fs::create_dir_all(no_job_orphan.join(".git")).unwrap();
    // A directory named after a real job that never recorded any delivery
    // progress events for it.
    let job_id = env.start_job("reconcile-orphan");
    let real_job_orphan =
        base.join(format!("{DELIVERY_WORKTREE_PREFIX}{job_id}-bbbb2222-000000000003"));
    std::fs::create_dir_all(real_job_orphan.join(".git")).unwrap();

    let report = env.service.reconcile().unwrap();
    assert!(report.removed_orphans.contains(&no_job_orphan), "{report:?}");
    assert!(
        report.removed_orphans.contains(&real_job_orphan),
        "{report:?}"
    );
    assert!(!no_job_orphan.exists());
    assert!(!real_job_orphan.exists());
    assert!(report.cleaned_deliveries.is_empty());
    assert!(report.cleanup_failures.is_empty());
}

// ---------------------------------------------------------------------------
// Gate
// ---------------------------------------------------------------------------

#[test]
fn reconcile_is_gated_on_jobs_core() {
    let env = TestEnv::disabled();
    let error = env.service.reconcile().unwrap_err();
    assert!(
        matches!(error, JobLifecycleError::JobsCoreDisabled),
        "reconcile must be gated: {error}"
    );
}

// ---------------------------------------------------------------------------
// Kill-and-restart
// ---------------------------------------------------------------------------

#[test]
#[serial]
fn reconciliation_kill_and_restart_delivery_has_no_duplicate_side_effects() {
    let env = TestEnv::enabled();
    let _grok_home = grok_home_guard(&env);
    let (repo, base_sha) = init_git_repo(env.work_dir());
    register_project(&env, "test-proj-restart", &repo);

    let job_id = env.start_job("delivery-kill-restart");
    write_diff_patch(&env, &job_id, &repo, "src", "fn main() {}\n");
    let epoch = env.service.current(&job_id).unwrap().owner_epoch;

    // Simulate the crash: the worktree exists and the `worktree_created`
    // boundary is durable, but the process died before commit (the real
    // crash equivalent is a kill between worktree creation and the commit
    // inside `deliver_to_repo`).
    let crashed_worktree = simulate_interrupted_delivery(&env, &job_id);
    assert!(crashed_worktree.exists());

    // Restart: a fresh service over the same directories reconciles at
    // construction and removes the abandoned worktree.
    let restarted = env.reopen();
    assert!(
        !crashed_worktree.exists(),
        "reconcile at construction must remove the abandoned worktree"
    );

    // Re-running the interrupted delivery succeeds with no duplicate side
    // effects: the ref was never transferred (the crash predated it), so no
    // RefExists refusal, and exactly one commit is created.
    let epoch = restarted.current(&job_id).unwrap().owner_epoch;
    let receipt = restarted
        .deliver(
            &job_id,
            &env.user(),
            "test:kill-restart:deliver",
            epoch,
            "test-proj-restart",
        )
        .expect("delivery after reconcile must succeed");
    assert!(!receipt.commit_sha.is_empty());

    // Exactly one `committed` boundary in the whole event history.
    let (events, _) = restarted.job_store().replay(&job_id).unwrap();
    let committed = events
        .iter()
        .filter(|event| {
            event.event_type == JobEventType::DeliveryProgress
                && event.payload.get("stage").and_then(|v| v.as_str()) == Some("committed")
        })
        .count();
    assert_eq!(committed, 1, "one delivery must produce exactly one commit");

    // The delivery ref exists, pointing at exactly one commit on top of the
    // base the crash was interrupted at (the initial commit) — the restarted
    // delivery created one commit, never two.
    let ref_name = format!("{DELIVERY_REF_PREFIX}/{job_id}/commit");
    let show_ref = Command::new("git")
        .args(["show-ref", "--verify", "--quiet", &ref_name])
        .current_dir(&repo)
        .status()
        .unwrap();
    assert!(show_ref.success(), "delivery ref must exist after restart");
    let commit_count = Command::new("git")
        .args(["rev-list", "--count", &format!("{base_sha}..{ref_name}")])
        .current_dir(&repo)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&commit_count.stdout).trim(),
        "1",
        "no duplicate commits under the delivery ref"
    );
}

// ---------------------------------------------------------------------------
// Report schema
// ---------------------------------------------------------------------------

#[test]
fn reconcile_report_round_trips_and_denies_unknown_fields() {
    let report = ReconcileReport::default();
    let json = serde_json::to_string(&report).unwrap();
    let restored: ReconcileReport = serde_json::from_str(&json).unwrap();
    assert!(restored.is_empty());

    let error: serde_json::Error =
        serde_json::from_str::<ReconcileReport>(r#"{"surprise":"nope"}"#).unwrap_err();
    assert!(error.to_string().contains("unknown field"));
}
