//! Tests for CROC-016 capability profiles: default profiles for all five
//! roles, role resolution, serde round trips, unknown-role fail-closed
//! behavior, and model identity validation.
//!
//! Everything is deterministic: no provider calls, no I/O, no config files.

use crate::croc::job_lifecycle::capability_profile::{
    CapabilityProfile, CapabilityProfileError, CapabilityProfileRegistry, CapabilityRole,
    ModelIdentity,
};
use std::str::FromStr;

fn worker_profile() -> CapabilityProfile {
    CapabilityProfile {
        role: CapabilityRole::Worker,
        model: ModelIdentity {
            provider: "xai".to_owned(),
            model_id: "grok-3".to_owned(),
            max_tokens: Some(16384),
            supports_tools: true,
            supports_images: false,
        },
        tools: vec!["job_show".to_owned()],
        max_concurrency: 4,
        priority: 20,
    }
}

#[test]
fn role_as_str_and_from_str_round_trip() {
    for role in CapabilityRole::ALL {
        assert_eq!(CapabilityRole::from_str(role.as_str()).unwrap(), role);
        assert_eq!(role.to_string(), role.as_str());
    }
}

#[test]
fn unknown_role_string_is_rejected() {
    assert!(matches!(
        "supervisor".parse::<CapabilityRole>(),
        Err(CapabilityProfileError::UnknownRole(_))
    ));
}

#[test]
fn default_profiles_cover_all_five_roles() {
    let registry = CapabilityProfileRegistry::default_profiles();
    assert_eq!(registry.list().len(), 5);
    for role in CapabilityRole::ALL {
        let profile = registry.resolve(role).expect("default profile for role");
        assert_eq!(profile.role, role);
        profile.validate().unwrap();
    }
}

#[test]
fn resolve_returns_the_role_bound_profile() {
    let registry = CapabilityProfileRegistry::default_profiles();
    for role in CapabilityRole::ALL {
        let profile = registry.resolve(role).unwrap();
        assert_eq!(profile.role, role);
    }
    // Distinct roles never share a profile object.
    assert_ne!(
        registry.resolve(CapabilityRole::Worker),
        registry.resolve(CapabilityRole::Reviewer)
    );
}

#[test]
fn resolve_unknown_role_returns_none() {
    let registry = CapabilityProfileRegistry::new();
    for role in CapabilityRole::ALL {
        assert!(registry.resolve(role).is_none());
    }
    // A registry with only a subset resolves the missing role to None.
    let mut partial = CapabilityProfileRegistry::new();
    partial.register(worker_profile());
    assert!(partial.resolve(CapabilityRole::Coordinator).is_none());
    assert!(partial.resolve(CapabilityRole::Worker).is_some());
}

#[test]
fn profile_json_round_trip_preserves_every_field() {
    let profile = worker_profile();
    let json = serde_json::to_string(&profile).unwrap();
    let restored: CapabilityProfile = serde_json::from_str(&json).unwrap();
    assert_eq!(profile, restored);

    let registry = CapabilityProfileRegistry::default_profiles();
    let json = serde_json::to_string(&registry).unwrap();
    let restored: CapabilityProfileRegistry = serde_json::from_str(&json).unwrap();
    assert_eq!(registry, restored);
}

#[test]
fn profile_unknown_json_field_is_rejected() {
    let json = r#"{
  "role": "worker",
  "model": {
    "provider": "xai",
    "model_id": "grok-3",
    "supports_tools": true,
    "supports_images": false
  },
  "tools": ["job_show"],
  "max_concurrency": 4,
  "priority": 20,
  "unexpected": true
}"#;
    let error = serde_json::from_str::<CapabilityProfile>(json).unwrap_err();
    assert!(error.to_string().contains("unknown field"));
}

#[test]
fn model_identity_validation_rejects_empty_and_zero_fields() {
    let valid = ModelIdentity {
        provider: "xai".to_owned(),
        model_id: "grok-3".to_owned(),
        max_tokens: Some(16384),
        supports_tools: true,
        supports_images: false,
    };
    valid.validate().unwrap();

    let empty_provider = ModelIdentity {
        provider: "  ".to_owned(),
        ..valid.clone()
    };
    assert!(matches!(
        empty_provider.validate(),
        Err(CapabilityProfileError::EmptyProvider)
    ));

    let empty_model = ModelIdentity {
        model_id: String::new(),
        ..valid.clone()
    };
    assert!(matches!(
        empty_model.validate(),
        Err(CapabilityProfileError::EmptyModelId)
    ));

    let zero_tokens = ModelIdentity {
        max_tokens: Some(0),
        ..valid
    };
    assert!(matches!(
        zero_tokens.validate(),
        Err(CapabilityProfileError::ZeroMaxTokens)
    ));
}

#[test]
fn profile_validation_rejects_zero_concurrency_and_empty_tools() {
    let zero_concurrency = CapabilityProfile {
        max_concurrency: 0,
        ..worker_profile()
    };
    assert!(matches!(
        zero_concurrency.validate(),
        Err(CapabilityProfileError::ZeroMaxConcurrency)
    ));

    let empty_tool = CapabilityProfile {
        tools: vec!["job_show".to_owned(), String::new()],
        ..worker_profile()
    };
    assert!(matches!(
        empty_tool.validate(),
        Err(CapabilityProfileError::EmptyToolName { index: 1 })
    ));
}
