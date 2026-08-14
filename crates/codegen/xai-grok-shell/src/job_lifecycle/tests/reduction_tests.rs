//! Tests for the CROC-042 hierarchical reduction engine.

use crate::croc::job_lifecycle::dedup::DedupTracker;
use crate::croc::job_lifecycle::findings::{
    Finding, FindingAction, FindingCategory, FindingSeverity, FindingStatus,
};
use crate::croc::job_lifecycle::reduction::{
    reduce_batched, reduce_findings, DedupStats, ReductionConfig, ReductionResult,
    EVIDENCE_TRUNCATE_CHARS,
};

/// A valid finding; callers override the fields under test. The description
/// and location embed `id` so two different ids never fingerprint alike.
fn sample_finding(id: &str) -> Finding {
    Finding {
        id: id.to_string(),
        severity: FindingSeverity::Medium,
        action: FindingAction::NoOp,
        category: FindingCategory::Correctness,
        description: format!("finding {id}: parse loop drops input under load"),
        evidence: format!("crates/api/src/parse.rs:42; evidence for {id}"),
        affected_location: Some(format!("crates/api/src/parse.rs:42-{id}")),
        violated_criterion: None,
        permitted_repair_scope: vec![],
        status: FindingStatus::Open,
    }
}

fn clone_with(finding: &Finding, mutate: impl FnOnce(&mut Finding)) -> Finding {
    let mut cloned = finding.clone();
    mutate(&mut cloned);
    cloned
}

// ---------------------------------------------------------------------------
// Within limits
// ---------------------------------------------------------------------------

#[test]
fn within_limits_preserves_all_findings() {
    let input: Vec<Finding> = (0..5).map(|i| sample_finding(&format!("f-{i}"))).collect();
    let mut dedup = DedupTracker::new();
    let result = reduce_findings(&input, &ReductionConfig::default(), &mut dedup);

    assert_eq!(
        result.reduced_findings, input,
        "a batch within the caps is preserved verbatim"
    );
    assert_eq!(result.dropped_count, 0);
    assert_eq!(
        result.dedup_stats,
        DedupStats {
            total_input: 5,
            duplicates_removed: 0,
            contradictions_found: 0,
            unique_output: 5,
        }
    );
    assert!(
        result.evidence_summary.contains("retained 5"),
        "{}",
        result.evidence_summary
    );
}

// ---------------------------------------------------------------------------
// Output cap
// ---------------------------------------------------------------------------

#[test]
fn batch_over_cap_keeps_top_by_severity() {
    let mut input: Vec<Finding> = Vec::new();
    for i in 0..10 {
        input.push(clone_with(&sample_finding(&format!("crit-{i}")), |f| {
            f.severity = FindingSeverity::Critical;
        }));
    }
    for i in 0..20 {
        input.push(clone_with(&sample_finding(&format!("high-{i}")), |f| {
            f.severity = FindingSeverity::High;
        }));
    }
    for i in 0..30 {
        input.push(clone_with(&sample_finding(&format!("med-{i}")), |f| {
            f.severity = FindingSeverity::Medium;
        }));
    }

    let config = ReductionConfig {
        max_fan_in: 10,
        max_output_findings: 50,
        preserve_evidence: true,
    };
    let mut dedup = DedupTracker::new();
    let result = reduce_findings(&input, &config, &mut dedup);

    // The retained set is the top 50 by severity: all Critical and High,
    // then the first 20 Medium in input order (stable within severity).
    let mut expected: Vec<Finding> = Vec::new();
    expected.extend(input.iter().take(10).cloned());
    expected.extend(input.iter().skip(10).take(20).cloned());
    expected.extend(input.iter().skip(30).take(20).cloned());
    assert_eq!(result.reduced_findings, expected);
    assert_eq!(result.dropped_count, 10);
    assert_eq!(
        result.reduced_findings.len() + result.dropped_count,
        input.len()
    );
    assert_eq!(
        result.dedup_stats,
        DedupStats {
            total_input: 60,
            duplicates_removed: 0,
            contradictions_found: 0,
            unique_output: 60,
        }
    );
}

// ---------------------------------------------------------------------------
// Deduplication
// ---------------------------------------------------------------------------

#[test]
fn duplicates_deduplicated_within_batch() {
    let original = sample_finding("f-1");
    let input = vec![original.clone(), original.clone(), original.clone()];

    let mut dedup = DedupTracker::new();
    let result = reduce_findings(&input, &ReductionConfig::default(), &mut dedup);

    assert_eq!(result.reduced_findings, vec![original]);
    assert_eq!(result.dropped_count, 2);
    assert_eq!(
        result.dedup_stats,
        DedupStats {
            total_input: 3,
            duplicates_removed: 2,
            contradictions_found: 0,
            unique_output: 1,
        }
    );
}

// ---------------------------------------------------------------------------
// Fan-in
// ---------------------------------------------------------------------------

#[test]
fn fan_in_respects_max_fan_in() {
    let input: Vec<Finding> = (0..25).map(|i| sample_finding(&format!("f-{i}"))).collect();

    let hierarchical = ReductionConfig {
        max_fan_in: 10,
        max_output_findings: 50,
        preserve_evidence: true,
    };
    let single_pass = ReductionConfig {
        max_fan_in: 100,
        max_output_findings: 50,
        preserve_evidence: true,
    };
    let mut dedup_a = DedupTracker::new();
    let mut dedup_b = DedupTracker::new();
    let a = reduce_findings(&input, &hierarchical, &mut dedup_a);
    let b = reduce_findings(&input, &single_pass, &mut dedup_b);

    // 25 inputs with fan-in 10 form 3 groups (10/10/5); the summary names
    // the grouping so the fan-in structure is observable.
    assert!(
        a.evidence_summary.contains("fan-in 10, 3 group(s)"),
        "summary: {}",
        a.evidence_summary
    );
    assert!(
        b.evidence_summary.contains("fan-in 100, 1 group(s)"),
        "summary: {}",
        b.evidence_summary
    );

    // A hierarchy over distinct findings within the cap is equivalent to a
    // single pass: same retained set, same stats, no drops.
    assert_eq!(a.reduced_findings, b.reduced_findings);
    assert_eq!(a.dedup_stats, b.dedup_stats);
    assert_eq!(a.dropped_count, 0);
    assert_eq!(a.dropped_count + a.reduced_findings.len(), input.len());
}

#[test]
fn fan_in_stage_caps_bind_with_small_max_output() {
    // 9 findings, fan-in 3: three groups of 3. With max_output 2 every
    // stage forwards only its top 2 and the root forwards the global top 2.
    let mut input: Vec<Finding> = Vec::new();
    for i in 0..9 {
        let mut finding = sample_finding(&format!("f-{i}"));
        if i == 0 || i == 8 {
            finding.severity = FindingSeverity::Critical;
        } else {
            finding.severity = FindingSeverity::Low;
        }
        input.push(finding);
    }
    let config = ReductionConfig {
        max_fan_in: 3,
        max_output_findings: 2,
        preserve_evidence: true,
    };

    let mut dedup = DedupTracker::new();
    let result = reduce_findings(&input, &config, &mut dedup);

    let mut expected = input.clone();
    expected.sort_by(|a, b| b.severity.cmp(&a.severity));
    expected.truncate(2);
    assert_eq!(result.reduced_findings, expected);
    assert_eq!(result.reduced_findings.len(), 2);
    assert_eq!(result.dropped_count, 7);
    assert_eq!(
        result.dropped_count + result.reduced_findings.len(),
        input.len()
    );
    assert_eq!(
        result.dedup_stats,
        DedupStats {
            total_input: 9,
            duplicates_removed: 0,
            contradictions_found: 0,
            unique_output: 9,
        }
    );
}

// ---------------------------------------------------------------------------
// Evidence preservation
// ---------------------------------------------------------------------------

#[test]
fn evidence_preserved_in_reduction() {
    let input: Vec<Finding> = (0..3)
        .map(|i| {
            let mut finding = sample_finding(&format!("f-{i}"));
            finding.evidence = format!("{}{i}", "x".repeat(1000));
            finding
        })
        .collect();

    let mut dedup = DedupTracker::new();
    let result = reduce_findings(&input, &ReductionConfig::default(), &mut dedup);

    assert_eq!(
        result.reduced_findings, input,
        "retained findings are verbatim clones including their evidence"
    );
    assert!(result.evidence_summary.contains("evidence preserved"));
}

#[test]
fn evidence_truncated_when_preservation_disabled() {
    let input: Vec<Finding> = (0..3)
        .map(|i| {
            let mut finding = sample_finding(&format!("f-{i}"));
            finding.evidence = format!("{}{i}", "y".repeat(2000));
            finding
        })
        .collect();
    let config = ReductionConfig {
        max_fan_in: 10,
        max_output_findings: 50,
        preserve_evidence: false,
    };

    let mut dedup = DedupTracker::new();
    let result = reduce_findings(&input, &config, &mut dedup);

    assert_eq!(result.reduced_findings.len(), 3);
    for finding in &result.reduced_findings {
        assert_eq!(finding.evidence.len(), EVIDENCE_TRUNCATE_CHARS);
        assert!(finding.evidence.starts_with("yyyy"));
    }
    assert!(result
        .evidence_summary
        .contains("evidence truncated to 512 chars"));
}

// ---------------------------------------------------------------------------
// Empty input
// ---------------------------------------------------------------------------

#[test]
fn empty_input_yields_empty_output() {
    let mut dedup = DedupTracker::new();
    let result = reduce_findings(&[], &ReductionConfig::default(), &mut dedup);

    assert!(result.reduced_findings.is_empty());
    assert_eq!(result.dropped_count, 0);
    assert_eq!(result.dedup_stats, DedupStats::default());
    assert!(result.evidence_summary.contains("no inputs"));

    // An empty batch list produces no results at all.
    assert!(reduce_batched(&[], &ReductionConfig::default()).is_empty());
}

// ---------------------------------------------------------------------------
// Batched reduction
// ---------------------------------------------------------------------------

#[test]
fn batched_reduction_produces_per_batch_results() {
    let a = sample_finding("f-a");
    let b = clone_with(&sample_finding("f-b"), |f| {
        f.severity = FindingSeverity::High;
    });
    let c = sample_finding("f-c");
    let batches = vec![vec![a.clone(), b.clone()], vec![a.clone(), c.clone()]];

    let results = reduce_batched(&batches, &ReductionConfig::default());

    assert_eq!(results.len(), 2, "one result per batch, in batch order");
    assert_eq!(results[0].reduced_findings, vec![a.clone(), b.clone()]);
    assert_eq!(
        results[0].dedup_stats,
        DedupStats {
            total_input: 2,
            duplicates_removed: 0,
            contradictions_found: 0,
            unique_output: 2,
        }
    );
    assert_eq!(results[0].dropped_count, 0);

    // `a` repeats batch 1's claim: the shared tracker classifies it as a
    // duplicate in batch 2, so only `c` is new material.
    assert_eq!(results[1].reduced_findings, vec![c]);
    assert_eq!(
        results[1].dedup_stats,
        DedupStats {
            total_input: 2,
            duplicates_removed: 1,
            contradictions_found: 0,
            unique_output: 1,
        }
    );
    assert_eq!(results[1].dropped_count, 1);
}

// ---------------------------------------------------------------------------
// Contradictions
// ---------------------------------------------------------------------------

#[test]
fn contradictions_counted_and_retained() {
    let blocker = clone_with(&sample_finding("f-1"), |f| {
        f.severity = FindingSeverity::Critical;
        f.description = "gate fails: build is broken".to_string();
    });
    let minor = clone_with(&sample_finding("f-1"), |f| {
        f.severity = FindingSeverity::Low;
        f.description = "gate fails: build is broken".to_string();
    });
    // Same category, same location, same claim, opposite severity: the
    // tracker classifies the second as a Contradiction, never a Duplicate.
    let input = vec![blocker.clone(), minor.clone()];

    let mut dedup = DedupTracker::new();
    let result: ReductionResult = reduce_findings(&input, &ReductionConfig::default(), &mut dedup);

    assert_eq!(result.dedup_stats.contradictions_found, 1);
    assert_eq!(result.dedup_stats.duplicates_removed, 0);
    assert_eq!(result.dedup_stats.unique_output, 2);
    assert_eq!(
        result.reduced_findings, input,
        "a conflict is new material for the reduction, not a repeat"
    );
    assert_eq!(result.dropped_count, 0);
    assert_eq!(
        dedup.contradiction_pairs().len(),
        1,
        "the conflicting pair is retained for human review"
    );
    assert!(result.evidence_summary.contains("1 contradictions"));
}
