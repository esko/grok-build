//! Tests for the CROC-060 git delivery state machine (commit scope).
//!
//! Delivery is git-heavy; tests that need a real repository use a
//! temporary git repo created inside the `TestEnv` tempdir. Pure validation
//! tests exercise the Rust logic without touching git.

use std::path::Path;
use std::process::Command;

use serial_test::serial;
use xai_grok_config::croc_job_store::JobId;
use xai_grok_config::croc_project_registry::{
    AddProjectRequest, ProjectRegistry, ProjectRisk,
};
use xai_grok_config::croc_work_packet::{
    Budgets, Decision, DecisionSource, EvaluatorStrength, ExecutionHints, Partitionability,
    ProjectRef, Risk, RiskLevel, SequentialDependency, VerificationKind, VerificationStep,
    WORK_PACKET_SCHEMA_VERSION, WorkPacket,
};
use xai_grok_test_support::EnvGuard;

use crate::croc::job_lifecycle::artifacts::{ArtifactKind, ArtifactStore, DiffArtifact};
use crate::croc::job_lifecycle::delivery::{
    DELIVERY_REF_PREFIX, DeliveryError, DeliveryReceipt, DeliveryState, sanitize_trailer_value,
};
use crate::croc::job_lifecycle::ship_report::{SHIP_REPORT_SCHEMA_VERSION, ShipReport};
use crate::croc::job_lifecycle::tests::TestEnv;
use crate::croc::job_lifecycle::{JobEventType, JobState};

/// A valid UUID v7, as minted by `JobId::new()`.
const JOB_ID: &str = "019fd86d-a7f3-7402-82f2-c9df62698cfa";

// ---------------------------------------------------------------------------
// Pure-logic unit tests (no git)
// ---------------------------------------------------------------------------

#[test]
fn sanitize_trailer_value_flattens_newlines_and_truncates() {
    let input = "line one\nline two\r\nline three";
    let result = sanitize_trailer_value(input);
    assert!(!result.contains('\n'));
    assert!(!result.contains('\r'));
    assert!(result.contains("line one"));
    assert!(result.contains("line two"));
    assert!(result.contains("line three"));
}

#[test]
fn delivery_state_stage_names_are_stable() {
    assert_eq!(DeliveryState::None.stage_name(), "none");
    assert_eq!(
        DeliveryState::WorktreeCreated.stage_name(),
        "worktree_created"
    );
    assert_eq!(
        DeliveryState::BranchCreated.stage_name(),
        "branch_created"
    );
    assert_eq!(DeliveryState::Staged.stage_name(), "staged");
    assert_eq!(DeliveryState::Committed.stage_name(), "committed");
    assert_eq!(
        DeliveryState::Failed("oops".to_string()).stage_name(),
        "failed"
    );
}

#[test]
fn delivery_requires_jobs_core_enabled() {
    let env = TestEnv::disabled();
    // The gate is checked before job existence, so a job id that does not
    // exist in the store is fine (and `start_job` cannot run with the gate
    // disabled).
    let job_id: JobId = JOB_ID.parse().unwrap();
    let result = env
        .service
        .deliver(&job_id, &env.user(), "test:gate", 0, "nonexistent");
    assert!(
        matches!(result, Err(DeliveryError::JobsCoreDisabled)),
        "expected JobsCoreDisabled, got {result:?}"
    );
}

#[test]
fn delivery_requires_running_job() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("delivery-state-test");
    // Pause the job first
    let epoch = env.service.current(&job_id).unwrap().owner_epoch;
    env.service
        .pause(&job_id, &env.user(), "test:pause", epoch, "testing")
        .unwrap();
    let epoch = env.service.current(&job_id).unwrap().owner_epoch;
    let result = env.service.deliver(
        &job_id,
        &env.user(),
        "test:not-running",
        epoch,
        "nonexistent",
    );
    assert!(
        matches!(result, Err(DeliveryError::NotRunning { .. })),
        "expected NotRunning, got {result:?}"
    );
}

#[test]
fn delivery_rejects_stale_owner_epoch() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("delivery-epoch-test");
    let result = env.service.deliver(
        &job_id,
        &env.user(),
        "test:stale-epoch",
        9999, // wrong epoch
        "nonexistent",
    );
    assert!(
        matches!(result, Err(DeliveryError::JobStore(_))),
        "expected JobStore(StaleOwner), got {result:?}"
    );
}

#[test]
fn delivery_idempotent_via_receipt() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("delivery-idempotent-test");

    // Write a fake receipt artifact — delivery must return it.
    let store = ArtifactStore::new(env.job_dir(&job_id));
    let receipt = DeliveryReceipt {
        job_id,
        unit_id: job_id.to_string(),
        branch: "croc/test".to_string(),
        base_revision: "abc123def456".to_string(),
        commit_sha: "def456abc123".to_string(),
        worktree_path: std::path::PathBuf::from("/tmp/test-worktree"),
        created_at_ms: 1_700_000_000_000,
    };
    store
        .write_json(ArtifactKind::DeliveryReceipt, &receipt)
        .unwrap();

    // Even though the project doesn't exist, delivery short-circuits on the
    // receipt and never touches git.
    let epoch = env.service.current(&job_id).unwrap().owner_epoch;
    let result = env.service.deliver(
        &job_id,
        &env.user(),
        "test:idempotent",
        epoch,
        "nonexistent",
    );
    let returned = result.expect("idempotent delivery must return existing receipt");
    assert_eq!(returned.job_id, job_id);
    assert_eq!(returned.commit_sha, "def456abc123");
}

// ---------------------------------------------------------------------------
// DeliveryReceipt JSON round-trip
// ---------------------------------------------------------------------------

#[test]
fn delivery_receipt_round_trips_through_json() {
    let receipt = DeliveryReceipt {
        job_id: JOB_ID.parse().unwrap(),
        unit_id: "unit-1".to_string(),
        branch: "croc/job-01J00AAAAAAAAAAAAAAAAAAA".to_string(),
        base_revision: "abcdef1234567890abcdef1234567890abcdef12".to_string(),
        commit_sha: "1234567890abcdef1234567890abcdef12345678".to_string(),
        worktree_path: std::path::PathBuf::from("/tmp/croc/worktrees/deliver-test"),
        created_at_ms: 1_700_000_000_000,
    };
    let json = serde_json::to_string_pretty(&receipt).unwrap();
    let restored: DeliveryReceipt = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, receipt);
}

#[test]
fn delivery_receipt_denies_unknown_fields() {
    let json = r#"{
  "job_id": "019fd86d-a7f3-7402-82f2-c9df62698cfa",
  "unit_id": "u",
  "branch": "croc/test",
  "base_revision": "abc123",
  "commit_sha": "def456",
  "worktree_path": "/tmp/x",
  "created_at_ms": 1700000000000,
  "surprise": "nope"
}"#;
    let error: serde_json::Error = serde_json::from_str::<DeliveryReceipt>(json).unwrap_err();
    assert!(error.to_string().contains("unknown field"));
}

// ---------------------------------------------------------------------------
// Git integration tests
// ---------------------------------------------------------------------------

/// Points the worktree metadata DB at a private temp dir. Worktree creation
/// registers in a process-global DB that resolves `$GROK_HOME` (falling back
/// to the real `$HOME/.grok` when unset), so git integration tests guard the
/// env and serialize, following the CROC-031 targeting test pattern.
/// `pub(crate)` so the CROC-023 reconciliation tests reuse it.
pub(crate) fn grok_home_guard(env: &TestEnv) -> EnvGuard {
    EnvGuard::set("GROK_HOME", env._dir.path().join("grok-home"))
}

/// Creates a minimal git repo inside `root`, returns (repo_path, initial_sha).
/// `pub(crate)` so the CROC-023 reconciliation tests reuse it.
pub(crate) fn init_git_repo(root: &Path) -> (std::path::PathBuf, String) {
    let repo = root.join("project");
    std::fs::create_dir_all(&repo).unwrap();

    let run = |args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(&repo)
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };

    run(&["init"]);
    run(&["config", "user.email", "test@croc.local"]);
    run(&["config", "user.name", "Croc Test"]);
    run(&["config", "commit.gpgsign", "false"]);
    run(&["config", "tag.gpgsign", "false"]);
    // An initial commit so HEAD is not unborn.
    std::fs::write(repo.join("README.md"), "# Test project\n").unwrap();
    run(&["add", "README.md"]);
    run(&["commit", "-m", "initial commit"]);
    let sha = run(&["rev-parse", "HEAD"]);
    assert!(!sha.is_empty());
    (repo, sha)
}

/// Registers a project via the registry's `add()` method.
/// `pub(crate)` so the CROC-023 reconciliation tests reuse it.
pub(crate) fn register_project(env: &TestEnv, id: &str, path: &Path) {
    let registry = ProjectRegistry::new(env.config.clone());
    registry
        .add(AddProjectRequest {
            id: id.parse().unwrap(),
            path: path.to_path_buf(),
            default_branch: None,
            risk: ProjectRisk::Low,
        })
        .unwrap();
}

/// Writes a change into the project repo, captures it as a unified diff,
/// reverts the change, and stores it as the job's `diff.patch` artifact.
///
/// This is the only change channel delivery accepts: the delivery worktree
/// is a clean copy of HEAD (`CleanTracked`), so files written into the
/// user's checkout never enter the delivery.
/// `pub(crate)` so the CROC-023 reconciliation tests reuse it.
pub(crate) fn write_diff_patch(env: &TestEnv, job_id: &JobId, repo: &Path, rel: &str, contents: &str) {
    std::fs::write(repo.join(rel), contents).unwrap();
    // NOTE: stdout is not trimmed — the patch must keep its trailing
    // newline, or `git apply` rejects the final hunk as corrupt.
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .args(args)
            .current_dir(repo)
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).to_string()
    };
    git(&["add", rel]);
    let patch = git(&["diff", "--cached", "--no-color"]);
    git(&["reset", "--quiet"]);
    std::fs::remove_file(repo.join(rel)).unwrap();
    assert!(!patch.is_empty(), "captured diff must not be empty");
    let store = ArtifactStore::new(env.job_dir(job_id));
    store
        .write_json(
            ArtifactKind::Diff,
            &DiffArtifact {
                git_patch: patch,
                changed_files: vec![rel.to_string()],
                additions: 1,
                deletions: 0,
            },
        )
        .unwrap();
}

#[test]
#[serial]
fn delivery_to_init_project_produces_commit_with_metadata_trailers() {
    let env = TestEnv::enabled();
    let _grok_home = grok_home_guard(&env);
    let (repo, base_sha) = init_git_repo(env.work_dir());
    register_project(&env, "test-proj", &repo);

    // Create and start a job targeting this project.
    let job_id = env.start_job("delivery-commit-test");
    // Make a change so there is something to commit (via diff.patch — the
    // delivery worktree is a clean copy of HEAD, never the user's checkout).
    write_diff_patch(&env, &job_id, &repo, "src", "fn main() {}\n");
    let epoch = env.service.current(&job_id).unwrap().owner_epoch;

    let result = env.service.deliver(
        &job_id,
        &env.user(),
        "test:deliver:commit",
        epoch,
        "test-proj",
    );

    let receipt = result.expect("delivery must succeed on init'd repo");
    assert!(!receipt.commit_sha.is_empty());
    assert_eq!(receipt.base_revision, base_sha);
    assert_eq!(receipt.unit_id, job_id.to_string());
    assert!(receipt.worktree_path.exists());

    // The ref must be reachable from the project repo (DEC-2).
    let ref_name = format!("{DELIVERY_REF_PREFIX}/{job_id}/commit");
    let show_ref = Command::new("git")
        .args(["show-ref", "--verify", "--quiet", &ref_name])
        .current_dir(&repo)
        .status()
        .unwrap();
    assert!(
        show_ref.success(),
        "ref {ref_name} not found in project repo"
    );

    // Commit message contains the expected trailers (DEC-1), and git itself
    // parses them as trailers.
    let commit_msg = {
        let output = Command::new("git")
            .args(["log", "-1", "--format=%B", &receipt.commit_sha])
            .current_dir(&repo)
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).to_string()
    };
    assert!(commit_msg.contains(&format!("Croc-Job-Id: {job_id}")));
    assert!(commit_msg.contains("Croc-Schema-Version: 1"));
    assert!(commit_msg.contains("Croc-Intent-Objective: intent for delivery-commit-test"));

    // `%(trailers)` runs git's trailer machinery over the commit message,
    // proving git itself parses the metadata as trailers (interpret-trailers
    // reads stdin/files, not a commit sha, so it cannot be used directly).
    let trailers = {
        let output = Command::new("git")
            .args(["log", "-1", "--format=%(trailers)", &receipt.commit_sha])
            .current_dir(&repo)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "git trailer parsing must succeed on the delivery commit"
        );
        String::from_utf8_lossy(&output.stdout).to_string()
    };
    assert!(trailers.contains(&format!("Croc-Job-Id: {job_id}")));
    assert!(trailers.contains("Croc-Schema-Version: 1"));
    assert!(trailers.contains("Croc-Intent-Objective: intent for delivery-commit-test"));

    // The delivered commit's tree contains the applied change.
    let blob = Command::new("git")
        .args(["show", format!("{}:src", receipt.commit_sha).as_str()])
        .current_dir(&repo)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8_lossy(&blob.stdout), "fn main() {}\n");

    // User's HEAD is unchanged (the delivery ref is not HEAD).
    let head = {
        let output = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&repo)
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };
    assert_eq!(head, base_sha, "user HEAD must be unchanged by delivery");

    // Every durable-observable side-effect boundary recorded a
    // DeliveryProgress event, in state-machine order.
    let (events, _) = env.service.job_store().replay(&job_id).unwrap();
    let stages: Vec<&str> = events
        .iter()
        .filter(|event| event.event_type == JobEventType::DeliveryProgress)
        .map(|event| event.payload.get("stage").unwrap().as_str().unwrap())
        .collect();
    assert_eq!(
        stages,
        ["worktree_created", "branch_created", "staged", "committed"],
        "delivery progress events must record every boundary in order"
    );

    // The receipt artifact exists and can be read back.
    let store = ArtifactStore::new(env.job_dir(&job_id));
    let restored: DeliveryReceipt = store
        .read_json(ArtifactKind::DeliveryReceipt)
        .unwrap()
        .expect("receipt artifact must exist");
    assert_eq!(restored.commit_sha, receipt.commit_sha);
    assert!(env
        .service
        .artifacts(&job_id)
        .unwrap()
        .iter()
        .any(|summary| summary.kind == ArtifactKind::DeliveryReceipt));

    // Idempotent rerun returns the same receipt without a second commit.
    let epoch = env.service.current(&job_id).unwrap().owner_epoch;
    let rerun = env
        .service
        .deliver(&job_id, &env.user(), "test:deliver:rerun", epoch, "test-proj")
        .unwrap();
    assert_eq!(rerun, receipt);
    let (events, _) = env.service.job_store().replay(&job_id).unwrap();
    let committed_boundaries = events
        .iter()
        .filter(|event| {
            event.event_type == JobEventType::DeliveryProgress
                && event.payload.get("stage").and_then(|v| v.as_str()) == Some("committed")
        })
        .count();
    assert_eq!(
        committed_boundaries, 1,
        "rerun must not record a second commit boundary"
    );
}

/// A minimal valid work packet (CROC-030) targeting `project_id` with the
/// given scope paths.
fn sample_work_packet(job_id: &str, project_id: &str, scope: Vec<String>) -> WorkPacket {
    WorkPacket {
        schema_version: WORK_PACKET_SCHEMA_VERSION,
        job_id: job_id.to_string(),
        objective: "Fix the seed file".to_string(),
        acceptance_criteria: vec!["seed reflects the patch".to_string()],
        constraints: vec![],
        explicit_exclusions: vec![],
        decisions: vec![Decision {
            id: "DEC-1".to_string(),
            text: "commit trailers carry croc metadata".to_string(),
            source: DecisionSource::Coordinator,
        }],
        open_product_questions: vec![],
        projects: vec![ProjectRef {
            id: project_id.to_string(),
            revision: "head".to_string(),
            scope,
        }],
        risk: Risk {
            level: RiskLevel::Low,
            rationale: "isolated worktree".to_string(),
            blast_radius: vec![],
        },
        verification: vec![VerificationStep {
            kind: VerificationKind::Check,
            value: "git show".to_string(),
        }],
        execution_hints: ExecutionHints {
            partitionability: Partitionability::Low,
            sequential_dependency: SequentialDependency::Low,
            evaluator_strength: EvaluatorStrength::Weak,
            suggested_roles: vec!["worker".to_string()],
        },
        budgets: Budgets {
            max_cost_usd: 1.0,
            max_agents: 1,
            max_wall_seconds: 60,
        },
    }
}

#[test]
#[serial]
fn delivery_refuses_if_delivery_ref_already_exists() {
    let env = TestEnv::enabled();
    let _grok_home = grok_home_guard(&env);
    let (repo, _base_sha) = init_git_repo(env.work_dir());
    register_project(&env, "test-proj-ref", &repo);

    let job_id = env.start_job("delivery-ref-exists-test");
    let epoch = env.service.current(&job_id).unwrap().owner_epoch;

    // First delivery: succeeds, creates the ref. The change travels via
    // diff.patch, not the user's checkout (delivery uses a clean worktree).
    write_diff_patch(&env, &job_id, &repo, "lib.rs", "// change 1\n");
    let first = env.service.deliver(
        &job_id,
        &env.user(),
        "test:ref:first",
        epoch,
        "test-proj-ref",
    );
    assert!(first.is_ok(), "first delivery must succeed: {first:?}");

    // Delete the receipt so idempotency doesn't short-circuit, but the ref
    // is still there — delivery must detect and refuse.
    let store = ArtifactStore::new(env.job_dir(&job_id));
    let receipt_path = store.path_for(ArtifactKind::DeliveryReceipt);
    std::fs::remove_file(&receipt_path).unwrap();

    let epoch = env.service.current(&job_id).unwrap().owner_epoch;
    let second = env.service.deliver(
        &job_id,
        &env.user(),
        "test:ref:second",
        epoch,
        "test-proj-ref",
    );
    assert!(
        matches!(second, Err(DeliveryError::RefExists { .. })),
        "delivery must refuse if ref already exists: {second:?}"
    );
}

#[test]
fn delivery_refuses_unregistered_project() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("delivery-unknown-proj");
    let epoch = env.service.current(&job_id).unwrap().owner_epoch;
    let result = env.service.deliver(
        &job_id,
        &env.user(),
        "test:unknown-project",
        epoch,
        "no-such-project",
    );
    assert!(
        matches!(result, Err(DeliveryError::Registry(_))),
        "expected Registry error, got {result:?}"
    );
}

#[test]
#[serial]
fn delivery_fails_when_nothing_to_commit() {
    let env = TestEnv::enabled();
    let _grok_home = grok_home_guard(&env);
    let (repo, _base_sha) = init_git_repo(env.work_dir());
    register_project(&env, "test-proj-clean", &repo);

    let job_id = env.start_job("delivery-nothing-test");
    let epoch = env.service.current(&job_id).unwrap().owner_epoch;

    // No diff.patch, no changes — delivery must fail with NothingToCommit.
    let result = env.service.deliver(
        &job_id,
        &env.user(),
        "test:nothing-to-commit",
        epoch,
        "test-proj-clean",
    );
    assert!(
        matches!(result, Err(DeliveryError::NothingToCommit { .. })),
        "expected NothingToCommit, got {result:?}"
    );
    // A failed delivery must not transfer any ref.
    let ref_name = format!("{DELIVERY_REF_PREFIX}/{job_id}/commit");
    let show_ref = Command::new("git")
        .args(["show-ref", "--verify", "--quiet", &ref_name])
        .current_dir(&repo)
        .status()
        .unwrap();
    assert!(!show_ref.success(), "failed delivery must not transfer a ref");
}

/// The user's checkout — including its dirty state — is never touched:
/// delivery works in an isolated clean worktree, commits the patch applied
/// on the clean base, and transfers only a ref.
#[test]
#[serial]
fn delivery_leaves_user_checkout_untouched() {
    let env = TestEnv::enabled();
    let _grok_home = grok_home_guard(&env);
    let (repo, base_sha) = init_git_repo(env.work_dir());
    register_project(&env, "dirty-proj", &repo);

    // Dirty the user's checkout: a modified tracked file and an untracked
    // file. CleanTracked worktree creation must not copy either.
    std::fs::write(repo.join("README.md"), "# user dirty\n").unwrap();
    std::fs::write(repo.join("untracked.txt"), "mine\n").unwrap();

    let job_id = env.start_job("delivery-dirty-test");
    // The diff.patch rewrites README.md from its *committed* content.
    let patch = "diff --git a/README.md b/README.md\n\
         --- a/README.md\n\
         +++ b/README.md\n\
         @@ -1 +1 @@\n\
         -# Test project\n\
         +# Test project (patched)\n";
    env.service
        .write_artifact(&job_id, ArtifactKind::Diff, patch)
        .unwrap();
    let epoch = env.service.current(&job_id).unwrap().owner_epoch;
    let receipt = env
        .service
        .deliver(&job_id, &env.user(), "test:deliver:dirty", epoch, "dirty-proj")
        .expect("delivery must succeed despite a dirty user checkout");

    // User checkout byte-identical and HEAD unchanged.
    assert_eq!(
        std::fs::read_to_string(repo.join("README.md")).unwrap(),
        "# user dirty\n"
    );
    assert_eq!(
        std::fs::read_to_string(repo.join("untracked.txt")).unwrap(),
        "mine\n"
    );
    let head = {
        let output = Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&repo)
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    };
    assert_eq!(head, base_sha);

    // The delivered commit is built on the clean base plus the patch — never
    // on the user's dirty content.
    let blob = Command::new("git")
        .args(["show", format!("{}:README.md", receipt.commit_sha).as_str()])
        .current_dir(&repo)
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&blob.stdout),
        "# Test project (patched)\n"
    );
}

/// Scope enforcement: with a work packet scope of `["a.txt"]`, a patch that
/// also touches `b.txt` is applied in the worktree but only `a.txt` is
/// committed — never a blind `git add -A`.
#[test]
#[serial]
fn delivery_scope_limits_committed_paths() {
    let env = TestEnv::enabled();
    let _grok_home = grok_home_guard(&env);
    let (repo, _base_sha) = init_git_repo(env.work_dir());
    register_project(&env, "scoped-proj", &repo);
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    std::fs::write(repo.join("b.txt"), "b\n").unwrap();
    let git = |args: &[&str]| {
        Command::new("git")
            .args(args)
            .current_dir(&repo)
            .output()
            .unwrap()
    };
    assert!(git(&["add", "a.txt", "b.txt"]).status.success());
    assert!(git(&["commit", "-m", "add a and b"]).status.success());

    let job_id = env.start_job("delivery-scope-test");
    env.service
        .write_artifact_json(
            &job_id,
            ArtifactKind::WorkPacket,
            &sample_work_packet(&job_id.to_string(), "scoped-proj", vec!["a.txt".to_string()]),
        )
        .unwrap();
    let patch = "diff --git a/a.txt b/a.txt\n\
         --- a/a.txt\n\
         +++ b/a.txt\n\
         @@ -1 +1 @@\n\
         -a\n\
         +a2\n\
         diff --git a/b.txt b/b.txt\n\
         --- a/b.txt\n\
         +++ b/b.txt\n\
         @@ -1 +1 @@\n\
         -b\n\
         +b2\n";
    env.service
        .write_artifact(&job_id, ArtifactKind::Diff, patch)
        .unwrap();
    let epoch = env.service.current(&job_id).unwrap().owner_epoch;
    let receipt = env
        .service
        .deliver(&job_id, &env.user(), "test:deliver:scope", epoch, "scoped-proj")
        .expect("scoped delivery must succeed");

    let blob = |path: &str| {
        let output = git(&["show", format!("{}:{path}", receipt.commit_sha).as_str()]);
        String::from_utf8_lossy(&output.stdout).to_string()
    };
    assert_eq!(blob("a.txt"), "a2\n");
    assert_eq!(
        blob("b.txt"),
        "b\n",
        "out-of-scope change must not be committed"
    );
}

/// Ship report pointer: completing with an empty delivery_pointer fills it
/// with the delivery commit SHA (CROC-060 acceptance criterion).
#[test]
#[serial]
fn delivery_populates_ship_report_delivery_pointer() {
    let env = TestEnv::enabled();
    let _grok_home = grok_home_guard(&env);
    let (repo, _base_sha) = init_git_repo(env.work_dir());
    register_project(&env, "pointer-proj", &repo);

    let job_id = env.start_job("delivery-pointer-test");
    write_diff_patch(&env, &job_id, &repo, "feature.txt", "new feature\n");
    let epoch = env.service.current(&job_id).unwrap().owner_epoch;
    let receipt = env
        .service
        .deliver(&job_id, &env.user(), "test:deliver:pointer", epoch, "pointer-proj")
        .expect("delivery must succeed");

    let report = ShipReport {
        schema_version: SHIP_REPORT_SCHEMA_VERSION,
        outcome: "delivered".to_string(),
        behavior_change: "seed updated".to_string(),
        verification: "git show".to_string(),
        risk: "low".to_string(),
        findings: "none".to_string(),
        unresolved_items: "none".to_string(),
        delivery_pointer: String::new(), // empty → filled from the receipt
    };
    let completed = env
        .service
        .complete(&job_id, &env.user(), &report)
        .unwrap();
    assert_eq!(completed.state, JobState::Succeeded);
    assert!(
        completed.ship_report_markdown.contains(&receipt.commit_sha),
        "ship report must point at the delivery commit"
    );
}

/// The `job_deliver` coordinator tool is registered and routes delivery
/// failures (here: an unregistered project) through the lifecycle error
/// channel.
#[test]
fn job_deliver_tool_is_registered_and_fails_through_lifecycle_error() {
    let env = TestEnv::enabled();
    let tools = crate::croc::job_lifecycle::coordinator_tools::CoordinatorTools::new(&env.service);
    let specs = tools.list_tools();
    let names: Vec<&str> = specs.iter().map(|spec| spec.name.as_str()).collect();
    assert!(names.contains(&"job_deliver"));

    let job_id = env.start_job("delivery-tool-test");
    let result = tools.execute(
        "job_deliver",
        serde_json::json!({ "job_id": job_id, "project_id": "missing" }),
    );
    assert!(
        result.is_err(),
        "unregistered project must fail through the tool"
    );
}
