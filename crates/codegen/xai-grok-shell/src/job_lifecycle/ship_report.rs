//! Ship report: the versioned completion report every completed job owns
//! (CROC-024 seam). This module provides the schema and the markdown
//! renderer; CROC-024 wires it into the final coordinator response and
//! requires completed jobs to always carry a versioned report.

use serde::{Deserialize, Serialize};

/// Schema version stamped on every ship report.
pub const SHIP_REPORT_SCHEMA_VERSION: u32 = 1;

/// Canonical artifact file name for the rendered report.
pub const SHIP_REPORT_ARTIFACT: &str = "ship_report.md";

/// The 7 seam fields of a completion report, per AGENTS.md and CROC-024.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShipReport {
    pub schema_version: u32,
    /// Outcome: what the job accomplished.
    pub outcome: String,
    /// Behavior change: what changed and what did not.
    pub behavior_change: String,
    /// Verification: how the job proved its claims.
    pub verification: String,
    /// Risk: what remains uncertain or risky.
    pub risk: String,
    /// Findings: defects found and repaired.
    pub findings: String,
    /// Unresolved items: what remains open.
    pub unresolved_items: String,
    /// Delivery pointer: where the delivered work lives.
    pub delivery_pointer: String,
}

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("ship report field '{0}' must not be empty")]
    MissingRequiredField(&'static str),
    #[error("unsupported ship report schema version: {found}")]
    UnsupportedSchemaVersion { found: u32 },
    #[error("invalid ship report json: {0}")]
    JsonParse(#[from] serde_json::Error),
}

impl ShipReport {
    /// Validates the schema version and all 7 seam fields.
    pub fn validate(&self) -> Result<(), RenderError> {
        if self.schema_version != SHIP_REPORT_SCHEMA_VERSION {
            return Err(RenderError::UnsupportedSchemaVersion {
                found: self.schema_version,
            });
        }
        for (field, value) in [
            ("outcome", &self.outcome),
            ("behavior_change", &self.behavior_change),
            ("verification", &self.verification),
            ("risk", &self.risk),
            ("findings", &self.findings),
            ("unresolved_items", &self.unresolved_items),
            ("delivery_pointer", &self.delivery_pointer),
        ] {
            if value.trim().is_empty() {
                return Err(RenderError::MissingRequiredField(field));
            }
        }
        Ok(())
    }

    /// Serializes as pretty JSON after validation.
    pub fn to_json(&self) -> Result<String, RenderError> {
        self.validate()?;
        let mut json = serde_json::to_string_pretty(self)?;
        json.push('\n');
        Ok(json)
    }

    /// Parses and validates a ship report from JSON.
    pub fn from_json(text: &str) -> Result<Self, RenderError> {
        let report: ShipReport = serde_json::from_str(text)?;
        report.validate()?;
        Ok(report)
    }

    /// Renders the 7 seam fields as a versioned markdown document
    /// (AGENTS.md completion report shape).
    pub fn render_markdown(&self) -> Result<String, RenderError> {
        self.validate()?;
        Ok(format!(
            "# Ship Report\n\n\
             Report schema version: {}\n\n\
             ## Outcome\n\n{}\n\n\
             ## Behavior Change\n\n{}\n\n\
             ## Verification\n\n{}\n\n\
             ## Risk\n\n{}\n\n\
             ## Findings\n\n{}\n\n\
             ## Unresolved Items\n\n{}\n\n\
             ## Delivery Pointer\n\n{}\n",
            self.schema_version,
            self.outcome,
            self.behavior_change,
            self.verification,
            self.risk,
            self.findings,
            self.unresolved_items,
            self.delivery_pointer,
        ))
    }
}

/// Renders a validated ship report as markdown (CROC-024 seam entry point).
pub fn render_ship_report(report: &ShipReport) -> Result<String, RenderError> {
    report.render_markdown()
}
