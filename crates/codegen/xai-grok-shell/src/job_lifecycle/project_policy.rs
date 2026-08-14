//! CROC-070 project policy: filter capability before routing and pass only
//! scoped credentials.
//!
//! The project's policy governs which providers, tools, network access, and
//! content flows are permitted. [`ProjectPolicy`] carries the seven policy
//! dimensions; the pure evaluators turn a routing request into a
//! [`PolicyEvaluation`] the router must fail closed on:
//!
//! - [`evaluate_provider_policy`] checks the requested provider *and* the
//!   `CapabilityProfile` (CROC-016) that would serve the request — the
//!   profile's bound provider and its toolset. A denied provider can never
//!   be selected, including as a fallback capability.
//! - [`evaluate_network_policy`] gates network access (the registry's
//!   `allow_network` default is `false`).
//! - [`redact_secrets`] applies the project's [`SecretRule`]s to content
//!   before it leaves the machine (Redact replaces, Block replaces and
//!   records, Warn records only).
//! - [`scope_child_environment`] strips credential-carrying environment
//!   variables from a child process unless they are explicitly scoped to
//!   the child's task.
//!
//! Enforcement is fail-closed: `JobLifecycleService::enforce_project_policy`
//! rejects a non-passing evaluation with [`PolicyError::Blocked`] unless the
//! request is a dry run, in which case the returned evaluation's
//! `dry_run_explanation` names the controlling policy — policy names and
//! violation details only, never source content, log content, or secret
//! values.
//!
//! Empty allowlists are unconstrained (the CROC-016 default profiles bind
//! every role to `xai`; a project without a configured provider policy must
//! keep working); `denied_providers` always applies and deny wins over
//! allow. All comparisons are exact, case-sensitive matches on the
//! `ModelIdentity.provider` namespace (`"anthropic"`, `"xai"`,
//! `"deepseek"`), and every decision function is pure and deterministic.

use serde::{Deserialize, Serialize};

use super::capability_profile::CapabilityProfile;
use xai_grok_config::croc_project_registry::InitialProjectPolicy;

/// The resolved policy governing one project's capability use. Values are
/// constructed explicitly, from [`ProjectPolicy::default`] (fail-closed),
/// or from [`ProjectPolicy::from_registry_policy`]; the serde surface is
/// ready for a future persisted policy document.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectPolicy {
    /// Provider namespaces that may serve this project, e.g. `["anthropic",
    /// "xai"]`. Empty = unconstrained; non-empty restricts routing to
    /// exactly these providers.
    pub allowed_providers: Vec<String>,
    /// Explicit denials. Deny always wins over the allowlist: a provider on
    /// this list can never be selected, including as a fallback.
    pub denied_providers: Vec<String>,
    /// Tool allowlist for this project. Empty = unconstrained; non-empty
    /// means a tool outside the list is a violation.
    pub allowed_tools: Vec<String>,
    /// Whether the project may reach the network. Defaults to `false`,
    /// matching the registry's `allow_network` default.
    pub network_allowed: bool,
    /// Content rules: patterns that must be redacted, blocked, or warned
    /// about before content leaves the machine.
    pub secret_redaction_rules: Vec<SecretRule>,
    /// Whether source code may leave the repository (e.g. sent to a
    /// provider). Fail-closed default: `false`.
    pub source_can_leave_repo: bool,
    /// What logs may carry for this project (content, metadata, or both).
    pub log_policy: LogPolicy,
}

impl Default for ProjectPolicy {
    /// The fail-closed default: network disabled, source confined to the
    /// repo, metadata-only logs, no allowlists (unconstrained), no denials,
    /// no secret rules. Matches the registry's `InitialProjectPolicy`
    /// default posture (`allow_network = false`).
    fn default() -> Self {
        Self {
            allowed_providers: Vec::new(),
            denied_providers: Vec::new(),
            allowed_tools: Vec::new(),
            network_allowed: false,
            secret_redaction_rules: Vec::new(),
            source_can_leave_repo: false,
            log_policy: LogPolicy::MetadataOnly,
        }
    }
}

impl ProjectPolicy {
    /// Maps the registry's CROC-020 project policy onto the enforcement
    /// policy: `allow_network` is inherited, every other dimension stays at
    /// the fail-closed default. This is the bridge from the existing
    /// `projects.toml` surface to the richer policy; provider/tool/secret
    /// configuration is a later slice.
    pub fn from_registry_policy(policy: &InitialProjectPolicy) -> Self {
        Self {
            network_allowed: policy.allow_network,
            ..Self::default()
        }
    }

    /// Whether logs may carry content (model text, outputs, screenshots) at
    /// all: `Full` and `ContentOnly` permit content; `MetadataOnly` does
    /// not.
    pub fn allows_content_in_logs(&self) -> bool {
        matches!(self.log_policy, LogPolicy::Full | LogPolicy::ContentOnly)
    }

    /// Whether logs may carry source code: only under `Full` logging *and*
    /// the source policy permitting source to leave the repo. Source and
    /// logs are separate rules that combine for this flow.
    pub fn allows_source_in_logs(&self) -> bool {
        self.log_policy == LogPolicy::Full && self.source_can_leave_repo
    }

    /// Whether logs may carry metadata (timestamps, paths, identities):
    /// `Full` and `MetadataOnly` permit metadata; `ContentOnly` does not.
    pub fn allows_metadata_in_logs(&self) -> bool {
        matches!(self.log_policy, LogPolicy::Full | LogPolicy::MetadataOnly)
    }

    /// Whether logs may carry secret material: only under `Full` logging.
    /// Secret rules still apply to content before it reaches any log.
    pub fn allows_secrets_in_logs(&self) -> bool {
        self.log_policy == LogPolicy::Full
    }
}

/// What a project's logs may carry. The ladder encodes the "source, logs,
/// and secrets have separate rules" criterion: `Full` permits content and
/// metadata; `ContentOnly` permits content but no metadata; `MetadataOnly`
/// permits metadata only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogPolicy {
    Full,
    ContentOnly,
    MetadataOnly,
}

/// One content rule: a regex pattern and what its matches trigger. Patterns
/// are matched as regexes (`regex` crate, already a shell dependency); an
/// invalid pattern fails closed with [`PolicyError::InvalidSecretPattern`]
/// instead of being silently skipped.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecretRule {
    /// Regex or keyword pattern, e.g. `AKIA[0-9A-Z]{16}`.
    pub pattern: String,
    pub action: SecretAction,
}

/// What a matching [`SecretRule`] does to content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecretAction {
    /// Replace every match with `[REDACTED]` and count it.
    Redact,
    /// Replace every match with `[REDACTED]` *and* record the hit: the
    /// caller must not proceed with content that triggered a Block rule.
    Block,
    /// Record the hit for human review without modifying the content.
    Warn,
}

/// One policy violation. `kind` is the typed dimension; `detail` is the
/// deterministic human-readable sentence (policy names and violation facts
/// only — never source content, log content, or secret values).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyViolation {
    pub kind: ViolationKind,
    pub detail: String,
}

/// The typed violation dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ViolationKind {
    /// The provider is on `denied_providers` (deny wins over allow).
    ProviderDenied,
    /// The provider is not on a non-empty `allowed_providers` (or the
    /// requested provider is empty — fail closed).
    ProviderNotAllowed,
    /// A tool is not on a non-empty `allowed_tools`.
    ToolNotAllowed,
    /// Network access is required but `network_allowed` is false.
    NetworkBlocked,
    /// Content matched a `Block` secret rule.
    SecretBlocked,
}

/// The outcome of one policy evaluation. `passed` is always the honest
/// verdict (`violations.is_empty()`); whether a non-passing evaluation
/// blocks is the caller's enforcement decision — the service fails closed
/// unless the request is a dry run, where `dry_run_explanation` explains
/// the controlling policy instead.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PolicyEvaluation {
    pub passed: bool,
    pub violations: Vec<PolicyViolation>,
    /// Human-readable summary of the controlling policy and any violations.
    /// Named "dry run" because that is where it is consumed, but it is
    /// populated on every evaluation so blocking failures carry the same
    /// explanation.
    pub dry_run_explanation: String,
}

/// Evaluates a routing request against the project policy: the requested
/// provider, the capability profile that would serve the request (its
/// bound provider and its toolset), and the tool allowlist.
///
/// Both providers are checked, so a capability bound to a denied or
/// not-allowed provider can never be selected — including as a fallback.
/// Violations are emitted in fixed order (requested provider denied →
/// capability provider denied → requested provider not allowed → capability
/// provider not allowed → tools in profile order), with identical
/// violations deduplicated, so the evaluation is deterministic.
pub fn evaluate_provider_policy(
    policy: &ProjectPolicy,
    requested_provider: &str,
    capability: &CapabilityProfile,
) -> PolicyEvaluation {
    let mut violations: Vec<PolicyViolation> = Vec::new();
    check_provider(policy, requested_provider, &mut violations);
    check_provider(policy, &capability.model.provider, &mut violations);
    if !policy.allowed_tools.is_empty() {
        for tool in &capability.tools {
            if !policy.allowed_tools.iter().any(|allowed| allowed == tool) {
                push_violation(
                    &mut violations,
                    ViolationKind::ToolNotAllowed,
                    format!("tool `{tool}` is not in the project's allowed tool list"),
                );
            }
        }
    }
    let dry_run_explanation = explain_policy(policy, &violations);
    let passed = violations.is_empty();
    PolicyEvaluation {
        passed,
        violations,
        dry_run_explanation,
    }
}

/// Evaluates the network dimension alone. A network-capable operation must
/// not proceed when `network_allowed` is false (the fail-closed default).
pub fn evaluate_network_policy(policy: &ProjectPolicy) -> PolicyEvaluation {
    let mut violations = Vec::new();
    if !policy.network_allowed {
        push_violation(
            &mut violations,
            ViolationKind::NetworkBlocked,
            "network access is disabled by project policy".to_owned(),
        );
    }
    let dry_run_explanation = explain_policy(policy, &violations);
    let passed = violations.is_empty();
    PolicyEvaluation {
        passed,
        violations,
        dry_run_explanation,
    }
}

/// Applies the project's secret rules to `input`, returning the content
/// with `Redact`/`Block` matches replaced by `[REDACTED]` plus the hit
/// record:
///
/// - `Redact`: matches replaced and counted (`redacted`); content may
///   proceed.
/// - `Block`: matches replaced and counted, and the pattern recorded in
///   `blocked` — the caller must not proceed with content that triggered a
///   Block rule (replacement is defense in depth in case the caller does).
/// - `Warn`: pattern recorded in `warnings`, content unchanged.
///
/// Rules apply in order to the current (already-redacted) content, so a
/// match can only be consumed once. An invalid pattern fails closed with
/// [`PolicyError::InvalidSecretPattern`] — a malformed rule must be
/// reported, never silently skipped.
pub fn redact_secrets(input: &str, rules: &[SecretRule]) -> Result<RedactionResult, PolicyError> {
    let mut text = input.to_string();
    let mut redacted = 0usize;
    let mut blocked: Vec<String> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    for rule in rules {
        let regex =
            regex::Regex::new(&rule.pattern).map_err(|_| PolicyError::InvalidSecretPattern {
                pattern: rule.pattern.clone(),
            })?;
        match rule.action {
            SecretAction::Redact | SecretAction::Block => {
                let count = replace_matches(&mut text, &regex);
                if count > 0 {
                    redacted += count;
                    if rule.action == SecretAction::Block {
                        blocked.push(rule.pattern.clone());
                    }
                }
            }
            SecretAction::Warn => {
                if regex.is_match(&text) {
                    warnings.push(rule.pattern.clone());
                }
            }
        }
    }
    Ok(RedactionResult {
        text,
        redacted,
        blocked,
        warnings,
    })
}

/// The outcome of [`redact_secrets`]: the processed content plus which
/// rules hit and how.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RedactionResult {
    /// The content with `Redact`/`Block` matches replaced by `[REDACTED]`.
    pub text: String,
    /// Number of matches replaced.
    pub redacted: usize,
    /// Patterns whose `Block` action matched; the caller must not proceed.
    pub blocked: Vec<String>,
    /// Patterns whose `Warn` action matched; the caller should surface
    /// these for human review.
    pub warnings: Vec<String>,
}

/// Replaces every match of `regex` in `text` with `[REDACTED]`, returning
/// how many matches were replaced.
fn replace_matches(text: &mut String, regex: &regex::Regex) -> usize {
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

/// Whether an environment variable name carries a credential. Name
/// components (split on `_`, `-`, `.`) are compared case-insensitively
/// against the credential tokens; a variable like `OPENAI_API_KEY` or
/// `AWS_SECRET_ACCESS_KEY` is credential-carrying, while `MONKEY`,
/// `KEYBOARD_LAYOUT`, or `PATH` is not (substring matching would
/// false-positive).
pub fn is_credential_env_name(name: &str) -> bool {
    const CREDENTIAL_TOKENS: [&str; 7] = [
        "token",
        "key",
        "secret",
        "password",
        "credential",
        "auth",
        "authorization",
    ];
    let lower = name.to_ascii_lowercase();
    lower
        .split(|c| c == '_' || c == '-' || c == '.')
        .any(|component| CREDENTIAL_TOKENS.contains(&component))
}

/// Scopes an environment for a child process (CROC-070: "child processes
/// do not inherit unrelated credentials"). Every credential-carrying
/// variable not explicitly listed in `scoped_credentials` is dropped;
/// non-credential variables (e.g. `PATH`, `HOME`, locale) always pass
/// through so a scoped child keeps a usable environment. The scoped list is
/// the caller's decision — typically the credentials of the provider the
/// child's task is scoped to. Deterministic: input order is preserved.
pub fn scope_child_environment(
    env: Vec<(String, String)>,
    scoped_credentials: &[String],
) -> Vec<(String, String)> {
    env.into_iter()
        .filter(|(name, _)| {
            !is_credential_env_name(name)
                || scoped_credentials.iter().any(|allowed| allowed == name)
        })
        .collect()
}

/// Typed errors for CROC-070 policy enforcement. Surfaced through
/// [`super::types::JobLifecycleError::Policy`]; a blocked request fails
/// closed with the typed evaluation so callers and humans see exactly which
/// dimension violated the policy.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum PolicyError {
    /// The evaluation did not pass and the request was not a dry run. The
    /// evaluation (violations and explanation) is carried for diagnostics.
    #[error("project policy blocked capability routing: {evaluation:?}")]
    Blocked { evaluation: PolicyEvaluation },
    /// A secret rule is not a valid regex. Policy misconfiguration fails
    /// closed: the rule is reported, never silently skipped.
    #[error("invalid secret rule pattern `{pattern}`; expected a valid regex")]
    InvalidSecretPattern { pattern: String },
}

fn check_provider(policy: &ProjectPolicy, provider: &str, violations: &mut Vec<PolicyViolation>) {
    if provider.trim().is_empty() {
        push_violation(
            violations,
            ViolationKind::ProviderNotAllowed,
            "requested provider is empty; a provider must be selected".to_owned(),
        );
        return;
    }
    if policy
        .denied_providers
        .iter()
        .any(|denied| denied == provider)
    {
        push_violation(
            violations,
            ViolationKind::ProviderDenied,
            format!("provider `{provider}` is denied by project policy"),
        );
        return;
    }
    if !policy.allowed_providers.is_empty()
        && !policy
            .allowed_providers
            .iter()
            .any(|allowed| allowed == provider)
    {
        push_violation(
            violations,
            ViolationKind::ProviderNotAllowed,
            format!("provider `{provider}` is not in the project's allowed providers"),
        );
    }
}

fn push_violation(violations: &mut Vec<PolicyViolation>, kind: ViolationKind, detail: String) {
    if !violations
        .iter()
        .any(|existing| existing.kind == kind && existing.detail == detail)
    {
        violations.push(PolicyViolation { kind, detail });
    }
}

/// Builds the deterministic human-readable policy summary. The text names
/// policy lists (provider/tool names), counts, and violation details only —
/// it never includes source content, log content, or secret values, so a
/// dry run can explain the controlling policy without sending anything.
fn explain_policy(policy: &ProjectPolicy, violations: &[PolicyViolation]) -> String {
    let allowed = list_or_any(&policy.allowed_providers);
    let denied = list_or_none(&policy.denied_providers);
    let tools = list_or_any(&policy.allowed_tools);
    let network = if policy.network_allowed {
        "enabled"
    } else {
        "disabled"
    };
    let source = if policy.source_can_leave_repo {
        "may leave the repository"
    } else {
        "must stay in the repository"
    };
    let log_policy = match policy.log_policy {
        LogPolicy::Full => "full",
        LogPolicy::ContentOnly => "content only",
        LogPolicy::MetadataOnly => "metadata only",
    };
    let mut lines = vec![
        format!("provider policy: allowed={allowed}, denied={denied}"),
        format!("tool policy: allowed={tools}"),
        format!("network policy: {network}"),
        format!("source policy: source {source}"),
        format!("log policy: {log_policy}"),
        format!(
            "secret rules: {} rule(s)",
            policy.secret_redaction_rules.len()
        ),
    ];
    for violation in violations {
        lines.push(format!("violation: {}", violation.detail));
    }
    lines.join("\n")
}

fn list_or_any(names: &[String]) -> String {
    if names.is_empty() {
        "any".to_owned()
    } else {
        format!("[{}]", names.join(", "))
    }
}

fn list_or_none(names: &[String]) -> String {
    if names.is_empty() {
        "none".to_owned()
    } else {
        format!("[{}]", names.join(", "))
    }
}
