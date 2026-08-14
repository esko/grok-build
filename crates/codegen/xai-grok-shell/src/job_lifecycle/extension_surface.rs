//! CROC-072 extension surfaces: the declarative schema, discovery, and
//! permission registry for every way a project can extend Croc, plus the
//! fail-closed validation that no extension can ever expand project policy
//! or tool access.
//!
//! The user-facing contract is `croc-user-docs-final/docs/guides/extensions.md`:
//! supported surfaces are `.croc/agents/*.md`, skills, coordinator-selected
//! prompt fragments (CROC-017), model profiles (CROC-016), evaluator
//! definitions (CROC-065), gates (CROC-034 vocabulary), toolset presets,
//! observer hooks (CROC-025), and optional CLI/subprocess adapters
//! (CROC-069/ADR-0019). ADR-0017 makes evaluators first-class versioned
//! artifacts; ADR-0020 enforces provider and tool policy before routing.
//!
//! [`ExtensionManifest`] is the registry: one [`ExtensionSurface`] per
//! extension kind, each carrying its schema version, its
//! [`DiscoveryMethod`] (`Registry` for named registrations, `Directory` for
//! file scans such as agent/skill markdown, `TraitImpl` for trait
//! implementations such as observers), the permissions the kind may draw
//! from the CROC-070 [`ProjectPolicy`], and an inline JSON example.
//! `compatibility_tests` names the tests that prove existing upstream
//! agents and skills keep validating.
//!
//! The permission contract is fail closed, mirroring the sibling modules'
//! `deny_unknown_fields` + `validate()` conventions:
//!
//! - The canonical vocabulary maps 1:1 onto `ProjectPolicy` dimensions:
//!   `provider:<ns>` (not denied and, if the allowlist is non-empty,
//!   listed), `tool:<name>` (empty allowlist unconstrained, else listed),
//!   `network`, `source:export`, `log:content`, `log:metadata`.
//! - Any other permission — including `secret:*`, which the CROC-070 policy
//!   has no grant for — is [`ExtensionError::UnknownPermission`]: unknown or
//!   unclassified permissions fail toward rejection, never silent
//!   acceptance.
//! - [`validate_extension`] rejects every permission the policy does not
//!   grant, so an extension can never widen provider, tool, network,
//!   source, or logging policy.
//!
//! [`validate_agent_definition`] and [`validate_skill_definition`] apply the
//! same contract to upstream-format definitions (markdown with `---`
//! frontmatter): declared `tools`/`allowed-tools` must be within the
//! policy's `allowed_tools`, a `model` with a `provider/` prefix must pass
//! provider policy, and unknown upstream fields are tolerated so existing
//! upstream agents and skills remain supported. The frontmatter parser is a
//! minimal strict parser (no YAML dependency); malformed frontmatter fails
//! closed.

use serde::{Deserialize, Serialize};

use super::project_policy::ProjectPolicy;

/// The eight core extension surface names, in canonical order. The
/// objective's "optional CLI adapters" are a documented optional surface
/// (see the CROC-072 intent) that is deliberately not part of the default
/// manifest.
pub const SURFACE_NAMES: [&str; 8] = [
    "agent",
    "skill",
    "prompt-fragment",
    "evaluator",
    "gate",
    "profile",
    "toolset",
    "hook",
];

/// Canonical permission prefixes and names. Anything outside this vocabulary
/// is unclassified and fails closed with [`ExtensionError::UnknownPermission`].
const PERMISSION_PROVIDER: &str = "provider:";
const PERMISSION_TOOL: &str = "tool:";
const PERMISSION_NETWORK: &str = "network";
const PERMISSION_SOURCE_EXPORT: &str = "source:export";
const PERMISSION_LOG_CONTENT: &str = "log:content";
const PERMISSION_LOG_METADATA: &str = "log:metadata";

/// How extensions of a surface are discovered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscoveryMethod {
    /// Registered by name in an in-process registry (CROC-065 evaluators,
    /// CROC-016 profiles, CROC-017 fragments, gates, toolsets).
    Registry,
    /// Discovered by directory scan (agent/skill markdown files).
    Directory,
    /// Discovered by trait implementation (CROC-025 observers, hooks).
    TraitImpl,
}

/// One extension surface: the schema/discovery/permission/example contract
/// for one extension kind. The serde surface is the future persisted
/// manifest document; `deny_unknown_fields` keeps a forward or foreign
/// writer from silently dropping first-class fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtensionSurface {
    /// Canonical surface name, e.g. `"evaluator"`, `"prompt-fragment"`.
    /// 1-64 chars of `[a-z0-9-]`, starting with a letter.
    pub name: String,
    /// Schema/edition version of this surface. Must be at least 1; bump it
    /// when the surface's schema changes.
    pub schema_version: u32,
    /// How extensions of this surface are discovered.
    pub discovery: DiscoveryMethod,
    /// The permissions this surface may draw from project policy, in the
    /// canonical vocabulary (`provider:<ns>`, `tool:<name>`, `network`,
    /// `source:export`, `log:content`, `log:metadata`). Every permission
    /// must be granted by the project's [`ProjectPolicy`]; an extension can
    /// never expand policy or tool access.
    pub permissions: Vec<String>,
    /// Inline JSON example of a compliant extension of this surface.
    pub example: String,
}

/// The extension-surface registry: every supported surface plus the names
/// of the tests that prove compatibility with existing upstream agents and
/// skills.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExtensionManifest {
    /// One surface per extension kind.
    pub surfaces: Vec<ExtensionSurface>,
    /// Test function names (valid Rust identifiers) that prove existing
    /// upstream agents and skills remain compatible.
    pub compatibility_tests: Vec<String>,
}

/// A parsed agent or skill definition in the upstream markdown-frontmatter
/// format. `name` and `description` are optional because upstream falls
/// back to the directory name and the first body paragraph; the fields that
/// matter for policy are `declared_tools` and `model`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentSkillDefinition {
    /// The `name` field, when present (upstream falls back to the file or
    /// directory name).
    pub name: Option<String>,
    /// The `description` field, when present (upstream falls back to the
    /// first body paragraph).
    pub description: Option<String>,
    /// The declared `tools` (agents) or `allowed-tools` (skills), split on
    /// commas and whitespace. Each must be within the policy's
    /// `allowed_tools` (an empty allowlist is unconstrained).
    pub declared_tools: Vec<String>,
    /// The `model` field, when present; a `provider/`-prefixed value's
    /// provider part must pass provider policy.
    pub model: Option<String>,
}

/// Validates an extension surface against the project policy, failing
/// closed on every dimension:
///
/// 1. the surface name must be well-formed (`[a-z0-9-]`, 1-64 chars,
///    starting with a letter, no double or trailing hyphens);
/// 2. `schema_version` must be at least 1;
/// 3. every permission must be in the canonical vocabulary
///    ([`ExtensionError::UnknownPermission`] otherwise) and granted by the
///    policy ([`ExtensionError::PolicyDenied`] otherwise) — an extension
///    can never expand project policy or tool access;
/// 4. the example must be a non-empty JSON document.
///
/// Checks run in fixed order, so identical inputs always produce identical
/// results.
pub fn validate_extension(
    surface: &ExtensionSurface,
    policy: &ProjectPolicy,
) -> Result<(), ExtensionError> {
    if !is_valid_surface_name(&surface.name) {
        return Err(ExtensionError::InvalidSurfaceName(surface.name.clone()));
    }
    if surface.schema_version == 0 {
        return Err(ExtensionError::InvalidSchemaVersion(surface.schema_version));
    }
    for permission in &surface.permissions {
        if !permission_granted_by_policy(permission, policy)? {
            return Err(ExtensionError::PolicyDenied {
                permission: permission.clone(),
                detail: denial_detail(permission),
            });
        }
    }
    if surface.example.trim().is_empty() {
        return Err(ExtensionError::InvalidExample {
            detail: "example is empty".to_owned(),
        });
    }
    if serde_json::from_str::<serde_json::Value>(&surface.example).is_err() {
        return Err(ExtensionError::InvalidExample {
            detail: "example is not valid JSON".to_owned(),
        });
    }
    Ok(())
}

/// The built-in extension manifest: the 8 core surfaces with their schema
/// version, discovery method, permission request, and inline JSON example,
/// plus the names of the compatibility tests for upstream agents and
/// skills. Debug builds assert that every surface validates under the
/// fail-closed default [`ProjectPolicy`] and that every example is JSON, so
/// a future surface that expands policy cannot silently ship.
pub fn default_manifest() -> ExtensionManifest {
    let manifest = ExtensionManifest {
        surfaces: vec![
            ExtensionSurface {
                name: "agent".to_owned(),
                schema_version: 1,
                discovery: DiscoveryMethod::Directory,
                permissions: vec![
                    "tool:job_show".to_owned(),
                    "tool:job_artifacts".to_owned(),
                ],
                example: "{\"name\":\"evidence-reviewer\",\"description\":\"Reviews job \
                           evidence against acceptance criteria\",\"tools\":[\"job_show\",\
                           \"job_artifacts\"]}"
                    .to_owned(),
            },
            ExtensionSurface {
                name: "skill".to_owned(),
                schema_version: 1,
                discovery: DiscoveryMethod::Directory,
                permissions: vec!["tool:job_show".to_owned()],
                example: "{\"name\":\"ship-report-checklist\",\"description\":\"Check the \
                           ship report for completeness\",\"allowed-tools\":[\"job_show\"]}"
                    .to_owned(),
            },
            ExtensionSurface {
                name: "prompt-fragment".to_owned(),
                schema_version: 1,
                discovery: DiscoveryMethod::Registry,
                permissions: vec!["log:metadata".to_owned()],
                example: "{\"name\":\"worker-implementation_brief\",\"version\":1,\
                           \"role\":\"worker\",\"phase\":\"implementation_brief\",\
                           \"content\":\"Implement {objective} per {topology_plan}: follow \
                           the brief in {work_packet}, stay within {constraints}.\",\
                           \"tool_digest\":\"2f3b5dc65d55347d875636970d84da1e34b00782ac82ddd04\
                           fdf503c1f68bf10\",\"removable\":true}"
                    .to_owned(),
            },
            ExtensionSurface {
                name: "evaluator".to_owned(),
                schema_version: 1,
                discovery: DiscoveryMethod::Registry,
                permissions: vec!["tool:cargo".to_owned()],
                example: "{\"name\":\"tests\",\"version\":\"croc-gate-0.1.0\",\
                           \"description\":\"Runs the repository test suite (cargo test \
                           --workspace)\",\"gate_name\":\"tests\",\"command\":[\"cargo\",\
                           \"test\",\"--workspace\"]}"
                    .to_owned(),
            },
            ExtensionSurface {
                name: "gate".to_owned(),
                schema_version: 1,
                discovery: DiscoveryMethod::Registry,
                permissions: vec!["tool:cargo".to_owned()],
                example: "{\"gate_name\":\"tests\",\"description\":\"Repository test suite \
                           gate\",\"evaluators\":[\"tests\"]}"
                    .to_owned(),
            },
            ExtensionSurface {
                name: "profile".to_owned(),
                schema_version: 1,
                discovery: DiscoveryMethod::Registry,
                permissions: vec![
                    "provider:xai".to_owned(),
                    "tool:job_show".to_owned(),
                    "tool:job_artifacts".to_owned(),
                    "tool:job_complete".to_owned(),
                ],
                example: "{\"role\":\"worker\",\"model\":{\"provider\":\"xai\",\
                           \"model_id\":\"grok-3\",\"max_tokens\":16384,\
                           \"supports_tools\":true,\"supports_images\":false},\
                           \"tools\":[\"job_show\",\"job_artifacts\",\"job_complete\"],\
                           \"max_concurrency\":4,\"priority\":20}"
                    .to_owned(),
            },
            ExtensionSurface {
                name: "toolset".to_owned(),
                schema_version: 1,
                discovery: DiscoveryMethod::Registry,
                permissions: vec![
                    "tool:job_show".to_owned(),
                    "tool:job_artifacts".to_owned(),
                    "tool:job_complete".to_owned(),
                ],
                example: "{\"name\":\"worker-core\",\"tools\":[\"job_show\",\
                           \"job_artifacts\",\"job_complete\"]}"
                    .to_owned(),
            },
            ExtensionSurface {
                name: "hook".to_owned(),
                schema_version: 1,
                discovery: DiscoveryMethod::TraitImpl,
                permissions: vec!["log:metadata".to_owned()],
                example: "{\"trait\":\"LifecycleObserver\",\"handler\":\"audit-observer\",\
                           \"events\":[\"GateEvaluated\",\"JobSucceeded\"]}"
                    .to_owned(),
            },
        ],
        compatibility_tests: vec![
            "compat_upstream_agents_validate".to_owned(),
            "compat_upstream_skills_validate".to_owned(),
            "compat_agents_cannot_expand_tools".to_owned(),
            "compat_skills_cannot_expand_tools".to_owned(),
            "compat_default_surfaces_validate_under_default_policy".to_owned(),
        ],
    };
    debug_assert_eq!(manifest.surfaces.len(), SURFACE_NAMES.len());
    let default_policy = ProjectPolicy::default();
    for surface in &manifest.surfaces {
        debug_assert!(
            serde_json::from_str::<serde_json::Value>(&surface.example).is_ok(),
            "surface {} example is not valid JSON",
            surface.name
        );
        debug_assert!(
            validate_extension(surface, &default_policy).is_ok(),
            "surface {} expands default project policy: {:?}",
            surface.name,
            validate_extension(surface, &default_policy)
        );
    }
    manifest
}

/// Validates an upstream-format agent definition (markdown with `---`
/// frontmatter: `name`, `description`, `tools`, `model`, plus tolerated
/// unknown fields such as `mode`) against the project policy. Declared
/// tools must be within the policy's `allowed_tools` and a `provider/`-
/// prefixed model must pass provider policy; anything else fails closed.
pub fn validate_agent_definition(
    markdown: &str,
    policy: &ProjectPolicy,
) -> Result<AgentSkillDefinition, ExtensionError> {
    validate_definition(markdown, policy, "tools")
}

/// Validates an upstream-format skill definition (`SKILL.md` with `---`
/// frontmatter: `name`, `description`, `allowed-tools`, plus tolerated
/// unknown fields such as `when-to-use` or `argument-hint`) against the
/// project policy, with the same fail-closed tool and provider checks as
/// [`validate_agent_definition`].
pub fn validate_skill_definition(
    markdown: &str,
    policy: &ProjectPolicy,
) -> Result<AgentSkillDefinition, ExtensionError> {
    validate_definition(markdown, policy, "allowed-tools")
}

/// Whether `name` is a valid Rust identifier: ASCII letters/digits/
/// underscores, no leading digit, not a Rust keyword. Used to keep
/// `compatibility_tests` entries runnable as test function names.
pub fn is_valid_rust_identifier(name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let mut chars = name.chars();
    let first = chars.next().unwrap();
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    !RUST_KEYWORDS.contains(&name)
}

/// Rust keywords and reserved words; none can name a test function.
const RUST_KEYWORDS: [&str; 51] = [
    "abstract", "as", "async", "await", "become", "box", "break", "const", "continue", "crate",
    "do", "dyn", "else", "enum", "extern", "false", "final", "fn", "for", "if", "impl", "in",
    "let", "loop", "match", "mod", "move", "mut", "override", "priv", "pub", "ref", "return",
    "self", "Self", "static", "struct", "super", "trait", "true", "try", "type", "typeof",
    "union", "unsafe", "unsized", "use", "virtual", "where", "while", "yield",
];

/// Whether `permission` is granted by `policy`. Unknown or unclassified
/// permissions fail closed with [`ExtensionError::UnknownPermission`].
fn permission_granted_by_policy(
    permission: &str,
    policy: &ProjectPolicy,
) -> Result<bool, ExtensionError> {
    if let Some(namespace) = permission.strip_prefix(PERMISSION_PROVIDER) {
        if namespace.is_empty() {
            return Err(ExtensionError::UnknownPermission {
                permission: permission.to_owned(),
            });
        }
        return Ok(provider_granted(policy, namespace));
    }
    if let Some(tool) = permission.strip_prefix(PERMISSION_TOOL) {
        if tool.is_empty() {
            return Err(ExtensionError::UnknownPermission {
                permission: permission.to_owned(),
            });
        }
        return Ok(tool_granted(policy, tool));
    }
    match permission {
        PERMISSION_NETWORK => Ok(policy.network_allowed),
        PERMISSION_SOURCE_EXPORT => Ok(policy.source_can_leave_repo),
        PERMISSION_LOG_CONTENT => Ok(policy.allows_content_in_logs()),
        PERMISSION_LOG_METADATA => Ok(policy.allows_metadata_in_logs()),
        _ => Err(ExtensionError::UnknownPermission {
            permission: permission.to_owned(),
        }),
    }
}

/// Provider grant semantics match CROC-070: deny always wins, an empty
/// allowlist is unconstrained, otherwise the namespace must be listed.
fn provider_granted(policy: &ProjectPolicy, namespace: &str) -> bool {
    !policy.denied_providers.iter().any(|denied| denied == namespace)
        && (policy.allowed_providers.is_empty()
            || policy.allowed_providers.iter().any(|allowed| allowed == namespace))
}

/// Tool grant semantics match CROC-070: an empty allowlist is
/// unconstrained, otherwise the tool must be listed (exact match).
fn tool_granted(policy: &ProjectPolicy, tool: &str) -> bool {
    policy.allowed_tools.is_empty()
        || policy.allowed_tools.iter().any(|allowed| allowed == tool)
}

/// Deterministic human-readable denial sentence: policy facts only, never
/// source content, log content, or secret values (CROC-070 convention).
fn denial_detail(permission: &str) -> String {
    match permission {
        PERMISSION_NETWORK => "network access is disabled by project policy".to_owned(),
        PERMISSION_SOURCE_EXPORT => {
            "source may not leave the repository per project policy".to_owned()
        }
        PERMISSION_LOG_CONTENT => "content logging is not permitted by project policy".to_owned(),
        _ => format!("permission `{permission}` is not granted by project policy"),
    }
}

/// Shared agent/skill validation: parse the frontmatter, check the name
/// when present, check every declared tool against the policy's tool
/// allowlist, and check a `provider/`-prefixed model against provider
/// policy. Unknown frontmatter fields are tolerated so existing upstream
/// definitions keep validating.
fn validate_definition(
    markdown: &str,
    policy: &ProjectPolicy,
    tools_key: &str,
) -> Result<AgentSkillDefinition, ExtensionError> {
    let fields = parse_frontmatter(markdown)?;
    let name = field_value(&fields, "name").map(str::to_owned);
    if let Some(name) = &name {
        if !is_valid_extension_name(name) {
            return Err(ExtensionError::InvalidName { name: name.clone() });
        }
    }
    let description = field_value(&fields, "description").map(str::to_owned);
    let declared_tools = match field_value(&fields, tools_key) {
        Some(value) => split_tools(value),
        None => Vec::new(),
    };
    for tool in &declared_tools {
        if !tool_granted(policy, tool) {
            return Err(ExtensionError::ToolDenied { tool: tool.clone() });
        }
    }
    let model = field_value(&fields, "model").map(str::to_owned);
    if let Some(model) = &model {
        if let Some(provider) = model.split_once('/').map(|(provider, _)| provider) {
            if !provider_granted(policy, provider) {
                return Err(ExtensionError::ProviderDenied {
                    provider: provider.to_owned(),
                });
            }
        }
    }
    Ok(AgentSkillDefinition {
        name,
        description,
        declared_tools,
        model,
    })
}

/// Agent/skill names follow the upstream rules: 1-64 chars of lowercase
/// letters, digits, and hyphens, starting and ending with a letter or
/// digit.
fn is_valid_extension_name(name: &str) -> bool {
    let length = name.len();
    length >= 1
        && length <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && name.chars().next().unwrap().is_ascii_alphanumeric()
        && name.chars().last().unwrap().is_ascii_alphanumeric()
}

/// Surface names follow the same shape plus the no-double-hyphen rule.
fn is_valid_surface_name(name: &str) -> bool {
    let length = name.len();
    length >= 1
        && length <= 64
        && name.chars().next().unwrap().is_ascii_lowercase()
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        && !name.ends_with('-')
        && !name.contains("--")
}

/// Parses the `---`-delimited YAML-subset frontmatter of an agent or skill
/// file into ordered `(key, value)` pairs. Supported shapes: `key: value`
/// scalars (quoted values stripped) and `key:` followed by `  - item` list
/// lines. Empty lines and `#` comments are skipped; duplicate keys and any
/// other shape (inline arrays, nested maps, unquoted multi-line values)
/// fail closed. Unknown keys are preserved so upstream files with extra
/// fields keep validating.
fn parse_frontmatter(markdown: &str) -> Result<Vec<(String, String)>, ExtensionError> {
    let mut lines = markdown.lines();
    let first = lines.next().ok_or_else(|| {
        ExtensionError::InvalidFrontmatter {
            detail: "missing frontmatter: file is empty".to_owned(),
        }
    })?;
    if first.trim() != "---" {
        return Err(ExtensionError::InvalidFrontmatter {
            detail: "frontmatter must start with a `---` line".to_owned(),
        });
    }
    let mut fields: Vec<(String, String)> = Vec::new();
    let mut list_key: Option<String> = None;
    for line in lines {
        let trimmed = line.trim();
        if trimmed == "---" {
            // A trailing key with no items declared an empty list; drop it.
            list_key = None;
            return Ok(fields);
        }
        if let Some(key) = list_key.take() {
            if let Some(item) = parse_list_item(trimmed) {
                fields.push((key.clone(), item.to_owned()));
                list_key = Some(key);
                continue;
            }
            // The list ended: the line is blank, a comment, or a new
            // `key: value` line (standard YAML: a list ends at the next
            // key). A malformed line fails closed below.
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let (key, value) = parse_key_value(trimmed)?;
        match value {
            Some(value) => push_scalar(&mut fields, key, value)?,
            None => {
                if fields.iter().any(|(existing, _)| *existing == key) {
                    return Err(ExtensionError::InvalidFrontmatter {
                        detail: format!("duplicate frontmatter key `{key}`"),
                    });
                }
                list_key = Some(key);
            }
        }
    }
    Err(ExtensionError::InvalidFrontmatter {
        detail: "unclosed frontmatter: missing closing `---`".to_owned(),
    })
}

/// Parses one `key: value` line. Keys are kebab-case (`[a-z0-9-]`,
/// non-empty); a key with an empty value opens a list (`key:` followed by
/// `  - item` lines). Quoted values are stripped of matching outer quotes.
fn parse_key_value(line: &str) -> Result<(String, Option<String>), ExtensionError> {
    let (raw_key, raw_value) = line.split_once(':').ok_or_else(|| {
        ExtensionError::InvalidFrontmatter {
            detail: format!("expected `key: value`, found `{line}`"),
        }
    })?;
    let key = raw_key.trim();
    if key.is_empty()
        || !key
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    {
        return Err(ExtensionError::InvalidFrontmatter {
            detail: format!("malformed frontmatter key `{key}`"),
        });
    }
    let value = raw_value.trim();
    if value.is_empty() {
        return Ok((key.to_owned(), None));
    }
    Ok((key.to_owned(), Some(strip_quotes(value).to_owned())))
}

/// One `- item` line inside a list, with the item stripped of matching
/// outer quotes. A bare `-` or a non-list line is not an item.
fn parse_list_item(line: &str) -> Option<&str> {
    let item = line.trim().strip_prefix("- ")?;
    let item = item.trim();
    if item.is_empty() {
        return None;
    }
    Some(strip_quotes(item))
}

/// Strips one pair of matching double or single quotes around a value.
fn strip_quotes(value: &str) -> &str {
    let bytes = value.as_bytes();
    if bytes.len() >= 2 {
        let (first, last) = (bytes[0], bytes[bytes.len() - 1]);
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            return &value[1..value.len() - 1];
        }
    }
    value
}

/// Appends one scalar field, rejecting duplicate keys (a list key may be
/// repeated only as list items, which append without this check).
fn push_scalar(
    fields: &mut Vec<(String, String)>,
    key: String,
    value: String,
) -> Result<(), ExtensionError> {
    if fields.iter().any(|(existing, _)| *existing == key) {
        return Err(ExtensionError::InvalidFrontmatter {
            detail: format!("duplicate frontmatter key `{key}`"),
        });
    }
    fields.push((key, value));
    Ok(())
}

/// The first value of `key`, in field order (the parser guarantees at most
/// one scalar or one list per key).
fn field_value<'a>(fields: &'a [(String, String)], key: &str) -> Option<&'a str> {
    fields
        .iter()
        .find(|(existing, _)| existing == key)
        .map(|(_, value)| value.as_str())
}

/// Splits a tool list on commas and whitespace: `"a, b"`, `"a b"`, and
/// `"- a"` list items all yield `["a", "b"]`.
fn split_tools(value: &str) -> Vec<String> {
    value
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|part| !part.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Typed validation failures, mirroring the sibling module conventions
/// (CROC-016/017/034/065/070): every defect is named exactly so a tool or
/// coordinator can surface it.
#[derive(Debug, thiserror::Error)]
pub enum ExtensionError {
    #[error(
        "invalid extension surface name `{0}`; expected 1-64 chars of [a-z0-9-] starting with a letter"
    )]
    InvalidSurfaceName(String),
    #[error("invalid schema_version {0}; expected >= 1")]
    InvalidSchemaVersion(u32),
    #[error(
        "unknown extension permission `{permission}`; extensions may only request provider:<ns>, tool:<name>, network, source:export, log:content, or log:metadata"
    )]
    UnknownPermission { permission: String },
    #[error("project policy denies extension permission `{permission}`: {detail}")]
    PolicyDenied { permission: String, detail: String },
    #[error("extension example must be a non-empty JSON document: {detail}")]
    InvalidExample { detail: String },
    #[error("invalid agent/skill frontmatter: {detail}")]
    InvalidFrontmatter { detail: String },
    #[error(
        "agent/skill name `{name}` must be 1-64 chars of [a-z0-9-] starting and ending with a letter or digit"
    )]
    InvalidName { name: String },
    #[error(
        "agent/skill tool `{tool}` is not allowed by project policy (allowed_tools is non-empty and does not list it)"
    )]
    ToolDenied { tool: String },
    #[error("agent/skill model provider `{provider}` is not allowed by project policy")]
    ProviderDenied { provider: String },
}
