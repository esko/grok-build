//! CROC-042 hierarchical reduction of worker findings.
//!
//! Population workers and evaluators produce findings; before the
//! coordinator sees them, the raw report stream is reduced with bounded
//! fan-in and evidence preservation. This module is the deterministic pure
//! engine for that step: [`reduce_findings`] records every input through the
//! shared CROC-043 [`DedupTracker`] exactly once, drops duplicates, and caps
//! the surviving findings to a bounded output set selected by severity, so
//! the coordinator never receives unbounded raw worker reports.
//!
//! The reduction is *hierarchical*: inputs are consumed in contiguous groups
//! of at most [`ReductionConfig::max_fan_in`], every group's unique
//! survivors are capped to [`ReductionConfig::max_output_findings`] before
//! being merged, and the merged survivors are capped once more at the root.
//! No stage ever holds more than `max_fan_in` raw inputs and no stage ever
//! forwards more than `max_output_findings`.
//!
//! The engine is pure: no I/O, no provider calls, no randomness, no
//! wall-clock input. Identical inputs and configuration always produce
//! identical results and identical [`ReductionResult::evidence_summary`]
//! strings. Reduction never rewrites a finding — a retained finding is a
//! verbatim clone (evidence included), and everything else is dropped and
//! counted, never merged or summarized away.

use super::dedup::{DedupTracker, FindingRelation};
use super::findings::Finding;

/// Length at which evidence is truncated when
/// [`ReductionConfig::preserve_evidence`] is `false`. The production shape
/// always preserves evidence (the field defaults to `true` per spec); this
/// is the documented fallback so the knob stays honest if a future caller
/// needs a smaller bounded set.
pub const EVIDENCE_TRUNCATE_CHARS: usize = 512;

/// Tuning knobs for one reduction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReductionConfig {
    /// Maximum inputs a single reducer stage consumes at once (default 10).
    pub max_fan_in: usize,
    /// Maximum findings after reduction (default 50).
    pub max_output_findings: usize,
    /// Always `true` per spec: retained findings keep their evidence
    /// verbatim. The `false` branch truncates evidence deterministically at
    /// [`EVIDENCE_TRUNCATE_CHARS`].
    pub preserve_evidence: bool,
}

impl Default for ReductionConfig {
    fn default() -> Self {
        Self {
            max_fan_in: 10,
            max_output_findings: 50,
            preserve_evidence: true,
        }
    }
}

/// Dedup accounting for one reduction call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DedupStats {
    /// Findings passed into the reduction.
    pub total_input: usize,
    /// Findings the tracker classified as [`FindingRelation::Duplicate`] and
    /// the reduction dropped.
    pub duplicates_removed: usize,
    /// Findings the tracker classified as [`FindingRelation::Contradiction`].
    /// Each conflict is retained as a pair in the tracker for human review;
    /// the count is the "needs review" signal.
    pub contradictions_found: usize,
    /// Post-dedup unique count. Invariant: `total_input ==
    /// duplicates_removed + unique_output` (every non-duplicate — including
    /// contradictions and related findings — is unique material, CROC-043
    /// DEC-7).
    pub unique_output: usize,
}

/// The outcome of one reduction call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReductionResult {
    /// Retained findings: verbatim clones of inputs, capped to
    /// `max_output_findings`, ordered by severity descending within input
    /// order. Empty for empty input.
    pub reduced_findings: Vec<Finding>,
    /// Everything the reduction removed: duplicates plus findings dropped by
    /// the stage and root caps. Invariant: `dropped_count +
    /// reduced_findings.len() == total_input`.
    pub dropped_count: usize,
    /// Deterministic one-line summary of what the reduction did: input and
    /// unique counts, duplicates and contradictions, retained count, cap,
    /// fan-in groups, and the evidence policy applied.
    pub evidence_summary: String,
    /// Per-call dedup accounting.
    pub dedup_stats: DedupStats,
}

/// Reduces `findings` with bounded fan-in and evidence preservation.
///
/// Every finding is recorded through the shared `dedup` tracker exactly
/// once. Duplicates are dropped; every other finding survives the dedup
/// stage (a contradiction is a conflict for human review, not a repeat).
/// Survivors are then capped to `config.max_output_findings`, selected by
/// severity (highest first, input order preserved within equal severity).
///
/// Fan-in is hierarchical: when more than `max_fan_in` findings arrive, they
/// are consumed in contiguous groups of at most `max_fan_in`; each group's
/// survivors are capped to `max_output_findings` before merging, and the
/// merged survivors are capped once more. With `max_fan_in >=
/// findings.len()` the reduction is a single pass and the result is
/// identical to a flat dedup-plus-cap.
///
/// The tracker is shared across calls: a finding this call classifies as a
/// duplicate may duplicate a finding recorded by an earlier call. The
/// per-call stats still account for exactly this call's inputs.
pub fn reduce_findings(
    findings: &[Finding],
    config: &ReductionConfig,
    dedup: &mut DedupTracker,
) -> ReductionResult {
    let total_input = findings.len();

    if total_input == 0 {
        return ReductionResult {
            reduced_findings: Vec::new(),
            dropped_count: 0,
            evidence_summary: "no inputs; nothing to reduce".to_string(),
            dedup_stats: DedupStats::default(),
        };
    }

    // 1. Record every input exactly once, in fan-in groups of at most
    //    `max_fan_in`, and collect each group's unique survivors.
    let fan_in = config.max_fan_in.max(1);
    let mut duplicates_removed = 0usize;
    let mut contradictions_found = 0usize;
    let mut survivors: Vec<Finding> = Vec::new();
    let mut stage_drops = 0usize;
    let mut group_count = 0usize;

    for group in findings.chunks(fan_in) {
        group_count += 1;
        let mut stage: Vec<Finding> = Vec::new();
        for finding in group {
            match dedup.record(finding) {
                FindingRelation::Duplicate => duplicates_removed += 1,
                FindingRelation::Contradiction => {
                    contradictions_found += 1;
                    stage.push(finding.clone());
                }
                FindingRelation::Related | FindingRelation::Distinct => {
                    stage.push(finding.clone());
                }
            }
        }
        // 2. Bounded stage output: each fan-in group forwards at most
        //    `max_output_findings` survivors to the merge.
        stage_drops += cap_by_severity(&mut stage, config.max_output_findings);
        survivors.extend(stage);
    }

    let unique_output = total_input - duplicates_removed;

    // 3. Root cap: the coordinator receives at most `max_output_findings`.
    let cap_drops = cap_by_severity(&mut survivors, config.max_output_findings);

    if !config.preserve_evidence {
        for finding in &mut survivors {
            if finding.evidence.len() > EVIDENCE_TRUNCATE_CHARS {
                finding.evidence.truncate(EVIDENCE_TRUNCATE_CHARS);
            }
        }
    }

    let retained = survivors.len();
    let dropped_count = duplicates_removed + stage_drops + cap_drops;

    let evidence_summary = if config.preserve_evidence {
        format!(
            "reduced {total_input} inputs to {unique_output} unique findings ({duplicates_removed} duplicates removed, {contradictions_found} contradictions), retained {retained} after cap {cap} (fan-in {fan_in}, {group_count} group(s)); evidence preserved in every retained finding",
            cap = config.max_output_findings,
        )
    } else {
        format!(
            "reduced {total_input} inputs to {unique_output} unique findings ({duplicates_removed} duplicates removed, {contradictions_found} contradictions), retained {retained} after cap {cap} (fan-in {fan_in}, {group_count} group(s)); evidence truncated to {truncate} chars",
            cap = config.max_output_findings,
            truncate = EVIDENCE_TRUNCATE_CHARS,
        )
    };

    ReductionResult {
        reduced_findings: survivors,
        dropped_count,
        evidence_summary,
        dedup_stats: DedupStats {
            total_input,
            duplicates_removed,
            contradictions_found,
            unique_output,
        },
    }
}

/// Reduces each batch in `batches` through one shared [`DedupTracker`],
/// returning one [`ReductionResult`] per batch in batch order.
///
/// The tracker is shared so a claim repeated in a later batch is a duplicate,
/// not new material: unique material is bounded across the whole report
/// stream, not just within one batch. Each result's stats cover that batch's
/// inputs against the cumulative tracker state. Batches larger than
/// `max_fan_in` are themselves reduced hierarchically.
pub fn reduce_batched(batches: &[Vec<Finding>], config: &ReductionConfig) -> Vec<ReductionResult> {
    let mut dedup = DedupTracker::new();
    batches
        .iter()
        .map(|batch| reduce_findings(batch, config, &mut dedup))
        .collect()
}

/// Orders `findings` by severity descending (highest first; input order
/// preserved within equal severity via the stable sort) and truncates to
/// `max`. Returns the number of findings dropped.
fn cap_by_severity(findings: &mut Vec<Finding>, max: usize) -> usize {
    let before = findings.len();
    if before > max {
        findings.sort_by(|a, b| b.severity.cmp(&a.severity));
        findings.truncate(max);
    }
    before - findings.len()
}
