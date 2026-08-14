//! Tests for the CROC-065 evaluator registry: the built-in set, custom
//! registration, gate lookup, JSON round-trips, validation, and the
//! service wiring.

use crate::croc::job_lifecycle::evaluator_registry::{
    DEFAULT_EVALUATOR_VERSION, EvaluatorError, EvaluatorRegistry, EvaluatorSpec,
};
use crate::croc::job_lifecycle::types::JobLifecycleError;

use super::TestEnv;

/// A valid custom evaluator spec for a gate the built-ins do not cover.
fn security_spec() -> EvaluatorSpec {
    EvaluatorSpec {
        name: "security".to_string(),
        version: "croc-gate-0.1.0".to_string(),
        description: "Runs the repository security audit".to_string(),
        gate_name: "security".to_string(),
        command: vec!["cargo".to_string(), "audit".to_string()],
    }
}

#[test]
fn default_registry_has_tests_build_lint_evaluators() {
    let registry = EvaluatorRegistry::default_registry();
    let names: Vec<&str> = registry
        .list()
        .iter()
        .map(|spec| spec.name.as_str())
        .collect();
    assert_eq!(names, ["tests", "build", "lint"]);
    for spec in registry.list() {
        assert_eq!(spec.version, DEFAULT_EVALUATOR_VERSION);
        assert_eq!(spec.gate_name, spec.name);
        assert!(!spec.description.trim().is_empty());
        assert!(spec.command.len() >= 2);
        assert_eq!(spec.command[0], "cargo");
        spec.validate().unwrap();
    }
    // The empty registry is distinct from the built-in set.
    assert!(EvaluatorRegistry::new().list().is_empty());
    assert!(EvaluatorRegistry::default().list().is_empty());
}

#[test]
fn register_custom_evaluator_appends_in_order() {
    let mut registry = EvaluatorRegistry::default_registry();
    registry.register(security_spec());
    let names: Vec<&str> = registry
        .list()
        .iter()
        .map(|spec| spec.name.as_str())
        .collect();
    assert_eq!(names, ["tests", "build", "lint", "security"]);
}

#[test]
fn find_evaluators_by_gate_name_supports_multiple_per_gate() {
    let mut registry = EvaluatorRegistry::default_registry();
    // A second evaluator for the same gate: find must return both, in
    // registration order.
    registry.register(EvaluatorSpec {
        name: "tests-flaky".to_string(),
        version: "croc-gate-0.1.0".to_string(),
        description: "Runs the tests with flaky retries".to_string(),
        gate_name: "tests".to_string(),
        command: vec!["cargo".to_string(), "test".to_string(), "--retries=2".to_string()],
    });
    registry.register(security_spec());

    let tests: Vec<&str> = registry
        .find("tests")
        .iter()
        .map(|spec| spec.name.as_str())
        .collect();
    assert_eq!(tests, ["tests", "tests-flaky"]);

    let security: Vec<&str> = registry
        .find("security")
        .iter()
        .map(|spec| spec.name.as_str())
        .collect();
    assert_eq!(security, ["security"]);

    // An unknown gate is an empty list, not an error.
    assert!(registry.find("benchmarks").is_empty());
}

#[test]
fn evaluator_spec_round_trips_through_json() {
    let spec = security_spec();
    let json = serde_json::to_string(&spec).unwrap();
    let parsed: EvaluatorSpec = serde_json::from_str(&json).unwrap();
    assert_eq!(parsed, spec);
    assert!(json.contains("\"gate_name\":\"security\""));
}

#[test]
fn evaluator_spec_rejects_unknown_json_fields() {
    let json = r#"{
        "name": "security",
        "version": "croc-gate-0.1.0",
        "description": "security audit",
        "gate_name": "security",
        "command": ["cargo", "audit"],
        "trust": "full"
    }"#;
    let error = serde_json::from_str::<EvaluatorSpec>(json).unwrap_err();
    assert!(error.to_string().contains("unknown field"));
}

#[test]
fn evaluator_spec_validate_rejects_empty_and_nul_fields() {
    let mut spec = security_spec();
    spec.validate().unwrap();

    let cases: [(&str, fn(&mut EvaluatorSpec)); 7] = [
        ("name", |s: &mut EvaluatorSpec| s.name = "  ".to_string()),
        ("version", |s: &mut EvaluatorSpec| s.version = String::new()),
        ("description", |s: &mut EvaluatorSpec| s.description = String::new()),
        ("gate_name", |s: &mut EvaluatorSpec| s.gate_name = String::new()),
        ("command", |s: &mut EvaluatorSpec| s.command = Vec::new()),
        ("program", |s: &mut EvaluatorSpec| s.command[0] = String::new()),
        ("nul", |s: &mut EvaluatorSpec| s.command[1] = "a\0b".to_string()),
    ];
    for (field, mutate) in cases {
        let mut broken = spec.clone();
        mutate(&mut broken);
        assert!(
            matches!(broken.validate(), Err(EvaluatorError::EmptyName | EvaluatorError::EmptyVersion | EvaluatorError::EmptyDescription | EvaluatorError::EmptyGateName | EvaluatorError::InvalidCommand)),
            "{field} should fail validation"
        );
    }
}

#[test]
fn service_exposes_default_evaluators_and_gates_on_jobs_core() {
    let env = TestEnv::enabled();
    let names: Vec<&str> = env
        .service
        .list_evaluators()
        .unwrap()
        .iter()
        .map(|spec| spec.name.as_str())
        .collect();
    assert_eq!(names, ["tests", "build", "lint"]);

    let tests = env.service.find_evaluator("tests").unwrap();
    assert_eq!(tests.len(), 1);
    assert_eq!(tests[0].name, "tests");
    assert_eq!(tests[0].version, DEFAULT_EVALUATOR_VERSION);

    let unknown = env.service.find_evaluator("benchmarks").unwrap();
    assert!(unknown.is_empty());

    // Every other service entry point gates on croc.jobs_core; the
    // evaluator discovery surface does too.
    let disabled = TestEnv::disabled();
    assert!(matches!(
        disabled.service.list_evaluators(),
        Err(JobLifecycleError::JobsCoreDisabled)
    ));
    assert!(matches!(
        disabled.service.find_evaluator("tests"),
        Err(JobLifecycleError::JobsCoreDisabled)
    ));
}
