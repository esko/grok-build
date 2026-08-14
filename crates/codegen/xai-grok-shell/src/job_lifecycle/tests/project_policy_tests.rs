//! Tests for CROC-070 project policy: provider allow/deny (including
//! fallback denial), tool allowlist, network gate, secret redaction,
//! child-env credential scoping, dry-run explanation through the service,
//! and serde round-trips.
//!
//! Everything is deterministic: no provider calls, no network, no config
//! files (the service tests use the shared `TestEnv` for the gate).

use xai_grok_config::croc_project_registry::InitialProjectPolicy;

use crate::croc::job_lifecycle::capability_profile::{
    CapabilityProfile, CapabilityRole, ModelIdentity,
};
use crate::croc::job_lifecycle::project_policy::{
    LogPolicy, PolicyError, PolicyEvaluation, ProjectPolicy, SecretAction, SecretRule,
    ViolationKind, evaluate_network_policy, evaluate_provider_policy, is_credential_env_name,
    redact_secrets, scope_child_environment,
};
use crate::croc::job_lifecycle::types::JobLifecycleError;

use super::TestEnv;

/// A worker capability bound to `provider`, carrying the two default worker
/// tools.
fn worker_capability(provider: &str) -> CapabilityProfile {
    CapabilityProfile {
        role: CapabilityRole::Worker,
        model: ModelIdentity {
            provider: provider.to_owned(),
            model_id: "grok-3".to_owned(),
            max_tokens: Some(16384),
            supports_tools: true,
            supports_images: false,
        },
        tools: vec!["job_show".to_owned(), "job_artifacts".to_owned()],
        max_concurrency: 4,
        priority: 20,
    }
}

/// A policy that allows `anthropic` and `xai`, denies `deepseek`, allows
/// the two worker tools, and enables network, source, and full logs.
fn policy() -> ProjectPolicy {
    ProjectPolicy {
        allowed_providers: vec!["anthropic".to_owned(), "xai".to_owned()],
        denied_providers: vec!["deepseek".to_owned()],
        allowed_tools: vec!["job_show".to_owned(), "job_artifacts".to_owned()],
        network_allowed: true,
        secret_redaction_rules: Vec::new(),
        source_can_leave_repo: true,
        log_policy: LogPolicy::Full,
    }
}

fn kinds(evaluation: &PolicyEvaluation) -> Vec<ViolationKind> {
    evaluation
        .violations
        .iter()
        .map(|violation| violation.kind)
        .collect()
}

#[test]
fn allowed_provider_passes() {
    let evaluation = evaluate_provider_policy(&policy(), "xai", &worker_capability("xai"));
    assert!(evaluation.passed, "expected no violations: {evaluation:?}");
    assert!(evaluation.violations.is_empty());
    assert!(
        evaluation
            .dry_run_explanation
            .contains("provider policy: allowed=[anthropic, xai], denied=[deepseek]")
    );
    assert!(
        evaluation
            .dry_run_explanation
            .contains("network policy: enabled")
    );
}

#[test]
fn denied_provider_is_rejected_even_when_allowlisted() {
    let mut p = policy();
    // Deny wins over allow: xai is both allowed and denied.
    p.denied_providers.push("xai".to_owned());
    let evaluation = evaluate_provider_policy(&p, "xai", &worker_capability("xai"));
    assert!(!evaluation.passed);
    // The identical requested/capability violation is reported once.
    assert_eq!(kinds(&evaluation), vec![ViolationKind::ProviderDenied]);
    assert!(
        evaluation
            .dry_run_explanation
            .contains("provider `xai` is denied")
    );
}

#[test]
fn denied_provider_cannot_be_selected_as_fallback_capability() {
    // The requested provider is fine, but the fallback capability is bound
    // to a denied provider: the capability must not be usable.
    let evaluation = evaluate_provider_policy(&policy(), "xai", &worker_capability("deepseek"));
    assert!(!evaluation.passed);
    assert_eq!(kinds(&evaluation), vec![ViolationKind::ProviderDenied]);
    assert!(
        evaluation
            .dry_run_explanation
            .contains("provider `deepseek` is denied")
    );
}

#[test]
fn provider_not_in_allowlist_is_violation() {
    let evaluation = evaluate_provider_policy(&policy(), "openai", &worker_capability("xai"));
    assert!(!evaluation.passed);
    assert_eq!(kinds(&evaluation), vec![ViolationKind::ProviderNotAllowed]);
    assert!(
        evaluation
            .dry_run_explanation
            .contains("provider `openai` is not in the project's allowed providers")
    );
}

#[test]
fn empty_requested_provider_fails_closed() {
    let evaluation = evaluate_provider_policy(&policy(), "", &worker_capability("xai"));
    assert!(!evaluation.passed);
    assert_eq!(kinds(&evaluation), vec![ViolationKind::ProviderNotAllowed]);
}

#[test]
fn tool_not_in_allowlist_is_violation() {
    let mut p = policy();
    p.allowed_tools = vec!["job_show".to_owned()];
    let evaluation = evaluate_provider_policy(&p, "xai", &worker_capability("xai"));
    assert!(!evaluation.passed);
    assert_eq!(kinds(&evaluation), vec![ViolationKind::ToolNotAllowed]);
    assert!(
        evaluation
            .dry_run_explanation
            .contains("tool `job_artifacts` is not in the project's allowed tool list")
    );
}

#[test]
fn violations_are_deduped_and_ordered_deterministically() {
    let mut p = policy();
    p.allowed_tools = vec!["job_show".to_owned()];
    // Requested provider and capability provider both denied (deduped),
    // then the tool violation.
    let evaluation = evaluate_provider_policy(&p, "deepseek", &worker_capability("deepseek"));
    assert!(!evaluation.passed);
    assert_eq!(
        kinds(&evaluation),
        vec![ViolationKind::ProviderDenied, ViolationKind::ToolNotAllowed]
    );
}

#[test]
fn empty_allowlists_are_unconstrained_and_defaults_are_fail_closed() {
    let p = ProjectPolicy::default();
    let evaluation = evaluate_provider_policy(&p, "xai", &worker_capability("xai"));
    assert!(
        evaluation.passed,
        "empty allowlists constrain nothing: {evaluation:?}"
    );

    // The fail-closed default posture: network disabled, source confined,
    // metadata-only logs.
    assert!(!p.network_allowed);
    assert!(!p.source_can_leave_repo);
    assert_eq!(p.log_policy, LogPolicy::MetadataOnly);
}

#[test]
fn network_disabled_is_blocked() {
    let evaluation = evaluate_network_policy(&ProjectPolicy::default());
    assert!(!evaluation.passed);
    assert_eq!(kinds(&evaluation), vec![ViolationKind::NetworkBlocked]);
    assert!(
        evaluation
            .dry_run_explanation
            .contains("network policy: disabled")
    );

    let mut p = ProjectPolicy::default();
    p.network_allowed = true;
    let evaluation = evaluate_network_policy(&p);
    assert!(evaluation.passed);
    assert!(evaluation.violations.is_empty());
    assert!(
        evaluation
            .dry_run_explanation
            .contains("network policy: enabled")
    );
}

#[test]
fn dry_run_explains_without_blocking() {
    let env = TestEnv::enabled();
    let evaluation = env
        .service
        .enforce_project_policy(&policy(), "deepseek", &worker_capability("xai"), true)
        .unwrap();
    assert!(
        !evaluation.passed,
        "dry run still reports the honest verdict"
    );
    assert_eq!(kinds(&evaluation), vec![ViolationKind::ProviderDenied]);
    assert!(
        evaluation
            .dry_run_explanation
            .contains("provider `deepseek` is denied")
    );
    assert!(
        evaluation
            .dry_run_explanation
            .contains("secret rules: 0 rule(s)")
    );
}

#[test]
fn dry_run_explanation_never_contains_content_or_secret_values() {
    let env = TestEnv::enabled();
    let mut p = policy();
    p.secret_redaction_rules = vec![SecretRule {
        pattern: "sk-[A-Za-z0-9]{20}".to_owned(),
        action: SecretAction::Redact,
    }];
    let evaluation = env
        .service
        .enforce_project_policy(&p, "xai", &worker_capability("xai"), true)
        .unwrap();
    // The explanation names the rule count but never the pattern value or
    // any content: a dry run explains the controlling policy without
    // sending source, log content, or secrets.
    assert!(
        evaluation
            .dry_run_explanation
            .contains("secret rules: 1 rule(s)")
    );
    assert!(!evaluation.dry_run_explanation.contains("sk-"));
    assert!(!evaluation.dry_run_explanation.contains("fn main"));
}

#[test]
fn enforcement_fails_closed_with_blocked_error() {
    let env = TestEnv::enabled();
    let error = env
        .service
        .enforce_project_policy(&policy(), "deepseek", &worker_capability("xai"), false)
        .unwrap_err();
    match error {
        JobLifecycleError::Policy(PolicyError::Blocked { evaluation }) => {
            assert!(!evaluation.passed);
            assert_eq!(kinds(&evaluation), vec![ViolationKind::ProviderDenied]);
        }
        other => panic!("expected a policy block, got {other:?}"),
    }
}

#[test]
fn enforcement_allowed_provider_passes_through_service() {
    let env = TestEnv::enabled();
    let evaluation = env
        .service
        .enforce_project_policy(&policy(), "xai", &worker_capability("xai"), false)
        .unwrap();
    assert!(evaluation.passed);
}

#[test]
fn enforce_project_policy_gates_on_jobs_core() {
    let env = TestEnv::disabled();
    let error = env
        .service
        .enforce_project_policy(&policy(), "xai", &worker_capability("xai"), true)
        .unwrap_err();
    assert!(matches!(error, JobLifecycleError::JobsCoreDisabled));
}

#[test]
fn secret_pattern_detected_is_redacted() {
    let rules = vec![SecretRule {
        pattern: "AKIA[0-9A-Z]{16}".to_owned(),
        action: SecretAction::Redact,
    }];
    let input = "aws key AKIA1234567890ABCDEF and more";
    let result = redact_secrets(input, &rules).unwrap();
    assert_eq!(result.text, "aws key [REDACTED] and more");
    assert_eq!(result.redacted, 1);
    assert!(result.blocked.is_empty());
    assert!(result.warnings.is_empty());
}

#[test]
fn block_rule_records_and_redacts_in_depth() {
    let rules = vec![SecretRule {
        pattern: "sk-[A-Za-z0-9]{8}".to_owned(),
        action: SecretAction::Block,
    }];
    let result = redact_secrets("using sk-abcdef12 here", &rules).unwrap();
    assert_eq!(result.blocked, vec!["sk-[A-Za-z0-9]{8}"]);
    assert_eq!(result.redacted, 1);
    // Defense in depth: even a blocked secret never survives in the text.
    assert!(!result.text.contains("sk-abcdef12"));
    assert_eq!(result.text, "using [REDACTED] here");
}

#[test]
fn warn_rule_records_without_modifying_content() {
    let rules = vec![SecretRule {
        pattern: "TODO-TOKEN".to_owned(),
        action: SecretAction::Warn,
    }];
    let result = redact_secrets("TODO-TOKEN in config", &rules).unwrap();
    assert_eq!(result.text, "TODO-TOKEN in config");
    assert_eq!(result.warnings, vec!["TODO-TOKEN"]);
    assert_eq!(result.redacted, 0);
}

#[test]
fn rules_apply_in_order_without_double_matching() {
    let rules = vec![
        SecretRule {
            pattern: "secret\\d+".to_owned(),
            action: SecretAction::Redact,
        },
        SecretRule {
            pattern: "secret".to_owned(),
            action: SecretAction::Warn,
        },
    ];
    let result = redact_secrets("value secret42", &rules).unwrap();
    assert_eq!(result.text, "value [REDACTED]");
    assert_eq!(result.redacted, 1);
    // The Warn rule scans the already-redacted text: no match left.
    assert!(result.warnings.is_empty());
}

#[test]
fn invalid_secret_pattern_fails_closed() {
    let rules = vec![SecretRule {
        pattern: "([unclosed".to_owned(),
        action: SecretAction::Redact,
    }];
    assert!(matches!(
        redact_secrets("x", &rules),
        Err(PolicyError::InvalidSecretPattern { pattern }) if pattern == "([unclosed"
    ));
}

#[test]
fn child_environment_drops_unrelated_credentials() {
    let env = vec![
        ("PATH".to_owned(), "/usr/bin".to_owned()),
        ("HOME".to_owned(), "/home/user".to_owned()),
        ("OPENAI_API_KEY".to_owned(), "sk-value".to_owned()),
        ("AWS_SECRET_ACCESS_KEY".to_owned(), "aws-value".to_owned()),
        ("MONKEY".to_owned(), "1".to_owned()),
    ];
    // Only the OpenAI key is scoped to the child's task; the AWS key is an
    // unrelated credential and must not be inherited.
    let scoped = scope_child_environment(env, &["OPENAI_API_KEY".to_owned()]);
    let names: Vec<&str> = scoped.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["PATH", "HOME", "OPENAI_API_KEY", "MONKEY"]);
}

#[test]
fn child_environment_without_scoped_credentials_drops_all_credentials() {
    let env = vec![
        ("PATH".to_owned(), "/usr/bin".to_owned()),
        ("GH_TOKEN".to_owned(), "ghp-value".to_owned()),
    ];
    let scoped = scope_child_environment(env, &[]);
    let names: Vec<&str> = scoped.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["PATH"]);
}

#[test]
fn credential_env_name_detection() {
    for name in [
        "OPENAI_API_KEY",
        "AWS_SECRET_ACCESS_KEY",
        "GH_TOKEN",
        "DATABASE_PASSWORD",
        "HTTP_AUTHORIZATION",
        "MY.API-KEY",
    ] {
        assert!(
            is_credential_env_name(name),
            "`{name}` should be credential-carrying"
        );
    }
    for name in [
        "PATH",
        "HOME",
        "LANG",
        "MONKEY",
        "KEYBOARD_LAYOUT",
        "WEBSOCKET",
        "TERM_PROGRAM",
    ] {
        assert!(
            !is_credential_env_name(name),
            "`{name}` should not be credential-carrying"
        );
    }
}

#[test]
fn log_policy_accessors_encode_separate_source_log_and_secret_rules() {
    let mut p = ProjectPolicy::default();
    // MetadataOnly: metadata yes, content/source/secrets no.
    assert!(p.allows_metadata_in_logs());
    assert!(!p.allows_content_in_logs());
    assert!(!p.allows_source_in_logs());
    assert!(!p.allows_secrets_in_logs());

    p.log_policy = LogPolicy::ContentOnly;
    assert!(p.allows_content_in_logs());
    assert!(!p.allows_metadata_in_logs());
    // Source needs the source rule too, even under content logging.
    assert!(!p.allows_source_in_logs());

    p.log_policy = LogPolicy::Full;
    assert!(p.allows_content_in_logs());
    assert!(p.allows_metadata_in_logs());
    assert!(p.allows_secrets_in_logs());
    assert!(!p.allows_source_in_logs(), "source rule still denies");
    p.source_can_leave_repo = true;
    assert!(p.allows_source_in_logs());
}

#[test]
fn project_policy_serde_round_trip_and_deny_unknown_fields() {
    let p = policy();
    let json = serde_json::to_string(&p).unwrap();
    let back: ProjectPolicy = serde_json::from_str(&json).unwrap();
    assert_eq!(p, back);

    assert!(
        serde_json::from_str::<ProjectPolicy>(
            r#"{"allowed_providers":["xai"],"denied_providers":[],"allowed_tools":[],
           "network_allowed":true,"secret_redaction_rules":[],
           "source_can_leave_repo":true,"log_policy":"full","unexpected":1}"#
        )
        .is_err()
    );
    assert!(
        serde_json::from_str::<ProjectPolicy>(
            r#"{"allowed_providers":[],"denied_providers":[],"allowed_tools":[],
           "network_allowed":true,"secret_redaction_rules":[],
           "source_can_leave_repo":true,"log_policy":"bogus"}"#
        )
        .is_err()
    );
}

#[test]
fn from_registry_policy_inherits_network_default() {
    let registry = InitialProjectPolicy::default();
    let p = ProjectPolicy::from_registry_policy(&registry);
    assert!(
        !p.network_allowed,
        "registry default is allow_network = false"
    );
    // Everything else stays at the fail-closed default.
    assert!(!p.source_can_leave_repo);
    assert_eq!(p.log_policy, LogPolicy::MetadataOnly);
    assert!(p.allowed_providers.is_empty() && p.denied_providers.is_empty());

    let mut registry = InitialProjectPolicy::default();
    registry.allow_network = true;
    assert!(ProjectPolicy::from_registry_policy(&registry).network_allowed);
}
