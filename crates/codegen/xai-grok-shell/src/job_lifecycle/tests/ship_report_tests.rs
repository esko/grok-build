//! Tests for the ship report schema and markdown renderer (CROC-024 seam).

use crate::croc::job_lifecycle::ship_report::{
    RenderError, SHIP_REPORT_SCHEMA_VERSION, ShipReport, render_ship_report,
};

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
