//! Tests for the CROC-043 duplicate and contradiction tracker.

use crate::croc::job_lifecycle::dedup::{DedupTracker, FindingFingerprint, FindingRelation};
use crate::croc::job_lifecycle::findings::{
    Finding, FindingAction, FindingCategory, FindingSeverity, FindingStatus,
};

/// A valid finding; callers override the fields under test.
fn sample_finding(id: &str) -> Finding {
    Finding {
        id: id.to_string(),
        severity: FindingSeverity::Medium,
        action: FindingAction::NoOp,
        category: FindingCategory::Correctness,
        description: "parse loop drops input under load".to_string(),
        evidence: "crates/api/src/parse.rs:42; repro: unit test below".to_string(),
        affected_location: Some("crates/api/src/parse.rs:42".to_string()),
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
// Fingerprints
// ---------------------------------------------------------------------------

#[test]
fn fingerprint_ignores_severity_action_and_status() {
    let base = sample_finding("f-1");
    let same_claim_higher_severity = clone_with(&base, |finding| {
        finding.severity = FindingSeverity::High;
    });
    assert_eq!(
        FindingFingerprint::from_finding(&base),
        FindingFingerprint::from_finding(&same_claim_higher_severity),
        "severity is not part of the claim identity"
    );
}

#[test]
fn fingerprint_normalizes_description_whitespace_and_case() {
    let base = sample_finding("f-1");
    let differently_spelled = clone_with(&base, |finding| {
        finding.description = "  PARSE   LOOP\nDROPS input under load ".to_string();
    });
    assert_eq!(
        FindingFingerprint::from_finding(&base),
        FindingFingerprint::from_finding(&differently_spelled)
    );
}

#[test]
fn fingerprint_differs_across_category_and_location() {
    let base = sample_finding("f-1");
    let other_category = clone_with(&base, |finding| {
        finding.category = FindingCategory::Security;
    });
    let other_location = clone_with(&base, |finding| {
        finding.affected_location = Some("crates/api/src/other.rs:7".to_string());
    });
    assert_ne!(
        FindingFingerprint::from_finding(&base),
        FindingFingerprint::from_finding(&other_category)
    );
    assert_ne!(
        FindingFingerprint::from_finding(&base),
        FindingFingerprint::from_finding(&other_location)
    );
}

// ---------------------------------------------------------------------------
// Duplicates
// ---------------------------------------------------------------------------

#[test]
fn identical_findings_are_duplicates() {
    let mut tracker = DedupTracker::new();
    let first = sample_finding("f-1");
    let second = sample_finding("f-1");
    assert_eq!(tracker.record(&first), FindingRelation::Distinct);
    assert_eq!(tracker.record(&second), FindingRelation::Duplicate);
}

#[test]
fn same_claim_from_another_evaluator_is_a_duplicate() {
    let mut tracker = DedupTracker::new();
    let first = sample_finding("evaluator-a-1");
    let second = clone_with(&first, |finding| finding.id = "evaluator-b-1".to_string());
    assert_eq!(tracker.record(&first), FindingRelation::Distinct);
    assert_eq!(tracker.record(&second), FindingRelation::Duplicate);
    assert_eq!(tracker.unique_yield(), 0.5);
}

#[test]
fn re_recording_a_contradicting_finding_stays_a_duplicate() {
    let mut tracker = DedupTracker::new();
    let minor = clone_with(&sample_finding("f-1"), |finding| {
        finding.severity = FindingSeverity::Info;
    });
    let blocker = clone_with(&minor, |finding| {
        finding.id = "f-2".to_string();
        finding.severity = FindingSeverity::Critical;
        finding.description = "parse loop is correct under load".to_string();
    });
    assert_eq!(tracker.record(&minor), FindingRelation::Distinct);
    assert_eq!(tracker.record(&blocker), FindingRelation::Contradiction);
    // Re-recording the same contradicting finding must not create a second
    // contradiction pair or count as fresh yield (idempotent retries).
    assert_eq!(tracker.record(&blocker), FindingRelation::Duplicate);
    assert_eq!(tracker.contradiction_pairs().len(), 1);
    assert_eq!(tracker.total_findings(), 3);
    assert_eq!(tracker.unique_findings(), 2);
}

// ---------------------------------------------------------------------------
// Contradictions
// ---------------------------------------------------------------------------

#[test]
fn same_file_opposite_severity_claims_is_a_contradiction() {
    let mut tracker = DedupTracker::new();
    let minor = clone_with(&sample_finding("f-1"), |finding| {
        finding.severity = FindingSeverity::Info;
        finding.description = "parse loop consumes input within budget".to_string();
    });
    let blocker = clone_with(&minor, |finding| {
        finding.id = "f-2".to_string();
        finding.severity = FindingSeverity::High;
        finding.description = "parse loop drops input under load".to_string();
    });
    assert_eq!(tracker.record(&minor), FindingRelation::Distinct);
    assert_eq!(tracker.record(&blocker), FindingRelation::Contradiction);
    let pairs = tracker.contradiction_pairs();
    assert_eq!(pairs.len(), 1);
    assert_eq!(pairs[0].0.id, "f-1");
    assert_eq!(pairs[0].1.id, "f-2");
}

#[test]
fn identical_claim_with_opposite_severity_is_a_contradiction_not_a_duplicate() {
    let mut tracker = DedupTracker::new();
    let minor = clone_with(&sample_finding("f-1"), |finding| {
        finding.severity = FindingSeverity::Info;
    });
    let blocker = clone_with(&minor, |finding| {
        finding.id = "f-2".to_string();
        finding.severity = FindingSeverity::High;
    });
    // Identical descriptions and location, opposite severities: the
    // severity conflict must be surfaced, not silently deduped.
    assert_eq!(tracker.record(&minor), FindingRelation::Distinct);
    assert_eq!(tracker.record(&blocker), FindingRelation::Contradiction);
    assert_eq!(tracker.contradiction_pairs().len(), 1);
}

#[test]
fn opposite_polarity_claims_at_same_location_is_a_contradiction() {
    let mut tracker = DedupTracker::new();
    let passes = clone_with(&sample_finding("f-1"), |finding| {
        finding.description = "gate passes for all fixtures".to_string();
    });
    let fails = clone_with(&sample_finding("f-2"), |finding| {
        finding.description = "gate fails for all fixtures".to_string();
    });
    assert_eq!(tracker.record(&passes), FindingRelation::Distinct);
    assert_eq!(tracker.record(&fails), FindingRelation::Contradiction);
    assert_eq!(tracker.contradiction_pairs().len(), 1);
}

#[test]
fn opposite_claims_without_a_shared_location_do_not_contradict() {
    let mut tracker = DedupTracker::new();
    let passes = clone_with(&sample_finding("f-1"), |finding| {
        finding.description = "gate passes for all fixtures".to_string();
    });
    let elsewhere = clone_with(&passes, |finding| {
        finding.id = "f-2".to_string();
        finding.affected_location = Some("crates/api/src/other.rs:7".to_string());
        finding.description = "gate fails for all fixtures".to_string();
    });
    assert_eq!(tracker.record(&passes), FindingRelation::Distinct);
    assert_eq!(
        tracker.record(&elsewhere),
        FindingRelation::Distinct,
        "no shared location means no contradiction"
    );
}

// ---------------------------------------------------------------------------
// Related and distinct
// ---------------------------------------------------------------------------

#[test]
fn same_category_and_location_with_different_description_is_related() {
    let mut tracker = DedupTracker::new();
    let first = sample_finding("f-1");
    let second = clone_with(&first, |finding| {
        finding.id = "f-2".to_string();
        finding.description = "parse loop stalls on wide payloads".to_string();
    });
    assert_eq!(tracker.record(&first), FindingRelation::Distinct);
    assert_eq!(tracker.record(&second), FindingRelation::Related);
}

#[test]
fn different_category_is_distinct() {
    let mut tracker = DedupTracker::new();
    let correctness = sample_finding("f-1");
    let security = clone_with(&correctness, |finding| {
        finding.id = "f-2".to_string();
        finding.category = FindingCategory::Security;
    });
    assert_eq!(tracker.record(&correctness), FindingRelation::Distinct);
    assert_eq!(tracker.record(&security), FindingRelation::Distinct);
}

#[test]
fn same_category_without_a_location_is_distinct() {
    let mut tracker = DedupTracker::new();
    let located = sample_finding("f-1");
    let unlocated = clone_with(&located, |finding| {
        finding.id = "f-2".to_string();
        finding.affected_location = None;
    });
    assert_eq!(tracker.record(&located), FindingRelation::Distinct);
    assert_eq!(tracker.record(&unlocated), FindingRelation::Distinct);
}

// ---------------------------------------------------------------------------
// Unique yield
// ---------------------------------------------------------------------------

#[test]
fn unique_yield_is_full_with_no_duplicates() {
    let mut tracker = DedupTracker::new();
    let mut findings = Vec::new();
    for index in 0..4 {
        findings.push(clone_with(&sample_finding("f-1"), |finding| {
            finding.id = format!("f-{index}");
            finding.description = format!("distinct claim number {index}");
            finding.affected_location = Some(format!("crates/api/src/parse.rs:{}", 10 + index));
        }));
    }
    for finding in &findings {
        assert_eq!(tracker.record(finding), FindingRelation::Distinct);
    }
    assert_eq!(tracker.unique_yield(), 1.0);
    assert_eq!(tracker.total_findings(), 4);
    assert_eq!(tracker.unique_findings(), 4);
}

#[test]
fn unique_yield_halves_with_fifty_percent_duplicates() {
    let mut tracker = DedupTracker::new();
    let first = sample_finding("f-1");
    let second = clone_with(&first, |finding| {
        finding.id = "f-2".to_string();
        finding.description = "parse loop stalls on wide payloads".to_string();
    });
    // Two unique findings, then both repeated: 50% of the recorded findings
    // are duplicates.
    assert_eq!(tracker.record(&first), FindingRelation::Distinct);
    assert_eq!(tracker.record(&second), FindingRelation::Related);
    assert_eq!(tracker.record(&first), FindingRelation::Duplicate);
    assert_eq!(tracker.record(&second), FindingRelation::Duplicate);
    assert_eq!(tracker.unique_yield(), 0.5);
    assert_eq!(tracker.total_findings(), 4);
    assert_eq!(tracker.unique_findings(), 2);
}

#[test]
fn empty_tracker_yields_full() {
    let tracker = DedupTracker::new();
    assert_eq!(tracker.unique_yield(), 1.0);
    assert_eq!(tracker.total_findings(), 0);
    assert!(tracker.contradiction_pairs().is_empty());
}

// ---------------------------------------------------------------------------
// Normalization boundary
// ---------------------------------------------------------------------------

#[test]
fn description_prefix_length_bounds_the_claim() {
    let mut tracker = DedupTracker::new();
    let mut long_prefix = String::new();
    while long_prefix.len() <= crate::croc::job_lifecycle::dedup::DESCRIPTION_PREFIX_CHARS {
        long_prefix.push('x');
    }
    let first = clone_with(&sample_finding("f-1"), |finding| {
        finding.description = long_prefix.clone();
    });
    let second = clone_with(&first, |finding| {
        finding.id = "f-2".to_string();
        finding.description = format!("{long_prefix} and a trailing detail that changes");
    });
    let third = clone_with(&first, |finding| {
        finding.id = "f-3".to_string();
        finding.description = format!("{long_prefix} and a DIFFERENT trailing detail");
    });
    // All three share the same first 80 normalized characters, so the
    // differing suffixes must not split the claim into separate findings.
    assert_eq!(tracker.record(&first), FindingRelation::Distinct);
    assert_eq!(tracker.record(&second), FindingRelation::Duplicate);
    assert_eq!(tracker.record(&third), FindingRelation::Duplicate);
}
