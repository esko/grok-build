//! Tests for the coordinator tools: happy paths, parameter validation,
//! unknown tools, and gating.

use super::TestEnv;
use crate::croc::job_lifecycle::coordinator_tools::{CoordinatorTools, ToolError};
use crate::croc::job_lifecycle::types::JobLifecycleError;
use serde_json::{Value, json};

fn tools(env: &TestEnv) -> CoordinatorTools<'_> {
    CoordinatorTools::new(&env.service)
}

fn job_id_of(response: &Value) -> String {
    response
        .get("job_id")
        .unwrap()
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn tool_registry_lists_all_tools_with_required_params() {
    let env = TestEnv::enabled();
    let specs = tools(&env).list_tools();
    assert_eq!(specs.len(), 15);
    let deliver = specs.iter().find(|s| s.name == "job_deliver").unwrap();
    assert_eq!(
        deliver.required_params,
        vec!["job_id".to_string(), "project_id".to_string()]
    );
    let start = specs.iter().find(|s| s.name == "job_start").unwrap();
    assert_eq!(
        start.required_params,
        vec!["name".to_string(), "intent".to_string()]
    );
    let complete = specs.iter().find(|s| s.name == "job_complete").unwrap();
    assert_eq!(
        complete.required_params,
        vec![
            "job_id".to_string(),
            "outcome".to_string(),
            "behavior_change".to_string(),
            "verification".to_string(),
            "risk".to_string(),
            "findings".to_string(),
            "unresolved_items".to_string(),
            "delivery_pointer".to_string(),
        ]
    );
    let ship_report = specs.iter().find(|s| s.name == "job_ship_report").unwrap();
    assert_eq!(ship_report.required_params, vec!["job_id".to_string()]);
}

#[test]
fn job_start_and_show_happy_path() {
    let env = TestEnv::enabled();
    let start = tools(&env)
        .execute(
            "job_start",
            json!({ "name": "tool job", "intent": "do it", "parameters": { "n": 1 } }),
        )
        .unwrap();
    assert_eq!(start["state"], json!("running"));
    assert_eq!(start["name"], json!("tool job"));
    let job_id = job_id_of(&start);

    let show = tools(&env)
        .execute("job_show", json!({ "job_id": job_id }))
        .unwrap();
    assert_eq!(show["state"], json!("running"));
    assert_eq!(show["metadata"]["name"], json!("tool job"));
    assert_eq!(show["event_count"], json!(2));
    assert_eq!(show["ship_report_present"], json!(false));
}

#[test]
fn job_pause_resume_cancel_happy_path() {
    let env = TestEnv::enabled();
    let start = tools(&env)
        .execute("job_start", json!({ "name": "n", "intent": "i" }))
        .unwrap();
    let job_id = job_id_of(&start);

    let paused = tools(&env)
        .execute("job_pause", json!({ "job_id": job_id, "reason": "quota" }))
        .unwrap();
    assert_eq!(paused["state"], json!("paused"));
    assert_eq!(paused["reason"], json!("quota"));

    let resumed = tools(&env)
        .execute("job_resume", json!({ "job_id": job_id }))
        .unwrap();
    assert_eq!(resumed["state"], json!("running"));

    // Retrying the same pause request is idempotent: the store's dedup
    // returns AlreadyApplied rather than writing a second event. Events so
    // far: created, started, paused, resumed = 4; the retry adds nothing.
    tools(&env)
        .execute("job_pause", json!({ "job_id": job_id, "reason": "quota" }))
        .unwrap();
    let view = tools(&env)
        .execute("job_show", json!({ "job_id": job_id }))
        .unwrap();
    assert_eq!(view["event_count"], json!(4));

    let cancelled = tools(&env)
        .execute("job_cancel", json!({ "job_id": job_id }))
        .unwrap();
    assert_eq!(cancelled["state"], json!("cancelled"));

    // A pause with a different reason after cancel is an invalid
    // transition (the fresh key reaches the store's transition check).
    let error = tools(&env)
        .execute(
            "job_pause",
            json!({ "job_id": job_id, "reason": "different" }),
        )
        .unwrap_err();
    assert!(matches!(
        error,
        ToolError::Lifecycle(JobLifecycleError::JobStore(_))
    ));
}

#[test]
fn job_artifacts_lists_and_filters() {
    let env = TestEnv::enabled();
    let start = tools(&env)
        .execute("job_start", json!({ "name": "n", "intent": "i" }))
        .unwrap();
    let job_id = job_id_of(&start);

    let empty = tools(&env)
        .execute("job_artifacts", json!({ "job_id": job_id }))
        .unwrap();
    assert_eq!(empty["artifacts"].as_array().unwrap().len(), 0);

    tools(&env)
        .execute("job_approve", json!({ "job_id": job_id, "comments": "ok" }))
        .unwrap();
    let all = tools(&env)
        .execute("job_artifacts", json!({ "job_id": job_id }))
        .unwrap();
    assert_eq!(all["artifacts"].as_array().unwrap().len(), 1);
    assert_eq!(all["artifacts"][0]["kind"], json!("approval"));

    let filtered = tools(&env)
        .execute(
            "job_artifacts",
            json!({ "job_id": job_id, "kind": "approval" }),
        )
        .unwrap();
    assert_eq!(filtered["artifacts"].as_array().unwrap().len(), 1);

    let error = tools(&env)
        .execute("job_artifacts", json!({ "job_id": job_id, "kind": "nope" }))
        .unwrap_err();
    assert!(matches!(error, ToolError::InvalidParameters(_, _)));
}

#[test]
fn job_steer_sequences_and_job_approve_are_durable() {
    let env = TestEnv::enabled();
    let start = tools(&env)
        .execute("job_start", json!({ "name": "n", "intent": "i" }))
        .unwrap();
    let job_id = job_id_of(&start);

    let first = tools(&env)
        .execute(
            "job_steer",
            json!({ "job_id": job_id, "instruction": "one" }),
        )
        .unwrap();
    assert_eq!(first["steer_sequence"], json!(1));
    let second = tools(&env)
        .execute(
            "job_steer",
            json!({ "job_id": job_id, "instruction": "two" }),
        )
        .unwrap();
    assert_eq!(second["steer_sequence"], json!(2));

    tools(&env)
        .execute("job_approve", json!({ "job_id": job_id }))
        .unwrap();

    let reopened = env.reopen();
    let view = CoordinatorTools::new(&reopened)
        .execute("job_show", json!({ "job_id": job_id }))
        .unwrap();
    assert_eq!(view["steer_count"], json!(2));
    assert_eq!(view["approvals"].as_array().unwrap().len(), 1);
    assert_eq!(view["approvals"][0]["decision"], json!("approved"));
}

#[test]
fn job_list_reports_all_jobs() {
    let env = TestEnv::enabled();
    tools(&env)
        .execute("job_start", json!({ "name": "a", "intent": "i" }))
        .unwrap();
    tools(&env)
        .execute("job_start", json!({ "name": "b", "intent": "i" }))
        .unwrap();
    let list = tools(&env).execute("job_list", json!({})).unwrap();
    let jobs = list["jobs"].as_array().unwrap();
    assert_eq!(jobs.len(), 2);
    assert!(jobs.iter().all(|j| j["state"] == json!("running")));
}

#[test]
fn unknown_tool_is_rejected() {
    let env = TestEnv::enabled();
    let error = tools(&env)
        .execute("job_launch_missiles", json!({}))
        .unwrap_err();
    assert!(matches!(error, ToolError::UnknownTool(name) if name == "job_launch_missiles"));
}

#[test]
fn missing_and_invalid_parameters_are_rejected() {
    let env = TestEnv::enabled();
    let missing = tools(&env).execute("job_start", json!({})).unwrap_err();
    assert!(
        matches!(missing, ToolError::InvalidParameters(ref tool, _) if tool == "job_start"),
        "unexpected: {missing:?}"
    );

    let bad_id = tools(&env)
        .execute("job_show", json!({ "job_id": "not-a-uuid" }))
        .unwrap_err();
    assert!(
        matches!(bad_id, ToolError::InvalidParameters(ref tool, _) if tool == "job_show"),
        "unexpected: {bad_id:?}"
    );

    let missing_instruction = tools(&env)
        .execute(
            "job_steer",
            json!({ "job_id": "00000000-0000-7000-8000-000000000001" }),
        )
        .unwrap_err();
    assert!(
        matches!(missing_instruction, ToolError::InvalidParameters(ref tool, _) if tool == "job_steer"),
        "unexpected: {missing_instruction:?}"
    );
}

#[test]
fn gate_disabled_rejects_tools() {
    let env = TestEnv::disabled();
    let error = tools(&env)
        .execute("job_start", json!({ "name": "n", "intent": "i" }))
        .unwrap_err();
    assert!(
        matches!(
            error,
            ToolError::Lifecycle(JobLifecycleError::JobsCoreDisabled)
        ),
        "unexpected: {error:?}"
    );
    let error = tools(&env).execute("job_list", json!({})).unwrap_err();
    assert!(matches!(
        error,
        ToolError::Lifecycle(JobLifecycleError::JobsCoreDisabled)
    ));
}

#[test]
fn job_start_twice_mints_two_distinct_jobs() {
    let env = TestEnv::enabled();
    let first = tools(&env)
        .execute("job_start", json!({ "name": "n", "intent": "i" }))
        .unwrap();
    let second = tools(&env)
        .execute("job_start", json!({ "name": "n", "intent": "i" }))
        .unwrap();
    assert_ne!(job_id_of(&first), job_id_of(&second));
    let list = tools(&env).execute("job_list", json!({})).unwrap();
    assert_eq!(list["jobs"].as_array().unwrap().len(), 2);
}

#[test]
fn show_reports_the_same_state_as_the_store() {
    let env = TestEnv::enabled();
    let start = tools(&env)
        .execute("job_start", json!({ "name": "n", "intent": "i" }))
        .unwrap();
    let job_id: xai_grok_config::croc_job_store::JobId = job_id_of(&start).parse().unwrap();
    let view = tools(&env)
        .execute("job_show", json!({ "job_id": job_id }))
        .unwrap();
    let stored = env.service.current(&job_id).unwrap();
    assert_eq!(view["state"], json!(stored.state));
    assert_eq!(view["owner_epoch"], json!(stored.owner_epoch));
    assert_eq!(view["last_sequence"], json!(stored.last_sequence));
}
