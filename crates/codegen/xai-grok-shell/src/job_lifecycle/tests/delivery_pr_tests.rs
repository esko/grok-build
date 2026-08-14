//! Tests for the CROC-062 PR, CI, and merge adapters.
//!
//! Pure-logic tests exercise classification, parsing, and merge-policy
//! decisions without I/O. Service-level tests inject a scripted
//! [`ScriptedRunner`] for the remote boundary (gh/git), so PR create/update
//! idempotency and merge enforcement are exercised without a network.

use std::path::Path;
use std::sync::{Arc, Mutex};

use xai_grok_config::croc_job_store::JobId;
use xai_grok_config::croc_project_registry::{
    AddProjectRequest, ProjectRegistry, ProjectRisk,
};

use crate::croc::job_lifecycle::artifacts::{ArtifactKind, ArtifactStore};
use crate::croc::job_lifecycle::delivery::DeliveryReceipt;
use crate::croc::job_lifecycle::delivery_pr::{
    CiClassification, GhCheckRun, MergeDecision, MergePolicy, PrCommandOutput, PrDeliveryError,
    PrReceipt, PrRemoteRunner, PrState, apply_pr_view, check_merge_policy, classify_ci_result,
    classify_pr_checks, derive_pr_state, parse_gh_pr_view, parse_remote_repo,
    required_checks_passing, review_approved,
};
use crate::croc::job_lifecycle::findings::{
    Finding, FindingAction, FindingCategory, FindingSeverity, FindingStatus, GateOutcome,
    GateResult, InfrastructureFailure,
};
use crate::croc::job_lifecycle::service::JobLifecycleService;
use crate::croc::job_lifecycle::tests::TestEnv;
use crate::croc::job_lifecycle::tests::delivery_tests::{init_git_repo, register_project};

/// A valid UUID v7, as minted by `JobId::new()`.
const JOB_ID: &str = "019fd86d-a7f3-7402-82f2-c9df62698cfa";

// ---------------------------------------------------------------------------
// Scripted remote runner
// ---------------------------------------------------------------------------

fn out(status: i32, stdout: &str, stderr: &str) -> PrCommandOutput {
    PrCommandOutput {
        status,
        stdout: stdout.to_string(),
        stderr: stderr.to_string(),
    }
}

/// A scripted [`PrRemoteRunner`]: records every call and answers from a
/// responder closure, so PR/merge logic runs without a network.
#[derive(Clone)]
struct ScriptedRunner {
    calls: Arc<Mutex<Vec<String>>>,
    respond: Arc<dyn Fn(&str, &[&str]) -> PrCommandOutput + Send + Sync>,
}

impl ScriptedRunner {
    fn new(respond: impl Fn(&str, &[&str]) -> PrCommandOutput + Send + Sync + 'static) -> Self {
        Self {
            calls: Arc::new(Mutex::new(Vec::new())),
            respond: Arc::new(respond),
        }
    }

    fn log(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }

    fn count(&self, needle: &str) -> usize {
        self.log().iter().filter(|call| call.contains(needle)).count()
    }
}

impl PrRemoteRunner for ScriptedRunner {
    fn run(
        &self,
        _cwd: &Path,
        program: &str,
        args: &[&str],
    ) -> Result<PrCommandOutput, PrDeliveryError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("{program} {}", args.join(" ")));
        Ok((self.respond)(program, args))
    }
}

// Host view fixtures (`gh pr view --json ...`).
const VIEW_PASSED: &str = r#"{"number":7,"url":"https://github.com/acme/widgets/pull/7","state":"OPEN","mergeable":"MERGEABLE","reviewDecision":"APPROVED","statusCheckRollup":[{"name":"build","status":"COMPLETED","conclusion":"SUCCESS"},{"name":"tests","status":"COMPLETED","conclusion":"SUCCESS"}]}"#;
const VIEW_PENDING: &str = r#"{"number":7,"url":"https://github.com/acme/widgets/pull/7","state":"OPEN","mergeable":"MERGEABLE","reviewDecision":"REVIEW_REQUIRED","statusCheckRollup":[{"name":"build","status":"IN_PROGRESS","conclusion":null}]}"#;
const VIEW_CANCELLED: &str = r#"{"number":7,"url":"https://github.com/acme/widgets/pull/7","state":"OPEN","mergeable":"MERGEABLE","reviewDecision":"APPROVED","statusCheckRollup":[{"name":"build","status":"COMPLETED","conclusion":"CANCELLED"}]}"#;
const VIEW_FAILED: &str = r#"{"number":7,"url":"https://github.com/acme/widgets/pull/7","state":"OPEN","mergeable":"MERGEABLE","reviewDecision":"APPROVED","statusCheckRollup":[{"name":"build","status":"COMPLETED","conclusion":"FAILURE"}]}"#;
const VIEW_CONFLICTING: &str = r#"{"number":7,"url":"https://github.com/acme/widgets/pull/7","state":"OPEN","mergeable":"CONFLICTING","reviewDecision":"APPROVED","statusCheckRollup":[]}"#;
const VIEW_MERGED: &str = r#"{"number":7,"url":"https://github.com/acme/widgets/pull/7","state":"MERGED","mergeable":"UNKNOWN","reviewDecision":"APPROVED","statusCheckRollup":[]}"#;
const VIEW_REVIEW_REQUIRED: &str = r#"{"number":7,"url":"https://github.com/acme/widgets/pull/7","state":"OPEN","mergeable":"MERGEABLE","reviewDecision":"REVIEW_REQUIRED","statusCheckRollup":[{"name":"build","status":"COMPLETED","conclusion":"SUCCESS"}]}"#;

/// The happy host: GitHub remote, branch absent (creatable), gh create/view/
/// edit/merge succeed, branch protection absent (404).
fn happy_respond(view_json: &'static str) -> impl Fn(&str, &[&str]) -> PrCommandOutput {
    move |program, args| match program {
        "git" => match args.first().copied().unwrap_or("") {
            "remote" => out(0, "https://github.com/acme/widgets.git", ""),
            "ls-remote" => out(2, "", ""),
            "push" => out(0, "", ""),
            "rev-parse" => out(0, "abc123def456\n", ""),
            _ => out(1, "", "unexpected git args"),
        },
        "gh" => match args.first().copied().unwrap_or("") {
            "pr" => match args.get(1).copied().unwrap_or("") {
                "create" => out(
                    0,
                    r#"{"number":7,"url":"https://github.com/acme/widgets/pull/7","state":"OPEN"}"#,
                    "",
                ),
                "view" => out(0, view_json, ""),
                "edit" => out(0, "", ""),
                "merge" => out(0, "", ""),
                _ => out(1, "", "unexpected gh pr args"),
            },
            "api" => out(1, "", "HTTP 404: Not Found"),
            _ => out(1, "", "unexpected gh args"),
        },
        _ => out(1, "", "unexpected program"),
    }
}

/// Gate-enabled env with a registered Low-risk project, a running job, and
/// a delivery receipt naming a scripted worktree.
fn pr_env(
    respond: impl Fn(&str, &[&str]) -> PrCommandOutput + Send + Sync + 'static,
) -> (TestEnv, JobId, ScriptedRunner) {
    let env = TestEnv::enabled();
    let job_id = env.start_job("pr-test");
    let (repo, _sha) = init_git_repo(env._dir.path());
    register_project(&env, "widgets", &repo);
    let store = ArtifactStore::new(env.job_dir(&job_id));
    let delivery = DeliveryReceipt {
        job_id,
        unit_id: job_id.to_string(),
        branch: "croc/pr-test".to_string(),
        base_revision: "abc123def456".to_string(),
        commit_sha: "abc123def456".to_string(),
        worktree_path: env._dir.path().join("worktree"),
        created_at_ms: 1_700_000_000_000,
    };
    store
        .write_json(ArtifactKind::DeliveryReceipt, &delivery)
        .unwrap();
    let scripted = ScriptedRunner::new(respond);
    (env, job_id, scripted)
}

/// Writes a PR receipt artifact for `job_id` into its artifact store.
fn write_pr_receipt(env: &TestEnv, job_id: &JobId, receipt: &PrReceipt) {
    ArtifactStore::new(env.job_dir(job_id))
        .write_json(ArtifactKind::PrReceipt, receipt)
        .unwrap();
}

fn pr_receipt(job_id: JobId, state: PrState, ci: CiClassification, mergeable: bool) -> PrReceipt {
    PrReceipt {
        job_id,
        pr_number: 7,
        pr_url: "https://github.com/acme/widgets/pull/7".to_string(),
        branch: "croc/pr-test".to_string(),
        base_branch: "main".to_string(),
        state,
        ci_status: ci,
        mergeable,
        created_at_ms: 1_700_000_000_000,
    }
}

fn blocker_finding(id: &str) -> Finding {
    Finding {
        id: id.to_string(),
        severity: FindingSeverity::High,
        action: FindingAction::NoOp,
        category: FindingCategory::Correctness,
        description: "a blocker".to_string(),
        evidence: "evidence".to_string(),
        affected_location: None,
        violated_criterion: None,
        permitted_repair_scope: vec![],
        status: FindingStatus::Open,
    }
}

fn check_run(name: &str, conclusion: Option<&str>) -> GhCheckRun {
    GhCheckRun {
        name: name.to_string(),
        status: "COMPLETED".to_string(),
        conclusion: conclusion.map(str::to_string),
    }
}

// ---------------------------------------------------------------------------
// CI classification (CROC-034 classifier integration)
// ---------------------------------------------------------------------------

#[test]
fn classify_ci_result_success_is_passed() {
    assert_eq!(classify_ci_result("success", "ignored"), CiClassification::Passed);
    assert_eq!(classify_ci_result("SUCCESS", ""), CiClassification::Passed);
}

#[test]
fn classify_ci_result_cancelled_never_dispatches_source_repair() {
    let class = classify_ci_result("cancelled", "cancelled by user");
    assert_eq!(class, CiClassification::Cancelled);
    assert!(!class.may_dispatch_source_repair());
    // The classification must never depend on the detail: a cancelled run
    // is cancelled regardless of what the logs say.
    assert_eq!(
        classify_ci_result("CANCELLED", "assertion failed in lib.rs"),
        CiClassification::Cancelled
    );
}

#[test]
fn classify_ci_result_infrastructure_enospc_never_dispatches_source_repair() {
    let class = classify_ci_result(
        "failure",
        "fatal: no space left on device (ENOSPC) while writing object",
    );
    assert_eq!(
        class,
        CiClassification::InfrastructureFailure(InfrastructureFailure::EnvironmentExhaustion)
    );
    assert!(!class.may_dispatch_source_repair());
}

#[test]
fn classify_ci_result_infrastructure_503_never_dispatches_source_repair() {
    let class = classify_ci_result("FAILURE", "503 Service Unavailable: upstream timed out");
    assert_eq!(
        class,
        CiClassification::InfrastructureFailure(InfrastructureFailure::ProviderOutage)
    );
    assert!(!class.may_dispatch_source_repair());
}

#[test]
fn classify_ci_result_code_assertion_is_a_defect() {
    let class = classify_ci_result(
        "failure",
        "assertion `left == right` failed\n  left: 3\n right: 4\n at lib.rs:42",
    );
    assert_eq!(class, CiClassification::Failed);
    assert!(class.may_dispatch_source_repair());
}

#[test]
fn classify_ci_result_code_compile_error_is_a_defect() {
    let class = classify_ci_result(
        "FAILURE",
        "error[E0308]: mismatched types in src/main.rs:12:5",
    );
    assert_eq!(class, CiClassification::Failed);
    assert!(class.may_dispatch_source_repair());
}

#[test]
fn classify_ci_result_unknown_conclusion_fails_toward_review() {
    assert_eq!(classify_ci_result("SKIPPED", ""), CiClassification::Unknown);
    assert_eq!(classify_ci_result("neutral", ""), CiClassification::Unknown);
    assert_eq!(classify_ci_result("", ""), CiClassification::Unknown);
    assert!(!CiClassification::Unknown.may_dispatch_source_repair());
}

#[test]
fn classify_pr_checks_all_success_is_passed() {
    let checks = vec![check_run("build", Some("SUCCESS")), check_run("tests", Some("SUCCESS"))];
    assert_eq!(classify_pr_checks(&checks, ""), CiClassification::Passed);
}

#[test]
fn classify_pr_checks_cancelled_is_never_a_defect() {
    let checks = vec![check_run("build", Some("CANCELLED"))];
    assert_eq!(classify_pr_checks(&checks, "user cancelled"), CiClassification::Cancelled);
    assert!(!classify_pr_checks(&checks, "").may_dispatch_source_repair());
}

#[test]
fn classify_pr_checks_failure_without_detail_is_unknown_human_review() {
    let checks = vec![check_run("build", Some("FAILURE"))];
    assert_eq!(classify_pr_checks(&checks, ""), CiClassification::Unknown);
    assert!(!classify_pr_checks(&checks, "").may_dispatch_source_repair());
}

#[test]
fn classify_pr_checks_failure_with_infrastructure_detail() {
    let checks = vec![check_run("build", Some("FAILURE"))];
    assert_eq!(
        classify_pr_checks(&checks, "no space left on device (ENOSPC)"),
        CiClassification::InfrastructureFailure(InfrastructureFailure::EnvironmentExhaustion)
    );
    assert_eq!(
        classify_pr_checks(&checks, "503 Service Unavailable"),
        CiClassification::InfrastructureFailure(InfrastructureFailure::ProviderOutage)
    );
}

#[test]
fn classify_pr_checks_failure_with_defect_detail() {
    let checks = vec![check_run("build", Some("FAILURE"))];
    assert_eq!(
        classify_pr_checks(&checks, "assertion `left == right` failed at lib.rs:42"),
        CiClassification::Failed
    );
}

#[test]
fn classify_pr_checks_pending_or_empty_is_unknown() {
    let pending = vec![GhCheckRun {
        name: "build".to_string(),
        status: "IN_PROGRESS".to_string(),
        conclusion: None,
    }];
    assert_eq!(classify_pr_checks(&pending, ""), CiClassification::Unknown);
    assert_eq!(classify_pr_checks(&[], ""), CiClassification::Unknown);
}

// ---------------------------------------------------------------------------
// Review status, required checks, remote parsing, gh view parsing
// ---------------------------------------------------------------------------

#[test]
fn review_approved_only_for_approved_decision() {
    assert!(review_approved(Some("APPROVED")));
    assert!(review_approved(Some("approved")));
    assert!(!review_approved(Some("CHANGES_REQUESTED")));
    assert!(!review_approved(Some("REVIEW_REQUIRED")));
    assert!(!review_approved(None));
}

#[test]
fn required_checks_passing_is_exact_and_vacuous_when_empty() {
    let checks = vec![check_run("build", Some("SUCCESS")), check_run("tests", Some("FAILURE"))];
    assert!(required_checks_passing(&checks, &[]));
    assert!(required_checks_passing(&checks, &["build".to_string()]));
    assert!(!required_checks_passing(&checks, &["tests".to_string()]));
    assert!(!required_checks_passing(&checks, &["lint".to_string()]));
    let pending = vec![GhCheckRun {
        name: "build".to_string(),
        status: "IN_PROGRESS".to_string(),
        conclusion: None,
    }];
    assert!(!required_checks_passing(&pending, &["build".to_string()]));
}

#[test]
fn parse_remote_repo_accepts_github_forms_and_rejects_others() {
    assert_eq!(parse_remote_repo("https://github.com/acme/widgets.git").unwrap(), "acme/widgets");
    assert_eq!(parse_remote_repo("https://github.com/acme/widgets").unwrap(), "acme/widgets");
    assert_eq!(parse_remote_repo("git@github.com:acme/widgets.git").unwrap(), "acme/widgets");
    assert_eq!(
        parse_remote_repo("ssh://git@github.com/acme/widgets.git").unwrap(),
        "acme/widgets"
    );
    for unsupported in [
        "https://gitlab.com/acme/widgets.git",
        "git@gitlab.com:acme/widgets.git",
        "not a url",
        "https://github.com/acme",
    ] {
        assert!(
            matches!(
                parse_remote_repo(unsupported),
                Err(PrDeliveryError::UnsupportedHost { .. })
            ),
            "expected UnsupportedHost for {unsupported:?}"
        );
    }
}

#[test]
fn derive_pr_state_follows_host_and_ci() {
    assert_eq!(
        derive_pr_state("MERGED", &CiClassification::Passed),
        PrState::Merged
    );
    assert_eq!(derive_pr_state("closed", &CiClassification::Passed), PrState::Closed);
    assert_eq!(
        derive_pr_state("OPEN", &CiClassification::Passed),
        PrState::CiPassed
    );
    assert_eq!(
        derive_pr_state("OPEN", &CiClassification::Failed),
        PrState::CiFailed
    );
    assert_eq!(
        derive_pr_state("OPEN", &CiClassification::Unknown),
        PrState::CiPending
    );
    assert_eq!(
        derive_pr_state("OPEN", &CiClassification::Cancelled),
        PrState::CiPending
    );
}

#[test]
fn parse_gh_pr_view_reads_full_view_and_create_output() {
    let view = parse_gh_pr_view(VIEW_PASSED).unwrap();
    assert_eq!(view.number, 7);
    assert_eq!(view.state, "OPEN");
    assert_eq!(view.mergeable, "MERGEABLE");
    assert_eq!(view.review_decision.as_deref(), Some("APPROVED"));
    assert_eq!(view.checks.len(), 2);
    // `gh pr create` emits only number/url/state; mergeability and the
    // rollup default leniently.
    let created = parse_gh_pr_view(
        r#"{"number":7,"url":"https://github.com/acme/widgets/pull/7","state":"OPEN"}"#,
    )
    .unwrap();
    assert_eq!(created.number, 7);
    assert_eq!(created.mergeable, "UNKNOWN");
    assert!(created.checks.is_empty());
    assert!(matches!(
        parse_gh_pr_view(r#"{"url":"https://github.com/acme/widgets/pull/7"}"#),
        Err(PrDeliveryError::InvalidGhOutput(_))
    ));
}

#[test]
fn apply_pr_view_refreshes_state_ci_and_mergeability_only() {
    let receipt = pr_receipt(JOB_ID.parse().unwrap(), PrState::Created, CiClassification::Unknown, false);
    let view = parse_gh_pr_view(VIEW_PASSED).unwrap();
    let refreshed = apply_pr_view(receipt.clone(), &view, "");
    assert_eq!(refreshed.pr_number, 7);
    assert_eq!(refreshed.pr_url, receipt.pr_url);
    assert_eq!(refreshed.state, PrState::CiPassed);
    assert_eq!(refreshed.ci_status, CiClassification::Passed);
    assert!(refreshed.mergeable);
}

#[test]
fn pr_receipt_round_trips_and_denies_unknown_fields() {
    let receipt = pr_receipt(JOB_ID.parse().unwrap(), PrState::CiPassed, CiClassification::Passed, true);
    let json = serde_json::to_string_pretty(&receipt).unwrap();
    let restored: PrReceipt = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, receipt);
    let with_unknown = json.replacen("\"created_at_ms\"", "\"surprise\": 1, \"created_at_ms\"", 1);
    let error: serde_json::Error = serde_json::from_str::<PrReceipt>(&with_unknown).unwrap_err();
    assert!(error.to_string().contains("unknown field"));
}

// ---------------------------------------------------------------------------
// Merge policy (pure)
// ---------------------------------------------------------------------------

#[test]
fn merge_policy_defaults_are_fail_safe() {
    let policy = MergePolicy::default();
    assert!(policy.require_ci_pass);
    assert!(policy.require_approval);
    assert!(policy.require_reviewers);
    assert!(policy.branch_protection);
    assert!(policy.required_checks.is_empty());
}

#[test]
fn merge_allowed_when_all_gates_pass() {
    let receipt = pr_receipt(JOB_ID.parse().unwrap(), PrState::CiPassed, CiClassification::Passed, true);
    let decision = check_merge_policy(
        &MergePolicy::default(),
        &receipt,
        true,
        true,
        true,
        &[],
    );
    assert_eq!(decision, MergeDecision::Allowed);
}

#[test]
fn merge_blocked_when_ci_has_not_passed() {
    for ci in [
        CiClassification::Unknown,
        CiClassification::Cancelled,
        CiClassification::InfrastructureFailure(InfrastructureFailure::ProviderOutage),
        CiClassification::Failed,
    ] {
        let description = format!("{ci:?}");
        let receipt = pr_receipt(JOB_ID.parse().unwrap(), PrState::CiPending, ci, true);
        let decision = check_merge_policy(&MergePolicy::default(), &receipt, true, true, true, &[]);
        let MergeDecision::Blocked { reasons } = decision else {
            panic!("expected blocked for ci {description}");
        };
        assert!(
            reasons.iter().any(|reason| reason.contains("CI has not passed")),
            "expected a CI reason in {reasons:?}"
        );
    }
}

#[test]
fn merge_blocked_when_approval_missing_croc036() {
    let receipt = pr_receipt(JOB_ID.parse().unwrap(), PrState::CiPassed, CiClassification::Passed, true);
    let decision = check_merge_policy(&MergePolicy::default(), &receipt, true, true, false, &[]);
    let MergeDecision::Blocked { reasons } = decision else {
        panic!("expected blocked");
    };
    assert!(reasons.iter().any(|reason| reason.contains("Croc approval")));
}

#[test]
fn merge_blocked_when_reviewers_have_not_approved() {
    let receipt = pr_receipt(JOB_ID.parse().unwrap(), PrState::CiPassed, CiClassification::Passed, true);
    let decision = check_merge_policy(&MergePolicy::default(), &receipt, true, false, true, &[]);
    let MergeDecision::Blocked { reasons } = decision else {
        panic!("expected blocked");
    };
    assert!(reasons.iter().any(|reason| reason.contains("reviewers")));
}

#[test]
fn merge_blocked_when_required_checks_fail() {
    let receipt = pr_receipt(JOB_ID.parse().unwrap(), PrState::CiPassed, CiClassification::Passed, true);
    let policy = MergePolicy {
        required_checks: vec!["build".to_string()],
        ..MergePolicy::default()
    };
    let decision = check_merge_policy(&policy, &receipt, false, true, true, &[]);
    let MergeDecision::Blocked { reasons } = decision else {
        panic!("expected blocked");
    };
    assert!(reasons.iter().any(|reason| reason.contains("required status checks")));
}

#[test]
fn merge_blocked_when_branch_protection_checks_fail() {
    let receipt = pr_receipt(JOB_ID.parse().unwrap(), PrState::CiPassed, CiClassification::Passed, true);
    let policy = MergePolicy {
        required_checks: vec![],
        branch_protection: true,
        ..MergePolicy::default()
    };
    let decision = check_merge_policy(&policy, &receipt, false, true, true, &[]);
    let MergeDecision::Blocked { reasons } = decision else {
        panic!("expected blocked");
    };
    assert!(reasons.iter().any(|reason| reason.contains("required status checks")));
}

#[test]
fn merge_blocked_when_blocker_findings_exist() {
    let receipt = pr_receipt(JOB_ID.parse().unwrap(), PrState::CiPassed, CiClassification::Passed, true);
    let decision = check_merge_policy(
        &MergePolicy::default(),
        &receipt,
        true,
        true,
        true,
        &[blocker_finding("F-1")],
    );
    let MergeDecision::Blocked { reasons } = decision else {
        panic!("expected blocked");
    };
    assert!(reasons.iter().any(|reason| reason.contains("blocker finding 'F-1'")));
}

#[test]
fn merge_blocked_when_pr_is_not_mergeable() {
    let receipt = pr_receipt(JOB_ID.parse().unwrap(), PrState::CiPassed, CiClassification::Passed, false);
    let decision = check_merge_policy(&MergePolicy::default(), &receipt, true, true, true, &[]);
    let MergeDecision::Blocked { reasons } = decision else {
        panic!("expected blocked");
    };
    assert!(reasons.iter().any(|reason| reason.contains("not mergeable")));
}

#[test]
fn merge_blocked_when_pr_is_merged_or_closed() {
    for state in [PrState::Merged, PrState::Closed] {
        let receipt = pr_receipt(JOB_ID.parse().unwrap(), state, CiClassification::Passed, true);
        let decision = check_merge_policy(&MergePolicy::default(), &receipt, true, true, true, &[]);
        let MergeDecision::Blocked { reasons } = decision else {
            panic!("expected blocked for {state:?}");
        };
        assert!(reasons.iter().any(|reason| reason.contains("not open")));
    }
}

// ---------------------------------------------------------------------------
// Service-level: PR create/update idempotency
// ---------------------------------------------------------------------------

#[test]
fn deliver_pr_requires_jobs_core_enabled() {
    let env = TestEnv::disabled();
    let job_id: JobId = JOB_ID.parse().unwrap();
    let scripted = ScriptedRunner::new(|_, _| out(0, "", ""));
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let result = service.deliver_pr(
        &job_id,
        &env.user(),
        "test:gate",
        0,
        "widgets",
        "title",
        "body",
    );
    assert!(
        matches!(result, Err(PrDeliveryError::JobsCoreDisabled)),
        "expected JobsCoreDisabled, got {result:?}"
    );
    assert!(scripted.log().is_empty());
}

#[test]
fn deliver_pr_requires_a_delivery_receipt_first() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("pr-no-delivery");
    let (repo, _) = init_git_repo(env._dir.path());
    register_project(&env, "widgets", &repo);
    // No DeliveryReceipt artifact: the PR must fail closed before any
    // remote call.
    let scripted = ScriptedRunner::new(|_, _| out(0, "", ""));
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let result = service.deliver_pr(
        &job_id,
        &env.user(),
        "test:pr",
        epoch,
        "widgets",
        "title",
        "body",
    );
    assert!(
        matches!(result, Err(PrDeliveryError::MissingDeliveryReceipt { .. })),
        "expected MissingDeliveryReceipt, got {result:?}"
    );
    assert!(scripted.log().is_empty());
}

#[test]
fn deliver_pr_create_is_idempotent_on_rerun() {
    let (env, job_id, scripted) = pr_env(happy_respond(VIEW_PASSED));
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let first = service
        .deliver_pr(&job_id, &env.user(), "test:pr:1", epoch, "widgets", "Title", "Body")
        .expect("first deliver_pr must succeed");
    assert_eq!(first.pr_number, 7);
    assert_eq!(first.branch, "croc/pr-test");
    assert_eq!(first.base_branch, "main");
    assert_eq!(first.ci_status, CiClassification::Passed);
    assert_eq!(first.state, PrState::CiPassed);

    // Rerun: same PR number, no second create, one in-place edit.
    let second = service
        .deliver_pr(&job_id, &env.user(), "test:pr:2", epoch, "widgets", "Title v2", "Body v2")
        .expect("rerun deliver_pr must succeed");
    assert_eq!(second.pr_number, 7);
    assert_eq!(second.state, PrState::Updated);
    assert_eq!(second.pr_url, first.pr_url);
    assert_eq!(scripted.count("gh pr create"), 1, "a rerun must not create a second PR");
    assert_eq!(scripted.count("pr edit 7"), 1, "a rerun must update the existing PR");
    assert_eq!(scripted.count("git push origin"), 1, "the branch is pushed once");
}

#[test]
fn deliver_pr_recovers_from_host_already_exists() {
    // Simulate a crash between `gh pr create` and the receipt write: the
    // rerun's create is rejected by the host and falls back to view + edit.
    let respond = |program: &str, args: &[&str]| match (program, args.first().copied().unwrap_or("")) {
        ("gh", "pr") if args.get(1) == Some(&"create") => out(
            1,
            "",
            "a pull request already exists for this branch: https://github.com/acme/widgets/pull/7",
        ),
        _ => {
            let happy = happy_respond(VIEW_PASSED);
            happy(program, args)
        }
    };
    let (env, job_id, scripted) = pr_env(respond);
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let receipt = service
        .deliver_pr(&job_id, &env.user(), "test:pr", epoch, "widgets", "Title", "Body")
        .expect("already-exists fallback must succeed");
    assert_eq!(receipt.pr_number, 7);
    assert_eq!(scripted.count("gh pr view"), 2, "view-by-branch fallback plus refresh");
}

#[test]
fn deliver_pr_refuses_to_move_an_existing_remote_branch() {
    let respond = |program: &str, args: &[&str]| match (program, args.first().copied().unwrap_or("")) {
        // The remote branch exists at a different sha: no force-push.
        ("git", "ls-remote") => out(0, "def4567890ab\trefs/heads/croc/pr-test\n", ""),
        ("git", "rev-parse") => out(0, "abc123def456\n", ""),
        _ => {
            let happy = happy_respond(VIEW_PASSED);
            happy(program, args)
        }
    };
    let (env, job_id, scripted) = pr_env(respond);
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let result = service.deliver_pr(
        &job_id,
        &env.user(),
        "test:pr",
        epoch,
        "widgets",
        "Title",
        "Body",
    );
    assert!(
        matches!(result, Err(PrDeliveryError::RemoteBranchExists { .. })),
        "expected RemoteBranchExists, got {result:?}"
    );
    assert_eq!(scripted.count("git push"), 0, "no push may happen before the sha check");
    assert_eq!(scripted.count("gh pr create"), 0, "no PR may be created for a moved branch");
}

#[test]
fn deliver_pr_fails_closed_without_a_github_remote() {
    let respond = |program: &str, args: &[&str]| match (program, args.first().copied().unwrap_or("")) {
        ("git", "remote") => out(1, "", "error: No such remote 'origin'"),
        _ => {
            let happy = happy_respond(VIEW_PASSED);
            happy(program, args)
        }
    };
    let (env, job_id, scripted) = pr_env(respond);
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let result = service.deliver_pr(
        &job_id,
        &env.user(),
        "test:pr",
        epoch,
        "widgets",
        "Title",
        "Body",
    );
    assert!(
        matches!(result, Err(PrDeliveryError::NoRemoteConfigured { .. })),
        "expected NoRemoteConfigured, got {result:?}"
    );
}

// ---------------------------------------------------------------------------
// Service-level: merge enforcement
// ---------------------------------------------------------------------------

#[test]
fn merge_pr_blocked_when_ci_has_not_passed_and_no_merge_is_attempted() {
    let (env, job_id, scripted) = pr_env(happy_respond(VIEW_PENDING));
    write_pr_receipt(
        &env,
        &job_id,
        &pr_receipt(job_id, PrState::Created, CiClassification::Unknown, true),
    );
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let result = service.merge_pr(
        &job_id,
        &env.user(),
        "test:merge",
        epoch,
        "widgets",
        &MergePolicy::default(),
    );
    let Err(PrDeliveryError::MergeBlocked { reasons }) = result else {
        panic!("expected MergeBlocked, got {result:?}");
    };
    assert!(
        reasons.iter().any(|reason| reason.contains("CI has not passed")),
        "expected a CI reason in {reasons:?}"
    );
    assert_eq!(scripted.count("gh pr merge"), 0, "a blocked policy never merges");
}

#[test]
fn merge_pr_blocked_when_cancelled_ci_and_no_merge_is_attempted() {
    let (env, job_id, scripted) = pr_env(happy_respond(VIEW_CANCELLED));
    write_pr_receipt(
        &env,
        &job_id,
        &pr_receipt(job_id, PrState::Created, CiClassification::Unknown, true),
    );
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let result = service.merge_pr(
        &job_id,
        &env.user(),
        "test:merge",
        epoch,
        "widgets",
        &MergePolicy::default(),
    );
    let Err(PrDeliveryError::MergeBlocked { reasons }) = result else {
        panic!("expected MergeBlocked, got {result:?}");
    };
    assert!(
        reasons.iter().any(|reason| reason.contains("CI has not passed")),
        "expected a CI reason in {reasons:?}"
    );
    assert_eq!(scripted.count("gh pr merge"), 0);
}

#[test]
fn merge_pr_blocked_when_croc_approval_missing_croc036() {
    // High project risk makes the CROC-036 policy require approval; without
    // an approval.json artifact the merge fails closed.
    let env = TestEnv::enabled();
    let job_id = env.start_job("pr-approval-test");
    let (repo, _) = init_git_repo(env._dir.path());
    ProjectRegistry::new(env.config.clone())
        .add(AddProjectRequest {
            id: "widgets".parse().unwrap(),
            path: repo,
            default_branch: None,
            risk: ProjectRisk::High,
        })
        .unwrap();
    let store = ArtifactStore::new(env.job_dir(&job_id));
    store
        .write_json(
            ArtifactKind::DeliveryReceipt,
            &DeliveryReceipt {
                job_id,
                unit_id: job_id.to_string(),
                branch: "croc/pr-test".to_string(),
                base_revision: "abc123def456".to_string(),
                commit_sha: "abc123def456".to_string(),
                worktree_path: env._dir.path().join("worktree"),
                created_at_ms: 1_700_000_000_000,
            },
        )
        .unwrap();
    write_pr_receipt(
        &env,
        &job_id,
        &pr_receipt(job_id, PrState::CiPassed, CiClassification::Passed, true),
    );
    let scripted = ScriptedRunner::new(happy_respond(VIEW_PASSED));
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let result = service.merge_pr(
        &job_id,
        &env.user(),
        "test:merge",
        epoch,
        "widgets",
        &MergePolicy::default(),
    );
    let Err(PrDeliveryError::MergeBlocked { reasons }) = result else {
        panic!("expected MergeBlocked, got {result:?}");
    };
    assert!(
        reasons.iter().any(|reason| reason.contains("Croc approval")),
        "expected an approval reason in {reasons:?}"
    );
    assert_eq!(scripted.count("gh pr merge"), 0);
}

#[test]
fn merge_pr_succeeds_when_every_gate_passes() {
    let (env, job_id, scripted) = pr_env(happy_respond(VIEW_PASSED));
    write_pr_receipt(
        &env,
        &job_id,
        &pr_receipt(job_id, PrState::CiPassed, CiClassification::Passed, true),
    );
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let merged = service
        .merge_pr(
            &job_id,
            &env.user(),
            "test:merge",
            epoch,
            "widgets",
            &MergePolicy::default(),
        )
        .expect("all gates pass: merge must succeed");
    assert_eq!(merged.pr_number, 7);
    assert_eq!(merged.state, PrState::Merged);
    assert_eq!(scripted.count("gh pr merge 7"), 1);
    // The merged state is durable: a fresh service reads Merged back.
    let store = ArtifactStore::new(env.job_dir(&job_id));
    let persisted = store.read_json::<PrReceipt>(ArtifactKind::PrReceipt).unwrap().unwrap();
    assert_eq!(persisted.state, PrState::Merged);
}

#[test]
fn merge_pr_idempotent_when_receipt_already_merged() {
    let (env, job_id, scripted) = pr_env(|_, _| panic!("a merged receipt needs no remote calls"));
    write_pr_receipt(
        &env,
        &job_id,
        &pr_receipt(job_id, PrState::Merged, CiClassification::Passed, true),
    );
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let merged = service
        .merge_pr(
            &job_id,
            &env.user(),
            "test:merge",
            epoch,
            "widgets",
            &MergePolicy::default(),
        )
        .expect("an already-merged receipt returns without remote calls");
    assert_eq!(merged.state, PrState::Merged);
    assert!(scripted.log().is_empty());
}

#[test]
fn merge_pr_accepts_host_merged_state_idempotently() {
    // A human merged on the host: the fresh view wins, the receipt is
    // persisted as Merged, and no second merge is attempted.
    let (env, job_id, scripted) = pr_env(happy_respond(VIEW_MERGED));
    write_pr_receipt(
        &env,
        &job_id,
        &pr_receipt(job_id, PrState::CiPassed, CiClassification::Passed, true),
    );
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let merged = service
        .merge_pr(
            &job_id,
            &env.user(),
            "test:merge",
            epoch,
            "widgets",
            &MergePolicy::default(),
        )
        .expect("host-merged is a successful idempotent merge");
    assert_eq!(merged.state, PrState::Merged);
    assert_eq!(scripted.count("gh pr merge"), 0);
}

#[test]
fn merge_pr_blocked_when_reviewers_have_not_approved() {
    let (env, job_id, scripted) = pr_env(happy_respond(VIEW_REVIEW_REQUIRED));
    write_pr_receipt(
        &env,
        &job_id,
        &pr_receipt(job_id, PrState::CiPassed, CiClassification::Passed, true),
    );
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let result = service.merge_pr(
        &job_id,
        &env.user(),
        "test:merge",
        epoch,
        "widgets",
        &MergePolicy::default(),
    );
    let Err(PrDeliveryError::MergeBlocked { reasons }) = result else {
        panic!("expected MergeBlocked, got {result:?}");
    };
    assert!(reasons.iter().any(|reason| reason.contains("reviewers")));
    assert_eq!(scripted.count("gh pr merge"), 0);
}

#[test]
fn merge_pr_blocked_when_pr_is_not_mergeable() {
    let (env, job_id, scripted) = pr_env(happy_respond(VIEW_CONFLICTING));
    write_pr_receipt(
        &env,
        &job_id,
        &pr_receipt(job_id, PrState::CiPassed, CiClassification::Passed, true),
    );
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let result = service.merge_pr(
        &job_id,
        &env.user(),
        "test:merge",
        epoch,
        "widgets",
        &MergePolicy::default(),
    );
    let Err(PrDeliveryError::MergeBlocked { reasons }) = result else {
        panic!("expected MergeBlocked, got {result:?}");
    };
    assert!(reasons.iter().any(|reason| reason.contains("not mergeable")));
    assert_eq!(scripted.count("gh pr merge"), 0);
}

#[test]
fn merge_pr_joins_branch_protection_required_checks() {
    // Branch protection requires build + lint; the view shows lint failing,
    // so the merge is blocked even though the policy lists no checks.
    let respond = |program: &str, args: &[&str]| match (program, args.first().copied().unwrap_or("")) {
        ("gh", "api") => out(0, "build\nlint\n", ""),
        _ => {
            let happy = happy_respond(VIEW_FAILED);
            happy(program, args)
        }
    };
    let (env, job_id, scripted) = pr_env(respond);
    write_pr_receipt(
        &env,
        &job_id,
        &pr_receipt(job_id, PrState::CiPassed, CiClassification::Passed, true),
    );
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let result = service.merge_pr(
        &job_id,
        &env.user(),
        "test:merge",
        epoch,
        "widgets",
        &MergePolicy::default(),
    );
    let Err(PrDeliveryError::MergeBlocked { reasons }) = result else {
        panic!("expected MergeBlocked, got {result:?}");
    };
    assert!(
        reasons.iter().any(|reason| reason.contains("required status checks")),
        "expected a required-checks reason in {reasons:?}"
    );
    assert_eq!(scripted.count("gh pr merge"), 0);
}

// ---------------------------------------------------------------------------
// Service-level: PR status refresh (review/CI tracking)
// ---------------------------------------------------------------------------

#[test]
fn refresh_pr_tracks_passed_ci_and_mergeability() {
    let (env, job_id, scripted) = pr_env(happy_respond(VIEW_PASSED));
    write_pr_receipt(
        &env,
        &job_id,
        &pr_receipt(job_id, PrState::Created, CiClassification::Unknown, false),
    );
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let refreshed = service
        .refresh_pr(&job_id, &env.user(), "test:status", epoch, "widgets", "")
        .expect("refresh must succeed");
    assert_eq!(refreshed.state, PrState::CiPassed);
    assert_eq!(refreshed.ci_status, CiClassification::Passed);
    assert!(refreshed.mergeable);
    // Durable: re-read from the artifact store.
    let persisted = ArtifactStore::new(env.job_dir(&job_id))
        .read_json::<PrReceipt>(ArtifactKind::PrReceipt)
        .unwrap()
        .unwrap();
    assert_eq!(persisted.ci_status, CiClassification::Passed);
}

#[test]
fn refresh_pr_classifies_infrastructure_failure_with_detail() {
    let (env, job_id, scripted) = pr_env(happy_respond(VIEW_FAILED));
    write_pr_receipt(
        &env,
        &job_id,
        &pr_receipt(job_id, PrState::CiPassed, CiClassification::Passed, true),
    );
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let refreshed = service
        .refresh_pr(
            &job_id,
            &env.user(),
            "test:status",
            epoch,
            "widgets",
            "fatal: no space left on device (ENOSPC)",
        )
        .expect("refresh must succeed");
    assert_eq!(
        refreshed.ci_status,
        CiClassification::InfrastructureFailure(InfrastructureFailure::EnvironmentExhaustion)
    );
    assert!(!refreshed.ci_status.may_dispatch_source_repair());
    // Without detail the same failure is Unknown: human review, never a
    // silent defect label.
    let refreshed = service
        .refresh_pr(&job_id, &env.user(), "test:status", epoch, "widgets", "")
        .expect("refresh must succeed");
    assert_eq!(refreshed.ci_status, CiClassification::Unknown);
}

#[test]
fn refresh_pr_classifies_code_defect_with_detail() {
    let (env, job_id, scripted) = pr_env(happy_respond(VIEW_FAILED));
    write_pr_receipt(
        &env,
        &job_id,
        &pr_receipt(job_id, PrState::CiPassed, CiClassification::Passed, true),
    );
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let refreshed = service
        .refresh_pr(
            &job_id,
            &env.user(),
            "test:status",
            epoch,
            "widgets",
            "assertion `left == right` failed at lib.rs:42",
        )
        .expect("refresh must succeed");
    assert_eq!(refreshed.ci_status, CiClassification::Failed);
    assert!(refreshed.ci_status.may_dispatch_source_repair());
    assert_eq!(refreshed.state, PrState::CiFailed);
}

#[test]
fn refresh_pr_requires_an_existing_pr_receipt() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("pr-no-receipt");
    let (repo, _) = init_git_repo(env._dir.path());
    register_project(&env, "widgets", &repo);
    let scripted = ScriptedRunner::new(|_, _| out(0, "", ""));
    let service = JobLifecycleService::with_pr_runner(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
        Box::new(scripted.clone()),
    );
    let epoch = service.current(&job_id).unwrap().owner_epoch;
    let result = service.refresh_pr(
        &job_id,
        &env.user(),
        "test:status",
        epoch,
        "widgets",
        "",
    );
    assert!(
        matches!(result, Err(PrDeliveryError::MissingPrReceipt { .. })),
        "expected MissingPrReceipt, got {result:?}"
    );
    assert!(scripted.log().is_empty());
}
