//! Tests for CROC-056 security and redaction hardening: builtin secret
//! redaction fixtures, the artifact credential audit, and the STRIDE threat
//! model.

use crate::croc::job_lifecycle::artifacts::{ArtifactKind, ArtifactStore};
use crate::croc::job_lifecycle::security::{
    audit_artifacts, builtin_patterns, redact_secrets, threat_model_check, ThreatModel,
};

#[test]
fn aws_key_redaction_replaces_access_and_secret_keys() {
    let text = format!(
        "credentials: AKIAIOSFODNN7EXAMPLE, aws_secret_access_key={}",
        "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY"
    );
    let (redacted, count) = redact_secrets(&text);
    assert!(!redacted.contains("AKIAIOSFODNN7EXAMPLE"));
    assert!(!redacted.contains("wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY"));
    assert_eq!(redacted.matches("[REDACTED]").count(), 2);
    assert_eq!(count, 2);
}

#[test]
fn token_redaction_replaces_github_jwt_api_and_private_keys() {
    let github = "ghp_0123456789abcdef0123456789abcdef0123";
    let jwt = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.\
               eyJzdWIiOiIxMjM0NTY3ODkwIn0.\
               SflKxwRJSMeKKF2QT4fwpMeJf36POk6yJV_adQssw5c";
    let api = "api_key = sk-abcdefghijklmnopqrstuvwxyz0123456789";
    let pem = "-----BEGIN RSA PRIVATE KEY-----\n\
               MIIEpAIBAAKCAQEA7EXAMPLEKEYBODY\n\
               -----END RSA PRIVATE KEY-----";
    let text = format!("{github}\n{jwt}\n{api}\n{pem}");
    let (redacted, count) = redact_secrets(&text);
    for secret in [github, jwt, api, pem] {
        assert!(!redacted.contains(secret), "secret not redacted: {secret}");
    }
    assert_eq!(redacted.matches("[REDACTED]").count(), 4);
    assert_eq!(count, 4);
}

#[test]
fn clean_text_is_unchanged_with_zero_matches() {
    let text = "The coordinator routed the worker findings to the repair gate \
                and recorded the outcome.";
    let (redacted, count) = redact_secrets(text);
    assert_eq!(redacted, text);
    assert_eq!(count, 0);
}

#[test]
fn builtin_patterns_cover_the_five_secret_categories() {
    let names: Vec<&str> = builtin_patterns()
        .iter()
        .map(|pattern| pattern.name)
        .collect();
    for expected in [
        "private_key",
        "aws_access_key",
        "aws_secret_key",
        "github_token",
        "jwt",
        "api_key",
        "sk_key",
    ] {
        assert!(
            names.contains(&expected),
            "missing builtin pattern {expected}"
        );
    }
}

#[test]
fn artifact_audit_finds_credential_leaks() {
    let dir = tempfile::tempdir().unwrap();
    let store = ArtifactStore::new(dir.path().to_path_buf());
    store
        .write(
            ArtifactKind::Finding,
            "evidence: AKIAIOSFODNN7EXAMPLE found in config\n",
        )
        .unwrap();
    store
        .write(
            ArtifactKind::Diff,
            "diff --git a/x b/x\n+ token ghp_0123456789abcdef0123456789abcdef0123\n",
        )
        .unwrap();
    store
        .write(ArtifactKind::Intent, "objective: ship the milestone")
        .unwrap();

    let audit = audit_artifacts(&store);
    assert!(!audit.is_clean());
    assert!(audit.unreadable.is_empty());
    assert_eq!(audit.total_leaks(), 2);
    let leaks: Vec<(&str, &str)> = audit
        .findings
        .iter()
        .map(|leak| (leak.artifact.as_str(), leak.pattern.as_str()))
        .collect();
    assert!(leaks.contains(&("finding.json", "aws_access_key")));
    assert!(leaks.contains(&("diff.patch", "github_token")));
    assert!(
        !leaks.iter().any(|(artifact, _)| *artifact == "intent.json"),
        "clean artifact must not be flagged"
    );
}

#[test]
fn artifact_audit_clean_store_has_no_findings() {
    let dir = tempfile::tempdir().unwrap();
    let store = ArtifactStore::new(dir.path().to_path_buf());
    store
        .write(ArtifactKind::Intent, "objective: ship the milestone")
        .unwrap();

    let audit = audit_artifacts(&store);
    assert!(audit.is_clean());
    assert!(audit.findings.is_empty());
    assert!(audit.unreadable.is_empty());
}

#[cfg(unix)]
#[test]
fn artifact_audit_records_unreadable_artifacts() {
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().unwrap();
    let store = ArtifactStore::new(dir.path().to_path_buf());
    std::fs::create_dir_all(store.artifacts_dir()).unwrap();
    symlink(
        "/nonexistent/croc-target",
        store.path_for(ArtifactKind::Finding),
    )
    .unwrap();

    let audit = audit_artifacts(&store);
    assert!(audit.is_clean(), "an unreadable artifact is not a leak");
    assert_eq!(audit.unreadable.len(), 1);
    assert!(audit.unreadable[0].contains("finding.json"));
}

#[test]
fn threat_model_covers_all_six_stride_categories() {
    assert_eq!(ThreatModel::ALL.len(), 6);
    let letters: String = ThreatModel::ALL
        .iter()
        .map(|threat| threat.letter())
        .collect();
    assert_eq!(letters, "STRIDE");
    let mut distinct = ThreatModel::ALL.to_vec();
    distinct.dedup();
    assert_eq!(distinct.len(), 6, "STRIDE categories must be distinct");

    // One operation that touches all six dimensions must surface all six
    // risks, in STRIDE order.
    let operation = "authenticate user, modify artifacts, approve merge, \
                     send logs, run workers, grant capability";
    let risks = threat_model_check(operation, "coordinator");
    let covered: Vec<ThreatModel> = risks.iter().map(|risk| risk.threat).collect();
    assert_eq!(covered, ThreatModel::ALL.to_vec());
    for risk in &risks {
        assert!(!risk.rationale.is_empty());
        assert_eq!(risk.operation, operation);
        assert_eq!(risk.capability, "coordinator");
    }
}

#[test]
fn threat_model_check_is_deterministic_and_unrelated_ops_are_clean() {
    let operation = "run the worker tests";
    let first = threat_model_check(operation, "worker");
    let second = threat_model_check(operation, "worker");
    assert_eq!(first, second);

    let unrelated = threat_model_check("print the summary", "observer");
    assert!(unrelated.is_empty());
}
