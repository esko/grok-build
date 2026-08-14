//! CROC-074 first-job fixture: the complete end-to-end walkthrough from
//! installation to cleanup against the public sample repository
//! (`fixtures/croc-baselines/medium`, materialized as a real git repo).
//!
//! Every C1-C3 seam is exercised in one deterministic pass: provider policy
//! preview → registration → intent/budget preview → start → live status →
//! diff → evidence → gate → repair → approval → delivery → report →
//! cleanup. Nothing here touches the network or a provider; the evaluator
//! is the fixture's own worker-visible test suite compiled with `rustc`
//! (the same offline shape `fixtures/croc-baselines/scripts/verify.sh`
//! validates, CROC-004).
//!
//! The second test captures the walkthrough as an executable transcript of
//! [`HeadlessRequest`]/`HeadlessResponse` JSON documents (CROC-069) plus
//! service-side observations; re-running every captured request against a
//! fresh runner reproduces success at every step — the property release CI
//! regenerates the transcript from.

use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;
use serde_json::{json, Value};
use serial_test::serial;
use xai_grok_config::croc_job_store::{JobId, JobState};
use xai_grok_config::croc_project_registry::ProjectRegistry;
use xai_grok_config::croc_work_packet::{
    Budgets, Decision, DecisionSource, EvaluatorStrength, ExecutionHints, Partitionability,
    ProjectRef, Risk, RiskLevel, SequentialDependency, VerificationKind, VerificationStep,
    WorkPacket, WORK_PACKET_SCHEMA_VERSION,
};

use crate::croc::job_lifecycle::artifacts::{
    ArtifactKind, ArtifactStore, DiffArtifact, TestEvidence,
};
use crate::croc::job_lifecycle::budget::{BudgetEnforcement, BudgetTracker};
use crate::croc::job_lifecycle::capability_profile::{CapabilityProfileRegistry, CapabilityRole};
use crate::croc::job_lifecycle::delivery::{DeliveryReceipt, DELIVERY_REF_PREFIX};
use crate::croc::job_lifecycle::evaluator_registry::DEFAULT_EVALUATOR_VERSION;
use crate::croc::job_lifecycle::executor::EvaluationRun;
use crate::croc::job_lifecycle::findings::{
    Finding, FindingAction, FindingCategory, FindingSeverity, FindingStatus, GateOutcome,
    GateResult,
};
use crate::croc::job_lifecycle::headless::{HeadlessRequest, HeadlessRunner, EXIT_OK};
use crate::croc::job_lifecycle::project_policy::ProjectPolicy;
use crate::croc::job_lifecycle::repair_loop::{RepairLoopConfig, RepairLoopResult, RepairOutcome};
use crate::croc::job_lifecycle::service::JobLifecycleService;
use crate::croc::job_lifecycle::ship_report::{ShipReport, SHIP_REPORT_SCHEMA_VERSION};
use crate::croc::job_lifecycle::tests::delivery_tests::{
    grok_home_guard, init_git_repo, register_project,
};
use crate::croc::job_lifecycle::tests::TestEnv;
use crate::croc::job_lifecycle::types::now_ms;

/// The registered project id for the sample repository (CROC-020).
const PROJECT_ID: &str = "c1-medium-cart";
/// The CROC-035 permitted repair scope — exactly the files the
/// known-good patch changes.
const REPAIR_SCOPE: [&str; 2] = ["src/inventory.rs", "src/pricing.rs"];
/// The coordinator-path event trail (no supervisor attach): created,
/// started, the four CROC-060 delivery boundaries, succeeded.
const PIPELINE_TRAIL: [&str; 7] = [
    "job_created",
    "job_started",
    "delivery_progress",
    "delivery_progress",
    "delivery_progress",
    "delivery_progress",
    "job_succeeded",
];

// ---------------------------------------------------------------------------
// Fixture materialization (the public sample repository)
// ---------------------------------------------------------------------------

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn medium_fixture_root() -> PathBuf {
    repo_root().join("fixtures/croc-baselines/medium")
}

fn known_good_patch() -> PathBuf {
    repo_root().join("fixtures/croc-baselines/evaluator/known-good.patch")
}

/// The worker-visible gate: compiles the fixture's `tests/visible.rs`
/// (dependency-free, `#[path]` module includes) and runs it. Exit 0 →
/// pass; the test harness exits 101 when a test fails; 2/3 → harness
/// failures (tempdir, rustc), never mislabeled as candidate code.
fn visible_tests_evaluator() -> Vec<String> {
    let script = "\
out=$(mktemp -d \"${TMPDIR:-/tmp}/croc-fixture.XXXXXX\") || exit 2
trap 'rm -rf \"$out\"' EXIT
rustc --edition=2021 --test tests/visible.rs -o \"$out/visible-test\" || exit 3
\"$out/visible-test\"";
    vec!["sh".to_string(), "-c".to_string(), script.to_string()]
}

/// Materializes the sample repository (CROC-074): the medium fixture's
/// worker-visible seed (`src/`, `tests/`, `INSTRUCTIONS.md`) as a git
/// repository at `<work>/project` with one commit. Evaluator-owned
/// material (`evaluator/`, known-good patches) never enters the repo.
/// Returns `(repo_path, seed_commit_sha)`.
fn materialize_sample_repository(env: &TestEnv) -> (PathBuf, String) {
    let fixture_root = medium_fixture_root();
    let (repo, _initial) = init_git_repo(env.work_dir());
    copy_tree(&fixture_root.join("src"), &repo.join("src"));
    copy_tree(&fixture_root.join("tests"), &repo.join("tests"));
    std::fs::copy(
        fixture_root.join("INSTRUCTIONS.md"),
        repo.join("INSTRUCTIONS.md"),
    )
    .unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "seed the sample repository"]);
    let seed_sha = git(&repo, &["rev-parse", "HEAD"]);
    (repo, seed_sha)
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let source = entry.path();
        let destination = to.join(entry.file_name());
        if source.is_dir() {
            copy_tree(&source, &destination);
        } else {
            std::fs::copy(&source, &destination).unwrap();
        }
    }
}

fn git(repo: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(args)
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

/// A pipeline service whose cwd is the sample repository (the honest
/// worker topology: evaluator and repair commands operate repo-relative).
fn pipeline_service(env: &TestEnv, cwd: &Path) -> JobLifecycleService {
    JobLifecycleService::new(env.config.clone(), env.data.clone(), cwd.to_path_buf())
}

// ---------------------------------------------------------------------------
// Intent, budget, finding, gate, evidence, report builders
// ---------------------------------------------------------------------------

/// A minimal valid work packet (CROC-030) targeting the sample project.
fn sample_work_packet(job_id: &JobId) -> WorkPacket {
    WorkPacket {
        schema_version: WORK_PACKET_SCHEMA_VERSION,
        job_id: job_id.to_string(),
        objective: "Fix the seed cart so the visible checks pass".to_string(),
        acceptance_criteria: vec!["merging the same SKU sums quantities".to_string()],
        constraints: vec![],
        explicit_exclusions: vec![],
        decisions: vec![Decision {
            id: "DEC-1".to_string(),
            text: "the delivered commit carries croc metadata trailers".to_string(),
            source: DecisionSource::Coordinator,
        }],
        open_product_questions: vec![],
        projects: vec![ProjectRef {
            id: PROJECT_ID.to_string(),
            revision: "head".to_string(),
            scope: vec!["src/inventory.rs".to_string(), "src/pricing.rs".to_string()],
        }],
        risk: Risk {
            level: RiskLevel::Low,
            rationale: "isolated delivery worktree".to_string(),
            blast_radius: vec![],
        },
        verification: vec![VerificationStep {
            kind: VerificationKind::Check,
            value: "rustc --edition=2021 --test tests/visible.rs".to_string(),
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

/// The worker's scoped auto-fix finding (CROC-034/035) behind the failed
/// gate: severity below blocker, action `auto_fix`, non-empty permitted
/// repair scope covering exactly the files the known-good patch changes.
fn auto_fix_finding() -> Finding {
    Finding {
        id: "F-1".to_string(),
        severity: FindingSeverity::Medium,
        action: FindingAction::AutoFix,
        category: FindingCategory::Correctness,
        description: "the seed cart fails the visible checks".to_string(),
        evidence: "visible suite fails on the seed (exit 101)".to_string(),
        affected_location: Some("src/inventory.rs".to_string()),
        violated_criterion: Some("merging the same SKU sums quantities".to_string()),
        permitted_repair_scope: REPAIR_SCOPE.iter().map(|s| s.to_string()).collect(),
        status: FindingStatus::Open,
    }
}

/// A valid `AutoFix` gate result: the outcome findings and the top-level
/// findings are exactly the auto-fix finding (no blockers, no ask-user —
/// so the repair loop reaches `Fixed` without escalation).
fn auto_fix_gate_result(finding: &Finding) -> GateResult {
    GateResult {
        gate_name: "tests".to_string(),
        outcome: GateOutcome::AutoFix(vec![finding.clone()]),
        findings: vec![finding.clone()],
        evaluator_version: DEFAULT_EVALUATOR_VERSION.to_string(),
        evaluated_at_ms: now_ms(),
    }
}

/// Test evidence derived from a real evaluation run: the visible suite
/// deterministically has 2 tests, of which the seed run fails 1.
fn test_evidence_from_run(run: &EvaluationRun) -> TestEvidence {
    let passed = run.exit_code == 0;
    TestEvidence {
        command: "rustc --edition=2021 --test tests/visible.rs".to_string(),
        passed,
        total_tests: 2,
        passed_tests: if passed { 2 } else { 1 },
        failed_tests: if passed { 0 } else { 1 },
        ignored_tests: 0,
        raw_output: run.stderr.clone(),
    }
}

/// The 7-field completion report (CROC-024). The `delivery_pointer` is
/// deliberately empty: `complete` fills it from the delivery receipt.
fn completion_report() -> ShipReport {
    ShipReport {
        schema_version: SHIP_REPORT_SCHEMA_VERSION,
        outcome: "delivered".to_string(),
        behavior_change: "seed cart fixed and delivered".to_string(),
        verification: "rustc --edition=2021 --test tests/visible.rs".to_string(),
        risk: "low".to_string(),
        findings: "none".to_string(),
        unresolved_items: "none".to_string(),
        delivery_pointer: String::new(),
    }
}

// ---------------------------------------------------------------------------
// Diff capture (the CROC-060 change channel)
// ---------------------------------------------------------------------------

/// Captures one file's change as the job's `diff.patch` artifact and
/// restores the working tree to its committed content: the diff artifact
/// is the delivery change channel, the gate evaluates the candidate tree
/// (which the evaluator's `#[path]` includes must still be able to read).
/// Counts are computed from the patch, so the artifact never contradicts
/// its own content.
fn capture_file_diff(
    env: &TestEnv,
    job_id: &JobId,
    repo: &Path,
    rel: &str,
    contents: &str,
) -> DiffArtifact {
    let original = std::fs::read_to_string(repo.join(rel)).unwrap();
    std::fs::write(repo.join(rel), contents).unwrap();
    let status = Command::new("git")
        .args(["add", rel])
        .current_dir(repo)
        .status()
        .unwrap();
    assert!(status.success());
    let output = Command::new("git")
        .args(["diff", "--cached", "--no-color"])
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(output.status.success());
    // Untrimmed: the patch must keep its trailing newline, or
    // `git apply` rejects the final hunk as corrupt.
    let patch = String::from_utf8_lossy(&output.stdout).into_owned();
    git(repo, &["reset", "--quiet"]);
    std::fs::write(repo.join(rel), original).unwrap();
    assert!(!patch.is_empty(), "captured diff must not be empty");
    let (additions, deletions) = count_diff_lines(&patch);
    let artifact = DiffArtifact {
        git_patch: patch,
        changed_files: vec![rel.to_string()],
        additions,
        deletions,
    };
    ArtifactStore::new(env.job_dir(job_id))
        .write_json(ArtifactKind::Diff, &artifact)
        .unwrap();
    artifact
}

/// Captures the repaired working tree as the job's `diff.patch` artifact:
/// stage `src`, diff against HEAD, unstage. The repo HEAD stays the seed
/// commit; the tree keeps the fix (delivery applies the patch in its own
/// clean worktree, CROC-060).
fn capture_fix_diff(
    env: &TestEnv,
    job_id: &JobId,
    repo: &Path,
    changed_files: Vec<String>,
) -> DiffArtifact {
    git(repo, &["add", "src"]);
    let output = Command::new("git")
        .args(["diff", "--cached", "--no-color"])
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(output.status.success());
    let patch = String::from_utf8_lossy(&output.stdout).into_owned();
    git(repo, &["reset", "--quiet"]);
    assert!(!patch.is_empty(), "captured fix diff must not be empty");
    let (additions, deletions) = count_diff_lines(&patch);
    let artifact = DiffArtifact {
        git_patch: patch,
        changed_files,
        additions,
        deletions,
    };
    ArtifactStore::new(env.job_dir(job_id))
        .write_json(ArtifactKind::Diff, &artifact)
        .unwrap();
    artifact
}

fn count_diff_lines(patch: &str) -> (usize, usize) {
    let mut additions = 0;
    let mut deletions = 0;
    for line in patch.lines() {
        if let Some(rest) = line.strip_prefix('+') {
            if !rest.starts_with('+') {
                additions += 1;
            }
        } else if let Some(rest) = line.strip_prefix('-') {
            if !rest.starts_with('-') {
                deletions += 1;
            }
        }
    }
    (additions, deletions)
}

// ---------------------------------------------------------------------------
// Delivery and completion assertions (CROC-060/024/023)
// ---------------------------------------------------------------------------

/// Asserts the CROC-060 delivery contract: receipt fields, the transferred
/// ref, the delivered commit containing the fix, and the protected user
/// checkout unchanged.
fn assert_delivery(repo: &Path, job_id: &JobId, receipt: &DeliveryReceipt, base_sha: &str) {
    assert!(!receipt.commit_sha.is_empty());
    assert_eq!(receipt.base_revision, base_sha);
    assert_eq!(receipt.unit_id, job_id.to_string());
    assert!(
        receipt.worktree_path.exists(),
        "delivery worktree must exist"
    );

    let ref_name = format!("{DELIVERY_REF_PREFIX}/{job_id}/commit");
    let status = Command::new("git")
        .args(["show-ref", "--verify", "--quiet", &ref_name])
        .current_dir(repo)
        .status()
        .unwrap();
    assert!(status.success(), "ref {ref_name} not found in project repo");

    // The delivered tree carries both fixes from the known-good patch.
    let blob = |path: &str| {
        let output = Command::new("git")
            .args(["show", format!("{}:{path}", receipt.commit_sha).as_str()])
            .current_dir(repo)
            .output()
            .unwrap();
        assert!(output.status.success());
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    assert!(
        blob("src/inventory.rs").contains("existing.quantity += quantity;"),
        "delivered inventory.rs must carry the quantity fix"
    );
    assert!(
        blob("src/pricing.rs").contains("sub * (100 - discount_percent as u64) / 100"),
        "delivered pricing.rs must carry the discount fix"
    );

    // The user's checkout is untouched: HEAD is still the seed.
    assert_eq!(
        git(repo, &["rev-parse", "HEAD"]),
        base_sha,
        "user HEAD must be unchanged by delivery"
    );
}

fn event_trail(svc: &JobLifecycleService, job_id: &JobId) -> Vec<String> {
    svc.show(job_id)
        .unwrap()
        .events
        .iter()
        .map(|event| event.event_type.clone())
        .collect()
}

// ---------------------------------------------------------------------------
// Test 1: the complete first-job pipeline
// ---------------------------------------------------------------------------

#[test]
#[serial]
fn first_job_fixture_full_pipeline() {
    let env = TestEnv::enabled();
    let _grok_home = grok_home_guard(&env);
    let (repo, base_sha) = materialize_sample_repository(&env);
    register_project(&env, PROJECT_ID, &repo);
    let svc = pipeline_service(&env, &repo);

    // 1. Provider policy preview (CROC-070): the dry run explains instead
    // of blocking; the same request against a denied provider fails closed.
    let profiles = CapabilityProfileRegistry::default_profiles();
    let capability = profiles
        .resolve(CapabilityRole::Worker)
        .expect("default worker capability profile");
    let evaluation = svc
        .enforce_project_policy(&ProjectPolicy::default(), "xai", capability, true)
        .unwrap();
    assert!(evaluation.passed, "{}", evaluation.dry_run_explanation);
    assert!(
        evaluation
            .dry_run_explanation
            .contains("provider policy: allowed=any, denied=none"),
        "{}",
        evaluation.dry_run_explanation
    );
    let mut denied = ProjectPolicy::default();
    denied.denied_providers.push("xai".to_string());
    assert!(
        svc.enforce_project_policy(&denied, "xai", capability, false)
            .is_err(),
        "a denied provider must fail closed"
    );

    // 2. Registration (CROC-020): the sample repository is registered
    // before any job; the registry persists it.
    let registry = ProjectRegistry::new(env.config.clone());
    let projects = registry.list().unwrap();
    assert!(
        projects
            .iter()
            .any(|project| project.id.as_str() == PROJECT_ID),
        "the sample repository must be registered"
    );

    // 3. Intent/budget preview (CROC-030/038): the work packet carries the
    // objective, criteria, and budgets; the tracker previews the limits
    // before any spend, and the service enforces the same limits.
    let started = svc
        .start(
            &env.user(),
            "first-job:start",
            "first-job",
            "fix the seed cart so the visible checks pass",
            json!({
                "project": PROJECT_ID,
                "budgets": { "max_cost_usd": 1.0, "max_agents": 1, "max_wall_seconds": 60 },
            }),
        )
        .unwrap();
    let job_id = started.job_id;

    // The work packet artifact is persisted under the started job (the
    // intent design existed before start; the job is what it targets).
    let work_packet = sample_work_packet(&job_id);
    svc.write_artifact_json(&job_id, ArtifactKind::WorkPacket, &work_packet)
        .unwrap();
    let mut tracker = BudgetTracker::new(
        BudgetEnforcement::from_budgets(&work_packet.budgets),
        now_ms(),
    );
    svc.assert_within_budget(&tracker).unwrap();
    tracker.record_cost(0.25);
    tracker.record_tokens(12_000);
    svc.assert_within_budget(&tracker).unwrap();
    assert_eq!(tracker.cost_usd(), 0.25);

    // 4. Start (CROC-022 `job_start`): the job is Running with the intent
    // carried in metadata.
    let view = svc.show(&job_id).unwrap();
    assert_eq!(view.state, JobState::Running);
    let metadata = view.metadata.as_ref().expect("start carries metadata");
    assert_eq!(metadata.name, "first-job");
    assert_eq!(
        metadata.intent,
        "fix the seed cart so the visible checks pass"
    );
    assert_eq!(
        event_trail(&svc, &job_id),
        ["job_created", "job_started"],
        "a started job shows exactly its genesis events"
    );

    // 5. Diff (CROC-060 change channel): the worker's first change fixes
    // only the visible failure (the quantity-sum bug). The artifact is the
    // channel; the gate evaluates the candidate tree.
    let seed_inventory =
        std::fs::read_to_string(medium_fixture_root().join("src/inventory.rs")).unwrap();
    let first_attempt = seed_inventory.replacen(
        "existing.quantity = quantity;",
        "existing.quantity += quantity;",
        1,
    );
    let first_diff = capture_file_diff(&env, &job_id, &repo, "src/inventory.rs", &first_attempt);
    assert_eq!(
        first_diff.changed_files,
        vec!["src/inventory.rs".to_string()]
    );
    assert_eq!(first_diff.additions, 1);
    assert_eq!(first_diff.deletions, 1);

    // 6. Evidence (CROC-034): the worker's verification run against the
    // seed tree — one of the two visible tests fails.
    let initial = svc
        .run_evaluator(
            &job_id,
            &visible_tests_evaluator(),
            "tests",
            DEFAULT_EVALUATOR_VERSION,
        )
        .unwrap();
    assert_eq!(initial.exit_code, 101, "the seed deterministically fails");
    let failing_evidence = test_evidence_from_run(&initial);
    failing_evidence.validate().unwrap();
    svc.write_artifact_json(&job_id, ArtifactKind::TestEvidence, &failing_evidence)
        .unwrap();

    // 7. Gate (CROC-033): the failing result is recorded and the repair
    // loop escalates to human review — a failed gate never triggers
    // repair and never silently passes (CROC-035/037).
    assert!(
        !svc.has_infrastructure_failure(&job_id).unwrap(),
        "a fixture test failure must not classify as infrastructure"
    );
    svc.record_gate_result(&job_id, &initial.gate_result)
        .unwrap();
    let stock = svc
        .run_repair_loop(&job_id, &RepairLoopConfig::default(), |_| {
            unreachable!("a failed gate never triggers repair")
        })
        .unwrap();
    assert!(
        matches!(stock, RepairLoopResult::Escalated { .. }),
        "a failed gate must escalate to human review: {stock:?}"
    );

    // 8. Repair (CROC-035): the worker records the scoped auto-fix finding,
    // and the repair loop applies the known-good patch through the
    // CROC-033 executor (scope-enforced), reruns the gate (exit 0 →
    // pass), and returns Fixed.
    let finding = auto_fix_finding();
    finding.validate().unwrap();
    svc.write_artifact_json(&job_id, ArtifactKind::Finding, &finding)
        .unwrap();
    svc.record_gate_result(&job_id, &auto_fix_gate_result(&finding))
        .unwrap();
    let mut apply = vec!["git".to_string(), "apply".to_string()];
    apply.push("-p2".to_string());
    apply.push(known_good_patch().to_string_lossy().into_owned());
    let scope: Vec<String> = REPAIR_SCOPE.iter().map(|s| s.to_string()).collect();
    let loop_result = svc
        .run_repair_loop(&job_id, &RepairLoopConfig::default(), |findings| {
            assert_eq!(findings.len(), 1);
            assert_eq!(findings[0].id, "F-1");
            let repair = svc
                .run_repair(&job_id, &apply, &scope)
                .map_err(|error| error.to_string())?;
            let rerun = svc
                .run_evaluator(
                    &job_id,
                    &visible_tests_evaluator(),
                    "tests",
                    DEFAULT_EVALUATOR_VERSION,
                )
                .map_err(|error| error.to_string())?;
            Ok((repair.changed_paths, rerun.gate_result))
        })
        .unwrap();
    let repaired = match &loop_result {
        RepairLoopResult::Repaired { outcome, attempts } => {
            assert_eq!(*outcome, RepairOutcome::Fixed, "{loop_result:?}");
            attempts
        }
        other => panic!("expected Repaired(Fixed), got {other:?}"),
    };
    assert_eq!(repaired.len(), 1);
    assert_eq!(
        repaired[0].changed_paths, scope,
        "repair must change exactly the scoped paths"
    );

    // The passing rerun is now the canonical gate result, and the repair
    // loop classifies a pass as NotNeeded.
    let gate: GateResult = ArtifactStore::new(env.job_dir(&job_id))
        .read_json(ArtifactKind::GateResult)
        .unwrap()
        .expect("gate result artifact must exist");
    assert!(gate.outcome.is_pass(), "gate must pass after repair");
    let pass_loop = svc
        .run_repair_loop(&job_id, &RepairLoopConfig::default(), |_| {
            unreachable!("a passing gate needs no repair")
        })
        .unwrap();
    assert!(
        matches!(pass_loop, RepairLoopResult::NotNeeded),
        "a passing gate must need no repair: {pass_loop:?}"
    );

    // Evidence updated to the passing rerun (last-wins artifact), and the
    // diff artifact overwritten with the full fix — the change channel the
    // delivery will commit.
    let rerun_evidence = test_evidence_from_run(
        &svc.run_evaluator(
            &job_id,
            &visible_tests_evaluator(),
            "tests",
            DEFAULT_EVALUATOR_VERSION,
        )
        .unwrap(),
    );
    rerun_evidence.validate().unwrap();
    svc.write_artifact_json(&job_id, ArtifactKind::TestEvidence, &rerun_evidence)
        .unwrap();
    let fixed_diff = capture_fix_diff(
        &env,
        &job_id,
        &repo,
        REPAIR_SCOPE.iter().map(|s| s.to_string()).collect(),
    );
    assert_eq!(fixed_diff.changed_files, scope);
    assert_eq!(fixed_diff.additions, 2);
    assert_eq!(fixed_diff.deletions, 2);

    // 9. Approval (CROC-036): the approval artifact is recorded durably
    // and read back through the live view.
    let approval = svc
        .approve(
            &job_id,
            "first-job-approver",
            "approved",
            "fixture walkthrough",
        )
        .unwrap();
    assert_eq!(approval.approver, "first-job-approver");
    let view = svc.show(&job_id).unwrap();
    assert_eq!(view.approvals.len(), 1);
    assert_eq!(view.approvals[0].decision, "approved");

    // 10. Delivery (CROC-060): the fix is committed in an isolated clean
    // worktree with croc metadata trailers, and the receipt is durable.
    let epoch = svc.current(&job_id).unwrap().owner_epoch;
    let receipt = svc
        .deliver(&job_id, &env.user(), "first-job:deliver", epoch, PROJECT_ID)
        .unwrap();
    assert_delivery(&repo, &job_id, &receipt, &base_sha);
    let commit_msg = git(&repo, &["log", "-1", "--format=%B", &receipt.commit_sha]);
    assert!(commit_msg.contains(&format!("Croc-Job-Id: {job_id}")));
    assert!(commit_msg.contains("Croc-Schema-Version: 1"));
    // The objective trailer prefers the work packet's objective (CROC-060),
    // with the start intent as the fallback.
    assert!(
        commit_msg.contains("Croc-Intent-Objective: Fix the seed cart so the visible checks pass")
    );
    let store = ArtifactStore::new(env.job_dir(&job_id));
    let restored: DeliveryReceipt = store
        .read_json(ArtifactKind::DeliveryReceipt)
        .unwrap()
        .expect("receipt artifact must exist");
    assert_eq!(restored.commit_sha, receipt.commit_sha);

    // 11. Report (CROC-024): completion publishes the 7-field ship report
    // and transitions the job to Succeeded; the empty delivery_pointer is
    // filled from the receipt.
    let completed = svc
        .complete(&job_id, &env.user(), &completion_report())
        .unwrap();
    assert_eq!(completed.state, JobState::Succeeded);
    assert!(
        completed.ship_report_markdown.contains(&receipt.commit_sha),
        "ship report must point at the delivery commit"
    );
    let view = svc.show(&job_id).unwrap();
    assert_eq!(view.state, JobState::Succeeded);
    assert!(view.ship_report_present);

    // 12. Cleanup (CROC-023): reconciliation finds no abandoned deliveries
    // and no orphaned worktrees (the delivered job keeps its worktree by
    // design; nothing else references or leaks one).
    let report = svc.reconcile().unwrap();
    assert!(
        report.is_empty(),
        "reconcile must find nothing to clean: {report:?}"
    );

    // The full event trail is exactly the pipeline: genesis, four delivery
    // boundaries, success — no surprises.
    assert_eq!(event_trail(&svc, &job_id), PIPELINE_TRAIL);
}

// ---------------------------------------------------------------------------
// Test 2: the captured walkthrough transcript
// ---------------------------------------------------------------------------

/// One captured walkthrough step: a headless request/response pair
/// (machine JSON, re-executable) or a service-side observation note.
/// Serialized so the transcript can be written to disk and regenerated
/// by release CI.
#[derive(Debug, Clone, Serialize)]
struct TranscriptEntry {
    /// Stable phase name (provider, registration, intent_budget, start,
    /// status, diff, evidence, gate, repair, approval, delivery, report,
    /// cleanup, export).
    phase: String,
    /// The raw headless request document, when this step is headless.
    #[serde(skip_serializing_if = "Option::is_none")]
    request: Option<Value>,
    /// The raw headless response document, when this step is headless.
    #[serde(skip_serializing_if = "Option::is_none")]
    response: Option<Value>,
    /// A service-side observation (no headless surface for this seam).
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
}

fn service_step(phase: &str, note: String) -> TranscriptEntry {
    TranscriptEntry {
        phase: phase.to_string(),
        request: None,
        response: None,
        note: Some(note),
    }
}

/// Executes one headless request, captures request and response documents
/// into the transcript, and asserts the stable machine contract: exit 0,
/// success, no prose. Returns the parsed response.
fn headless_step(
    runner: &HeadlessRunner,
    transcript: &mut Vec<TranscriptEntry>,
    phase: &str,
    request: HeadlessRequest,
) -> Value {
    let request_json = serde_json::to_string(&request).unwrap();
    let response_json = runner.execute_json(&request_json);
    assert_eq!(
        response_json.lines().count(),
        1,
        "headless output is exactly one JSON document"
    );
    let response: Value = serde_json::from_str(&response_json).unwrap();
    assert_eq!(response["exit_code"], EXIT_OK, "{phase}: {response_json}");
    assert_eq!(response["success"], true, "{phase}: {response_json}");
    assert_eq!(response["error"], Value::Null, "{phase}: {response_json}");
    let text = serde_json::to_string(&response).unwrap();
    assert!(!text.contains("message"), "{phase}: no prose field");
    transcript.push(TranscriptEntry {
        phase: phase.to_string(),
        request: Some(serde_json::from_str(&request_json).unwrap()),
        response: Some(response.clone()),
        note: None,
    });
    response
}

fn headless_runner(env: &TestEnv) -> HeadlessRunner {
    HeadlessRunner::new(JobLifecycleService::new(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
    ))
}

#[test]
#[serial]
fn first_job_fixture_captured_walkthrough() {
    let env = TestEnv::enabled();
    let _grok_home = grok_home_guard(&env);
    let (repo, base_sha) = materialize_sample_repository(&env);
    register_project(&env, PROJECT_ID, &repo);
    let svc = pipeline_service(&env, &repo);
    let runner = headless_runner(&env);
    let mut transcript: Vec<TranscriptEntry> = Vec::new();

    // Provider policy preview (CROC-070): dry run explains, denial blocks.
    let profiles = CapabilityProfileRegistry::default_profiles();
    let capability = profiles
        .resolve(CapabilityRole::Worker)
        .expect("default worker capability profile");
    let evaluation = svc
        .enforce_project_policy(&ProjectPolicy::default(), "xai", capability, true)
        .unwrap();
    assert!(evaluation.passed);
    transcript.push(service_step(
        "provider",
        format!("policy dry run passed: {}", evaluation.dry_run_explanation),
    ));
    let mut denied = ProjectPolicy::default();
    denied.denied_providers.push("xai".to_string());
    assert!(svc
        .enforce_project_policy(&denied, "xai", capability, false)
        .is_err());
    transcript.push(service_step(
        "provider",
        "denied provider fails closed (no silent fallback)".to_string(),
    ));

    // Registration (CROC-020).
    let registry = ProjectRegistry::new(env.config.clone());
    assert!(registry
        .list()
        .unwrap()
        .iter()
        .any(|project| project.id.as_str() == PROJECT_ID));
    transcript.push(service_step(
        "registration",
        format!("project '{PROJECT_ID}' registered at {}", repo.display()),
    ));

    // Start (CROC-069 headless): the genesis request is the transcript's
    // first machine document and becomes the job's request document.
    let started = headless_step(
        &runner,
        &mut transcript,
        "start",
        HeadlessRequest {
            operation: "start".to_string(),
            job_id: None,
            idempotency_key: "fixture:walkthrough:start".to_string(),
            params: json!({
                "name": "first-job-walkthrough",
                "intent": "fix the seed cart so the visible checks pass",
                "parameters": { "project": PROJECT_ID },
            }),
        },
    );
    let job_id: JobId = started["data"]["job_id"]
        .as_str()
        .expect("start data carries a machine-readable job_id")
        .parse()
        .unwrap();
    assert_eq!(started["data"]["state"], "running");

    // Intent/budget preview (CROC-030/038): the work packet targets the
    // started job; the tracker previews the limits the service enforces.
    let work_packet = sample_work_packet(&job_id);
    svc.write_artifact_json(&job_id, ArtifactKind::WorkPacket, &work_packet)
        .unwrap();
    let mut tracker = BudgetTracker::new(
        BudgetEnforcement::from_budgets(&work_packet.budgets),
        now_ms(),
    );
    svc.assert_within_budget(&tracker).unwrap();
    tracker.record_cost(0.25);
    svc.assert_within_budget(&tracker).unwrap();
    transcript.push(service_step(
        "intent_budget",
        format!(
            "work packet budgets previewed (${:.2}/$1.00, {} agent, {}s) and enforced",
            tracker.cost_usd(),
            work_packet.budgets.max_agents,
            work_packet.budgets.max_wall_seconds,
        ),
    ));

    // Live status (CROC-069 observe): the genesis events are observable
    // immediately, before any artifact exists.
    let observed = headless_step(
        &runner,
        &mut transcript,
        "status",
        HeadlessRequest {
            operation: "observe".to_string(),
            job_id: Some(job_id),
            idempotency_key: String::new(),
            params: json!({}),
        },
    );
    assert_eq!(observed["data"]["state"], "running");
    assert_eq!(observed["data"]["event_count"], 2);
    assert_eq!(observed["data"]["events"][0]["event_type"], "job_created");
    assert_eq!(observed["data"]["events"][1]["event_type"], "job_started");

    // Diff (CROC-060 change channel): the worker's first change — fixes
    // only the visible failure; the working tree stays the clean seed.
    let seed_inventory =
        std::fs::read_to_string(medium_fixture_root().join("src/inventory.rs")).unwrap();
    let first_attempt = seed_inventory.replacen(
        "existing.quantity = quantity;",
        "existing.quantity += quantity;",
        1,
    );
    let first_diff = capture_file_diff(&env, &job_id, &repo, "src/inventory.rs", &first_attempt);
    transcript.push(service_step(
        "diff",
        format!(
            "worker diff captured: {} (+{} -{})",
            first_diff.changed_files.join(", "),
            first_diff.additions,
            first_diff.deletions,
        ),
    ));

    // Evidence (CROC-034): the worker's verification run fails on the
    // seed tree — one of the two visible tests.
    let initial = svc
        .run_evaluator(
            &job_id,
            &visible_tests_evaluator(),
            "tests",
            DEFAULT_EVALUATOR_VERSION,
        )
        .unwrap();
    assert_eq!(initial.exit_code, 101);
    let failing_evidence = test_evidence_from_run(&initial);
    failing_evidence.validate().unwrap();
    svc.write_artifact_json(&job_id, ArtifactKind::TestEvidence, &failing_evidence)
        .unwrap();
    transcript.push(service_step(
        "evidence",
        format!(
            "test evidence recorded: {}/{} passed (exit {})",
            failing_evidence.passed_tests, failing_evidence.total_tests, initial.exit_code,
        ),
    ));

    // Gate (CROC-033/035): the failing gate escalates to human review —
    // never silently accepted, never misclassified as infrastructure.
    assert!(!svc.has_infrastructure_failure(&job_id).unwrap());
    svc.record_gate_result(&job_id, &initial.gate_result)
        .unwrap();
    let stock = svc
        .run_repair_loop(&job_id, &RepairLoopConfig::default(), |_| {
            unreachable!("a failed gate never triggers repair")
        })
        .unwrap();
    assert!(matches!(stock, RepairLoopResult::Escalated { .. }));
    transcript.push(service_step(
        "gate",
        "gate 'tests' failed (exit 101): repair loop escalated to human review".to_string(),
    ));

    // Repair (CROC-035): the scoped auto-fix finding, the scope-bounded
    // repair through the CROC-033 executor, and the passing gate rerun.
    let finding = auto_fix_finding();
    finding.validate().unwrap();
    svc.write_artifact_json(&job_id, ArtifactKind::Finding, &finding)
        .unwrap();
    svc.record_gate_result(&job_id, &auto_fix_gate_result(&finding))
        .unwrap();
    let mut apply = vec!["git".to_string(), "apply".to_string()];
    apply.push("-p2".to_string());
    apply.push(known_good_patch().to_string_lossy().into_owned());
    let scope: Vec<String> = REPAIR_SCOPE.iter().map(|s| s.to_string()).collect();
    let loop_result = svc
        .run_repair_loop(&job_id, &RepairLoopConfig::default(), |findings| {
            let repair = svc
                .run_repair(&job_id, &apply, &scope)
                .map_err(|error| error.to_string())?;
            let rerun = svc
                .run_evaluator(
                    &job_id,
                    &visible_tests_evaluator(),
                    "tests",
                    DEFAULT_EVALUATOR_VERSION,
                )
                .map_err(|error| error.to_string())?;
            Ok((repair.changed_paths, rerun.gate_result))
        })
        .unwrap();
    let attempts = match &loop_result {
        RepairLoopResult::Repaired { outcome, attempts } => {
            assert_eq!(*outcome, RepairOutcome::Fixed, "{loop_result:?}");
            attempts
        }
        other => panic!("expected Repaired(Fixed), got {other:?}"),
    };
    assert_eq!(attempts[0].changed_paths, scope);
    // Evidence and diff updated to the fixed state (last-wins artifacts):
    // the evidence now passes and the change channel carries the full fix.
    let rerun = svc
        .run_evaluator(
            &job_id,
            &visible_tests_evaluator(),
            "tests",
            DEFAULT_EVALUATOR_VERSION,
        )
        .unwrap();
    assert_eq!(rerun.exit_code, 0, "retry gate must exit 0 (pass)");
    let passing_evidence = test_evidence_from_run(&rerun);
    passing_evidence.validate().unwrap();
    svc.write_artifact_json(&job_id, ArtifactKind::TestEvidence, &passing_evidence)
        .unwrap();
    let fixed_diff = capture_fix_diff(
        &env,
        &job_id,
        &repo,
        REPAIR_SCOPE.iter().map(|s| s.to_string()).collect(),
    );
    transcript.push(service_step(
        "repair",
        format!(
            "auto-fix F-1 repaired in 1 attempt: gate rerun exit 0 (pass), \
             evidence updated, diff updated ({} +{} -{})",
            fixed_diff.changed_files.join(", "),
            fixed_diff.additions,
            fixed_diff.deletions,
        ),
    ));

    // Approval (CROC-069 headless approve, CROC-036 policy).
    let approved = headless_step(
        &runner,
        &mut transcript,
        "approval",
        HeadlessRequest {
            operation: "approve".to_string(),
            job_id: Some(job_id),
            idempotency_key: "fixture:walkthrough:approve".to_string(),
            params: json!({ "approver": "fixture-approver", "decision": "approved" }),
        },
    );
    assert_eq!(approved["data"]["approved"], true);

    // Delivery (CROC-060): the git commit with metadata trailers.
    let epoch = svc.current(&job_id).unwrap().owner_epoch;
    let receipt = svc
        .deliver(
            &job_id,
            &env.user(),
            "fixture:walkthrough:deliver",
            epoch,
            PROJECT_ID,
        )
        .unwrap();
    assert_delivery(&repo, &job_id, &receipt, &base_sha);
    transcript.push(service_step(
        "delivery",
        format!(
            "delivered commit {} (ref {DELIVERY_REF_PREFIX}/{job_id}/commit)",
            receipt.commit_sha
        ),
    ));

    // Report (CROC-069 headless deliver, CROC-024): completion publishes
    // the 7-field ship report and succeeds the job; the report points at
    // the delivery commit.
    let mut report = completion_report();
    report.delivery_pointer = receipt.commit_sha.clone();
    let delivered = headless_step(
        &runner,
        &mut transcript,
        "report",
        HeadlessRequest {
            operation: "deliver".to_string(),
            job_id: Some(job_id),
            idempotency_key: "fixture:walkthrough:report".to_string(),
            params: json!({ "report": report }),
        },
    );
    assert_eq!(delivered["data"]["state"], "succeeded");
    assert_eq!(delivered["data"]["ship_report"], "ship_report.md");
    assert_eq!(
        delivered["data"]["schema_version"],
        SHIP_REPORT_SCHEMA_VERSION
    );

    // Cleanup (CROC-023): reconciliation finds no abandoned deliveries
    // and no orphaned worktrees.
    let reconcile = svc.reconcile().unwrap();
    assert!(reconcile.is_empty(), "{reconcile:?}");
    transcript.push(service_step(
        "cleanup",
        "reconcile: no abandoned delivery worktrees, no orphans".to_string(),
    ));

    // Live status after completion: the succeeded state, the artifacts,
    // and the request document are all observable.
    let final_status = headless_step(
        &runner,
        &mut transcript,
        "status_final",
        HeadlessRequest {
            operation: "observe".to_string(),
            job_id: Some(job_id),
            idempotency_key: String::new(),
            params: json!({}),
        },
    );
    assert_eq!(final_status["data"]["state"], "succeeded");
    assert_eq!(final_status["data"]["ship_report_present"], true);
    let artifacts = final_status["data"]["artifacts"].as_array().unwrap();
    let kinds: Vec<&str> = artifacts
        .iter()
        .map(|artifact| artifact["kind"].as_str().unwrap())
        .collect();
    for expected in [
        "work_packet",
        "diff",
        "test_evidence",
        "gate_result",
        "finding",
        "approval",
        "delivery_receipt",
        "ship_report",
    ] {
        assert!(
            kinds.contains(&expected),
            "missing artifact {expected}: {kinds:?}"
        );
    }

    // Export (CROC-069): the full machine-readable history is one JSONL
    // document per event, in order.
    let exported = headless_step(
        &runner,
        &mut transcript,
        "export",
        HeadlessRequest {
            operation: "export".to_string(),
            job_id: Some(job_id),
            idempotency_key: String::new(),
            params: json!({}),
        },
    );
    assert_eq!(exported["data"]["exported_count"], 7);
    let path = exported["data"]["path"].as_str().unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    let event_types: Vec<String> = text
        .lines()
        .map(|line| {
            let event: Value = serde_json::from_str(line).expect("every line is one JSON event");
            event["event_type"]
                .as_str()
                .expect("event_type is a string")
                .to_string()
        })
        .collect();
    assert_eq!(event_types, PIPELINE_TRAIL);

    // The transcript covers the whole walkthrough in order.
    let phases: Vec<&str> = transcript
        .iter()
        .map(|entry| entry.phase.as_str())
        .collect();
    assert_eq!(
        phases,
        [
            "provider",
            "provider",
            "registration",
            "start",
            "intent_budget",
            "status",
            "diff",
            "evidence",
            "gate",
            "repair",
            "approval",
            "delivery",
            "report",
            "cleanup",
            "status_final",
            "export",
        ]
    );

    // The transcript is executable: re-issuing every captured request
    // document against a fresh runner reproduces success at every step —
    // the property release CI regenerates the transcript with. Durable
    // semantics make this safe: the start request dedups to its job,
    // approval is last-wins, and the report retry is an idempotent no-op.
    let fresh = headless_runner(&env);
    for entry in &transcript {
        let Some(request) = &entry.request else {
            continue;
        };
        let response_json = fresh.execute_json(&serde_json::to_string(request).unwrap());
        let response: Value = serde_json::from_str(&response_json).unwrap();
        assert_eq!(
            response["exit_code"], EXIT_OK,
            "re-issuing phase '{}' must succeed: {response_json}",
            entry.phase
        );
        assert_eq!(response["success"], true, "phase '{}'", entry.phase);
    }

    // The transcript serializes (release CI can persist it) and carries
    // exactly the captured machine documents.
    let serialized = serde_json::to_string_pretty(&transcript).unwrap();
    assert!(serialized.contains("\"phase\": \"start\""));
    assert!(serialized.contains("\"phase\": \"report\""));
}
