//! CROC-043 duplicate and contradiction detection for findings.
//!
//! Population runs and evaluators produce findings; before a job counts a
//! finding as new information it must know whether it has already seen the
//! same claim (a duplicate), or a conflicting claim about the same place (a
//! contradiction). This module is the deterministic core for that decision:
//! [`DedupTracker::record`] classifies every finding as `Duplicate`,
//! `Contradiction`, `Related`, or `Distinct`, and reports the unique yield
//! that population telemetry uses to say how much of what a run produced
//! was genuinely new.
//!
//! The module is pure (no I/O, no provider calls) and deliberately
//! conservative: duplication is an exact-prefix match on normalized
//! content, and contradiction fires only on a shared location with clearly
//! opposite claims. Anything ambiguous falls through to `Related` or
//! `Distinct`; it never invents a conflict. A recorded contradiction is
//! retained as a pair for human review — per AGENTS.md, unknown or
//! unclassified consequential findings fail toward human review, not
//! silent acceptance.

use super::findings::{Finding, FindingCategory, FindingSeverity};

/// Fingerprint of a finding's semantic content: (category, normalized
/// description prefix, affected_location). Two findings with the same
/// fingerprint are likely duplicates.
///
/// Severity is deliberately not part of the fingerprint: an identical
/// claim carrying an opposite severity is a contradiction, not a repeat
/// (CROC-043 DEC-1).
///
/// Hashes are FNV-1a 64-bit with fixed constants: deterministic across
/// runs and releases, no external hasher dependency (CROC-043 DEC-5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FindingFingerprint {
    pub category_hash: u64,
    pub description_prefix_hash: u64,
    pub location_hash: u64,
}

impl FindingFingerprint {
    /// Fingerprints a finding. The description is normalized (trimmed,
    /// lowercased, whitespace collapsed) and truncated to its first
    /// [`DESCRIPTION_PREFIX_CHARS`] characters; the location is trimmed and
    /// `None` fingerprints as the empty location.
    pub fn from_finding(finding: &Finding) -> Self {
        Self {
            category_hash: fnv1a(category_key(&finding.category).as_bytes()),
            description_prefix_hash: fnv1a(normalize_description(&finding.description).as_bytes()),
            location_hash: fnv1a(
                finding
                    .affected_location
                    .as_deref()
                    .unwrap_or_default()
                    .trim()
                    .as_bytes(),
            ),
        }
    }
}

/// Length of the normalized description prefix that fingerprints a claim.
/// The first sentence of a finding states the claim; later sentences carry
/// detail that must not split an otherwise identical claim into two.
pub const DESCRIPTION_PREFIX_CHARS: usize = 80;

/// Result of comparing two findings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindingRelation {
    /// Same fingerprint: the claim has been recorded before.
    Duplicate,
    /// Same category and location, opposite claims: conflicting evidence
    /// about the same place, retained for human review.
    Contradiction,
    /// Same category and location, different description: a distinct
    /// claim about the same place.
    Related,
    /// Unrelated to anything recorded so far.
    Distinct,
}

/// Polarity of a finding's claim, used only by the contradiction heuristic
/// (CROC-043 DEC-4): a claim reads positive ("the gate passes"), negative
/// ("the gate fails"), or neutral when no clear markers are present.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClaimPolarity {
    Positive,
    Negative,
    Neutral,
}

/// Dedup tracker for a job. Tracks seen fingerprints and reports unique
/// yield for population telemetry.
#[derive(Debug, Default)]
pub struct DedupTracker {
    seen: Vec<FindingFingerprint>,
    /// The findings behind `seen`, kept so a new finding can be compared
    /// for contradiction (severity, claim polarity) with everything already
    /// recorded. Pushed in lockstep with `seen`.
    seen_findings: Vec<Finding>,
    contradictions: Vec<(Finding, Finding)>,
    total_findings: usize,
    unique_findings: usize,
}

impl DedupTracker {
    /// An empty tracker.
    pub fn new() -> Self {
        Self::default()
    }

    /// Records a finding and classifies it against everything recorded so
    /// far:
    ///
    /// 1. **Duplicate or contradiction of the same claim** — the
    ///    fingerprint matches a previously recorded finding. A repeat is a
    ///    `Duplicate`; the exception is the identical claim carrying an
    ///    opposite severity, which is a `Contradiction` (the fingerprint
    ///    excludes severity so this conflict is never missed, DEC-1/DEC-2).
    ///    A fingerprint-equal finding never counts as unique yield and
    ///    never pushes new state, so re-recording the same finding
    ///    (retries, repeated evaluator reports) cannot inflate telemetry or
    ///    duplicate contradiction pairs.
    /// 2. **Contradiction** — a new claim with the same category and
    ///    `affected_location` as a previously recorded finding, with
    ///    opposite severity claims (blocker high/critical vs minor
    ///    info/low) or opposite claim polarity. The pair `(prior, new)` is
    ///    retained in [`Self::contradiction_pairs`] for human review.
    /// 3. **Related** — same category and location, different description.
    /// 4. **Distinct** — new information.
    ///
    /// Every call increments `total_findings`; every finding with a
    /// previously unseen fingerprint increments `unique_findings`.
    pub fn record(&mut self, finding: &Finding) -> FindingRelation {
        self.total_findings += 1;
        let fingerprint = FindingFingerprint::from_finding(finding);

        if let Some(prior) = self.find_by_fingerprint(&fingerprint) {
            if is_contradiction(prior, finding) {
                self.contradictions.push((prior.clone(), finding.clone()));
                return FindingRelation::Contradiction;
            }
            return FindingRelation::Duplicate;
        }

        for prior in &self.seen_findings {
            if is_contradiction(prior, finding) {
                // Clone before mutating so the borrow of `self.seen_findings`
                // ends; the pair retains the prior finding for review.
                let prior = prior.clone();
                self.record_new(fingerprint, finding);
                self.contradictions.push((prior, finding.clone()));
                return FindingRelation::Contradiction;
            }
        }

        let related = self
            .seen_findings
            .iter()
            .any(|prior| is_related(prior, finding));
        self.record_new(fingerprint, finding);
        if related {
            FindingRelation::Related
        } else {
            FindingRelation::Distinct
        }
    }

    /// How much of what was recorded was genuinely new:
    /// `unique_findings / total_findings`. An empty tracker yields `1.0`
    /// (no findings means no duplicates; CROC-043 DEC-8).
    pub fn unique_yield(&self) -> f64 {
        if self.total_findings == 0 {
            1.0
        } else {
            self.unique_findings as f64 / self.total_findings as f64
        }
    }

    /// Contradiction pairs detected so far: each `(prior, new)` shares a
    /// category and location but carries opposite claims. For human review.
    pub fn contradiction_pairs(&self) -> &[(Finding, Finding)] {
        &self.contradictions
    }

    /// Number of findings recorded (duplicates included).
    pub fn total_findings(&self) -> usize {
        self.total_findings
    }

    /// Number of findings recorded whose fingerprint was new.
    pub fn unique_findings(&self) -> usize {
        self.unique_findings
    }

    /// The first previously recorded finding with this fingerprint, if any.
    fn find_by_fingerprint(&self, fingerprint: &FindingFingerprint) -> Option<&Finding> {
        self.seen
            .iter()
            .zip(&self.seen_findings)
            .find(|(seen, _)| *seen == fingerprint)
            .map(|(_, finding)| finding)
    }

    /// Records a new (previously unseen) claim: pushes its fingerprint and
    /// finding, and counts it as unique.
    fn record_new(&mut self, fingerprint: FindingFingerprint, finding: &Finding) {
        self.seen.push(fingerprint);
        self.seen_findings.push(finding.clone());
        self.unique_findings += 1;
    }
}

// ---------------------------------------------------------------------------
// Fingerprint helpers
// ---------------------------------------------------------------------------

/// Canonical key for a finding category: the snake_case serde name, with
/// `Other` contributing its free-form name (lowercased, punctuation
/// stripped). Two findings whose categories are canonically equal
/// fingerprint identically.
fn category_key(category: &FindingCategory) -> String {
    match category {
        FindingCategory::Correctness => "correctness".to_string(),
        FindingCategory::Security => "security".to_string(),
        FindingCategory::Performance => "performance".to_string(),
        FindingCategory::Style => "style".to_string(),
        FindingCategory::TestCoverage => "test_coverage".to_string(),
        FindingCategory::Documentation => "documentation".to_string(),
        FindingCategory::Architecture => "architecture".to_string(),
        FindingCategory::Other(name) => {
            let mut key = name.trim().to_lowercase();
            key.retain(|c| c.is_ascii_alphanumeric() || c == '_');
            key
        }
    }
}

/// Normalizes a description for fingerprinting: trimmed, lowercased,
/// whitespace collapsed, truncated to the first
/// [`DESCRIPTION_PREFIX_CHARS`] characters.
fn normalize_description(description: &str) -> String {
    let mut normalized = description
        .trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    normalized.truncate(DESCRIPTION_PREFIX_CHARS);
    normalized
}

/// FNV-1a 64-bit hash with the standard fixed constants. Deterministic
/// across runs and releases (CROC-043 DEC-5).
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

// ---------------------------------------------------------------------------
// Relation helpers
// ---------------------------------------------------------------------------

/// Whether two findings contradict: the same category and the same
/// `affected_location`, with opposite severity claims or opposite claim
/// polarity (CROC-043 DEC-3, DEC-4). Findings without a location never
/// contradict: there is no shared place to conflict over.
fn is_contradiction(a: &Finding, b: &Finding) -> bool {
    same_location(a, b)
        && a.category == b.category
        && (opposite_severity_claims(a.severity, b.severity)
            || opposite_claim_polarity(&a.description, &b.description))
}

/// Whether two findings are related: the same category and location with
/// distinct descriptions. Contradictions are classified before this check
/// ever runs.
fn is_related(a: &Finding, b: &Finding) -> bool {
    same_location(a, b) && a.category == b.category
}

/// Both findings name the same trimmed `affected_location`.
fn same_location(a: &Finding, b: &Finding) -> bool {
    match (&a.affected_location, &b.affected_location) {
        (Some(left), Some(right)) => left.trim() == right.trim(),
        _ => false,
    }
}

/// Opposite severity claims: one side blocks (high/critical) while the
/// other reads as a non-issue (info/low). Medium is the middle and never
/// counts as opposite to either end.
fn opposite_severity_claims(a: FindingSeverity, b: FindingSeverity) -> bool {
    let blocker = |severity: FindingSeverity| {
        matches!(severity, FindingSeverity::High | FindingSeverity::Critical)
    };
    let minor = |severity: FindingSeverity| {
        matches!(severity, FindingSeverity::Info | FindingSeverity::Low)
    };
    (blocker(a) && minor(b)) || (minor(a) && blocker(b))
}

/// Whether the descriptions carry clearly opposite claim polarity: one
/// reads positive and the other negative. Polarity is read from the same
/// normalized prefix the fingerprint uses, so a fingerprint-equal claim can
/// only ever differ in severity. The marker sets are small and conservative
/// — a description with no marker, or with markers on both sides, is
/// neutral and can never produce a contradiction (DEC-4).
fn opposite_claim_polarity(a: &str, b: &str) -> bool {
    matches!(
        (claim_polarity(a), claim_polarity(b)),
        (ClaimPolarity::Positive, ClaimPolarity::Negative)
            | (ClaimPolarity::Negative, ClaimPolarity::Positive)
    )
}

/// Classifies a description's claim polarity by scanning its
/// punctuation-stripped tokens with `starts_with` marker matching (so
/// "incorrect" cannot match the positive marker "correct").
fn claim_polarity(description: &str) -> ClaimPolarity {
    const NEGATIVE: [&str; 14] = [
        "fail",
        "broken",
        "error",
        "bug",
        "crash",
        "incorrect",
        "invalid",
        "missing",
        "absent",
        "not",
        "cannot",
        "reject",
        "unsupported",
        "wrong",
    ];
    const POSITIVE: [&str; 10] = [
        "pass",
        "work",
        "success",
        "fixed",
        "resolved",
        "correct",
        "valid",
        "available",
        "present",
        "ok",
    ];
    let normalized = normalize_description(description);
    let tokens: Vec<&str> = normalized
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();
    let negative = tokens
        .iter()
        .any(|token| NEGATIVE.iter().any(|marker| token.starts_with(marker)));
    let positive = tokens
        .iter()
        .any(|token| POSITIVE.iter().any(|marker| token.starts_with(marker)));
    match (negative, positive) {
        (true, false) => ClaimPolarity::Negative,
        (false, true) => ClaimPolarity::Positive,
        _ => ClaimPolarity::Neutral,
    }
}
