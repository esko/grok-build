//! Tests for the ship report schema, markdown renderer, and its lifecycle
//! wiring (CROC-024 seam): completed jobs always carry a versioned report.

use super::TestEnv;
use crate::croc::job_lifecycle::artifacts::ArtifactKind;
use crate::croc::job_lifecycle::coordinator_tools::{CoordinatorTools, ToolError};
use crate::croc::job_lifecycle::ship_report::{
    RenderError, SHIP_REPORT_SCHEMA_VERSION, ShipReport, render_ship_report,
};
use crate::croc::job_lifecycle::types::JobLifecycleError;
use serde_json::json;
use xai_grok_config::croc_job_store::{JobState, JobStoreError};

fn sample_report() -> ShipReport {
    ShipReport {
        schema_version: SHIP_REPORT_SCHEMA_VERSION,
        outcome: "shipped".to_string(),
        behavior_change: "x changed".to_string(),
        verification: "tests pass".to_string(),
        risk: "low".to_string(),
        findings: "none".to_string(),
        unresolved_items: "none".to_string(),
        delivery_pointer: "branch main".to_string(),
    }
}

#[test]
fn render_markdown_includes_all_seven_sections_and_version() {
    let rendered = render_ship_report(&sample_report()).unwrap();
    for header in [
        "# Ship Report",
        "Report schema version: 1",
        "## Outcome",
        "## Behavior Change",
        "## Verification",
        "## Risk",
        "## Findings",
        "## Unresolved Items",
        "## Delivery Pointer",
    ] {
        assert!(
            rendered.contains(header),
            "missing {header:?} in:\n{rendered}"
        );
    }
    assert!(rendered.contains("\nshipped\n"));
}

#[test]
fn missing_field_is_rejected() {
    let mut report = sample_report();
    report.risk = "  ".to_string();
    let error = render_ship_report(&report).unwrap_err();
    assert!(
        matches!(error, RenderError::MissingRequiredField("risk")),
        "unexpected error: {error:?}"
    );
}

#[test]
fn unsupported_schema_version_is_rejected() {
    let mut report = sample_report();
    report.schema_version = 2;
    let json = serde_json::to_string(&report).unwrap();
    let error = ShipReport::from_json(&json).unwrap_err();
    assert!(
        matches!(error, RenderError::UnsupportedSchemaVersion { found: 2 }),
        "unexpected error: {error:?}"
    );
}

#[test]
fn to_json_from_json_round_trip_preserves_all_fields() {
    let original = sample_report();
    let json = original.to_json().unwrap();
    let restored = ShipReport::from_json(&json).unwrap();
    assert_eq!(restored, original);
}

#[test]
fn renderer_rejects_invalid_json() {
    let error = ShipReport::from_json("{not json").unwrap_err();
    assert!(matches!(error, RenderError::JsonParse(_)));
}

// ---------------------------------------------------------------------------
// Lifecycle wiring (service.complete + coordinator tools)
// ---------------------------------------------------------------------------

fn complete_params(job_id: &str) -> serde_json::Value {
    json!({
        "job_id": job_id,
        "outcome": "shipped",
        "behavior_change": "x changed",
        "verification": "tests pass",
        "risk": "low",
        "findings": "none",
        "unresolved_items": "none",
        "delivery_pointer": "branch main",
    })
}

#[test]
fn completed_job_always_has_ship_report_artifact() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("complete");
    let outcome = env
        .service
        .complete(&job_id, &env.coordinator(), &sample_report())
        .unwrap();
    assert_eq!(outcome.state, JobState::Succeeded);
    assert!(outcome.ship_report_markdown.contains("## Outcome"));
    assert!(
        outcome
            .ship_report_markdown
            .contains("Report schema version: 1")
    );

    let view = env.service.show(&job_id).unwrap();
    assert_eq!(view.state, JobState::Succeeded);
    assert!(view.ship_report_present);
    assert!(
        view.ship_report_markdown
            .as_deref()
            .unwrap()
            .contains("\nshipped\n")
    );

    // The canonical ship_report.md artifact exists and is listed.
    let artifacts = env.service.artifacts(&job_id).unwrap();
    let report_artifacts: Vec<_> = artifacts
        .iter()
        .filter(|a| a.kind == ArtifactKind::ShipReport)
        .collect();
    assert_eq!(report_artifacts.len(), 1);
    assert_eq!(report_artifacts[0].file_name, "ship_report.md");

    // Durable: a process-equivalent reopen still sees the report.
    let reopened = env.reopen();
    let view = reopened.show(&job_id).unwrap();
    assert!(view.ship_report_present);
    assert!(view.ship_report_markdown.is_some());
}

#[test]
fn completion_rejects_empty_fields_without_state_change() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("strict");
    for field in [
        "outcome",
        "behavior_change",
        "verification",
        "risk",
        "findings",
        "unresolved_items",
        "delivery_pointer",
    ] {
        let mut report = sample_report();
        let target = match field {
            "outcome" => &mut report.outcome,
            "behavior_change" => &mut report.behavior_change,
            "verification" => &mut report.verification,
            "risk" => &mut report.risk,
            "findings" => &mut report.findings,
            "unresolved_items" => &mut report.unresolved_items,
            "delivery_pointer" => &mut report.delivery_pointer,
            _ => unreachable!("every seam field is matched"),
        };
        *target = "  ".to_string();
        let error = env
            .service
            .complete(&job_id, &env.coordinator(), &report)
            .unwrap_err();
        assert!(
            matches!(&error, JobLifecycleError::Serialize(message) if message.contains(field)),
            "field {field:?} produced unexpected error: {error:?}"
        );
    }
    // Nothing changed durably: still running, no succeed event, no report.
    let view = env.service.show(&job_id).unwrap();
    assert_eq!(view.state, JobState::Running);
    assert_eq!(view.event_count, 2);
    assert!(!view.ship_report_present);
    assert!(
        env.service
            .artifacts(&job_id)
            .unwrap()
            .iter()
            .all(|a| a.kind != ArtifactKind::ShipReport)
    );
}

#[test]
fn completing_twice_is_idempotent_and_completed_reports_are_immutable() {
    let env = TestEnv::enabled();
    let job_id = env.start_job("idempotent");
    let first = env
        .service
        .complete(&job_id, &env.coordinator(), &sample_report())
        .unwrap();
    assert_eq!(first.state, JobState::Succeeded);

    // The same completion again is a no-op: one JobSucceeded event only.
    let second = env
        .service
        .complete(&job_id, &env.coordinator(), &sample_report())
        .unwrap();
    assert_eq!(second.state, JobState::Succeeded);
    assert_eq!(second.ship_report_markdown, first.ship_report_markdown);
    let view = env.service.show(&job_id).unwrap();
    assert_eq!(view.event_count, 3); // created, started, succeeded

    // A retry after a process-equivalent reopen still dedups (the
    // content-derived idempotency key is stable across restarts).
    let reopened = env.reopen();
    let retry = reopened
        .complete(&job_id, &env.coordinator(), &sample_report())
        .unwrap();
    assert_eq!(retry.state, JobState::Succeeded);
    assert_eq!(reopened.show(&job_id).unwrap().event_count, 3);

    // A *different* report for a completed job is rejected and the
    // original report is left untouched.
    let mut different = sample_report();
    different.outcome = "changed outcome".to_string();
    let error = reopened
        .complete(&job_id, &env.coordinator(), &different)
        .unwrap_err();
    assert!(
        matches!(
            error,
            JobLifecycleError::JobStore(JobStoreError::InvalidTransition { .. })
        ),
        "unexpected error: {error:?}"
    );
    let markdown = reopened
        .read_ship_report_markdown(&job_id)
        .unwrap()
        .unwrap();
    assert!(markdown.contains("\nshipped\n"));
    assert!(!markdown.contains("changed outcome"));
}

#[test]
fn ship_report_is_present_in_job_show_and_readback_tools() {
    let env = TestEnv::enabled();
    let tools = CoordinatorTools::new(&env.service);
    let start = tools
        .execute("job_start", json!({ "name": "reported", "intent": "i" }))
        .unwrap();
    let job_id = start["job_id"].as_str().unwrap().to_string();

    // Before completion: no report, readback reports absent.
    let before = tools
        .execute("job_show", json!({ "job_id": job_id }))
        .unwrap();
    assert_eq!(before["ship_report_present"], json!(false));
    assert!(before["ship_report_markdown"].is_null());
    let absent = tools
        .execute("job_ship_report", json!({ "job_id": job_id }))
        .unwrap();
    assert_eq!(absent["present"], json!(false));
    assert!(absent["ship_report_markdown"].is_null());

    // Complete through the tool with all 7 seam fields.
    let complete = tools
        .execute("job_complete", complete_params(&job_id))
        .unwrap();
    assert_eq!(complete["state"], json!("succeeded"));
    assert_eq!(complete["ship_report_present"], json!(true));
    assert!(
        complete["ship_report_markdown"]
            .as_str()
            .unwrap()
            .contains("## Outcome")
    );

    // job_show now carries the report content.
    let show = tools
        .execute("job_show", json!({ "job_id": job_id }))
        .unwrap();
    assert_eq!(show["ship_report_present"], json!(true));
    assert!(
        show["ship_report_markdown"]
            .as_str()
            .unwrap()
            .contains("## Delivery Pointer")
    );
    assert!(
        show["ship_report_markdown"]
            .as_str()
            .unwrap()
            .contains("\nshipped\n")
    );

    // Retrying the same completion through the tool is safe.
    let retry = tools
        .execute("job_complete", complete_params(&job_id))
        .unwrap();
    assert_eq!(retry["state"], json!("succeeded"));
    assert_eq!(
        retry["ship_report_markdown"],
        complete["ship_report_markdown"]
    );

    // job_ship_report reads the persisted report back.
    let report = tools
        .execute("job_ship_report", json!({ "job_id": job_id }))
        .unwrap();
    assert_eq!(report["present"], json!(true));
    assert!(
        report["ship_report_markdown"]
            .as_str()
            .unwrap()
            .contains("Report schema version: 1")
    );

    // A completion with an empty seam field fails closed at the tool.
    let error = tools
        .execute(
            "job_complete",
            json!({
                "job_id": job_id,
                "outcome": "  ",
                "behavior_change": "b",
                "verification": "v",
                "risk": "r",
                "findings": "f",
                "unresolved_items": "u",
                "delivery_pointer": "d",
            }),
        )
        .unwrap_err();
    assert!(
        matches!(error, ToolError::Lifecycle(JobLifecycleError::Serialize(_))),
        "unexpected error: {error:?}"
    );
}
