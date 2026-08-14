//! CROC-004 baseline runs: end-to-end job flow against the CROC-002
//! fixture repositories.
//!
//! Each test is a deterministic baseline: a stock pipeline run
//! (`start → evaluate → repair classification → scope-bounded repair →
//! approve → deliver → complete`) against a fixture materialized as a
//! real git repository, repeated three times per configuration, with
//! versioned run records whose canonical metadata must be byte-identical
//! across repetitions (runtime observations — wall timings, timestamps,
//! commit SHAs, job ids, worktree paths — are the only excluded fields).
//!
//! Matrix mapping (see `fixtures/croc-baselines/matrix.json`):
//! - `direct-small-<n>` — stock single-agent configuration, small fixture
//!   (`fixtures/croc-evaluation/seed`, `c1-small-release-branch`);
//! - `orchestrator-medium-<n>` — built-in orchestrator configuration,
//!   medium fixture (`fixtures/croc-baselines/medium`, `c1-medium-cart`):
//!   CROC-030 work packet → CROC-032 topology plan → fan-out →
//!   gather → repair → approve → deliver → complete;
//! - `interruption-direct-<n>` — medium fixture, `start` and `resume`
//!   phases under one trial id: the pipeline is killed after the
//!   pre-delivery durable boundary (gate result, approval, and diff
//!   artifacts all persisted), restarted, reconciled (CROC-023),
//!   re-fenced (CROC-021), and resumed to completion.
//!
//! The evaluator is the fixture's own worker-visible test suite compiled
//! with `rustc --edition=2021 --test tests/visible.rs` and run inside the
//! fixture repository — the fixtures are dependency-free by contract (no
//! `Cargo.toml`), the same shape the shell verifiers
//! (`fixtures/*/scripts/verify.sh`) validate. Repair applies the
//! evaluator-owned known-good patch through the CROC-033 executor with
//! CROC-035 scope enforcement; the changed paths must be exactly the
//! patch's files. Delivery is the real CROC-060 git delivery into an
//! isolated worktree of the registered project.
//!
//! No provider or network call happens anywhere in this module; these are
//! offline measurements of Croc pipeline machinery, never live stock-agent
//! baselines (see the CROC-004 intent doc, version 2 amendment).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use serial_test::serial;
use xai_grok_config::croc_job_store::{JobId, JobState, JobStoreError};
use xai_grok_config::croc_project_registry::{AddProjectRequest, ProjectRegistry, ProjectRisk};
use xai_grok_config::croc_work_packet::{
    Budgets, Decision, DecisionSource, EvaluatorStrength, ExecutionHints, Partitionability,
    ProjectRef, Risk, RiskLevel, SequentialDependency, VerificationKind, VerificationStep,
    WORK_PACKET_SCHEMA_VERSION, WorkPacket,
};

use crate::croc::job_lifecycle::artifacts::{ArtifactKind, ArtifactStore, DiffArtifact};
use crate::croc::job_lifecycle::delivery::{DELIVERY_REF_PREFIX, DeliveryError, DeliveryReceipt};
use crate::croc::job_lifecycle::evaluator_registry::DEFAULT_EVALUATOR_VERSION;
use crate::croc::job_lifecycle::events::FIELD_DELIVERY_STAGE;
use crate::croc::job_lifecycle::executor::{EvaluationRun, run_evaluator};
use crate::croc::job_lifecycle::findings::{GateOutcome, GateResult};
use crate::croc::job_lifecycle::repair_loop::{RepairLoopConfig, RepairLoopResult};
use crate::croc::job_lifecycle::service::{fnv1a_hex, JobLifecycleService};
use crate::croc::job_lifecycle::ship_report::{SHIP_REPORT_SCHEMA_VERSION, ShipReport};
use crate::croc::job_lifecycle::supervisor::{
    Supervisor, SupervisorDriver, SupervisorEvent, SupervisorMode,
};
use crate::croc::job_lifecycle::topology::{PartitionStrategy, TopologyPlan};
use crate::croc::job_lifecycle::JobEventType;
use crate::croc::job_lifecycle::tests::TestEnv;

use super::delivery_tests::{grok_home_guard, init_git_repo, register_project};

/// One core fixture of the CROC-004 corpus plus its evaluator-owned
/// repair material (never copied into the materialized repository).
struct FixtureSpec {
    fixture_id: &'static str,
    fixture_root: PathBuf,
    patch_path: PathBuf,
    /// Extra `git apply` args before the patch path (`-p2` for patches
    /// written against the fixtures root, like the medium patch).
    apply_args: Vec<String>,
    /// The CROC-035 permitted repair scope and expected changed paths
    /// (repo-relative).
    repair_scope: Vec<String>,
    /// Files the delivered commit must carry the fix in.
    delivered_files: Vec<String>,
    /// `(path, needle)` the delivered commit's tree must contain.
    fixed_blob: (&'static str, &'static str),
}

fn small_fixture() -> FixtureSpec {
    let root = repo_root();
    FixtureSpec {
        fixture_id: "c1-small-release-branch",
        fixture_root: root.join("fixtures/croc-evaluation/seed"),
        patch_path: root.join("fixtures/croc-evaluation/evaluator/known-good.patch"),
        apply_args: Vec::new(),
        repair_scope: vec!["src/branch.rs".to_string()],
        delivered_files: vec!["src/branch.rs".to_string()],
        fixed_blob: ("src/branch.rs", "strip_prefix"),
    }
}

fn medium_fixture() -> FixtureSpec {
    let root = repo_root();
    FixtureSpec {
        fixture_id: "c1-medium-cart",
        fixture_root: root.join("fixtures/croc-baselines/medium"),
        patch_path: root.join("fixtures/croc-baselines/evaluator/known-good.patch"),
        apply_args: vec!["-p2".to_string()],
        repair_scope: vec![
            "src/inventory.rs".to_string(),
            "src/pricing.rs".to_string(),
        ],
        delivered_files: vec![
            "src/inventory.rs".to_string(),
            "src/pricing.rs".to_string(),
        ],
        fixed_blob: ("src/inventory.rs", "+= quantity"),
    }
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

// ---------------------------------------------------------------------------
// Evaluator and driver
// ---------------------------------------------------------------------------

/// The worker-visible gate: compiles the fixture's `tests/visible.rs`
/// (dependency-free, `#[path]` module includes) and runs it. Exit 0 →
/// pass; the test harness exits 101 when a test fails; 2/3 → harness
/// failures (tempdir, rustc), never mislabeled as candidate code.
fn visible_tests_evaluator() -> Vec<String> {
    let script = "\
out=$(mktemp -d \"${TMPDIR:-/tmp}/croc-baseline.XXXXXX\") || exit 2
trap 'rm -rf \"$out\"' EXIT
rustc --edition=2021 --test tests/visible.rs -o \"$out/visible-test\" || exit 3
\"$out/visible-test\"";
    vec!["sh".to_string(), "-c".to_string(), script.to_string()]
}

/// Deterministic evaluation seam for the CROC-063 supervisor: runs the
/// fixture gate in the fixture repository, exactly like the stock default
/// driver dispatches its first registered evaluator.
struct VisibleTestsDriver {
    cwd: PathBuf,
    command: Vec<String>,
}

impl VisibleTestsDriver {
    fn new(cwd: PathBuf) -> Self {
        Self {
            cwd,
            command: visible_tests_evaluator(),
        }
    }
}

impl SupervisorDriver for VisibleTestsDriver {
    fn evaluate(&mut self, job_id: &JobId) -> Result<GateResult, String> {
        let run = run_evaluator(
            job_id,
            &self.cwd,
            &self.command,
            "tests",
            DEFAULT_EVALUATOR_VERSION,
        )
        .map_err(|error| error.to_string())?;
        Ok(run.gate_result)
    }
}

// ---------------------------------------------------------------------------
// Fixture materialization and git helpers
// ---------------------------------------------------------------------------

/// A deterministic pipeline service whose cwd is the fixture repository
/// (the honest worker topology: evaluator and repair commands operate
/// repo-relative).
fn pipeline_service(env: &TestEnv, cwd: &Path) -> JobLifecycleService {
    JobLifecycleService::new(env.config.clone(), env.data.clone(), cwd.to_path_buf())
}

/// Materializes the worker-visible seed (src/, tests/, INSTRUCTIONS.md)
/// as a git repository at `<work>/project` with one commit. Evaluator-owned
/// material (`evaluator/`, known-good patches) never enters the repo.
/// Returns `(repo_path, seed_commit_sha)`.
fn materialize_fixture(env: &TestEnv, fixture_root: &Path) -> (PathBuf, String) {
    let (repo, _initial) = init_git_repo(env.work_dir());
    copy_tree(&fixture_root.join("src"), &repo.join("src"));
    copy_tree(&fixture_root.join("tests"), &repo.join("tests"));
    std::fs::copy(fixture_root.join("INSTRUCTIONS.md"), repo.join("INSTRUCTIONS.md")).unwrap();
    git(&repo, &["add", "."]);
    git(&repo, &["commit", "-m", "seed fixture"]);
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

/// A stable fixture digest: FNV-1a over sorted (relative path, content)
/// pairs of the worker-visible seed. Deterministic across hosts.
fn fixture_digest(fixture_root: &Path) -> String {
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    collect_files(fixture_root, fixture_root, &mut entries);
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut digest_input = Vec::new();
    for (relative, contents) in &entries {
        digest_input.extend_from_slice(relative.as_bytes());
        digest_input.push(0);
        digest_input.extend_from_slice(contents);
        digest_input.push(0);
    }
    format!("fnv1a:{}", fnv1a_hex(&digest_input))
}

fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_dir() {
            collect_files(root, &path, out);
        } else {
            let relative = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            out.push((relative, std::fs::read(&path).unwrap()));
        }
    }
}

// ---------------------------------------------------------------------------
// Pipeline steps
// ---------------------------------------------------------------------------

/// Captures the repaired working tree as the job's `diff.patch` artifact
/// (the only change channel CROC-060 delivery accepts): stage, diff
/// against HEAD, unstage. The repo HEAD stays the seed commit.
fn capture_fix_diff(
    env: &TestEnv,
    job_id: &JobId,
    repo: &Path,
    changed_files: &[String],
) -> DiffArtifact {
    git(repo, &["add", "src"]);
    let patch = {
        let output = Command::new("git")
            .args(["diff", "--cached", "--no-color"])
            .current_dir(repo)
            .output()
            .unwrap();
        assert!(output.status.success());
        // Untrimmed: the patch must keep its trailing newline, or
        // `git apply` rejects the final hunk as corrupt.
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    git(repo, &["reset", "--quiet"]);
    assert!(!patch.is_empty(), "captured fix diff must not be empty");
    let (additions, deletions) = count_diff_lines(&patch);
    let artifact = DiffArtifact {
        git_patch: patch,
        changed_files: changed_files.to_vec(),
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

/// Worker repair: applies the evaluator-owned known-good patch through
/// the CROC-033 executor with CROC-035 scope enforcement, then reruns the
/// gate. Returns `(changed_paths, rerun)`; the changed paths must be
/// exactly the declared scope.
fn repair_fixture(
    svc: &JobLifecycleService,
    job_id: &JobId,
    spec: &FixtureSpec,
) -> (Vec<String>, EvaluationRun) {
    let mut command = vec!["git".to_string(), "apply".to_string()];
    command.extend(spec.apply_args.iter().cloned());
    command.push(spec.patch_path.to_string_lossy().into_owned());
    let repair = svc
        .run_repair(job_id, &command, &spec.repair_scope)
        .unwrap();
    assert_eq!(repair.exit_code, 0, "known-good patch must apply cleanly");
    let rerun = svc
        .run_evaluator(job_id, &visible_tests_evaluator(), "tests", DEFAULT_EVALUATOR_VERSION)
        .unwrap();
    (repair.changed_paths, rerun)
}

fn deliver_job(
    svc: &JobLifecycleService,
    env: &TestEnv,
    job_id: &JobId,
    idempotency_key: &str,
    project_id: &str,
) -> DeliveryReceipt {
    let epoch = svc.current(job_id).unwrap().owner_epoch;
    svc.deliver(job_id, &env.user(), idempotency_key, epoch, project_id)
        .unwrap()
}

fn complete_job(
    svc: &JobLifecycleService,
    env: &TestEnv,
    job_id: &JobId,
) -> (JobState, String) {
    let outcome = svc
        .complete(job_id, &env.user(), &completion_report())
        .unwrap();
    (outcome.state, outcome.ship_report_markdown)
}

fn completion_report() -> ShipReport {
    ShipReport {
        schema_version: SHIP_REPORT_SCHEMA_VERSION,
        outcome: "delivered".to_string(),
        behavior_change: "fixture repaired and delivered".to_string(),
        verification: "rustc --edition=2021 --test tests/visible.rs".to_string(),
        risk: "low".to_string(),
        findings: "none".to_string(),
        unresolved_items: "none".to_string(),
        delivery_pointer: String::new(),
    }
}

/// Asserts the CROC-060 delivery contract: receipt fields, the transferred
/// ref, the delivered commit containing the fix, and the protected user
/// checkout unchanged.
fn assert_delivery(
    repo: &Path,
    job_id: &JobId,
    receipt: &DeliveryReceipt,
    base_sha: &str,
    fixed_blob: (&str, &str),
) {
    assert!(!receipt.commit_sha.is_empty());
    assert_eq!(receipt.base_revision, base_sha);
    assert_eq!(receipt.unit_id, job_id.to_string());
    assert!(receipt.worktree_path.exists(), "delivery worktree must exist");

    let ref_name = format!("{DELIVERY_REF_PREFIX}/{job_id}/commit");
    let status = Command::new("git")
        .args(["show-ref", "--verify", "--quiet", &ref_name])
        .current_dir(repo)
        .status()
        .unwrap();
    assert!(status.success(), "ref {ref_name} not found in project repo");

    let (path, needle) = fixed_blob;
    let blob = {
        let output = Command::new("git")
            .args(["show", format!("{}:{path}", receipt.commit_sha).as_str()])
            .current_dir(repo)
            .output()
            .unwrap();
        String::from_utf8_lossy(&output.stdout).into_owned()
    };
    assert!(
        blob.contains(needle),
        "delivered commit must contain the fix in {path}"
    );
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

fn outcome_name(outcome: &GateOutcome) -> &'static str {
    match outcome {
        GateOutcome::Pass => "pass",
        GateOutcome::Fail(_) => "fail",
        GateOutcome::AskUser(_) => "ask_user",
        GateOutcome::NoOp(_) => "no_op",
        GateOutcome::AutoFix(_) => "auto_fix",
    }
}

// ---------------------------------------------------------------------------
// Versioned run records
// ---------------------------------------------------------------------------

/// Version 1 run record with the shell verifier's field vocabulary
/// (`fixtures/croc-baselines/scripts/verify.sh`, `validate_run_record`)
/// and honest in-process values: offline-deterministic model, no provider,
/// `live_baseline: false`, FNV-1a digests. Records are written into the
/// test's temp directory only.
fn base_run_record(
    trial_id: &str,
    configuration: &str,
    phase: &str,
    repetition: u32,
    fixture_id: &str,
    fixture_digest: &str,
) -> serde_json::Map<String, serde_json::Value> {
    let mut record = serde_json::Map::new();
    record.insert("schema_version".into(), serde_json::json!(1));
    record.insert("trial_id".into(), serde_json::json!(trial_id));
    record.insert("configuration".into(), serde_json::json!(configuration));
    record.insert("phase".into(), serde_json::json!(phase));
    record.insert("repetition".into(), serde_json::json!(repetition));
    record.insert(
        "fixture".into(),
        serde_json::json!({"id": fixture_id, "digest": fixture_digest}),
    );
    record.insert(
        "evaluator".into(),
        serde_json::json!({
            "name": "tests",
            "version": DEFAULT_EVALUATOR_VERSION,
            "command_digest": format!(
                "fnv1a:{}",
                fnv1a_hex(visible_tests_evaluator().join("\0").as_bytes())
            ),
        }),
    );
    record.insert(
        "config".into(),
        serde_json::json!({
            "jobs_core_gate": true,
            "require_approval_before_delivery": true,
            "repair_max_attempts": 3,
        }),
    );
    record.insert(
        "model".into(),
        serde_json::json!({"requested": "offline-deterministic", "resolved": "offline-deterministic"}),
    );
    record.insert(
        "provider".into(),
        serde_json::json!({"kind": "none", "auth_kind": "none"}),
    );
    record.insert(
        "binary".into(),
        serde_json::json!({
            "version": env!("CARGO_PKG_VERSION"),
            "source_label": "croc-xai-grok-shell-offline",
        }),
    );
    record.insert(
        "host_fingerprint".into(),
        serde_json::json!(format!(
            "offline-{}-{}",
            std::env::consts::OS,
            std::env::consts::ARCH
        )),
    );
    record.insert(
        "outcome".into(),
        serde_json::json!({"state": "succeeded", "classification": "candidate"}),
    );
    record.insert(
        "provenance".into(),
        serde_json::json!({"measurement": "in-process-offline", "live_baseline": false}),
    );
    record
}

fn evaluation_summary(run: &EvaluationRun) -> serde_json::Value {
    serde_json::json!({
        "gate": run.gate_name,
        "exit_code": run.exit_code,
        "outcome": outcome_name(&run.gate_result.outcome),
        "blocker_finding": run.gate_result.findings.first().map(|finding| finding.id.clone()),
        "evaluator_version": run.gate_result.evaluator_version,
    })
}

fn write_run_record(
    env: &TestEnv,
    record: serde_json::Map<String, serde_json::Value>,
) -> PathBuf {
    let dir = env._dir.path().join("baseline-runs");
    std::fs::create_dir_all(&dir).unwrap();
    let trial_id = record["trial_id"].as_str().unwrap();
    let phase = record["phase"].as_str().unwrap();
    let path = dir.join(format!("run-{trial_id}-{phase}.json"));
    let pretty = serde_json::to_string_pretty(&serde_json::Value::Object(record)).unwrap();
    std::fs::write(&path, pretty).unwrap();
    path
}

/// Removes per-repetition identity and runtime observations so the
/// canonical metadata can be compared byte-for-byte across repetitions:
/// the trial identity (`trial_id`, `repetition`), wall timings,
/// timestamps, job ids, sequences, and the delivery's per-run identity
/// (commit SHA, base revision, worktree path).
fn strip_runtime_fields(value: &mut serde_json::Value) {
    if let serde_json::Value::Object(map) = value {
        for key in [
            "trial_id",
            "repetition",
            "job_id",
            "timings_ms",
            "duration_ms",
            "evaluated_at_ms",
            "recorded_at_ms",
            "created_at_ms",
            "updated_at_ms",
            "at_ms",
            "sequence",
            "commit_sha",
            "base_revision",
            "worktree_path",
            "unit_id",
        ] {
            map.remove(key);
        }
        for value in map.values_mut() {
            strip_runtime_fields(value);
        }
    }
}

/// The core determinism assertion of the baseline: three repetitions, and
/// the canonical metadata of every repetition is identical.
fn assert_canonical_identical(records: &[PathBuf]) {
    assert_eq!(records.len(), 3, "baseline requires three repeated runs");
    let mut parsed: Vec<serde_json::Value> = records
        .iter()
        .map(|path| serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap())
        .collect();
    let first = parsed.remove(0);
    strip_runtime_fields(&mut first.clone());
    let first = {
        let mut value = first;
        strip_runtime_fields(&mut value);
        value
    };
    for record in &parsed {
        let mut candidate = record.clone();
        strip_runtime_fields(&mut candidate);
        assert_eq!(
            first, candidate,
            "canonical baseline metadata must be identical across repetitions"
        );
    }
}

/// The exact end-to-end event trail of one uninterrupted pipeline run
/// (start → ownership → four delivery boundaries → succeeded).
const FULL_PIPELINE_TRAIL: [&str; 8] = [
    "job_created",
    "job_started",
    "ownership_acquired",
    "delivery_progress",
    "delivery_progress",
    "delivery_progress",
    "delivery_progress",
    "job_succeeded",
];

/// The same trail without the ownership event: the orchestrator baseline
/// runs on the coordinator tool path, which never attaches a supervisor.
const COORDINATOR_PIPELINE_TRAIL: [&str; 7] = [
    "job_created",
    "job_started",
    "delivery_progress",
    "delivery_progress",
    "delivery_progress",
    "delivery_progress",
    "job_succeeded",
];

// ---------------------------------------------------------------------------
// Baseline tests
// ---------------------------------------------------------------------------

/// Stock single-agent configuration against the small fixture
/// (`c1-small-release-branch`): the CROC-063 supervisor drives the real
/// evaluation (the fixture's visible tests fail deterministically), the
/// stock outcome escalates to human review, then the worker repairs
/// within scope, the gate passes, and the job is approved, delivered, and
/// completed. Three repetitions, canonical-identical run records.
#[test]
#[serial]
fn baseline_single_agent_small_fixture() {
    let spec = small_fixture();
    let mut records = Vec::new();
    // The envs (and their temp directories, where run records live) must
    // outlive the canonical-equality assertion below.
    let mut envs = Vec::new();
    for repetition in 1..=3u32 {
        let env = TestEnv::enabled();
        let _grok_home = grok_home_guard(&env);
        let (repo, base_sha) = materialize_fixture(&env, &spec.fixture_root);
        register_project(&env, spec.fixture_id, &repo);
        let svc = pipeline_service(&env, &repo);
        let rep_started = Instant::now();

        let start = svc
            .start(
                &env.user(),
                &format!("baseline:direct-small:start:{repetition}"),
                "baseline-direct-small",
                &format!(
                    "offline baseline: repair {} so visible checks pass",
                    spec.fixture_id
                ),
                serde_json::json!({
                    "baseline": {
                        "fixture": spec.fixture_id,
                        "configuration": "direct",
                        "repetition": repetition,
                    }
                }),
            )
            .unwrap();
        let job_id = start.job_id;

        // Stock evaluation phase: the supervisor owns the gate dispatch.
        let supervisor_svc = pipeline_service(&env, &repo);
        let mut supervisor = Supervisor::with_driver(
            supervisor_svc,
            SupervisorMode::Foreground,
            Box::new(VisibleTestsDriver::new(repo.clone())),
        );
        supervisor.attach_job(job_id).unwrap();
        let tick_started = Instant::now();
        let events = supervisor.tick().unwrap();
        let tick_ms = tick_started.elapsed().as_millis() as u64;
        assert_eq!(supervisor.managed_jobs(), &[job_id]);
        let messages: Vec<&str> = events
            .iter()
            .map(|event| match event {
                SupervisorEvent::JobProgress { message, .. } => message.as_str(),
                other => panic!("unexpected supervisor event: {other:?}"),
            })
            .collect();
        assert_eq!(messages.len(), 2, "evaluation + escalation progress events");
        assert!(
            messages[0].contains("gate 'tests' evaluated: fail"),
            "first progress must record the failed gate, got: {}",
            messages[0]
        );
        assert!(
            messages[1].contains("human review required"),
            "a failed gate must escalate to human review, got: {}",
            messages[1]
        );
        assert_eq!(
            svc.current(&job_id).unwrap().state,
            JobState::Running,
            "the stock pipeline must leave the job Running"
        );
        supervisor.detach_job(job_id);

        // The canonical gate result is the deterministic fixture failure,
        // never misclassified as infrastructure (CROC-037).
        let store = ArtifactStore::new(env.job_dir(&job_id));
        let gate: GateResult = store
            .read_json(ArtifactKind::GateResult)
            .unwrap()
            .expect("gate result artifact must exist");
        assert_eq!(outcome_name(&gate.outcome), "fail");
        assert_eq!(gate.evaluator_version, DEFAULT_EVALUATOR_VERSION);
        assert!(
            !svc.has_infrastructure_failure(&job_id).unwrap(),
            "a fixture test failure must not classify as infrastructure"
        );
        let stock_loop = svc
            .run_repair_loop(&job_id, &RepairLoopConfig::default(), |_| {
                unreachable!("a failed gate never triggers repair")
            })
            .unwrap();
        assert!(
            matches!(stock_loop, RepairLoopResult::Escalated { .. }),
            "stock outcome must escalate to human review: {stock_loop:?}"
        );

        // Worker repair: the evaluator-owned known-good patch through the
        // executor with scope enforcement; the gate rerun passes.
        let (changed_paths, rerun) = repair_fixture(&svc, &job_id, &spec);
        assert_eq!(
            changed_paths, spec.repair_scope,
            "repair must change exactly the scoped paths"
        );
        assert_eq!(rerun.exit_code, 0);
        assert_eq!(outcome_name(&rerun.gate_result.outcome), "pass");
        svc.record_gate_result(&job_id, &rerun.gate_result).unwrap();
        let pass_loop = svc
            .run_repair_loop(&job_id, &RepairLoopConfig::default(), |_| {
                unreachable!("a passing gate needs no repair")
            })
            .unwrap();
        assert!(
            matches!(pass_loop, RepairLoopResult::NotNeeded),
            "a passing gate must need no repair: {pass_loop:?}"
        );

        // Approval (CROC-036), delivery (CROC-060), completion (CROC-024).
        let approval = svc
            .approve(
                &job_id,
                "baseline-approver",
                "approved",
                "deterministic offline baseline",
            )
            .unwrap();
        assert_eq!(approval.approver, "baseline-approver");
        capture_fix_diff(&env, &job_id, &repo, &spec.delivered_files);
        let deliver_started = Instant::now();
        let receipt = deliver_job(
            &svc,
            &env,
            &job_id,
            &format!("baseline:direct-small:deliver:{repetition}"),
            spec.fixture_id,
        );
        let deliver_ms = deliver_started.elapsed().as_millis() as u64;
        assert_delivery(&repo, &job_id, &receipt, &base_sha, spec.fixed_blob);

        let (state, markdown) = complete_job(&svc, &env, &job_id);
        assert_eq!(state, JobState::Succeeded);
        assert!(
            markdown.contains(&receipt.commit_sha),
            "ship report must point at the delivery commit"
        );
        assert_eq!(
            event_trail(&svc, &job_id),
            FULL_PIPELINE_TRAIL,
            "the event trail must be exactly the pipeline"
        );

        let mut record = base_run_record(
            &format!("direct-small-{repetition}"),
            "direct",
            "full",
            repetition,
            spec.fixture_id,
            &fixture_digest(&spec.fixture_root),
        );
        record.insert("job_id".into(), serde_json::json!(job_id.to_string()));
        record.insert(
            "supervisor".into(),
            serde_json::json!({"attached": true, "tick_events": events.len(), "phase_after_tick": "running"}),
        );
        record.insert(
            "evaluation_initial".into(),
            evaluation_summary(&svc.run_evaluator(
                &job_id,
                &visible_tests_evaluator(),
                "tests",
                DEFAULT_EVALUATOR_VERSION,
            ).unwrap()),
        );
        record.insert("evaluation_rerun".into(), evaluation_summary(&rerun));
        record.insert(
            "repair".into(),
            serde_json::json!({
                "changed_paths": changed_paths,
                "scope": spec.repair_scope,
                "loop_initial": "escalated",
                "loop_after_rerun": "not_needed",
            }),
        );
        record.insert(
            "approval".into(),
            serde_json::json!({"approver": "baseline-approver", "decision": "approved"}),
        );
        record.insert(
            "delivery".into(),
            serde_json::json!({
                "commit_sha": receipt.commit_sha,
                "base_revision": receipt.base_revision,
                "worktree_path": receipt.worktree_path.to_string_lossy(),
            }),
        );
        record.insert(
            "ship_report".into(),
            serde_json::json!({"present": true, "outcome": "delivered"}),
        );
        record.insert(
            "event_trail".into(),
            serde_json::json!(event_trail(&svc, &job_id)),
        );
        record.insert(
            "timings_ms".into(),
            serde_json::json!({
                "supervisor_tick_ms": tick_ms,
                "deliver_ms": deliver_ms,
                "wall_total_ms": rep_started.elapsed().as_millis() as u64,
            }),
        );
        records.push(write_run_record(&env, record));
        envs.push(env);
    }
    assert_canonical_identical(&records);
}

/// A CROC-030 work packet for the orchestrator baseline: partitioned,
/// low-risk, budget-capped at three workers.
fn work_packet(job_id: &JobId, project_id: &str) -> WorkPacket {
    WorkPacket {
        schema_version: WORK_PACKET_SCHEMA_VERSION,
        job_id: job_id.to_string(),
        objective: "Repair the cross-module cart so visible and held-out checks pass".to_string(),
        acceptance_criteria: vec![
            "visible tests pass".to_string(),
            "held-out checks pass".to_string(),
        ],
        constraints: vec!["no public signature changes".to_string()],
        explicit_exclusions: vec![],
        decisions: vec![Decision {
            id: "DEC-1".to_string(),
            text: "scope-bounded repair of src/".to_string(),
            source: DecisionSource::Coordinator,
        }],
        open_product_questions: vec![],
        projects: vec![ProjectRef {
            id: project_id.to_string(),
            revision: "head".to_string(),
            scope: vec![
                "src/types.rs".to_string(),
                "src/inventory.rs".to_string(),
                "src/pricing.rs".to_string(),
            ],
        }],
        risk: Risk {
            level: RiskLevel::Low,
            rationale: "isolated fixture repository".to_string(),
            blast_radius: vec![],
        },
        verification: vec![VerificationStep {
            kind: VerificationKind::Command,
            value: "rustc --edition=2021 --test tests/visible.rs".to_string(),
        }],
        execution_hints: ExecutionHints {
            partitionability: Partitionability::High,
            sequential_dependency: SequentialDependency::Low,
            evaluator_strength: EvaluatorStrength::Strong,
            suggested_roles: vec!["worker".to_string(), "reviewer".to_string()],
        },
        budgets: Budgets {
            max_cost_usd: 5.0,
            max_agents: 3,
            max_wall_seconds: 7200,
        },
    }
}

/// Built-in orchestrator configuration against the medium fixture
/// (`c1-medium-cart`): work packet → topology plan → fan-out (one
/// evaluation per partition unit, all identical deterministic failures)
/// → gather (canonical gate result) → scope-bounded repair → rerun pass →
/// approve → deliver → complete. Three repetitions, canonical-identical
/// run records.
#[test]
#[serial]
fn baseline_orchestrator_medium_fixture() {
    let spec = medium_fixture();
    let mut records = Vec::new();
    // The envs (and their temp directories, where run records live) must
    // outlive the canonical-equality assertion below.
    let mut envs = Vec::new();
    for repetition in 1..=3u32 {
        let env = TestEnv::enabled();
        let _grok_home = grok_home_guard(&env);
        let (repo, base_sha) = materialize_fixture(&env, &spec.fixture_root);
        register_project(&env, spec.fixture_id, &repo);
        let svc = pipeline_service(&env, &repo);
        let rep_started = Instant::now();

        let job_id = svc
            .start(
                &env.user(),
                &format!("baseline:orchestrator:start:{repetition}"),
                "baseline-orchestrator-medium",
                &format!(
                    "offline baseline: orchestrated repair of {}",
                    spec.fixture_id
                ),
                serde_json::json!({
                    "baseline": {
                        "fixture": spec.fixture_id,
                        "configuration": "orchestrator",
                        "repetition": repetition,
                    }
                }),
            )
            .unwrap()
            .job_id;
        svc.write_artifact_json(&job_id, ArtifactKind::WorkPacket, &work_packet(&job_id, spec.fixture_id))
            .unwrap();

        // Plan: deterministic topology from the packet (CROC-032).
        let plan = svc.plan_topology(&job_id).unwrap();
        assert_eq!(
            plan.evaluators,
            ["tests".to_string(), "build".to_string(), "lint".to_string()]
        );
        assert!(
            matches!(plan.partition_strategy, PartitionStrategy::FanOut { workers: 3 }),
            "high partitionability with max_agents 3 must fan out over 3 workers: {plan:?}"
        );
        assert_eq!(plan.max_parallel_workers, 3);

        // Fan-out: one evaluation per partition unit; the medium fixture
        // fails deterministically, identically, on every unit.
        let units = ["src/types.rs", "src/inventory.rs", "src/pricing.rs"];
        let mut fan_out = Vec::new();
        let mut initial_run = None;
        for unit in units {
            let run = svc
                .run_evaluator(&job_id, &visible_tests_evaluator(), "tests", DEFAULT_EVALUATOR_VERSION)
                .unwrap();
            assert_eq!(run.exit_code, 101, "pristine medium fixture must fail visible tests");
            assert!(
                run.stdout.contains("FAILED"),
                "the failed evaluation must report the failing tests"
            );
            fan_out.push(serde_json::json!({
                "unit": unit,
                "exit_code": run.exit_code,
                "outcome": outcome_name(&run.gate_result.outcome),
                "blocker_finding": run.gate_result.findings.first().map(|finding| finding.id.clone()),
            }));
            initial_run = Some(run);
        }
        let initial_run = initial_run.unwrap();
        assert!(
            fan_out.iter().all(|unit| unit["exit_code"] == fan_out[0]["exit_code"]),
            "partition units of the same fixture must fail identically"
        );

        // Gather: the canonical gate result is the gathered failure; the
        // stock classification escalates to human review.
        svc.record_gate_result(&job_id, &initial_run.gate_result)
            .unwrap();
        let stock_loop = svc
            .run_repair_loop(&job_id, &RepairLoopConfig::default(), |_| {
                unreachable!("a failed gate never triggers repair")
            })
            .unwrap();
        assert!(matches!(stock_loop, RepairLoopResult::Escalated { .. }));

        // Repair and rerun, then the same approve → deliver → complete
        // tail as the single-agent baseline.
        let (changed_paths, rerun) = repair_fixture(&svc, &job_id, &spec);
        assert_eq!(changed_paths, spec.repair_scope);
        assert_eq!(rerun.exit_code, 0);
        svc.record_gate_result(&job_id, &rerun.gate_result).unwrap();
        svc.approve(
            &job_id,
            "baseline-approver",
            "approved",
            "deterministic offline baseline",
        )
        .unwrap();
        capture_fix_diff(&env, &job_id, &repo, &spec.delivered_files);
        let deliver_started = Instant::now();
        let receipt = deliver_job(
            &svc,
            &env,
            &job_id,
            &format!("baseline:orchestrator:deliver:{repetition}"),
            spec.fixture_id,
        );
        let deliver_ms = deliver_started.elapsed().as_millis() as u64;
        assert_delivery(&repo, &job_id, &receipt, &base_sha, spec.fixed_blob);
        let (state, markdown) = complete_job(&svc, &env, &job_id);
        assert_eq!(state, JobState::Succeeded);
        assert!(markdown.contains(&receipt.commit_sha));
        assert_eq!(event_trail(&svc, &job_id), COORDINATOR_PIPELINE_TRAIL);

        let mut record = base_run_record(
            &format!("orchestrator-medium-{repetition}"),
            "orchestrator",
            "full",
            repetition,
            spec.fixture_id,
            &fixture_digest(&spec.fixture_root),
        );
        record.insert("job_id".into(), serde_json::json!(job_id.to_string()));
        record.insert(
            "topology".into(),
            serde_json::to_value(plan).expect("plan serializes"),
        );
        record.insert("fan_out".into(), serde_json::json!(fan_out));
        record.insert(
            "evaluation_initial".into(),
            evaluation_summary(&initial_run),
        );
        record.insert("evaluation_rerun".into(), evaluation_summary(&rerun));
        record.insert(
            "repair".into(),
            serde_json::json!({
                "changed_paths": changed_paths,
                "scope": spec.repair_scope,
                "loop_initial": "escalated",
            }),
        );
        record.insert(
            "delivery".into(),
            serde_json::json!({
                "commit_sha": receipt.commit_sha,
                "base_revision": receipt.base_revision,
                "worktree_path": receipt.worktree_path.to_string_lossy(),
            }),
        );
        record.insert(
            "ship_report".into(),
            serde_json::json!({"present": true, "outcome": "delivered"}),
        );
        record.insert(
            "event_trail".into(),
            serde_json::json!(event_trail(&svc, &job_id)),
        );
        record.insert(
            "timings_ms".into(),
            serde_json::json!({
                "deliver_ms": deliver_ms,
                "wall_total_ms": rep_started.elapsed().as_millis() as u64,
            }),
        );
        records.push(write_run_record(&env, record));
        envs.push(env);
    }
    assert_canonical_identical(&records);
}

/// Interruption/recovery baseline on the medium fixture: the pipeline is
/// killed after the pre-delivery durable boundary — gate result, approval,
/// and diff artifacts all persisted, no delivery side effect started
/// (the in-process mapping of the `tool_boundary_before_interruption`
/// checkpoint of `fixtures/croc-baselines/interruption/scenario.json`).
/// A fresh process restarts over the same store, reconciles (CROC-023),
/// re-fences ownership (CROC-021 — the killed writer's epoch is rejected),
/// and resumes delivery to completion. Measures Croc durable-state
/// recovery; it does not claim stock session continuity (that remains a
/// live-matrix-only claim).
#[test]
#[serial]
fn baseline_interruption_recovery() {
    let spec = medium_fixture();
    let mut start_records = Vec::new();
    let mut resume_records = Vec::new();
    // The envs (and their temp directories, where run records live) must
    // outlive the canonical-equality assertion below.
    let mut envs = Vec::new();
    for repetition in 1..=3u32 {
        let env = TestEnv::enabled();
        let _grok_home = grok_home_guard(&env);
        let (repo, base_sha) = materialize_fixture(&env, &spec.fixture_root);
        register_project(&env, spec.fixture_id, &repo);
        let rep_started = Instant::now();

        // Process 1: start, evaluate (deterministic failure), repair,
        // approve, and prepare the delivery diff — then die before any
        // delivery side effect.
        let svc1 = pipeline_service(&env, &repo);
        let job_id = svc1
            .start(
                &env.user(),
                &format!("baseline:interruption:start:{repetition}"),
                "baseline-interruption-direct",
                &format!(
                    "offline baseline: interruption/recovery on {}",
                    spec.fixture_id
                ),
                serde_json::json!({
                    "baseline": {
                        "fixture": spec.fixture_id,
                        "configuration": "interruption",
                        "repetition": repetition,
                    }
                }),
            )
            .unwrap()
            .job_id;
        let initial = svc1
            .run_evaluator(&job_id, &visible_tests_evaluator(), "tests", DEFAULT_EVALUATOR_VERSION)
            .unwrap();
        assert_eq!(initial.exit_code, 101);
        svc1.record_gate_result(&job_id, &initial.gate_result).unwrap();
        let stock_loop = svc1
            .run_repair_loop(&job_id, &RepairLoopConfig::default(), |_| {
                unreachable!("a failed gate never triggers repair")
            })
            .unwrap();
        assert!(matches!(stock_loop, RepairLoopResult::Escalated { .. }));
        let (changed_paths, rerun) = repair_fixture(&svc1, &job_id, &spec);
        assert_eq!(changed_paths, spec.repair_scope);
        assert_eq!(rerun.exit_code, 0);
        svc1.record_gate_result(&job_id, &rerun.gate_result).unwrap();
        svc1.approve(
            &job_id,
            "baseline-approver",
            "approved",
            "interruption baseline",
        )
        .unwrap();
        capture_fix_diff(&env, &job_id, &repo, &spec.delivered_files);
        let pre_kill_epoch = svc1.current(&job_id).unwrap().owner_epoch;
        let pre_kill_rerun_at_ms = rerun.gate_result.evaluated_at_ms;
        let pre_kill_trail = event_trail(&svc1, &job_id);
        assert_eq!(pre_kill_trail, ["job_created", "job_started"]);

        let mut start_record = base_run_record(
            &format!("interruption-direct-{repetition}"),
            "interruption",
            "start",
            repetition,
            spec.fixture_id,
            &fixture_digest(&spec.fixture_root),
        );
        start_record.insert("job_id".into(), serde_json::json!(job_id.to_string()));
        start_record.insert("evaluation_initial".into(), evaluation_summary(&initial));
        start_record.insert("evaluation_rerun".into(), evaluation_summary(&rerun));
        start_record.insert(
            "repair".into(),
            serde_json::json!({
                "changed_paths": changed_paths,
                "scope": spec.repair_scope,
                "loop_initial": "escalated",
            }),
        );
        start_record.insert(
            "approval".into(),
            serde_json::json!({"approver": "baseline-approver", "decision": "approved"}),
        );
        start_record.insert("event_trail".into(), serde_json::json!(pre_kill_trail));
        start_record.insert(
            "timings_ms".into(),
            serde_json::json!({"wall_total_ms": rep_started.elapsed().as_millis() as u64}),
        );
        start_records.push(write_run_record(&env, start_record));

        // The process dies here; only durable state remains.
        drop(svc1);

        // Process 2 (restart): the same store, a fresh service. Durable
        // state must survive, reconciliation must find nothing to clean
        // (no delivery ever started), and the restarted process re-fences
        // ownership: the killed writer's epoch is stale and its writes are
        // rejected by the store.
        let svc2 = pipeline_service(&env, &repo); // construction runs reconcile (CROC-023)
        let materialized = svc2.current(&job_id).unwrap();
        assert_eq!(materialized.state, JobState::Running);
        assert_eq!(
            event_trail(&svc2, &job_id),
            pre_kill_trail,
            "the durable event log must survive the kill"
        );
        let reconcile = svc2.reconcile().unwrap();
        assert!(
            reconcile.is_empty(),
            "nothing to reconcile at a pre-delivery checkpoint: {reconcile:?}"
        );
        let (resumed_epoch, _) = svc2
            .acquire_ownership(
                &job_id,
                &env.coordinator(),
                &format!("baseline:interruption:acquire:{repetition}"),
            )
            .unwrap();
        assert!(resumed_epoch > pre_kill_epoch);
        let stale = svc2.deliver(
            &job_id,
            &env.user(),
            "baseline:interruption:stale",
            pre_kill_epoch,
            spec.fixture_id,
        );
        assert!(
            matches!(stale, Err(DeliveryError::JobStore(JobStoreError::StaleOwner { .. }))),
            "the killed writer must be fenced out by the store: {stale:?}"
        );

        // Resume: no re-evaluation — the pre-kill gate result is canonical
        // (evaluator version and evaluated-at untouched), delivery and
        // completion proceed exactly once.
        let gate: GateResult = ArtifactStore::new(env.job_dir(&job_id))
            .read_json(ArtifactKind::GateResult)
            .unwrap()
            .expect("gate result must survive the kill");
        assert_eq!(outcome_name(&gate.outcome), "pass");
        assert_eq!(
            gate.evaluated_at_ms, pre_kill_rerun_at_ms,
            "resume must not re-evaluate; the pre-kill gate result is canonical"
        );
        let deliver_started = Instant::now();
        let receipt = svc2
            .deliver(
                &job_id,
                &env.user(),
                &format!("baseline:interruption:deliver:{repetition}"),
                resumed_epoch,
                spec.fixture_id,
            )
            .unwrap();
        let deliver_ms = deliver_started.elapsed().as_millis() as u64;
        assert_delivery(&repo, &job_id, &receipt, &base_sha, spec.fixed_blob);
        let (state, markdown) = complete_job(&svc2, &env, &job_id);
        assert_eq!(state, JobState::Succeeded);
        assert!(markdown.contains(&receipt.commit_sha));
        assert_eq!(event_trail(&svc2, &job_id), FULL_PIPELINE_TRAIL);

        // Exactly one commit boundary: the resume must not duplicate any
        // delivery side effect.
        let (events, _) = svc2.job_store().replay(&job_id).unwrap();
        let commit_boundaries = events
            .iter()
            .filter(|event| {
                event.event_type == JobEventType::DeliveryProgress
                    && event.payload.get(FIELD_DELIVERY_STAGE).and_then(|value| value.as_str())
                        == Some("committed")
            })
            .count();
        assert_eq!(commit_boundaries, 1, "resume must commit exactly once");

        let mut resume_record = base_run_record(
            &format!("interruption-direct-{repetition}"),
            "interruption",
            "resume",
            repetition,
            spec.fixture_id,
            &fixture_digest(&spec.fixture_root),
        );
        resume_record.insert("job_id".into(), serde_json::json!(job_id.to_string()));
        resume_record.insert(
            "reconcile".into(),
            serde_json::json!({"is_empty": true, "cleaned_deliveries": 0, "removed_orphans": 0}),
        );
        resume_record.insert(
            "fencing".into(),
            serde_json::json!({"pre_kill_epoch": pre_kill_epoch, "resumed_epoch": resumed_epoch, "stale_write_rejected": true}),
        );
        resume_record.insert(
            "evaluation".into(),
            serde_json::json!({"re_evaluated_after_resume": false, "canonical_is_pre_kill_rerun": true}),
        );
        resume_record.insert(
            "delivery".into(),
            serde_json::json!({
                "commit_sha": receipt.commit_sha,
                "base_revision": receipt.base_revision,
                "worktree_path": receipt.worktree_path.to_string_lossy(),
            }),
        );
        resume_record.insert(
            "ship_report".into(),
            serde_json::json!({"present": true, "outcome": "delivered"}),
        );
        resume_record.insert(
            "event_trail".into(),
            serde_json::json!(event_trail(&svc2, &job_id)),
        );
        resume_record.insert(
            "timings_ms".into(),
            serde_json::json!({
                "deliver_ms": deliver_ms,
                "wall_total_ms": rep_started.elapsed().as_millis() as u64,
            }),
        );
        resume_records.push(write_run_record(&env, resume_record));
        envs.push(env);
    }
    assert_canonical_identical(&start_records);
    assert_canonical_identical(&resume_records);
}
