//! CROC-016 capability profiles: resolve coordinator, planner, worker,
//! reviewer, and verifier profiles.
//!
//! Every role gets one profile binding a resolved model identity (provider,
//! model id, token/vision/tool capabilities) to an allowed toolset and
//! dispatch constraints (max concurrency, priority). Profiles are
//! configurable and persisted with the resolved model identity: every type
//! round-trips through serde with `deny_unknown_fields` (forward-reader
//! rule: a foreign writer cannot silently drop fields), and `validate()`
//! must pass before a profile is used or persisted.
//!
//! `resolve` is the only lookup and fails closed: a role absent from the
//! registry is `None`, never a synthetic default. This slice is the
//! resolved-profile surface; dispatch enforcement is owned by later issues
//! (CROC-070 routing/policy, CROC-075 provider capability matrix).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// A role that a model can be assigned to. The canonical role vocabulary:
/// `as_str()` and `FromStr` let the CROC-030 `suggested_roles` strings and
/// future profile configuration bind to these variants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapabilityRole {
    Coordinator,
    Planner,
    Worker,
    Reviewer,
    Verifier,
}

impl CapabilityRole {
    /// All roles in canonical order (default registry order).
    pub const ALL: [CapabilityRole; 5] = [
        CapabilityRole::Coordinator,
        CapabilityRole::Planner,
        CapabilityRole::Worker,
        CapabilityRole::Reviewer,
        CapabilityRole::Verifier,
    ];

    /// Stable snake_case name (e.g. `"coordinator"`, `"worker"`).
    pub fn as_str(&self) -> &'static str {
        match self {
            CapabilityRole::Coordinator => "coordinator",
            CapabilityRole::Planner => "planner",
            CapabilityRole::Worker => "worker",
            CapabilityRole::Reviewer => "reviewer",
            CapabilityRole::Verifier => "verifier",
        }
    }
}

impl fmt::Display for CapabilityRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for CapabilityRole {
    type Err = CapabilityProfileError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "coordinator" => Ok(CapabilityRole::Coordinator),
            "planner" => Ok(CapabilityRole::Planner),
            "worker" => Ok(CapabilityRole::Worker),
            "reviewer" => Ok(CapabilityRole::Reviewer),
            "verifier" => Ok(CapabilityRole::Verifier),
            _ => Err(CapabilityProfileError::UnknownRole(value.to_owned())),
        }
    }
}

/// Resolved model identity for a role. This is what routing and policy
/// decisions (CROC-070) will read; it is persisted with the profile so a
/// role can never silently fall back to an unconfigured model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModelIdentity {
    /// Provider namespace, e.g. `"anthropic"`, `"xai"`, `"deepseek"`.
    pub provider: String,
    /// Model id within the provider, e.g. `"claude-sonnet-5"`, `"grok-3"`.
    pub model_id: String,
    /// Hard output token cap for this role's model, when bounded.
    pub max_tokens: Option<u64>,
    /// Whether the model can call tools for this role.
    pub supports_tools: bool,
    /// Whether the model can accept image inputs for this role.
    pub supports_images: bool,
}

impl ModelIdentity {
    /// Fail-closed check before the identity is used or persisted: provider
    /// and model id must be non-empty, and a present token cap must be
    /// greater than zero.
    pub fn validate(&self) -> Result<(), CapabilityProfileError> {
        if self.provider.trim().is_empty() {
            return Err(CapabilityProfileError::EmptyProvider);
        }
        if self.model_id.trim().is_empty() {
            return Err(CapabilityProfileError::EmptyModelId);
        }
        if self.max_tokens == Some(0) {
            return Err(CapabilityProfileError::ZeroMaxTokens);
        }
        Ok(())
    }
}

/// A capability profile binds a role to a model and toolset.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityProfile {
    pub role: CapabilityRole,
    pub model: ModelIdentity,
    /// Allowed tool names for this role (e.g. the CROC-022 `job_*` tools).
    pub tools: Vec<String>,
    /// Max parallel agents for this role; must be at least 1.
    pub max_concurrency: usize,
    /// 0-255, lower = higher priority.
    pub priority: u8,
}

impl CapabilityProfile {
    /// Fail-closed check before the profile is registered or persisted.
    pub fn validate(&self) -> Result<(), CapabilityProfileError> {
        self.model.validate()?;
        if self.max_concurrency == 0 {
            return Err(CapabilityProfileError::ZeroMaxConcurrency);
        }
        for (index, tool) in self.tools.iter().enumerate() {
            if tool.trim().is_empty() {
                return Err(CapabilityProfileError::EmptyToolName { index });
            }
        }
        Ok(())
    }
}

/// The profile registry maps roles to profiles. Storage is a `Vec` in
/// registration order (mirroring the CROC-065 evaluator registry); the
/// registry itself round-trips through serde so a persisted registry loads
/// without a second schema.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilityProfileRegistry {
    profiles: Vec<CapabilityProfile>,
}

impl CapabilityProfileRegistry {
    /// An empty registry; [`CapabilityProfileRegistry::default_profiles`]
    /// provides the built-in profiles.
    pub fn new() -> Self {
        Self {
            profiles: Vec::new(),
        }
    }

    /// Resolves the profile bound to `role`. An unknown role is `None`,
    /// never a synthetic default (fail closed). The first registered
    /// profile for the role wins; callers should register each role at
    /// most once.
    pub fn resolve(&self, role: CapabilityRole) -> Option<&CapabilityProfile> {
        self.profiles.iter().find(|profile| profile.role == role)
    }

    /// Registers one profile (appends; like the evaluator registry,
    /// duplicate registration is preserved, not silently overwritten).
    /// Callers should run [`CapabilityProfile::validate`] first.
    pub fn register(&mut self, profile: CapabilityProfile) {
        self.profiles.push(profile);
    }

    /// Every registered profile, in registration order.
    pub fn list(&self) -> &[CapabilityProfile] {
        &self.profiles
    }

    /// The built-in profiles: one per role, resolving to the default xAI
    /// model identity. Defaults are data, not runtime enforcement — this
    /// slice does not gate dispatch.
    pub fn default_profiles() -> Self {
        let identity = |model_id: &str, max_tokens: Option<u64>, images: bool| ModelIdentity {
            provider: "xai".to_owned(),
            model_id: model_id.to_owned(),
            max_tokens,
            supports_tools: true,
            supports_images: images,
        };
        let mut registry = Self::new();
        for (role, model_id, max_tokens, images, tools, concurrency, priority) in [
            (
                CapabilityRole::Coordinator,
                "grok-3",
                None,
                true,
                vec![
                    "job_start".to_owned(),
                    "job_steer".to_owned(),
                    "job_approve".to_owned(),
                ],
                1,
                0u8,
            ),
            (
                CapabilityRole::Planner,
                "grok-3",
                None,
                true,
                vec!["job_show".to_owned(), "job_artifacts".to_owned()],
                1,
                10u8,
            ),
            (
                CapabilityRole::Worker,
                "grok-3",
                Some(16384),
                false,
                vec![
                    "job_show".to_owned(),
                    "job_artifacts".to_owned(),
                    "job_complete".to_owned(),
                ],
                4,
                20u8,
            ),
            (
                CapabilityRole::Reviewer,
                "grok-3",
                Some(8192),
                true,
                vec!["job_show".to_owned(), "job_artifacts".to_owned()],
                2,
                30u8,
            ),
            (
                CapabilityRole::Verifier,
                "grok-3",
                Some(8192),
                false,
                vec!["job_show".to_owned(), "job_artifacts".to_owned()],
                2,
                40u8,
            ),
        ] {
            let profile = CapabilityProfile {
                role,
                model: identity(model_id, max_tokens, images),
                tools,
                max_concurrency: concurrency,
                priority,
            };
            debug_assert!(profile.validate().is_ok());
            registry.register(profile);
        }
        registry
    }
}

/// Typed errors for capability profile construction, validation, and role
/// parsing. Mirrors the CROC-065 evaluator and CROC-034 findings error
/// conventions.
#[derive(Debug, thiserror::Error)]
pub enum CapabilityProfileError {
    #[error("unknown capability role `{0}`; expected coordinator, planner, worker, reviewer, or verifier")]
    UnknownRole(String),
    #[error("provider must not be empty")]
    EmptyProvider,
    #[error("model_id must not be empty")]
    EmptyModelId,
    #[error("max_tokens must be greater than 0")]
    ZeroMaxTokens,
    #[error("max_concurrency must be greater than 0")]
    ZeroMaxConcurrency,
    #[error("tool name at index {index} is empty")]
    EmptyToolName { index: usize },
}
