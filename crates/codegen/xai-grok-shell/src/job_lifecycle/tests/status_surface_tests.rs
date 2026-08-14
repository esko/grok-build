//! Tests for the CROC-055 Herdr status surface.

use xai_grok_config::croc_job_store::{Actor, ActorKind, JobId};
use xai_grok_config::croc_work_packet::{
    Budgets, EvaluatorStrength, ExecutionHints, Partitionability, Risk, RiskLevel,
    SequentialDependency, WORK_PACKET_SCHEMA_VERSION, WorkPacket,
};

use crate::croc::job_lifecycle::findings::{
    Finding, FindingAction, FindingCategory, FindingSeverity, FindingStatus, GateOutcome,
    GateResult,
};
use crate::croc::job_lifecycle::status_surface::{
    DetailLevel, JobHealth, render_status,
};
use crate::croc::job_lifecycle::tests::TestEnv;
use crate::croc::job_lifecycle::types::now_ms;

/// A valid finding; the description and location make its dedup fingerprint
/// controllable (two findings with the same description and location are
/// duplicates, CROC-043).
fn finding(id: &str, description: &str, location: &str) -> Finding {
    Finding {
        id: id.to_string(),
        severity: FindingSeverity::Medium,
        action: FindingAction::NoOp,
        category: FindingCategory::Correctness,
        description: description.to_string(),
        evidence: "repro: unit test below".to_string(),
        affected_location: Some(location.to_string()),
        violated_criterion: None,
        permitted_repair_scope: vec![],
        status: FindingStatus::Open,
    }
}

/// A blocker finding (severity high) so a `fail` outcome validates.
fn blocker_finding(id: &str, description: &str) -> Finding {
    Finding {
        severity: FindingSeverity::High,
        ..finding(id, description, "build.log:1")
    }
}

fn gate_result(
    gate_name: &str,
    evaluated_at_ms: u64,
    outcome: GateOutcome,
    findings: Vec<Finding>,
) -> GateResult {
    GateResult {
        gate_name: gate_name.to_string(),
        outcome,
        findings,
        evaluator_version: "test-evaluator-0.1.0".to_string(),
        evaluated_at_ms,
    }
}

fn worker_actor(name: &str) -> Actor {
    Actor {
        kind: ActorKind::Worker,
        id: format!("worker-{name}"),
    }
}

/// Starts a job as a worker actor (a leaf-worker job, DEC-1).
fn start_worker(env: &TestEnv, name: &str) -> JobId {
    let key = format!("test:worker:{}:{}", name, now_ms());
    env.service
        .start(
            &worker_actor(name),
            &key,
            name,
            &format!("worker intent for {name}"),
            serde_json::json!({}),
        )
        .unwrap()
        .job_id
}

// ---------------------------------------------------------------------------
// Detail levels
// ---------------------------------------------------------------------------

#[test]
fn summary_hides_worker_noise_full_shows_all_jobs() {
    let env = TestEnv::enabled();
    env.start_job("coordinator-job");
    start_worker(&env, "worker-job");

    let summary = render_status(&env.service, DetailLevel::Summary);
    assert_eq!(
        summary.jobs.len(),
        1,
        "Summary must hide leaf-worker jobs (DEC-1)"
    );
    assert_eq!(summary.jobs[0].name, "coordinator-job");
    assert_eq!(summary.jobs[0].unit_count, 0, "no work packet, nothing planned");
    assert_eq!(summary.jobs[0].health, JobHealth::Healthy);
    // The population aggregate is the drill-up of worker state and stays in
    // Summary (DEC-3).
    let population = summary.population.expect("a worker exists");
    assert_eq!(population.total_workers, 1);
    assert_eq!(population.active_workers, 1);

    let full = render_status(&env.service, DetailLevel::Full);
    assert_eq!(full.jobs.len(), 2, "Full mode shows all jobs");
    let names: Vec<String> = full.jobs.iter().map(|job| job.name.clone()).collect();
    assert!(names.contains(&"coordinator-job".to_string()));
    assert!(names.contains(&"worker-job".to_string()));
}

#[test]
fn summary_hides_worker_gate_and_approval_detail() {
    let env = TestEnv::enabled();
    let worker = start_worker(&env, "worker-job");
    env.service
        .record_gate_result(
            &worker,
            &gate_result("tests", 1001, GateOutcome::Pass, vec![]),
        )
        .unwrap();
    env.service
        .approve(&worker, "alice", "approved", "worker detail")
        .unwrap();

    let summary = render_status(&env.service, DetailLevel::Summary);
    assert!(summary.gates.is_empty(), "worker gates are noise in Summary");
    assert!(
        summary.approvals.is_empty(),
        "worker approvals are noise in Summary"
    );

    let full = render_status(&env.service, DetailLevel::Full);
    assert_eq!(full.gates.len(), 1, "Full drills down into worker gates");
    assert_eq!(full.approvals.len(), 1);
}

// ---------------------------------------------------------------------------
// Coordinator aggregate
// ---------------------------------------------------------------------------

#[test]
fn coordinator_status_aggregates_across_mixed_outcomes() {
    let env = TestEnv::enabled();
    let succeeded = env.start_job("job-succeeded");
    let failed = env.start_job("job-failed");
    let cancelled = env.start_job("job-cancelled");
    let running = env.start_job("job-running");

    let epoch = env.service.current(&succeeded).unwrap().owner_epoch;
    env.service
        .succeed(&succeeded, &env.user(), "test:succeed:1", epoch, "done")
        .unwrap();
    let epoch = env.service.current(&failed).unwrap().owner_epoch;
    env.service
        .fail(&failed, &env.user(), "test:fail:1", epoch, "gate failed", None)
        .unwrap();
    let epoch = env.service.current(&cancelled).unwrap().owner_epoch;
    env.service
        .cancel(&cancelled, &env.user(), "test:cancel:1", epoch, "superseded")
        .unwrap();
    let _ = running;

    let surface = render_status(&env.service, DetailLevel::Summary);
    assert_eq!(surface.coordinator.active_jobs, 1, "only the running job is active");
    assert_eq!(surface.coordinator.completed_jobs, 1);
    assert_eq!(surface.coordinator.failed_jobs, 1);
    // Cancelled is terminal but neither completed nor failed: it is counted
    // in none of the three counters (its row still shows the state).
    assert!(surface.coordinator.uptime_seconds <= 60, "uptime is seconds since the oldest job was created");
    assert_eq!(surface.jobs.len(), 4, "all four jobs are visible in the jobs list");

    // The surface is a stable, serializable contract.
    let round_tripped: crate::croc::job_lifecycle::status_surface::StatusSurface =
        serde_json::from_str(&serde_json::to_string(&surface).unwrap()).unwrap();
    assert_eq!(round_tripped, surface);
}

// ---------------------------------------------------------------------------
// Population
// ---------------------------------------------------------------------------

#[test]
fn population_status_includes_yield_and_saturation() {
    let env = TestEnv::enabled();
    // Worker 1 produces two distinct claims.
    let w1 = start_worker(&env, "worker-a");
    env.service
        .record_gate_result(
            &w1,
            &gate_result(
                "tests",
                1001,
                GateOutcome::Pass,
                vec![
                    finding(
                        "f-1",
                        "parse loop drops input under load",
                        "crates/api/src/parse.rs:42",
                    ),
                    finding(
                        "f-2",
                        "retry storm on auth failures",
                        "crates/api/src/auth.rs:17",
                    ),
                ],
            ),
        )
        .unwrap();
    // Worker 2 re-finds worker 1's first claim and adds one new claim.
    let w2 = start_worker(&env, "worker-b");
    env.service
        .record_gate_result(
            &w2,
            &gate_result(
                "tests",
                2001,
                GateOutcome::Pass,
                vec![
                    finding(
                        "f-1b",
                        "parse loop drops input under load",
                        "crates/api/src/parse.rs:42",
                    ),
                    finding(
                        "f-3",
                        "unbounded request buffer growth",
                        "crates/api/src/http.rs:9",
                    ),
                ],
            ),
        )
        .unwrap();

    let surface = render_status(&env.service, DetailLevel::Summary);
    let population = surface.population.expect("worker jobs exist");
    assert_eq!(population.total_workers, 2);
    assert_eq!(population.active_workers, 2, "both workers are running");
    // Four findings total, three distinct claims: yield 3/4, saturation 1/4
    // — regardless of which worker's f-1 is counted first, the second is a
    // duplicate.
    assert!(
        (population.unique_yield - 0.75).abs() < 1e-9,
        "unique_yield = {}",
        population.unique_yield
    );
    assert!(
        (population.saturation - 0.25).abs() < 1e-9,
        "saturation = {}",
        population.saturation
    );
}

#[test]
fn no_worker_jobs_renders_no_population() {
    let env = TestEnv::enabled();
    env.start_job("coordinator-job");
    let surface = render_status(&env.service, DetailLevel::Full);
    assert!(surface.population.is_none(), "no leaf workers, no population");
}

// ---------------------------------------------------------------------------
// Gates and approvals
// ---------------------------------------------------------------------------

#[test]
fn gate_status_surfaces_from_gate_result_artifact() {
    let env = TestEnv::enabled();
    let job = env.start_job("gate-job");
    env.service
        .record_gate_result(
            &job,
            &gate_result("tests", 1234, GateOutcome::Pass, vec![]),
        )
        .unwrap();

    let surface = render_status(&env.service, DetailLevel::Summary);
    assert_eq!(surface.gates.len(), 1);
    assert_eq!(surface.gates[0].gate_name, "tests");
    assert_eq!(surface.gates[0].outcome, "pass", "stable wire name (CROC-025)");
    assert_eq!(surface.gates[0].evaluated_at_ms, 1234);
}

#[test]
fn approval_status_surfaces_from_approval_artifact() {
    let env = TestEnv::enabled();
    let job = env.start_job("approval-job");
    env.service
        .approve(&job, "alice", "approved", "looks good")
        .unwrap();

    let surface = render_status(&env.service, DetailLevel::Summary);
    assert_eq!(surface.approvals.len(), 1);
    assert_eq!(surface.approvals[0].decision, "approved");
    assert_eq!(surface.approvals[0].approver, "alice");
    assert!(surface.approvals[0].at_ms > 0);
}

// ---------------------------------------------------------------------------
// Health
// ---------------------------------------------------------------------------

#[test]
fn health_classifies_from_state_and_gate_outcome() {
    let env = TestEnv::enabled();
    let passing = env.start_job("job-passing");
    env.service
        .record_gate_result(&passing, &gate_result("tests", 1001, GateOutcome::Pass, vec![]))
        .unwrap();

    let asking = env.start_job("job-asking");
    env.service
        .record_gate_result(
            &asking,
            &gate_result(
                "tests",
                1002,
                GateOutcome::AskUser(vec![Finding {
                    action: FindingAction::AskUser,
                    ..finding(
                        "f-ask",
                        "product choice: schema migration strategy",
                        "crates/api/src/schema.rs:1",
                    )
                }]),
                vec![Finding {
                    action: FindingAction::AskUser,
                    ..finding(
                        "f-ask",
                        "product choice: schema migration strategy",
                        "crates/api/src/schema.rs:1",
                    )
                }],
            ),
        )
        .unwrap();

    let failing = env.start_job("job-failing");
    env.service
        .record_gate_result(
            &failing,
            &gate_result(
                "build",
                1003,
                GateOutcome::Fail("build is broken".to_string()),
                vec![blocker_finding("f-block", "build is broken")],
            ),
        )
        .unwrap();

    let dead = env.start_job("job-dead");
    let epoch = env.service.current(&dead).unwrap().owner_epoch;
    env.service
        .fail(&dead, &env.user(), "test:fail:dead", epoch, "unrecoverable", None)
        .unwrap();

    let surface = render_status(&env.service, DetailLevel::Full);
    let by_name = |name: &str| {
        surface
            .jobs
            .iter()
            .find(|job| job.name == name)
            .unwrap_or_else(|| panic!("job {name} missing"))
            .health
    };
    assert_eq!(by_name("job-passing"), JobHealth::Healthy);
    assert_eq!(by_name("job-asking"), JobHealth::ReviewNeeded);
    assert_eq!(by_name("job-failing"), JobHealth::Failing);
    assert_eq!(by_name("job-dead"), JobHealth::Failing);
}

// ---------------------------------------------------------------------------
// Unit count
// ---------------------------------------------------------------------------

#[test]
fn unit_count_surfaces_planned_fan_out_width() {
    let env = TestEnv::enabled();
    let planned = env.start_job("job-planned");
    env.service
        .write_artifact_json(
            &planned,
            crate::croc::job_lifecycle::artifacts::ArtifactKind::WorkPacket,
            &WorkPacket {
                schema_version: WORK_PACKET_SCHEMA_VERSION,
                job_id: planned.to_string(),
                objective: "ship the feature".to_string(),
                acceptance_criteria: vec!["works".to_string()],
                constraints: vec![],
                explicit_exclusions: vec![],
                decisions: vec![],
                open_product_questions: vec![],
                projects: vec![],
                risk: Risk {
                    level: RiskLevel::Low,
                    rationale: "low risk test packet".to_string(),
                    blast_radius: vec![],
                },
                verification: vec![],
                execution_hints: ExecutionHints {
                    partitionability: Partitionability::High,
                    sequential_dependency: SequentialDependency::Low,
                    evaluator_strength: EvaluatorStrength::Medium,
                    suggested_roles: vec![],
                },
                budgets: Budgets {
                    max_cost_usd: 1.0,
                    max_agents: 4,
                    max_wall_seconds: 60,
                },
            },
        )
        .unwrap();

    let plain = env.start_job("job-plain");

    let surface = render_status(&env.service, DetailLevel::Full);
    let by_name = |name: &str| surface.jobs.iter().find(|job| job.name == name).unwrap();
    assert_eq!(by_name("job-planned").unit_count, 4, "High partitionability fans out to the budget-capped width");
    assert_eq!(by_name("job-plain").unit_count, 0, "no work packet, nothing planned");
}

// ---------------------------------------------------------------------------
// Fail-safe rendering
// ---------------------------------------------------------------------------

#[test]
fn disabled_gate_renders_an_empty_surface() {
    let env = TestEnv::disabled();
    let surface = render_status(&env.service, DetailLevel::Full);
    assert!(surface.jobs.is_empty());
    assert!(surface.population.is_none());
    assert!(surface.gates.is_empty());
    assert!(surface.approvals.is_empty());
    assert_eq!(surface.coordinator.active_jobs, 0);
    assert_eq!(surface.coordinator.completed_jobs, 0);
    assert_eq!(surface.coordinator.failed_jobs, 0);
    assert_eq!(surface.coordinator.uptime_seconds, 0);
}
