//! CROC-056 security and redaction hardening: builtin secret patterns, the
//! artifact credential audit, and the STRIDE threat model.
//!
//! Three layers, all pure and deterministic:
//!
//! - [`SecretPattern`] + [`redact_secrets`]: builtin regex patterns for AWS
//!   access/secret keys, GitHub tokens, JWTs, API keys, and PEM private-key
//!   blocks, applied to any text before it leaves the machine. This is the
//!   pattern-driven complement to the policy-rule-driven
//!   [`super::project_policy::redact_secrets`] (CROC-070); the pattern
//!   sources are exported as `*_PATTERN` constants so a project policy can
//!   reuse them in a [`SecretRule`](super::project_policy::SecretRule).
//! - [`audit_artifacts`]: scans every artifact in an
//!   [`ArtifactStore`](super::artifacts::ArtifactStore) for the same
//!   patterns and returns a [`CredentialAudit`] naming which artifact leaked
//!   which pattern how many times. Artifacts that cannot be read are
//!   recorded in `unreadable` — never silently skipped, per the project rule
//!   that unknown findings fail toward human review.
//! - [`ThreatModel`] + [`threat_model_check`]: the STRIDE threat model
//!   (Spoofing, Tampering, Repudiation, InfoDisclosure, DoS, Elevation)
//!   evaluated against an operation and the capability serving it. Risks
//!   are returned in STRIDE order; a later slice can consult them to
//!   intercept destructive or capability-elevating actions.
//!
//! Every function is pure and deterministic: the same input always produces
//! the same output, and no decision here makes a provider call or writes
//! state.

use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use super::artifacts::ArtifactStore;

// ---------------------------------------------------------------------------
// Builtin secret patterns
// ---------------------------------------------------------------------------

/// PEM private-key block (plain, RSA, EC, DSA, OpenSSH): the whole block is
/// the secret, so the pattern spans from `BEGIN` through `END`.
pub const PRIVATE_KEY_PATTERN: &str =
    r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z0-9 ]*PRIVATE KEY-----";

/// AWS access key id: `AKIA` (long-term) or `ASIA` (session) plus 16
/// uppercase alphanumerics.
pub const AWS_ACCESS_KEY_PATTERN: &str = r"\b(?:AKIA|ASIA)[0-9A-Z]{16}\b";

/// AWS secret access key: the labeled `aws_secret_access_key` (any
/// separator style) followed by its 40-character base64 value. Labeled to
/// avoid flagging every 40-character base64 string in prose.
pub const AWS_SECRET_KEY_PATTERN: &str =
    r"(?i)\baws[_-]?secret[_-]?access[_-]?key\b[^A-Za-z0-9]{0,4}[A-Za-z0-9/+=]{40}";

/// GitHub token: classic PATs (`ghp_`, `gho_`, `ghu_`, `ghs_`, `ghr_` plus
/// 36 alphanumerics) and fine-grained tokens (`github_pat_...`).
pub const GITHUB_TOKEN_PATTERN: &str =
    r"\b(?:gh[pousr]_[0-9A-Za-z]{36}|github_pat_[0-9A-Za-z_]{22,})\b";

/// JSON Web Token (JWS compact serialization): three dot-separated
/// base64url segments, anchored on the `eyJ` header prefix.
pub const JWT_PATTERN: &str = r"\beyJ[A-Za-z0-9_-]{5,}\.[A-Za-z0-9_-]{4,}\.[A-Za-z0-9_-]{4,}";

/// Generic labeled API key: `api_key`/`api-key`/`apikey` (any case)
/// followed by a 16+ character value.
pub const API_KEY_PATTERN: &str = r"(?i)\bapi[_-]?key\b[^A-Za-z0-9]{0,4}[A-Za-z0-9_\-]{16,}";

/// Provider secret key in the `sk-...` convention (OpenAI-style). Applied
/// last so a labeled value is attributed to the labeled pattern first.
pub const SK_KEY_PATTERN: &str = r"\bsk-[A-Za-z0-9]{20,}\b";

/// One builtin secret pattern: a compiled regex plus its stable identity.
/// Compiled once at first use; the sources are `const`s, so compilation
/// cannot fail at runtime.
#[derive(Debug, Clone)]
pub struct SecretPattern {
    /// Stable identifier, e.g. `aws_access_key`; used in audit findings.
    pub name: &'static str,
    /// What the pattern matches, for human-readable reporting.
    pub description: &'static str,
    /// The regex source, exported so a CROC-070 `SecretRule` can reuse it.
    pub source: &'static str,
    regex: Regex,
}

impl SecretPattern {
    fn new(name: &'static str, description: &'static str, source: &'static str) -> Self {
        Self {
            name,
            description,
            source,
            regex: Regex::new(source).expect("builtin secret pattern must compile"),
        }
    }

    /// Number of non-overlapping matches in `text`.
    pub fn matches(&self, text: &str) -> usize {
        self.regex.find_iter(text).count()
    }

    /// Whether the pattern matches anywhere in `text`.
    pub fn is_match(&self, text: &str) -> bool {
        self.regex.is_match(text)
    }
}

/// The builtin pattern set, compiled once on first use. Ordered most
/// specific first: a PEM block, a GitHub token, a JWT, then labeled AWS and
/// API keys, then the bare `sk-` convention — so redaction attributes a
/// value to the most specific pattern and a labeled `api_key` value is not
/// consumed before its own pattern runs.
pub fn builtin_patterns() -> &'static [SecretPattern] {
    static BUILTIN: OnceLock<Vec<SecretPattern>> = OnceLock::new();
    BUILTIN.get_or_init(|| {
        vec![
            SecretPattern::new(
                "private_key",
                "PEM private key block (RSA/EC/DSA/OpenSSH)",
                PRIVATE_KEY_PATTERN,
            ),
            SecretPattern::new(
                "github_token",
                "GitHub personal access or fine-grained token",
                GITHUB_TOKEN_PATTERN,
            ),
            SecretPattern::new(
                "jwt",
                "JSON Web Token (JWS compact serialization)",
                JWT_PATTERN,
            ),
            SecretPattern::new(
                "aws_secret_key",
                "AWS secret access key",
                AWS_SECRET_KEY_PATTERN,
            ),
            SecretPattern::new(
                "aws_access_key",
                "AWS access key id",
                AWS_ACCESS_KEY_PATTERN,
            ),
            SecretPattern::new("api_key", "labeled API key", API_KEY_PATTERN),
            SecretPattern::new("sk_key", "provider secret key (sk-...)", SK_KEY_PATTERN),
        ]
    })
}

/// Replaces every match of `regex` in `text` with `[REDACTED]`, returning
/// how many matches were replaced. Same replacement convention as
/// [`super::project_policy::redact_secrets`] (CROC-070).
fn replace_matches(text: &mut String, regex: &Regex) -> usize {
    let mut rebuilt = String::with_capacity(text.len());
    let mut last = 0usize;
    let mut count = 0usize;
    for found in regex.find_iter(text) {
        rebuilt.push_str(&text[last..found.start()]);
        rebuilt.push_str("[REDACTED]");
        count += 1;
        last = found.end();
    }
    rebuilt.push_str(&text[last..]);
    *text = rebuilt;
    count
}

/// Redacts every builtin secret match in `text`, returning the redacted
/// text and how many matches were replaced.
///
/// Patterns apply in [`builtin_patterns`] order to the current
/// (already-redacted) text, so a match can only be consumed once. Clean
/// text is returned unchanged with count 0. This is the pattern-driven
/// complement to the policy-rule-driven
/// [`super::project_policy::redact_secrets`]; the two share the
/// `[REDACTED]` replacement token so downstream consumers see one format.
pub(crate) fn redact_secrets(text: &str) -> (String, usize) {
    let mut redacted = text.to_string();
    let mut found = 0usize;
    for pattern in builtin_patterns() {
        let count = replace_matches(&mut redacted, &pattern.regex);
        found += count;
    }
    (redacted, found)
}

// ---------------------------------------------------------------------------
// Artifact credential audit
// ---------------------------------------------------------------------------

/// One credential leak: which artifact, which pattern, how many matches.
/// `matches` counts per pattern on the *original* artifact content, so one
/// artifact can carry multiple leaks and one value can appear under more
/// than one pattern (e.g. a token value also matching the generic API-key
/// pattern) — the audit reports what it saw.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CredentialLeak {
    /// Canonical artifact file name, e.g. `finding.json`.
    pub artifact: String,
    /// The [`SecretPattern::name`] that matched.
    pub pattern: String,
    /// How many matches the pattern found in the artifact.
    pub matches: usize,
}

/// The outcome of an artifact credential audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CredentialAudit {
    /// Every leak found, in deterministic order (artifacts sorted by file
    /// name, patterns in [`builtin_patterns`] order).
    pub findings: Vec<CredentialLeak>,
    /// Artifacts (or the artifact directory) that could not be read, as
    /// human-readable lines. Recorded, never silently skipped: a leak in an
    /// unreadable artifact is a finding the caller must surface.
    pub unreadable: Vec<String>,
}

impl CredentialAudit {
    /// No leaks found. `unreadable` entries are not leaks but should still
    /// be reviewed.
    pub fn is_clean(&self) -> bool {
        self.findings.is_empty()
    }

    /// Total matches across all leaks.
    pub fn total_leaks(&self) -> usize {
        self.findings.iter().map(|leak| leak.matches).sum()
    }
}

/// Audits every artifact in `store` for builtin secret patterns.
///
/// Artifacts are read through the store's own symlink-safe surface
/// (`ArtifactStore::read`); a store-level failure to enumerate or read an
/// artifact is recorded in `CredentialAudit::unreadable` rather than
/// failing the whole audit, so the caller always gets the leaks that *were*
/// observable plus the list of what was not.
pub fn audit_artifacts(store: &ArtifactStore) -> CredentialAudit {
    let mut audit = CredentialAudit {
        findings: Vec::new(),
        unreadable: Vec::new(),
    };
    let summaries = match store.list() {
        Ok(summaries) => summaries,
        Err(error) => {
            audit
                .unreadable
                .push(format!("artifact directory: {error}"));
            return audit;
        }
    };
    for summary in summaries {
        let contents = match store.read(summary.kind) {
            Ok(Some(contents)) => contents,
            Ok(None) => continue,
            Err(error) => {
                audit
                    .unreadable
                    .push(format!("{}: {error}", summary.file_name));
                continue;
            }
        };
        for pattern in builtin_patterns() {
            let matches = pattern.matches(&contents);
            if matches > 0 {
                audit.findings.push(CredentialLeak {
                    artifact: summary.file_name.clone(),
                    pattern: pattern.name.to_string(),
                    matches,
                });
            }
        }
    }
    audit
}

// ---------------------------------------------------------------------------
// STRIDE threat model
// ---------------------------------------------------------------------------

/// The six STRIDE threat categories (Microsoft STRIDE: Spoofing, Tampering,
/// Repudiation, Information Disclosure, Denial of Service, Elevation of
/// Privilege). `ALL` is in STRIDE order and every check emits risks in that
/// order, so results are deterministic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreatModel {
    /// Pretending to be someone or something else (identity).
    Spoofing,
    /// Modifying data, artifacts, or state without authorization.
    Tampering,
    /// Denying an action after the fact; missing or weak audit trail.
    Repudiation,
    /// Exposing information to parties that must not see it.
    InfoDisclosure,
    /// Making the service or its evidence unavailable (Denial of Service).
    DenialOfService,
    /// Gaining privileges or capability beyond what was granted.
    Elevation,
}

impl ThreatModel {
    /// All six categories in STRIDE order.
    pub const ALL: [ThreatModel; 6] = [
        ThreatModel::Spoofing,
        ThreatModel::Tampering,
        ThreatModel::Repudiation,
        ThreatModel::InfoDisclosure,
        ThreatModel::DenialOfService,
        ThreatModel::Elevation,
    ];

    /// The STRIDE acronym letter.
    pub fn letter(self) -> &'static str {
        match self {
            ThreatModel::Spoofing => "S",
            ThreatModel::Tampering => "T",
            ThreatModel::Repudiation => "R",
            ThreatModel::InfoDisclosure => "I",
            ThreatModel::DenialOfService => "D",
            ThreatModel::Elevation => "E",
        }
    }

    /// Human-readable category name.
    pub fn name(self) -> &'static str {
        match self {
            ThreatModel::Spoofing => "spoofing",
            ThreatModel::Tampering => "tampering",
            ThreatModel::Repudiation => "repudiation",
            ThreatModel::InfoDisclosure => "information disclosure",
            ThreatModel::DenialOfService => "denial of service",
            ThreatModel::Elevation => "privilege escalation",
        }
    }

    /// One-sentence description, used in risk rationales.
    pub fn description(self) -> &'static str {
        match self {
            ThreatModel::Spoofing => {
                "an actor could be impersonated or the operation attributed to the wrong identity"
            }
            ThreatModel::Tampering => {
                "state, artifacts, or content could be modified without authorization"
            }
            ThreatModel::Repudiation => {
                "an action could be denied after the fact without a durable audit trail"
            }
            ThreatModel::InfoDisclosure => {
                "content or credentials could reach a party that must not see them"
            }
            ThreatModel::DenialOfService => {
                "the operation could exhaust resources or make the service unavailable"
            }
            ThreatModel::Elevation => {
                "the operation could grant more capability than the actor was scoped"
            }
        }
    }

    /// Keywords that flag this category. Matched case-insensitively as
    /// substrings of the operation or capability descriptor.
    fn keywords(self) -> &'static [&'static str] {
        match self {
            ThreatModel::Spoofing => &[
                "auth",
                "login",
                "identity",
                "credential",
                "token",
                "impersonat",
                "actor",
                "session",
            ],
            ThreatModel::Tampering => &[
                "write", "edit", "modify", "patch", "update", "append", "delete", "create",
                "merge", "commit", "artifact", "diff", "steer",
            ],
            ThreatModel::Repudiation => &[
                "approve",
                "acknowledge",
                "receipt",
                "record",
                "decision",
                "gate",
                "audit",
                "destroy",
                "ship",
                "push",
                "confirm",
            ],
            ThreatModel::InfoDisclosure => &[
                "read", "show", "display", "send", "upload", "share", "export", "report", "log",
                "network", "redact", "content",
            ],
            ThreatModel::DenialOfService => &[
                "run",
                "retry",
                "loop",
                "execute",
                "worker",
                "dispatch",
                "batch",
                "poll",
                "supervisor",
                "stop",
                "kill",
                "spawn",
                "test",
            ],
            ThreatModel::Elevation => &[
                "grant",
                "allow",
                "policy",
                "capability",
                "scope",
                "admin",
                "override",
                "bypass",
                "approve",
                "merge",
                "ship",
                "unlock",
                "escalate",
            ],
        }
    }
}

/// One threat-model risk: which STRIDE category applies to an operation
/// served by a capability, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThreatModelRisk {
    /// The STRIDE category that applies.
    pub threat: ThreatModel,
    /// The operation descriptor the check was given.
    pub operation: String,
    /// The capability descriptor the check was given.
    pub capability: String,
    /// Deterministic human-readable rationale: the matched keyword and the
    /// category description. Policy names and matched keywords only — never
    /// source content or secret values.
    pub rationale: String,
}

/// Evaluates `operation` (served by `capability`) against all six STRIDE
/// categories, returning the applicable risks in STRIDE order.
///
/// Pure and deterministic: each category is matched case-insensitively
/// against the operation and capability descriptors, first keyword that
/// hits wins, and the output order is fixed. A future slice can consult the
/// returned risks to intercept destructive or capability-elevating actions
/// (e.g. requiring approval before a destructive UI action proceeds).
pub fn threat_model_check(operation: &str, capability: &str) -> Vec<ThreatModelRisk> {
    let combined = format!("{operation} {capability}").to_lowercase();
    let mut risks = Vec::new();
    for threat in ThreatModel::ALL {
        let Some(keyword) = threat
            .keywords()
            .iter()
            .find(|keyword| combined.contains(**keyword))
        else {
            continue;
        };
        risks.push(ThreatModelRisk {
            threat,
            operation: operation.to_string(),
            capability: capability.to_string(),
            rationale: format!("keyword `{keyword}` matched; {}", threat.description()),
        });
    }
    risks
}
