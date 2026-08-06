//! Tests for the CLI command stubs: every `croc job ...` subcommand reads
//! the same materialized state through the shared service.

use super::TestEnv;
use crate::croc::job_lifecycle::cli_commands::{
    CliCommandResult, CrocJobSubcommand, handle_cli_subcommand_with,
};
use crate::croc::job_lifecycle::types::JobLifecycleError;
use serde_json::json;
use xai_grok_config::croc_job_store::JobId;

fn run(env: &TestEnv, cmd: CrocJobSubcommand) -> CliCommandResult {
    handle_cli_subcommand_with(&env.service, cmd).unwrap()
}

fn job_id_of(result: &CliCommandResult) -> JobId {
    result.job_id.clone().unwrap().parse().unwrap()
}

#[test]
fn cli_start_and_show_round_trip() {
    let env = TestEnv::enabled();
    let started = run(
        &env,
        CrocJobSubcommand::Start {
            name: "cli job".to_string(),
            intent: "verify the stubs".to_string(),
            parameters: json!({ "budget": 5 }),
        },
    );
    assert!(started.success);
    assert!(started.message.contains("Created and started job"));
    assert_eq!(started.data["state"], json!("running"));
    let job_id = job_id_of(&started);

    let shown = run(&env, CrocJobSubcommand::Show { job_id });
    assert_eq!(shown.data["job"]["state"], json!("running"));
    assert_eq!(shown.data["job"]["metadata"]["name"], json!("cli job"));
    assert_eq!(
        shown.data["job"]["metadata"]["parameters"],
        json!({ "budget": 5 })
    );
    assert_eq!(shown.data["job"]["event_count"], json!(2));
}

#[test]
fn cli_commands_read_the_same_materialized_state_as_the_store() {
    let env = TestEnv::enabled();
    let started = run(
        &env,
        CrocJobSubcommand::Start {
            name: "n".to_string(),
            intent: "i".to_string(),
            parameters: json!(null),
        },
    );
    let job_id = job_id_of(&started);
    let shown = run(&env, CrocJobSubcommand::Show { job_id });
    let stored = env.service.current(&job_id).unwrap();
    assert_eq!(shown.data["job"]["state"], json!(stored.state));
    assert_eq!(shown.data["job"]["owner_epoch"], json!(stored.owner_epoch));
    assert_eq!(
        shown.data["job"]["last_sequence"],
        json!(stored.last_sequence)
    );
}

#[test]
fn cli_pause_resume_cancel_happy_path() {
    let env = TestEnv::enabled();
    let started = run(
        &env,
        CrocJobSubcommand::Start {
            name: "n".to_string(),
            intent: "i".to_string(),
            parameters: json!(null),
        },
    );
    let job_id = job_id_of(&started);

    let paused = run(
        &env,
        CrocJobSubcommand::Pause {
            job_id,
            reason: Some("quota".to_string()),
        },
    );
    assert_eq!(paused.data["state"], json!("paused"));
    assert_eq!(paused.data["reason"], json!("quota"));

    let resumed = run(&env, CrocJobSubcommand::Resume { job_id });
    assert_eq!(resumed.data["state"], json!("running"));

    let cancelled = run(
        &env,
        CrocJobSubcommand::Cancel {
            job_id,
            reason: None,
        },
    );
    assert_eq!(cancelled.data["state"], json!("cancelled"));
}

#[test]
fn cli_pause_is_idempotent_for_repeated_identical_requests() {
    let env = TestEnv::enabled();
    let started = run(
        &env,
        CrocJobSubcommand::Start {
            name: "n".to_string(),
            intent: "i".to_string(),
            parameters: json!(null),
        },
    );
    let job_id = job_id_of(&started);
    run(
        &env,
        CrocJobSubcommand::Pause {
            job_id,
            reason: Some("quota".to_string()),
        },
    );
    // Same command, same deterministic key: the store returns AlreadyApplied.
    run(
        &env,
        CrocJobSubcommand::Pause {
            job_id,
            reason: Some("quota".to_string()),
        },
    );
    let shown = run(&env, CrocJobSubcommand::Show { job_id });
    assert_eq!(shown.data["job"]["event_count"], json!(3));
}

#[test]
fn cli_artifacts_lists_and_filters_by_kind() {
    let env = TestEnv::enabled();
    let started = run(
        &env,
        CrocJobSubcommand::Start {
            name: "n".to_string(),
            intent: "i".to_string(),
            parameters: json!(null),
        },
    );
    let job_id = job_id_of(&started);

    let empty = run(&env, CrocJobSubcommand::Artifacts { job_id, kind: None });
    assert_eq!(empty.data["artifacts"].as_array().unwrap().len(), 0);

    env.service
        .approve(&job_id, "reviewer", "approved", "")
        .unwrap();
    let all = run(&env, CrocJobSubcommand::Artifacts { job_id, kind: None });
    assert_eq!(all.data["artifacts"].as_array().unwrap().len(), 1);

    let filtered = run(
        &env,
        CrocJobSubcommand::Artifacts {
            job_id,
            kind: Some(crate::croc::job_lifecycle::artifacts::ArtifactKind::Approval),
        },
    );
    assert_eq!(filtered.data["artifacts"].as_array().unwrap().len(), 1);
}

#[test]
fn cli_list_reports_all_jobs() {
    let env = TestEnv::enabled();
    run(
        &env,
        CrocJobSubcommand::Start {
            name: "a".to_string(),
            intent: "i".to_string(),
            parameters: json!(null),
        },
    );
    run(
        &env,
        CrocJobSubcommand::Start {
            name: "b".to_string(),
            intent: "i".to_string(),
            parameters: json!(null),
        },
    );
    let listed = run(&env, CrocJobSubcommand::List);
    assert_eq!(listed.data["jobs"].as_array().unwrap().len(), 2);
    assert!(listed.message.contains("2 job(s)"));
}

#[test]
fn cli_commands_survive_a_reopen() {
    let env = TestEnv::enabled();
    let started = run(
        &env,
        CrocJobSubcommand::Start {
            name: "n".to_string(),
            intent: "i".to_string(),
            parameters: json!(null),
        },
    );
    let job_id = job_id_of(&started);

    let reopened = env.reopen();
    let shown = handle_cli_subcommand_with(&reopened, CrocJobSubcommand::Show { job_id }).unwrap();
    assert_eq!(shown.data["job"]["state"], json!("running"));
}

#[test]
fn cli_commands_are_gated() {
    let env = TestEnv::disabled();
    let error = handle_cli_subcommand_with(
        &env.service,
        CrocJobSubcommand::Start {
            name: "n".to_string(),
            intent: "i".to_string(),
            parameters: json!(null),
        },
    )
    .unwrap_err();
    assert!(
        matches!(error, JobLifecycleError::JobsCoreDisabled),
        "unexpected: {error:?}"
    );
}

#[test]
fn cli_subcommand_serde_round_trip() {
    let command = CrocJobSubcommand::Pause {
        job_id: "00000000-0000-7000-8000-000000000001".parse().unwrap(),
        reason: Some("quota".to_string()),
    };
    let json = serde_json::to_string(&command).unwrap();
    let back: CrocJobSubcommand = serde_json::from_str(&json).unwrap();
    assert_eq!(back, command);
}

#[test]
fn cli_show_state_name_matches_store_serialization() {
    let env = TestEnv::enabled();
    let started = run(
        &env,
        CrocJobSubcommand::Start {
            name: "n".to_string(),
            intent: "i".to_string(),
            parameters: json!(null),
        },
    );
    let job_id = job_id_of(&started);
    let shown = run(&env, CrocJobSubcommand::Show { job_id });
    let state: String = shown.data["job"]["state"].as_str().unwrap().to_string();
    assert_eq!(state, "running");
    assert_eq!(shown.message, format!("Job {job_id} is running"));
}
