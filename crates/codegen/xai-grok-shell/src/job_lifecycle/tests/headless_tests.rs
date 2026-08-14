//! Tests for the CROC-069 headless interface: stable exit codes,
//! machine-only output, idempotent retries, request documents, resumable
//! events with sequence dedup, and the full CI fixture cycle
//! (start -> observe -> approve -> deliver -> export) through the
//! stdin/stdout JSON surface.

use super::TestEnv;
use crate::croc::job_lifecycle::headless::{
    EXIT_ERROR, EXIT_OK, HeadlessRequest, HeadlessRunner,
};
use crate::croc::job_lifecycle::service::JobLifecycleService;
use crate::croc::job_lifecycle::ship_report::{SHIP_REPORT_SCHEMA_VERSION, ShipReport};
use serde_json::{Value, json};
use xai_grok_config::croc_job_store::{JobId, JobState};

fn sample_report() -> ShipReport {
    ShipReport {
        schema_version: SHIP_REPORT_SCHEMA_VERSION,
        outcome: "implemented the headless interface".to_string(),
        behavior_change: "jobs can be driven by machine JSON with stable exit codes".to_string(),
        verification: "unit tests pass".to_string(),
        risk: "no supervisor yet; execution lands in a later issue".to_string(),
        findings: "none".to_string(),
        unresolved_items: "none".to_string(),
        delivery_pointer: "worktree agent-a0c501bbff4c76f44".to_string(),
    }
}

/// A runner over a fresh service on the same directories as `env`
/// (process-equivalent reopen: the runner owns its service).
fn headless_runner(env: &TestEnv) -> HeadlessRunner {
    HeadlessRunner::new(JobLifecycleService::new(
        env.config.clone(),
        env.data.clone(),
        env.cwd.clone(),
    ))
}

fn start_request(name: &str) -> HeadlessRequest {
    HeadlessRequest {
        operation: "start".to_string(),
        job_id: None,
        idempotency_key: String::new(),
        params: json!({ "name": name, "intent": format!("intent for {name}") }),
    }
}

fn observe_request(job_id: JobId, after_sequence: u64) -> HeadlessRequest {
    HeadlessRequest {
        operation: "observe".to_string(),
        job_id: Some(job_id),
        idempotency_key: String::new(),
        params: json!({ "after_sequence": after_sequence }),
    }
}

fn job_id_of(response: &crate::croc::job_lifecycle::headless::HeadlessResponse) -> JobId {
    response.data["job_id"]
        .as_str()
        .expect("start data carries a machine-readable job_id")
        .parse()
        .expect("job_id parses")
}

#[test]
fn start_succeeds_with_exit_0_and_machine_output() {
    let env = TestEnv::enabled();
    let runner = headless_runner(&env);
    let response = runner.execute(&start_request("machine-start"));

    assert!(response.success, "{}", response.error.clone().unwrap_or_default());
    assert_eq!(response.exit_code, EXIT_OK);
    assert_eq!(response.error, None);
    assert!(response.sequence > 0, "start emits at least the created + started events");
    assert_eq!(response.data["state"], "running");
    assert_eq!(response.data["last_sequence"], response.sequence);
    assert!(!response.data["job_id"].as_str().unwrap().is_empty());

    let text = serde_json::to_string(&response).unwrap();
    assert!(!text.contains("message"), "headless output carries no prose field");
}

#[test]
fn observe_returns_json_without_prose() {
    let env = TestEnv::enabled();
    let runner = headless_runner(&env);
    let started = runner.execute(&start_request("observe-me"));
    let job_id = job_id_of(&started);

    let response = runner.execute(&observe_request(job_id, 0));
    assert!(response.success, "{}", response.error.clone().unwrap_or_default());
    assert_eq!(response.exit_code, EXIT_OK);

    let data = &response.data;
    assert_eq!(data["state"], "running");
    assert_eq!(data["last_sequence"], response.sequence);
    let events = data["events"].as_array().expect("events is an array");
    assert!(events.len() >= 2, "created + started are observable");
    assert_eq!(events[0]["event_type"], "job_created");
    assert_eq!(events[1]["event_type"], "job_started");
    assert_eq!(data["event_count"], events.len());

    let text = serde_json::to_string(&data).unwrap();
    assert!(!text.contains("message"), "observe data carries no prose");
    assert!(!text.contains("msg\""), "no prose-ish key names either");
}

#[test]
fn approve_succeeds_and_is_durable() {
    let env = TestEnv::enabled();
    let runner = headless_runner(&env);
    let started = runner.execute(&start_request("approve-me"));
    let job_id = job_id_of(&started);

    let response = runner.execute(&HeadlessRequest {
        operation: "approve".to_string(),
        job_id: Some(job_id),
        idempotency_key: "approval-1".to_string(),
        params: json!({ "approver": "ci-fixture", "decision": "approved" }),
    });
    assert!(response.success, "{}", response.error.clone().unwrap_or_default());
    assert_eq!(response.exit_code, EXIT_OK);
    assert_eq!(response.data["approved"], true);
    assert_eq!(response.data["decision"], "approved");
    assert_eq!(response.data["approver"], "ci-fixture");
    assert_eq!(response.sequence, started.sequence, "approval adds no store event");

    // Durable: visible through the environment's own service (reopen).
    let approvals = env.service.show(&job_id).unwrap().approvals;
    assert_eq!(approvals.len(), 1);
    assert_eq!(approvals[0].approver, "ci-fixture");
}

#[test]
fn deliver_succeeds_with_receipt() {
    let env = TestEnv::enabled();
    let runner = headless_runner(&env);
    let started = runner.execute(&start_request("deliver-me"));
    let job_id = job_id_of(&started);

    let response = runner.execute(&HeadlessRequest {
        operation: "deliver".to_string(),
        job_id: Some(job_id),
        idempotency_key: "deliver-1".to_string(),
        params: json!({ "report": sample_report() }),
    });
    assert!(response.success, "{}", response.error.clone().unwrap_or_default());
    assert_eq!(response.exit_code, EXIT_OK);
    assert_eq!(response.data["state"], "succeeded");
    assert_eq!(response.data["ship_report"], "ship_report.md");
    assert_eq!(response.data["schema_version"], SHIP_REPORT_SCHEMA_VERSION);
    assert!(response.data["bytes"].as_u64().unwrap() > 0);
    assert_eq!(response.data["idempotent_retry"], false);
    assert!(response.sequence > started.sequence, "deliver appends the succeeded event");

    let view = env.service.show(&job_id).unwrap();
    assert_eq!(view.state, JobState::Succeeded);
    assert!(view.ship_report_present);
}

#[test]
fn export_produces_jsonl_with_payloads() {
    let env = TestEnv::enabled();
    let runner = headless_runner(&env);
    let started = runner.execute(&start_request("export-me"));
    let job_id = job_id_of(&started);

    let delivered = runner.execute(&HeadlessRequest {
        operation: "deliver".to_string(),
        job_id: Some(job_id),
        idempotency_key: String::new(),
        params: json!({ "report": sample_report() }),
    });
    assert!(delivered.success, "{}", delivered.error.clone().unwrap_or_default());

    let response = runner.execute(&HeadlessRequest {
        operation: "export".to_string(),
        job_id: Some(job_id),
        idempotency_key: String::new(),
        params: json!({}),
    });
    assert!(response.success, "{}", response.error.clone().unwrap_or_default());
    assert_eq!(response.exit_code, EXIT_OK);
    let exported_count = response.data["exported_count"].as_u64().unwrap();
    assert_eq!(exported_count, 3, "created + started + succeeded");
    assert_eq!(response.data["last_sequence"], response.sequence);
    assert_eq!(response.data["after_sequence"], 0);

    let path = response.data["path"].as_str().unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len() as u64, exported_count);
    for line in &lines {
        let event: Value = serde_json::from_str(line).expect("every export line is one JSON event");
        assert_eq!(event["job_id"], response.data["job_id"]);
        assert!(event["sequence"].as_u64().unwrap() > 0);
    }
    // Payloads are included, not just summaries.
    let last: Value = serde_json::from_str(lines.last().unwrap()).unwrap();
    assert_eq!(last["event_type"], "job_succeeded");
    assert!(last["payload"]["result_summary"].is_string());
}

#[test]
fn export_resumes_from_after_sequence() {
    let env = TestEnv::enabled();
    let runner = headless_runner(&env);
    let started = runner.execute(&start_request("resume-export"));
    let job_id = job_id_of(&started);

    let response = runner.execute(&HeadlessRequest {
        operation: "export".to_string(),
        job_id: Some(job_id),
        idempotency_key: String::new(),
        params: json!({ "after_sequence": started.sequence }),
    });
    assert!(response.success, "{}", response.error.clone().unwrap_or_default());
    assert_eq!(response.data["exported_count"], 0, "nothing newer than the follower's sequence");

    let path = response.data["path"].as_str().unwrap();
    assert_eq!(std::fs::read_to_string(path).unwrap(), "");
}

#[test]
fn invalid_operation_exits_1() {
    let env = TestEnv::enabled();
    let runner = headless_runner(&env);
    let response = runner.execute(&HeadlessRequest {
        operation: "frobnicate".to_string(),
        job_id: None,
        idempotency_key: String::new(),
        params: json!({}),
    });
    assert!(!response.success);
    assert_eq!(response.exit_code, EXIT_ERROR);
    assert_eq!(response.data, json!({}));
    let error = response.error.as_deref().expect("failure carries an error");
    assert!(error.contains("frobnicate"), "{error}");
    assert_eq!(response.sequence, 0);
}

#[test]
fn gate_disabled_exits_1_with_error() {
    let env = TestEnv::disabled();
    let runner = headless_runner(&env);
    let response = runner.execute(&start_request("gated"));
    assert!(!response.success);
    assert_eq!(response.exit_code, EXIT_ERROR);
    let error = response.error.as_deref().unwrap();
    assert!(error.contains("jobs_core"), "{error}");
}

#[test]
fn missing_required_params_exit_1() {
    let env = TestEnv::enabled();
    let runner = headless_runner(&env);

    let no_name = runner.execute(&HeadlessRequest {
        operation: "start".to_string(),
        job_id: None,
        idempotency_key: String::new(),
        params: json!({}),
    });
    assert!(!no_name.success);
    assert_eq!(no_name.exit_code, EXIT_ERROR);
    assert!(no_name.error.as_deref().unwrap().contains("name"));

    let no_job_id = runner.execute(&HeadlessRequest {
        operation: "observe".to_string(),
        job_id: None,
        idempotency_key: String::new(),
        params: json!({}),
    });
    assert_eq!(no_job_id.exit_code, EXIT_ERROR);
    assert!(no_job_id.error.as_deref().unwrap().contains("job_id"));

    let no_report = runner.execute(&HeadlessRequest {
        operation: "deliver".to_string(),
        job_id: None,
        idempotency_key: String::new(),
        params: json!({}),
    });
    assert_eq!(no_report.exit_code, EXIT_ERROR);
}

#[test]
fn execute_json_handles_malformed_input_as_exit_1() {
    let env = TestEnv::enabled();
    let runner = headless_runner(&env);
    let out = runner.execute_json("{not json");
    assert_eq!(out.lines().count(), 1, "stdout is exactly one JSON line");
    let response: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(response["success"], false);
    assert_eq!(response["exit_code"], EXIT_ERROR);
    assert!(response["error"].as_str().unwrap().contains("invalid request json"));
    assert_eq!(response["sequence"], 0);
}

#[test]
fn request_document_is_persisted_and_reissuable() {
    let env = TestEnv::enabled();
    let runner = headless_runner(&env);
    let request = start_request("documented");
    let started = runner.execute(&request);
    let job_id = job_id_of(&started);

    // The genesis request is the job's request document.
    let path = env.job_dir(&job_id).join("headless_request.json");
    let text = std::fs::read_to_string(&path).expect("request document persisted");
    let round_tripped: HeadlessRequest = serde_json::from_str(&text).unwrap();
    assert_eq!(round_tripped, request);

    // observe returns the document in machine data.
    let observed = runner.execute(&observe_request(job_id, 0));
    assert_eq!(observed.data["request"]["operation"], "start");
    assert_eq!(observed.data["request"]["params"]["name"], "documented");

    // The document is executable: feeding it back to stdin succeeds.
    let out = headless_runner(&env).execute_json(&text);
    assert_eq!(out.lines().count(), 1);
    let response: Value = serde_json::from_str(&out).unwrap();
    assert_eq!(response["success"], true);
}

#[test]
fn event_follower_dedups_via_sequence() {
    let env = TestEnv::enabled();
    let runner = headless_runner(&env);
    let started = runner.execute(&start_request("follow-me"));
    let job_id = job_id_of(&started);
    let last_sequence = started.sequence;

    // Resume from the last processed sequence: nothing is re-sent.
    let resume = runner.execute(&observe_request(job_id, last_sequence));
    assert_eq!(resume.data["event_count"], 0);
    assert_eq!(resume.data["last_sequence"], last_sequence);

    // Approval is an artifact, not a store event: no sequence bump, no
    // re-sent events.
    let approved = runner.execute(&HeadlessRequest {
        operation: "approve".to_string(),
        job_id: Some(job_id),
        idempotency_key: String::new(),
        params: json!({ "approver": "follower" }),
    });
    assert!(approved.success);
    assert_eq!(approved.sequence, last_sequence);
    let resume = runner.execute(&observe_request(job_id, last_sequence));
    assert_eq!(resume.data["event_count"], 0);

    // Deliver twice with the same key and report: the retry is an
    // idempotent no-op that appends nothing.
    let deliver = HeadlessRequest {
        operation: "deliver".to_string(),
        job_id: Some(job_id),
        idempotency_key: "follow-deliver".to_string(),
        params: json!({ "report": sample_report() }),
    };
    let first = runner.execute(&deliver);
    assert!(first.success, "{}", first.error.clone().unwrap_or_default());
    assert_eq!(first.data["idempotent_retry"], false);
    let second = runner.execute(&deliver);
    assert!(second.success, "{}", second.error.clone().unwrap_or_default());
    assert_eq!(second.data["idempotent_retry"], true);
    assert_eq!(second.sequence, first.sequence);

    // The follower sees the succeeded event exactly once: newer than the
    // pre-delivery sequence, and nothing after the delivery sequence.
    let follower = runner.execute(&observe_request(job_id, last_sequence));
    assert_eq!(follower.data["event_count"], 1);
    assert_eq!(follower.data["events"][0]["event_type"], "job_succeeded");
    let after_first = runner.execute(&observe_request(job_id, first.sequence));
    assert_eq!(after_first.data["event_count"], 0);

    // A process-equivalent reopen sees the same dedup boundary.
    let reopened = headless_runner(&env);
    let resume = reopened.execute(&observe_request(job_id, last_sequence));
    assert_eq!(resume.data["event_count"], 1, "reopen does not duplicate events");
}

#[test]
fn deliver_with_different_report_after_success_fails_closed() {
    let env = TestEnv::enabled();
    let runner = headless_runner(&env);
    let started = runner.execute(&start_request("immutable"));
    let job_id = job_id_of(&started);

    let first = runner.execute(&HeadlessRequest {
        operation: "deliver".to_string(),
        job_id: Some(job_id),
        idempotency_key: String::new(),
        params: json!({ "report": sample_report() }),
    });
    assert!(first.success, "{}", first.error.clone().unwrap_or_default());

    let mut different = sample_report();
    different.outcome = "a different outcome".to_string();
    let retry = runner.execute(&HeadlessRequest {
        operation: "deliver".to_string(),
        job_id: Some(job_id),
        idempotency_key: String::new(),
        params: json!({ "report": different }),
    });
    assert!(!retry.success);
    assert_eq!(retry.exit_code, EXIT_ERROR);
    let error = retry.error.as_deref().unwrap();
    assert!(error.contains("different ship report"), "{error}");

    // The original report is untouched.
    let rendered =
        std::fs::read_to_string(env.job_dir(&job_id).join("artifacts/ship_report.md")).unwrap();
    assert!(rendered.contains("implemented the headless interface"));
    assert!(!rendered.contains("a different outcome"));
}

#[test]
fn ci_fixture_full_cycle_without_tui() {
    let env = TestEnv::enabled();
    let runner = headless_runner(&env);

    // start
    let start = json!({
        "operation": "start",
        "job_id": null,
        "idempotency_key": "ci:cycle",
        "params": { "name": "ci-fixture", "intent": "run the full headless cycle" },
    });
    let start_out = runner.execute_json(&start.to_string());
    assert_eq!(start_out.lines().count(), 1);
    let start_resp: Value = serde_json::from_str(&start_out).unwrap();
    assert_eq!(start_resp["exit_code"], EXIT_OK, "{start_out}");
    assert_eq!(start_resp["error"], Value::Null, "no error on success");
    let job_id = start_resp["data"]["job_id"].as_str().unwrap().to_string();

    // observe
    let observe = json!({
        "operation": "observe",
        "job_id": job_id,
        "idempotency_key": "",
        "params": {},
    });
    let observe_out = runner.execute_json(&observe.to_string());
    assert_eq!(observe_out.lines().count(), 1);
    let observe_resp: Value = serde_json::from_str(&observe_out).unwrap();
    assert_eq!(observe_resp["exit_code"], EXIT_OK, "{observe_out}");
    let events = observe_resp["data"]["events"].as_array().unwrap();
    assert!(events.len() >= 2, "job is observable immediately after start");

    // approve
    let approve = json!({
        "operation": "approve",
        "job_id": job_id,
        "idempotency_key": "ci:approve",
        "params": { "approver": "ci-fixture", "decision": "approved" },
    });
    let approve_out = runner.execute_json(&approve.to_string());
    let approve_resp: Value = serde_json::from_str(&approve_out).unwrap();
    assert_eq!(approve_resp["exit_code"], EXIT_OK, "{approve_out}");
    assert_eq!(approve_resp["data"]["approved"], true);

    // deliver
    let deliver = json!({
        "operation": "deliver",
        "job_id": job_id,
        "idempotency_key": "ci:deliver",
        "params": { "report": serde_json::to_value(sample_report()).unwrap() },
    });
    let deliver_out = runner.execute_json(&deliver.to_string());
    let deliver_resp: Value = serde_json::from_str(&deliver_out).unwrap();
    assert_eq!(deliver_resp["exit_code"], EXIT_OK, "{deliver_out}");
    assert_eq!(deliver_resp["data"]["state"], "succeeded");
    assert_eq!(deliver_resp["data"]["ship_report"], "ship_report.md");

    // export
    let export = json!({
        "operation": "export",
        "job_id": job_id,
        "idempotency_key": "",
        "params": {},
    });
    let export_out = runner.execute_json(&export.to_string());
    let export_resp: Value = serde_json::from_str(&export_out).unwrap();
    assert_eq!(export_resp["exit_code"], EXIT_OK, "{export_out}");
    assert_eq!(export_resp["data"]["exported_count"], 3);
    let path = export_resp["data"]["path"].as_str().unwrap();
    let exported = std::fs::read_to_string(path).unwrap();
    assert_eq!(exported.lines().count(), 3);
    let event_types: Vec<String> = exported
        .lines()
        .map(|line| {
            let event: Value = serde_json::from_str(line).expect("every line is one JSON event");
            event["event_type"].as_str().expect("event_type is a string").to_string()
        })
        .collect();
    assert_eq!(
        event_types,
        vec![
            "job_created".to_string(),
            "job_started".to_string(),
            "job_succeeded".to_string(),
        ],
        "the exported JSONL is the full machine-readable history"
    );
}
