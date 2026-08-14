//! CROC-035 read-only review and repair loop.
//!
//! Separates judging from writing: when a gate evaluation produces
//! `auto_fix` findings, this module orchestrates bounded, observable repair
//! iterations. A separate repair worker (out of scope; a caller-provided
//! closure here) fixes only what the findings' `permitted_repair_scope`
//! allows, the originating gate reruns after each repair, and the loop
//! terminates on a pass (`Fixed`), on escalation (`Escalated` — a human
//! decision is pending), or when the repair budget is exhausted
//! (`Exhausted`).
//!
//! Repair can never bypass the gate: the loop only ever classifies the
//! rerun's own [`GateResult`] (validated with `GateResult::validate`), and
//! out-of-scope changes are rejected with [`RepairError::ScopeViolation`]
//! before the attempt is recorded.
//!
//! The engine here is pure (no I/O, no provider calls), mirroring the
//! CROC-036 approval policy split: [`JobLifecycleService::run_repair_loop`]
//! supplies the I/O (reading/writing the canonical `gate_result.json`,
//! reading `approval.json` for between-attempt approval) and drives the
//! iterations with the caller-provided repair-and-rerun closure.

use serde::{Deserialize, Serialize};
use xai_grok_config::croc_job_store::JobId;

use super::artifacts::{Approval, ArtifactKind, ArtifactStore};
use super::findings::{Finding, FindingAction, GateOutcome, GateResult};
use super::observer::{LifecycleEvent, repair_outcome_name};
use super::service::JobLifecycleService;
use super::types::JobLifecycleError;

/// Policy knobs for the repair loop. Every knob defaults to the fail-safe
/// value: repair is capped and, after the first repair, requires an explicit
/// human approval before continuing (CROC-036: high-risk ambiguity cannot
/// silently complete).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RepairLoopConfig {
    /// Maximum number of repair iterations per loop run. Default 3.
    pub max_attempts: usize,
    /// When true, every attempt after the first requires an
    /// `approval.json` artifact; without one the loop escalates. Default
    /// true.
    pub require_approval_between_attempts: bool,
}

impl Default for RepairLoopConfig {
    fn default() -> Self {
        Self {
            max_attempts: 3,
            require_approval_between_attempts: true,
        }
    }
}

impl RepairLoopConfig {
    /// Fail-closed config check: a zero-attempt loop could never repair.
    pub fn validate(&self) -> Result<(), RepairError> {
        if self.max_attempts == 0 {
            return Err(RepairError::InvalidMaxAttempts {
                max_attempts: self.max_attempts,
            });
        }
        Ok(())
    }
}

/// The outcome of one gate classification inside the loop.
///
/// `Retry` is an attempt-level classification (the rerun produced more
/// auto-fix findings) and is never a terminal loop outcome — a loop whose
/// last attempt retries terminates `Exhausted` when the budget is spent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepairOutcome {
    /// A gate rerun passed (or returned only no-op observations; per the
    /// quality-gates doc a no-op does not block the objective).
    Fixed,
    /// A gate rerun produced more auto-fix findings; the loop continues.
    Retry,
    /// The repair budget (`max_attempts`) was exhausted without a pass.
    Exhausted,
    /// A human decision is pending: an `ask_user` or blocker finding, a
    /// failed gate (infrastructure failures never trigger repair), or a
    /// missing between-attempt approval.
    Escalated,
}

/// One durable-observable repair iteration: which findings it was given,
/// what the worker changed (scope-enforced), and how the gate rerun
/// classified it. The loop returns the full attempt log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepairAttempt {
    /// 1-based attempt number.
    pub attempt: usize,
    /// Canonical gate name from the rerun result.
    pub gate_name: String,
    /// The auto-fix findings this attempt was asked to repair.
    pub findings: Vec<Finding>,
    /// Repo-relative paths the repair worker changed; every path is within
    /// the findings' `permitted_repair_scope` union.
    pub changed_paths: Vec<String>,
    /// How the gate rerun classified this attempt.
    pub outcome: RepairOutcome,
}

/// The result of running the repair loop for one persisted gate result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum RepairLoopResult {
    /// The gate outcome needed no repair (`pass` or `no_op`); no loop was
    /// entered and no repair worker ran.
    NotNeeded,
    /// The outcome requires human review before any repair (`ask_user` or
    /// `fail`); no repair worker ran.
    Escalated { reasons: Vec<String> },
    /// The loop ran one or more repair iterations.
    Repaired {
        outcome: RepairOutcome,
        attempts: Vec<RepairAttempt>,
    },
}

/// Repair failures fail toward review: every variant is typed and carries
/// enough context for a human or the coordinator to decide the next step.
#[derive(Debug, thiserror::Error)]
pub enum RepairError {
    #[error(
        "job {job_id} has no gate_result.json artifact; run a gate before entering the repair loop"
    )]
    NoGateResult { job_id: JobId },
    #[error("an auto-fix gate outcome must carry at least one finding")]
    EmptyAutoFixFindings,
    #[error("max_attempts must be at least 1, got {max_attempts}")]
    InvalidMaxAttempts { max_attempts: usize },
    #[error(
        "changed path '{path}' is outside the permitted repair scope; allowed scope: {allowed:?}"
    )]
    ScopeViolation { path: String, allowed: Vec<String> },
    #[error("auto-fix findings declare no permitted repair scope")]
    MissingRepairScope,
    #[error("repair or gate rerun failed: {0}")]
    RepairRerunFailed(String),
    #[error("gate rerun result is invalid: {0}")]
    GateResultInvalid(String),
}

/// Classifies a gate rerun: pass or no-op → [`RepairOutcome::Fixed`],
/// auto-fix → [`RepairOutcome::Retry`], ask-user or fail → Escalated. The
/// rerun result must already have passed `GateResult::validate`.
pub fn classify_rerun(result: &GateResult) -> RepairOutcome {
    match &result.outcome {
        GateOutcome::Pass | GateOutcome::NoOp(_) => RepairOutcome::Fixed,
        GateOutcome::AutoFix(_) => RepairOutcome::Retry,
        GateOutcome::AskUser(_) | GateOutcome::Fail(_) => RepairOutcome::Escalated,
    }
}

/// Every reason the result's findings give for human review: `ask_user`
/// findings and blocker findings (severity `high`/`critical`), deduplicated
/// in order. The gate's outcome findings and its top-level findings are
/// both considered, so a gate that records auto-fix and ask-user findings
/// together escalates the ask-user ones while its auto-fix ones are
/// repaired.
pub fn escalation_reasons(result: &GateResult) -> Vec<String> {
    let mut reasons = Vec::new();
    let mut consider = |finding: &Finding| {
        if finding.action == FindingAction::AskUser {
            push_unique(
                &mut reasons,
                format!("finding '{}' has action ask_user", finding.id),
            );
        }
        if finding.is_blocker() {
            push_unique(
                &mut reasons,
                format!("finding '{}' has blocker severity {:?}", finding.id, finding.severity),
            );
        }
    };
    for finding in &result.findings {
        consider(finding);
    }
    match &result.outcome {
        GateOutcome::AutoFix(findings)
        | GateOutcome::AskUser(findings)
        | GateOutcome::NoOp(findings) => {
            for finding in findings {
                consider(finding);
            }
        }
        GateOutcome::Fail(reason) => {
            push_unique(
                &mut reasons,
                format!("gate '{}' failed: {reason}", result.gate_name),
            );
        }
        GateOutcome::Pass => {}
    }
    reasons
}

/// Extracts the auto-fix findings a loop iteration must repair. Fail-closed:
/// an `AutoFix` outcome carrying no findings is an error, not a silent no-op
/// loop.
pub fn auto_fix_findings(result: &GateResult) -> Result<Vec<Finding>, RepairError> {
    let GateOutcome::AutoFix(findings) = &result.outcome else {
        return Err(RepairError::EmptyAutoFixFindings);
    };
    if findings.is_empty() {
        return Err(RepairError::EmptyAutoFixFindings);
    }
    Ok(findings.clone())
}

/// Enforces the repair scope: every changed path must lie within at least
/// one of the auto-fix findings' `permitted_repair_scope` entries, via the
/// shared [`check_paths_in_scope`] (one scope implementation for the loop
/// and the CROC-033 executor).
pub fn check_repair_scope(findings: &[Finding], changed_paths: &[String]) -> Result<(), RepairError> {
    let scope: Vec<String> = findings
        .iter()
        .flat_map(|finding| finding.permitted_repair_scope.iter().cloned())
        .collect();
    check_paths_in_scope(&scope, changed_paths)
}

/// Enforces a scope over changed paths: every changed path must lie within
/// at least one scope entry. A scope entry covers the exact path and, as a
/// directory prefix, everything below it (`crates/api` covers
/// `crates/api/src/lib.rs`); `"."` covers the whole repo. Paths are
/// repo-relative, matching the scope convention. Any out-of-scope path is
/// a hard rejection ([`RepairError::ScopeViolation`]), never a silent
/// trim; a scope with no non-empty entries is
/// [`RepairError::MissingRepairScope`].
///
/// `pub(crate)`: shared by the repair loop (over findings' scopes) and the
/// CROC-033 executor (over a caller-provided scope), so the path-in-scope
/// semantics live in exactly one place.
pub(crate) fn check_paths_in_scope(
    scope: &[String],
    changed_paths: &[String],
) -> Result<(), RepairError> {
    let mut scope: Vec<String> = scope
        .iter()
        .map(|entry| entry.trim().to_string())
        .filter(|entry| !entry.is_empty())
        .collect();
    scope.dedup();
    if scope.is_empty() {
        return Err(RepairError::MissingRepairScope);
    }
    for path in changed_paths {
        let path = path.trim();
        if path.is_empty() || !scope.iter().any(|entry| path_in_scope(path, entry)) {
            return Err(RepairError::ScopeViolation {
                path: path.to_string(),
                allowed: scope.clone(),
            });
        }
    }
    Ok(())
}

/// Whether `path` lies within scope entry `entry`.
fn path_in_scope(path: &str, entry: &str) -> bool {
    let path = normalize(path);
    let entry = normalize(entry).trim_end_matches('/');
    if entry == "." {
        return true;
    }
    if path == entry {
        return true;
    }
    path.strip_prefix(entry)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// Strips a leading `./` so `./crates/api` and `crates/api` match the same
/// paths.
fn normalize(entry: &str) -> &str {
    entry.strip_prefix("./").unwrap_or(entry)
}

fn push_unique(reasons: &mut Vec<String>, reason: String) {
    if !reasons.contains(&reason) {
        reasons.push(reason);
    }
}

impl JobLifecycleService {
    /// Runs the repair loop for the job's persisted `gate_result.json`
    /// artifact (CROC-035).
    ///
    /// The initial result decides the entry:
    /// - `pass`/`no_op` → [`RepairLoopResult::NotNeeded`], no repair;
    /// - `ask_user`/`fail` → [`RepairLoopResult::Escalated`], no repair
    ///   (a failed gate never triggers repair — CROC-037 infrastructure
    ///   failures especially);
    /// - `auto_fix` → up to `max_attempts` iterations.
    ///
    /// Each iteration calls `repair_and_rerun` with the auto-fix findings
    /// (the worker applies scope-bounded fixes and reruns the originating
    /// gate), enforces `check_repair_scope` on the returned changed paths
    /// (a violation is a hard rejection before the attempt is recorded),
    /// validates the rerun result, persists it as the canonical
    /// `gate_result.json` (one writer per artifact; a crash mid-loop leaves
    /// the latest evaluation durable), and classifies it. The attempt log
    /// is returned for observability. When `require_approval_between_
    /// attempts` is set, every attempt after the first requires an
    /// `approval.json` artifact; without one the loop escalates.
    pub fn run_repair_loop(
        &self,
        job_id: &JobId,
        config: &RepairLoopConfig,
        mut repair_and_rerun: impl FnMut(&[Finding]) -> Result<(Vec<String>, GateResult), String>,
    ) -> Result<RepairLoopResult, JobLifecycleError> {
        self.require_gate()?;
        self.job_store().load(job_id)?;
        config.validate()?;

        let artifact_store = ArtifactStore::new(self.paths().job_dir(job_id));
        let Some(initial) = artifact_store.read_json::<GateResult>(ArtifactKind::GateResult)?
        else {
            return Err(RepairError::NoGateResult { job_id: *job_id }.into());
        };
        match &initial.outcome {
            GateOutcome::Pass | GateOutcome::NoOp(_) => {
                return Ok(RepairLoopResult::NotNeeded);
            }
            GateOutcome::AskUser(_) | GateOutcome::Fail(_) => {
                log_failure_class(job_id, &initial);
                return Ok(RepairLoopResult::Escalated {
                    reasons: escalation_reasons(&initial),
                });
            }
            GateOutcome::AutoFix(_) => {}
        }

        let mut findings = auto_fix_findings(&initial)?;
        // The initial result may record ask-user/blocker findings next to
        // the auto-fix ones (a valid GateResult allows it): the auto-fix
        // findings are still repaired (bounded by scope) and the pending
        // human decision makes the terminal outcome Escalated.
        let mut reasons = escalation_reasons(&initial);
        let mut attempts: Vec<RepairAttempt> = Vec::new();
        let mut attempt = 0usize;
        loop {
            attempt += 1;
            if config.require_approval_between_attempts && attempt > 1 {
                let approved = artifact_store
                    .read_json::<Approval>(ArtifactKind::Approval)?
                    .is_some();
                if !approved {
                    push_unique(
                        &mut reasons,
                        format!("approval required before repair attempt {attempt}"),
                    );
                    return Ok(RepairLoopResult::Repaired {
                        outcome: RepairOutcome::Escalated,
                        attempts,
                    });
                }
            }

            let (changed_paths, rerun) = repair_and_rerun(&findings)
                .map_err(RepairError::RepairRerunFailed)?;
            // Scope enforcement before anything is recorded: an out-of-scope
            // change is rejected, never silently trimmed.
            check_repair_scope(&findings, &changed_paths)?;
            rerun.validate().map_err(|error| {
                RepairError::GateResultInvalid(error.to_string())
            })?;
            log_failure_class(job_id, &rerun);
            // Durable rerun through the canonical seam (validates, persists,
            // and emits GateEvaluated): the canonical gate result always
            // reflects the latest evaluation.
            self.record_gate_result(job_id, &rerun)?;

            let step = classify_rerun(&rerun);
            attempts.push(RepairAttempt {
                attempt,
                gate_name: rerun.gate_name.clone(),
                findings: findings.clone(),
                changed_paths,
                outcome: step,
            });
            // CROC-025: the attempt is observable on the transient stream.
            self.notify_observers(|| LifecycleEvent::RepairAttempted {
                job_id: *job_id,
                attempt,
                outcome: repair_outcome_name(step).to_string(),
            });
            for reason in escalation_reasons(&rerun) {
                push_unique(&mut reasons, reason);
            }
            if !reasons.is_empty() {
                return Ok(RepairLoopResult::Repaired {
                    outcome: RepairOutcome::Escalated,
                    attempts,
                });
            }
            match step {
                RepairOutcome::Fixed => {
                    return Ok(RepairLoopResult::Repaired {
                        outcome: RepairOutcome::Fixed,
                        attempts,
                    });
                }
                RepairOutcome::Escalated => {
                    return Ok(RepairLoopResult::Repaired {
                        outcome: RepairOutcome::Escalated,
                        attempts,
                    });
                }
                RepairOutcome::Retry => {
                    if attempt >= config.max_attempts {
                        return Ok(RepairLoopResult::Repaired {
                            outcome: RepairOutcome::Exhausted,
                            attempts,
                        });
                    }
                    findings = auto_fix_findings(&rerun)?;
                }
                RepairOutcome::Exhausted => {
                    unreachable!("Exhausted is never an attempt-level classification")
                }
            }
        }
    }
}

/// CROC-037 observability: a failed gate (initial or rerun) is never
/// repaired; a classified infrastructure failure is logged so the operator
/// can see why the loop stopped without dispatching code repair.
fn log_failure_class(job_id: &JobId, result: &GateResult) {
    if result.is_infrastructure_failure() {
        tracing::warn!(
            job_id = %job_id,
            gate = %result.gate_name,
            "gate failure classified as infrastructure failure; no code repair dispatched"
        );
    }
}
