//! CROC-072 extension surface tests: manifest shape, fail-closed policy
//! validation, upstream agent/skill compatibility, identifier rules, and
//! serde round-trips.
//!
//! The functions named in `ExtensionManifest::compatibility_tests`
//! (`compat_*`) are defined here and prove that existing upstream agents
//! and skills remain supported.

use crate::croc::job_lifecycle::capability_profile::CapabilityProfile;
use crate::croc::job_lifecycle::evaluator_registry::EvaluatorSpec;
use crate::croc::job_lifecycle::extension_surface::{
    DiscoveryMethod, ExtensionError, ExtensionManifest, ExtensionSurface, SURFACE_NAMES,
    default_manifest, is_valid_rust_identifier, validate_agent_definition, validate_extension,
    validate_skill_definition,
};
use crate::croc::job_lifecycle::project_policy::ProjectPolicy;
use crate::croc::job_lifecycle::prompt_fragments::PromptFragment;

/// A minimal surface for tests; most tests only exercise `permissions` and
/// `example`, so discovery/schema defaults are fixed.
fn surface(name: &str, permissions: Vec<&str>) -> ExtensionSurface {
    ExtensionSurface {
        name: name.to_owned(),
        schema_version: 1,
        discovery: DiscoveryMethod::Registry,
        permissions: permissions.into_iter().map(str::to_owned).collect(),
        example: "{\"name\":\"example\"}".to_owned(),
    }
}

/// The default fail-closed policy: no network, no source export,
/// metadata-only logs, unconstrained providers and tools.
fn default_policy() -> ProjectPolicy {
    ProjectPolicy::default()
}

#[test]
fn default_manifest_covers_all_8_surface_types() {
    let manifest = default_manifest();
    assert_eq!(manifest.surfaces.len(), 8);
    assert_eq!(manifest.surfaces.len(), SURFACE_NAMES.len());
    for (index, expected) in SURFACE_NAMES.iter().enumerate() {
        assert_eq!(manifest.surfaces[index].name, *expected, "surface {index}");
    }
}

#[test]
fn every_surface_has_schema_discovery_permissions_and_example() {
    let manifest = default_manifest();
    for surface in &manifest.surfaces {
        assert!(surface.schema_version >= 1, "{} schema_version", surface.name);
        match surface.discovery {
            DiscoveryMethod::Registry | DiscoveryMethod::Directory | DiscoveryMethod::TraitImpl => {}
        }
        assert!(!surface.permissions.is_empty(), "{} permissions", surface.name);
        assert!(!surface.example.trim().is_empty(), "{} example", surface.name);
        serde_json::from_str::<serde_json::Value>(&surface.example).unwrap_or_else(|error| {
            panic!("surface {} example is not valid JSON: {error}", surface.name)
        });
    }
}

#[test]
fn default_surfaces_validate_under_default_policy() {
    let policy = default_policy();
    for surface in &default_manifest().surfaces {
        validate_extension(surface, &policy)
            .unwrap_or_else(|error| panic!("surface {} failed: {error}", surface.name));
    }
}

#[test]
fn extension_cannot_expand_project_policy() {
    let policy = default_policy();
    // The fail-closed default denies network, source export, and content
    // logging; an extension asking for them is denied, never silently
    // accepted.
    for permission in ["network", "source:export", "log:content"] {
        let extension = surface("agent", vec![permission]);
        match validate_extension(&extension, &policy) {
            Err(ExtensionError::PolicyDenied {
                permission: denied, ..
            }) => assert_eq!(denied, permission),
            other => panic!("expected PolicyDenied for {permission}, got {other:?}"),
        }
    }
    // Deny wins over an empty allowlist.
    let policy = ProjectPolicy {
        denied_providers: vec!["xai".to_owned()],
        ..default_policy()
    };
    let extension = surface("profile", vec!["provider:xai"]);
    assert!(matches!(
        validate_extension(&extension, &policy),
        Err(ExtensionError::PolicyDenied { .. })
    ));
    // A provider outside a non-empty allowlist is denied.
    let policy = ProjectPolicy {
        allowed_providers: vec!["anthropic".to_owned()],
        ..default_policy()
    };
    let extension = surface("profile", vec!["provider:xai"]);
    assert!(matches!(
        validate_extension(&extension, &policy),
        Err(ExtensionError::PolicyDenied { .. })
    ));
    // The CROC-070 policy has no secret grant; a secret request is
    // unclassified and fails closed.
    let extension = surface("agent", vec!["secret:read"]);
    assert!(matches!(
        validate_extension(&extension, &default_policy()),
        Err(ExtensionError::UnknownPermission { .. })
    ));
    // Any unknown permission fails closed.
    let extension = surface("agent", vec!["everything"]);
    assert!(matches!(
        validate_extension(&extension, &default_policy()),
        Err(ExtensionError::UnknownPermission { .. })
    ));
    // A permission the policy grants passes.
    let extension = surface("agent", vec!["log:metadata"]);
    assert!(validate_extension(&extension, &default_policy()).is_ok());
}

#[test]
fn extension_cannot_expand_tool_access() {
    // A restrictive tool allowlist denies any tool outside it.
    let policy = ProjectPolicy {
        allowed_tools: vec!["cargo".to_owned()],
        ..default_policy()
    };
    let extension = surface("evaluator", vec!["tool:git"]);
    assert!(matches!(
        validate_extension(&extension, &policy),
        Err(ExtensionError::PolicyDenied {
            permission, ..
        }) if permission == "tool:git"
    ));
    // A listed tool passes.
    let extension = surface("evaluator", vec!["tool:cargo"]);
    assert!(validate_extension(&extension, &policy).is_ok());
    // An empty allowlist is unconstrained (CROC-070 semantics), so the
    // default policy cannot be "expanded" by tool requests.
    let extension = surface("evaluator", vec!["tool:git"]);
    assert!(validate_extension(&extension, &default_policy()).is_ok());
    // A bare `tool:` prefix is unclassified and fails closed.
    let extension = surface("evaluator", vec!["tool:"]);
    assert!(matches!(
        validate_extension(&extension, &default_policy()),
        Err(ExtensionError::UnknownPermission { .. })
    ));
}

#[test]
fn compatibility_test_names_are_valid_rust_identifiers() {
    for name in &default_manifest().compatibility_tests {
        assert!(
            is_valid_rust_identifier(name),
            "manifest lists {name:?}, which is not a valid Rust identifier"
        );
    }
    for valid in [
        "compat_upstream_agents_validate",
        "_private_test",
        "test1",
    ] {
        assert!(is_valid_rust_identifier(valid), "{valid:?}");
    }
    for invalid in ["", "1bad", "with space", "compat-tests", "fn", "loop", "Self", "type"] {
        assert!(!is_valid_rust_identifier(invalid), "{invalid:?}");
    }
}

#[test]
fn extension_surface_json_round_trip() {
    let surface = default_manifest().surfaces[0].clone();
    let json = serde_json::to_string(&surface).unwrap();
    let restored: ExtensionSurface = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, surface);
    // deny_unknown_fields: a foreign writer cannot silently drop fields.
    let with_unknown = format!("{{\"unknown_field\": 1, {}", &json[1..]);
    assert!(serde_json::from_str::<ExtensionSurface>(&with_unknown).is_err());
}

#[test]
fn manifest_json_round_trip() {
    let manifest = default_manifest();
    let json = serde_json::to_string(&manifest).unwrap();
    let restored: ExtensionManifest = serde_json::from_str(&json).unwrap();
    assert_eq!(restored, manifest);
}

#[test]
fn surface_examples_deserialize_into_real_schemas() {
    let manifest = default_manifest();
    let example = |name: &str| {
        manifest
            .surfaces
            .iter()
            .find(|surface| surface.name == name)
            .unwrap_or_else(|| panic!("missing surface {name}"))
            .example
            .clone()
    };
    // The profile example must match the CROC-016 CapabilityProfile schema
    // exactly (deny_unknown_fields) and pass its own validate().
    let profile: CapabilityProfile = serde_json::from_str(&example("profile")).unwrap();
    profile.validate().unwrap();
    assert_eq!(profile.role.as_str(), "worker");
    // The evaluator example must match the CROC-065 EvaluatorSpec schema.
    let evaluator: EvaluatorSpec = serde_json::from_str(&example("evaluator")).unwrap();
    evaluator.validate().unwrap();
    assert_eq!(evaluator.name, "tests");
    // The prompt-fragment example must match the CROC-017 PromptFragment
    // schema, including canonical placeholders and a non-empty digest.
    let fragment: PromptFragment = serde_json::from_str(&example("prompt-fragment")).unwrap();
    fragment.validate().unwrap();
    assert_eq!(fragment.name, "worker-implementation_brief");
}

#[test]
fn validate_rejects_malformed_surfaces() {
    let policy = default_policy();
    // Surface names: lowercase letters/digits/hyphens, no double or
    // trailing hyphens, must start with a letter.
    for name in ["Agent", "agent--x", "agent-", "1agent", ""] {
        let extension = surface(name, vec!["tool:job_show"]);
        assert!(
            matches!(
                validate_extension(&extension, &policy),
                Err(ExtensionError::InvalidSurfaceName(_))
            ),
            "expected InvalidSurfaceName for {name:?}"
        );
    }
    // schema_version must be at least 1.
    let mut extension = surface("agent", vec!["tool:job_show"]);
    extension.schema_version = 0;
    assert!(matches!(
        validate_extension(&extension, &policy),
        Err(ExtensionError::InvalidSchemaVersion(0))
    ));
    // The example must be non-empty JSON.
    let mut extension = surface("agent", vec!["tool:job_show"]);
    extension.example = "not json".to_owned();
    assert!(matches!(
        validate_extension(&extension, &policy),
        Err(ExtensionError::InvalidExample { .. })
    ));
    let mut extension = surface("agent", vec!["tool:job_show"]);
    extension.example = "   ".to_owned();
    assert!(matches!(
        validate_extension(&extension, &policy),
        Err(ExtensionError::InvalidExample { .. })
    ));
}

/// An upstream-format agent definition (`.grok/agents/` / `.croc/agents/`
/// markdown): `name`, `description`, `tools`, `model`, plus a tolerated
/// unknown field (`mode`).
const UPSTREAM_AGENT: &str = r#"---
name: evidence-reviewer
description: Reviews job evidence against acceptance criteria
tools: job_show, job_artifacts
model: xai/grok-3
mode: plan
---
Review the evidence in the artifact paths against the acceptance criteria.
"#;

/// An upstream-format skill definition (`SKILL.md`): `name`, `description`,
/// an `allowed-tools` YAML list, plus tolerated unknown fields
/// (`when-to-use`).
const UPSTREAM_SKILL: &str = r#"---
name: ship-report-checklist
description: Check the ship report for completeness
allowed-tools:
  - job_show
when-to-use: ship report
---
Check each section of the report: outcome, behavior changes, verification,
risks, and recommended action.
"#;

#[test]
fn compat_upstream_agents_validate() {
    let definition =
        validate_agent_definition(UPSTREAM_AGENT, &default_policy()).expect("upstream agent");
    assert_eq!(definition.name.as_deref(), Some("evidence-reviewer"));
    assert_eq!(
        definition.description.as_deref(),
        Some("Reviews job evidence against acceptance criteria")
    );
    assert_eq!(
        definition.declared_tools,
        vec!["job_show".to_owned(), "job_artifacts".to_owned()]
    );
    assert_eq!(definition.model.as_deref(), Some("xai/grok-3"));
}

#[test]
fn compat_upstream_skills_validate() {
    let definition =
        validate_skill_definition(UPSTREAM_SKILL, &default_policy()).expect("upstream skill");
    assert_eq!(definition.name.as_deref(), Some("ship-report-checklist"));
    assert_eq!(definition.declared_tools, vec!["job_show".to_owned()]);
    // A skill that declares no tools validates too (upstream skills may
    // omit allowed-tools entirely).
    let bare = "---\nname: readme-tidy\ndescription: Tidy the README\n---\nTidy it.\n";
    let definition = validate_skill_definition(bare, &default_policy()).unwrap();
    assert!(definition.declared_tools.is_empty());
}

#[test]
fn compat_agents_cannot_expand_tools() {
    let policy = ProjectPolicy {
        allowed_tools: vec!["job_show".to_owned()],
        ..default_policy()
    };
    let error = validate_agent_definition(UPSTREAM_AGENT, &policy).unwrap_err();
    assert!(
        matches!(&error, ExtensionError::ToolDenied { tool } if tool == "job_artifacts"),
        "{error}"
    );
}

#[test]
fn compat_skills_cannot_expand_tools() {
    let policy = ProjectPolicy {
        allowed_tools: vec!["job_artifacts".to_owned()],
        ..default_policy()
    };
    let error = validate_skill_definition(UPSTREAM_SKILL, &policy).unwrap_err();
    assert!(
        matches!(&error, ExtensionError::ToolDenied { tool } if tool == "job_show"),
        "{error}"
    );
}

#[test]
fn compat_default_surfaces_validate_under_default_policy() {
    let policy = default_policy();
    for surface in &default_manifest().surfaces {
        validate_extension(surface, &policy)
            .unwrap_or_else(|error| panic!("surface {} failed: {error}", surface.name));
    }
}

#[test]
fn agent_model_provider_respects_policy() {
    // A provider/ -prefixed model outside the provider allowlist is denied.
    let policy = ProjectPolicy {
        allowed_providers: vec!["anthropic".to_owned()],
        ..default_policy()
    };
    let error = validate_agent_definition(UPSTREAM_AGENT, &policy).unwrap_err();
    assert!(
        matches!(&error, ExtensionError::ProviderDenied { provider } if provider == "xai"),
        "{error}"
    );
    // A bare model id has no provider claim and passes.
    let bare_model = "---\nname: helper\ndescription: A helper\nmodel: grok-3\n---\nHelp.\n";
    let definition = validate_agent_definition(bare_model, &policy).unwrap();
    assert_eq!(definition.model.as_deref(), Some("grok-3"));
}

#[test]
fn agent_skill_names_follow_upstream_rules() {
    let policy = default_policy();
    for bad in ["Upper-Case", "under_score", "-leading", "trailing-", "a".repeat(65).as_str()] {
        let markdown = format!("---\nname: {bad}\ndescription: x\n---\nBody.\n");
        let error = validate_skill_definition(&markdown, &policy).unwrap_err();
        assert!(
            matches!(error, ExtensionError::InvalidName { .. }),
            "expected InvalidName for {bad:?}, got {error}"
        );
    }
}

#[test]
fn malformed_frontmatter_fails_closed() {
    let policy = default_policy();
    // No frontmatter at all.
    let error = validate_agent_definition("# just a note\n", &policy).unwrap_err();
    assert!(matches!(
        error,
        ExtensionError::InvalidFrontmatter { detail }
            if detail == "frontmatter must start with a `---` line"
    ));
    // Unclosed frontmatter.
    let error = validate_agent_definition("---\nname: x\n", &policy).unwrap_err();
    assert!(matches!(
        error,
        ExtensionError::InvalidFrontmatter { detail }
            if detail == "unclosed frontmatter: missing closing `---`"
    ));
    // A line that is neither `key: value` nor a list item.
    let error = validate_agent_definition("---\nname x\n---\n", &policy).unwrap_err();
    assert!(matches!(
        error,
        ExtensionError::InvalidFrontmatter { detail }
            if detail == "expected `key: value`, found `name x`"
    ));
    // Duplicate keys are rejected.
    let error = validate_agent_definition(
        "---\nname: a\nname: b\n---\n",
        &policy,
    )
    .unwrap_err();
    assert!(matches!(
        error,
        ExtensionError::InvalidFrontmatter { detail }
            if detail == "duplicate frontmatter key `name`"
    ));
    // A malformed line inside a list is rejected (a list only ends at a
    // blank line, a comment, or a new `key: value` line).
    let error = validate_skill_definition(
        "---\nallowed-tools:\n  - job_show\nnot a key value line\n---\n",
        &policy,
    )
    .unwrap_err();
    assert!(matches!(
        error,
        ExtensionError::InvalidFrontmatter { detail }
            if detail == "expected `key: value`, found `not a key value line`"
    ));
    // A list followed by another key is valid YAML and ends the list.
    let definition = validate_skill_definition(
        "---\nallowed-tools:\n  - job_show\nname: after-list\n---\n",
        &policy,
    )
    .unwrap();
    assert_eq!(definition.name.as_deref(), Some("after-list"));
    assert_eq!(definition.declared_tools, vec!["job_show".to_owned()]);
    // Empty input fails closed.
    let error = validate_agent_definition("", &policy).unwrap_err();
    assert!(matches!(
        error,
        ExtensionError::InvalidFrontmatter { detail }
            if detail == "missing frontmatter: file is empty"
    ));
}

#[test]
fn frontmatter_quotes_and_scalar_tools_are_accepted() {
    let policy = default_policy();
    let markdown = "---\nname: quoted\ndescription: \"A quoted description\"\n\
                    tools: job_show job_artifacts\n---\nBody.\n";
    let definition = validate_agent_definition(markdown, &policy).unwrap();
    assert_eq!(
        definition.description.as_deref(),
        Some("A quoted description")
    );
    assert_eq!(
        definition.declared_tools,
        vec!["job_show".to_owned(), "job_artifacts".to_owned()]
    );
    // Comments and blank lines inside the frontmatter are skipped.
    let markdown = "---\n# a comment\n\nname: tidy\n---\nBody.\n";
    let definition = validate_skill_definition(markdown, &policy).unwrap();
    assert_eq!(definition.name.as_deref(), Some("tidy"));
}

#[test]
fn returned_definitions_are_surfaces_of_the_directory_kind() {
    // The definitions validated here are what a Directory-discovered
    // surface loads: the agent and skill surfaces in the default manifest
    // must claim Directory discovery.
    let manifest = default_manifest();
    for name in ["agent", "skill"] {
        let surface = manifest
            .surfaces
            .iter()
            .find(|surface| surface.name == name)
            .unwrap();
        assert_eq!(surface.discovery, DiscoveryMethod::Directory);
    }
    // Sanity: the traits-based surface claims TraitImpl discovery.
    let hook = manifest
        .surfaces
        .iter()
        .find(|surface| surface.name == "hook")
        .unwrap();
    assert_eq!(hook.discovery, DiscoveryMethod::TraitImpl);
}
