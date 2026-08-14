//! CROC-065 typed evaluator registry.
//!
//! The registry is the coordinator's discovery surface for gates: every
//! evaluator declares which gate it evaluates (`gate_name`), the exact
//! argv to run it (`command`, no implicit shell), and the evaluator
//! version that any produced [`super::findings::GateResult`] must record
//! on its `evaluator_version` field. The gate engine (running evaluators
//! and wiring outcomes into the coordinator) is a later step; this slice
//! is the definitions and the lookup the coordinator will dispatch from.
//!
//! Types match the CROC-034 conventions: `deny_unknown_fields` so a
//! forward or foreign writer cannot silently drop first-class fields, and
//! a `validate()` that must be called before registration or persistence.
//! Command argv semantics mirror
//! [`xai_grok_config::croc_project_registry::CommandArgv`]: exact argv,
//! non-empty, no NUL bytes.

use serde::{Deserialize, Serialize};

/// Version shared by every built-in evaluator. Matches the version
/// vocabulary `GateResult::evaluator_version` documents (CROC-034,
/// e.g. `croc-gate-0.1.0`).
pub const DEFAULT_EVALUATOR_VERSION: &str = "croc-gate-0.1.0";

/// One versioned evaluator definition: what gate it evaluates, how it is
/// invoked, and which version a produced [`super::findings::GateResult`]
/// must record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvaluatorSpec {
    /// Stable evaluator name (e.g. `tests`, `build`, `lint`).
    pub name: String,
    /// Evaluator version; written to the produced `GateResult`'s
    /// `evaluator_version` field (e.g. `croc-gate-0.1.0`).
    pub version: String,
    /// What this evaluator checks, for the coordinator and humans.
    pub description: String,
    /// Which gate this evaluator evaluates. The coordinator dispatches an
    /// evaluation for a gate by running every evaluator registered for it.
    pub gate_name: String,
    /// Exact process argument vector (no implicit shell), matching the
    /// argv semantics of the project registry's [`CommandArgv`].
    pub command: Vec<String>,
}

impl EvaluatorSpec {
    /// Fail-closed check before registration or persistence: every
    /// required field non-empty, and a command with at least one
    /// non-empty program and no NUL bytes (the
    /// [`xai_grok_config::croc_project_registry::CommandArgv`] rules; a
    /// NUL could truncate argv at exec time).
    pub fn validate(&self) -> Result<(), EvaluatorError> {
        if self.name.trim().is_empty() {
            return Err(EvaluatorError::EmptyName);
        }
        if self.version.trim().is_empty() {
            return Err(EvaluatorError::EmptyVersion);
        }
        if self.description.trim().is_empty() {
            return Err(EvaluatorError::EmptyDescription);
        }
        if self.gate_name.trim().is_empty() {
            return Err(EvaluatorError::EmptyGateName);
        }
        if self.command.is_empty()
            || self.command[0].is_empty()
            || self.command.iter().any(|arg| arg.contains('\0'))
        {
            return Err(EvaluatorError::InvalidCommand);
        }
        Ok(())
    }
}

/// Typed registry of evaluators, in registration order. The coordinator
/// discovers which gates exist by listing the registry and dispatches an
/// evaluation for a gate through [`EvaluatorRegistry::find`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EvaluatorRegistry {
    evaluators: Vec<EvaluatorSpec>,
}

impl EvaluatorRegistry {
    /// An empty registry; [`EvaluatorRegistry::default_registry`] provides
    /// the built-in evaluators.
    pub fn new() -> Self {
        Self {
            evaluators: Vec::new(),
        }
    }

    /// Registers one evaluator definition (appends; duplicate
    /// registration is preserved, not silently overwritten). Callers
    /// should run [`EvaluatorSpec::validate`] first; `register` is
    /// append-only by design.
    pub fn register(&mut self, spec: EvaluatorSpec) {
        self.evaluators.push(spec);
    }

    /// Every registered evaluator, in registration order.
    pub fn list(&self) -> &[EvaluatorSpec] {
        &self.evaluators
    }

    /// Every evaluator registered for `gate_name`, in registration order.
    /// An unknown gate is an empty list, not an error: the registry
    /// defines the gate set.
    pub fn find(&self, gate_name: &str) -> Vec<&EvaluatorSpec> {
        self.evaluators
            .iter()
            .filter(|spec| spec.gate_name == gate_name)
            .collect()
    }

    /// The built-in evaluators: `tests`, `build`, and `lint`, all at
    /// [`DEFAULT_EVALUATOR_VERSION`], with deterministic cargo argv
    /// (exact argv, no implicit shell).
    pub fn default_registry() -> Self {
        Self {
            evaluators: vec![
                EvaluatorSpec {
                    name: "tests".to_string(),
                    version: DEFAULT_EVALUATOR_VERSION.to_string(),
                    description: "Runs the repository test suite (cargo test --workspace)"
                        .to_string(),
                    gate_name: "tests".to_string(),
                    command: vec![
                        "cargo".to_string(),
                        "test".to_string(),
                        "--workspace".to_string(),
                    ],
                },
                EvaluatorSpec {
                    name: "build".to_string(),
                    version: DEFAULT_EVALUATOR_VERSION.to_string(),
                    description: "Builds the repository workspace (cargo build --workspace)"
                        .to_string(),
                    gate_name: "build".to_string(),
                    command: vec![
                        "cargo".to_string(),
                        "build".to_string(),
                        "--workspace".to_string(),
                    ],
                },
                EvaluatorSpec {
                    name: "lint".to_string(),
                    version: DEFAULT_EVALUATOR_VERSION.to_string(),
                    description: "Lints the repository workspace with clippy, warnings denied"
                        .to_string(),
                    gate_name: "lint".to_string(),
                    command: vec![
                        "cargo".to_string(),
                        "clippy".to_string(),
                        "--workspace".to_string(),
                        "--".to_string(),
                        "-D".to_string(),
                        "warnings".to_string(),
                    ],
                },
            ],
        }
    }
}

/// Validation failures of an [`EvaluatorSpec`]. Every variant is typed so
/// a coordinator or tool can name the exact defect.
#[derive(Debug, thiserror::Error)]
pub enum EvaluatorError {
    #[error("evaluator name must not be empty")]
    EmptyName,
    #[error("evaluator version must not be empty")]
    EmptyVersion,
    #[error("evaluator description must not be empty")]
    EmptyDescription,
    #[error("evaluator gate_name must not be empty")]
    EmptyGateName,
    #[error(
        "evaluator command must be a non-empty argv with a non-empty program and no NUL bytes"
    )]
    InvalidCommand,
}
