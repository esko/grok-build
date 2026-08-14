//! CROC-036 approval policy: maps risk, findings, and gate outcomes to
//! auto-complete or require-user-decision. High-risk ambiguity cannot
//! silently complete.
//!
//! The policy is a pure decision engine: it inspects the project risk
//! level, the durable gate results, and the job's findings, and returns
//! whether the job may auto-complete or must wait for an explicit human
//! approval (an `approval.json` artifact, [`super::artifacts::Approval`]).
//! It performs no I/O and knows nothing about the job store;
//! [`super::service::JobLifecycleService::complete`] resolves the inputs
//! and enforces the decision.
//!
//! Under the default policy every consequential input requires approval —
//! high project risk, blocker findings (severity `high`/`critical`),
//! `ask_user` findings, and failed gates — while `auto_fix` findings with
//! no other triggers allow auto-completion (their repair is bounded by
//! `permitted_repair_scope` and rerun by the later CROC-034/CROC-037 gate
//! engine).

use serde::{Deserialize, Serialize};
use xai_grok_config::croc_project_registry::ProjectRisk;

use super::findings::{Finding, FindingAction, GateOutcome, GateResult};

/// Policy knobs mapping risk, findings, and gate outcomes to approval
/// requirements. Every knob defaults to the fail-safe value: anything
/// ambiguous or consequential requires approval; only `auto_fix` findings
/// with no other trigger may complete unattended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ApprovalPolicy {
    /// Projects with high risk always require approval for any delivery.
    pub high_risk_requires_approval: bool,
    /// Findings with severity Critical or High require approval.
    pub blocker_requires_approval: bool,
    /// ask_user findings always require approval.
    pub ask_user_requires_approval: bool,
    /// GateOutcome::Fail always requires approval.
    pub gate_fail_requires_approval: bool,
    /// If true, auto-fix findings with no blockers allow auto-completion.
    pub auto_fix_allows_completion: bool,
}

impl Default for ApprovalPolicy {
    fn default() -> Self {
        Self {
            high_risk_requires_approval: true,
            blocker_requires_approval: true,
            ask_user_requires_approval: true,
            gate_fail_requires_approval: true,
            auto_fix_allows_completion: true,
        }
    }
}

/// The policy's decision for one job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalDecision {
    /// Can auto-complete without human review.
    AutoComplete,
    /// Requires an explicit Approval artifact before completing.
    RequiresApproval { reasons: Vec<String> },
}

/// Evaluates whether a job may auto-complete under `policy`.
///
/// The decision is a pure function of the inputs, evaluated in a fixed
/// order (project risk, then each gate result, then the job's findings)
/// so identical inputs always produce identical output:
/// - high project risk requires approval;
/// - each `GateOutcome::Fail` requires approval, naming the gate;
/// - every finding with action `ask_user` requires approval;
/// - every blocker finding (severity `high` or `critical`) requires
///   approval;
/// - `auto_fix` findings require approval only when the policy forbids
///   auto-fix completion.
///
/// A finding may contribute several reasons (e.g. a high-severity
/// `ask_user` finding); reasons are deduplicated while preserving order.
/// `RequiresApproval` always carries at least one reason; when no input
/// triggers a rule the decision is `AutoComplete`.
pub fn evaluate(
    policy: &ApprovalPolicy,
    project_risk: ProjectRisk,
    gate_results: &[GateResult],
    findings: &[Finding],
) -> ApprovalDecision {
    let mut reasons: Vec<String> = Vec::new();
    if policy.high_risk_requires_approval && project_risk == ProjectRisk::High {
        push_unique(&mut reasons, "project risk is high".to_string());
    }
    for gate in gate_results {
        if policy.gate_fail_requires_approval
            && let GateOutcome::Fail(fail_reason) = &gate.outcome
        {
            push_unique(
                &mut reasons,
                format!("gate '{}' failed: {fail_reason}", gate.gate_name),
            );
        }
        for finding in &gate.findings {
            push_finding_reason(policy, finding, &mut reasons);
        }
    }
    for finding in findings {
        push_finding_reason(policy, finding, &mut reasons);
    }
    if reasons.is_empty() {
        ApprovalDecision::AutoComplete
    } else {
        ApprovalDecision::RequiresApproval { reasons }
    }
}

/// Appends every reason a finding contributes, deduplicated.
fn push_finding_reason(policy: &ApprovalPolicy, finding: &Finding, reasons: &mut Vec<String>) {
    if policy.ask_user_requires_approval && finding.action == FindingAction::AskUser {
        push_unique(
            reasons,
            format!("finding '{}' has action ask_user", finding.id),
        );
    }
    if policy.blocker_requires_approval && finding.is_blocker() {
        push_unique(
            reasons,
            format!(
                "finding '{}' has blocker severity {:?}",
                finding.id, finding.severity
            ),
        );
    }
    if !policy.auto_fix_allows_completion && finding.action == FindingAction::AutoFix {
        push_unique(
            reasons,
            format!(
                "finding '{}' is auto-fix and policy requires approval",
                finding.id
            ),
        );
    }
}

fn push_unique(reasons: &mut Vec<String>, reason: String) {
    if !reasons.contains(&reason) {
        reasons.push(reason);
    }
}
