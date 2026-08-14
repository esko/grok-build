//! CROC-017 prompt-fragment and stable-prefix library.
//!
//! A concise, versioned library of role prompt fragments covering the
//! lifecycle phases: grounding, architecture challenge, implementation
//! briefs, evidence review, repair, and synthesis. The coordinator
//! [`FragmentLibrary::compose`]s only the fragments it needs for a role set
//! and phase, and records the composed prompt's library digest and each
//! fragment's tool digest; every fragment is independently removable and
//! [`PromptFragment::validate`] enforces that as an invariant.
//!
//! Fragment content is the role-specific prompt text with `{placeholder}`
//! slots drawn from the canonical vocabulary
//! ([`CANONICAL_PLACEHOLDERS`]). Substitution is the coordinator's job
//! (a later issue owns the composition/recording surface); this library
//! exposes the placeholder names via [`PromptFragment::placeholders`].
//!
//! Digests are SHA-256 hex over deterministic inputs:
//! - `library_digest` covers every fragment's name, version, role, phase,
//!   and content in (name, version) sorted order, so it is independent of
//!   registration order and changes on any version *or* content edit.
//! - `tool_digest_for_role` hashes the role's default CROC-016 capability
//!   profile tool names (sorted), so a fragment's `tool_digest` drifts
//!   visibly when the role's configured toolset changes — the drift signal
//!   a coordinator compares when recording tool digests.

use std::fmt;

use serde::{Deserialize, Serialize};

use super::capability_profile::{CapabilityProfileRegistry, CapabilityRole};

/// When in the job lifecycle a fragment applies. Mirrors the coordinator's
/// phase vocabulary; the phases map onto planner (CROC-032 topology),
/// repair-loop (CROC-035), and gate-review concepts without owning them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FragmentPhase {
    /// Grounding: read the packet, criteria, constraints, and budget first.
    Grounding,
    /// Architecture challenge: attack the plan before work starts.
    ArchitectureChallenge,
    /// Implementation brief: the short role-specific brief to act on.
    ImplementationBrief,
    /// Evidence review: judge evidence and findings against criteria.
    EvidenceReview,
    /// Repair: bounded, scope-constrained repair of gate findings.
    Repair,
    /// Synthesis: compact final report.
    Synthesis,
}

impl FragmentPhase {
    /// All phases in canonical order, for exhaustive iteration in tests.
    pub const ALL: [FragmentPhase; 6] = [
        FragmentPhase::Grounding,
        FragmentPhase::ArchitectureChallenge,
        FragmentPhase::ImplementationBrief,
        FragmentPhase::EvidenceReview,
        FragmentPhase::Repair,
        FragmentPhase::Synthesis,
    ];

    /// Stable snake_case name (e.g. `"architecture_challenge"`).
    pub fn as_str(&self) -> &'static str {
        match self {
            FragmentPhase::Grounding => "grounding",
            FragmentPhase::ArchitectureChallenge => "architecture_challenge",
            FragmentPhase::ImplementationBrief => "implementation_brief",
            FragmentPhase::EvidenceReview => "evidence_review",
            FragmentPhase::Repair => "repair",
            FragmentPhase::Synthesis => "synthesis",
        }
    }
}

impl fmt::Display for FragmentPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The canonical placeholder vocabulary, alphabetically sorted. `validate()`
/// rejects any `{placeholder}` outside this set, so a composed fragment can
/// never silently carry a substitution key the coordinator does not know.
pub const CANONICAL_PLACEHOLDERS: [&str; 14] = [
    "acceptance_criteria",
    "artifact_paths",
    "budget",
    "constraints",
    "evidence",
    "findings",
    "gate_result",
    "objective",
    "previous_attempts",
    "question",
    "repair_scope",
    "report",
    "topology_plan",
    "work_packet",
];

/// One versioned role prompt fragment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PromptFragment {
    /// Stable identifier, `"{role}-{phase}"` for the default library.
    pub name: String,
    /// Schema/edition version of the fragment; bumping it changes the
    /// library digest.
    pub version: u32,
    /// Which role this fragment is for.
    pub role: CapabilityRole,
    /// When in the lifecycle this fragment applies.
    pub phase: FragmentPhase,
    /// The prompt text with `{placeholders}` from the canonical vocabulary.
    pub content: String,
    /// Hash of the tool definitions the role's default profile uses;
    /// recompute [`tool_digest_for_role`] to detect toolset drift.
    pub tool_digest: String,
    /// Every fragment is independently removable (CROC-017 acceptance);
    /// `validate()` rejects `false`.
    pub removable: bool,
}

impl PromptFragment {
    /// Fail-closed check before the fragment is composed or recorded:
    /// non-empty name/content/tool_digest, well-formed `{placeholder}`
    /// syntax, canonical placeholder vocabulary, and `removable == true`
    /// (every fragment is independently removable per acceptance).
    pub fn validate(&self) -> Result<(), FragmentError> {
        if self.name.trim().is_empty() {
            return Err(FragmentError::EmptyName);
        }
        if self.content.trim().is_empty() {
            return Err(FragmentError::EmptyContent);
        }
        if self.tool_digest.is_empty() {
            return Err(FragmentError::EmptyToolDigest);
        }
        if !self.removable {
            return Err(FragmentError::NotRemovable {
                name: self.name.clone(),
            });
        }
        placeholder_names_in(&self.content).map(|_| ())
    }

    /// Deduplicated placeholder names in order of first appearance: the
    /// substitution key set the coordinator must fill before composing.
    pub fn placeholders(&self) -> Result<Vec<&str>, FragmentError> {
        placeholder_names_in(&self.content)
    }
}

/// The versioned fragment library. Fragments are code-defined and
/// validated; the library is immutable once built.
#[derive(Debug, Clone, PartialEq)]
pub struct FragmentLibrary {
    fragments: Vec<PromptFragment>,
}

impl FragmentLibrary {
    /// An empty library; [`FragmentLibrary::default_library`] provides the
    /// built-in fragments.
    pub fn new() -> Self {
        Self {
            fragments: Vec::new(),
        }
    }

    /// The fragments for the requested roles and phase, in library order.
    /// Only the needed fragments: an empty role set composes nothing.
    pub fn compose(&self, roles: &[CapabilityRole], phase: FragmentPhase) -> Vec<&PromptFragment> {
        self.fragments
            .iter()
            .filter(|fragment| fragment.phase == phase && roles.contains(&fragment.role))
            .collect()
    }

    /// SHA-256 over every fragment's name, version, role, phase, and
    /// content, hashed in (name, version) sorted order so registration
    /// order never affects the digest. Changes on any version bump or
    /// content edit; this is the digest the coordinator records with a
    /// composed prompt.
    pub fn library_digest(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        let mut entries: Vec<&PromptFragment> = self.fragments.iter().collect();
        entries.sort_by(|a, b| a.name.cmp(&b.name).then(a.version.cmp(&b.version)));
        for fragment in entries {
            hasher.update(fragment.name.as_bytes());
            hasher.update([0u8]);
            hasher.update(fragment.version.to_le_bytes());
            hasher.update(fragment.role.as_str().as_bytes());
            hasher.update([0u8]);
            hasher.update(fragment.phase.as_str().as_bytes());
            hasher.update([0u8]);
            hasher.update(fragment.content.as_bytes());
            hasher.update([0u8]);
        }
        to_hex(&hasher.finalize())
    }

    /// The built-in library: the full role × phase matrix (5 × 6 = 30
    /// fragments), one concise fragment per role and phase, all at version
    /// 1, all removable, all validated in debug builds.
    pub fn default_library() -> Self {
        let mut library = Self::new();
        let entries: &[(CapabilityRole, FragmentPhase, &str)] = &[
            // Coordinator.
            (
                CapabilityRole::Coordinator,
                FragmentPhase::Grounding,
                "You are the coordinator for {objective}. Ground yourself in {work_packet}: \
                 acceptance criteria {acceptance_criteria}, constraints {constraints}, and \
                 budget {budget} before steering any agent.",
            ),
            (
                CapabilityRole::Coordinator,
                FragmentPhase::ArchitectureChallenge,
                "Challenge the architecture behind {objective}: if {work_packet} cannot meet \
                 {acceptance_criteria} under {constraints}, raise the concern before \
                 implementation starts.",
            ),
            (
                CapabilityRole::Coordinator,
                FragmentPhase::ImplementationBrief,
                "Brief the worker for {objective}: hand over {topology_plan}, the acceptance \
                 criteria {acceptance_criteria}, and budget {budget}. Keep the brief short and \
                 role-specific.",
            ),
            (
                CapabilityRole::Coordinator,
                FragmentPhase::EvidenceReview,
                "Review the evidence in {artifact_paths} against {acceptance_criteria}. \
                 Unknown or unclassified consequential findings fail toward human review, \
                 never silent acceptance.",
            ),
            (
                CapabilityRole::Coordinator,
                FragmentPhase::Repair,
                "Steer the repair for {objective}: from {findings}, approve only repairs \
                 inside {repair_scope} and within budget {budget}, then re-check {gate_result} \
                 after each attempt.",
            ),
            (
                CapabilityRole::Coordinator,
                FragmentPhase::Synthesis,
                "Synthesize the {objective} outcome into {report}: outcome, behavior changes, \
                 verification {evidence}, risks, and recommended action. Compact, no raw \
                 transcripts.",
            ),
            // Planner.
            (
                CapabilityRole::Planner,
                FragmentPhase::Grounding,
                "You are the planner for {objective}. Read {work_packet} and budget {budget}; \
                 decide what to run before proposing {topology_plan}.",
            ),
            (
                CapabilityRole::Planner,
                FragmentPhase::ArchitectureChallenge,
                "Challenge the architecture for {objective}: is {topology_plan} conservative \
                 enough for the risk in {work_packet}? Propose the minimal change satisfying \
                 {acceptance_criteria}.",
            ),
            (
                CapabilityRole::Planner,
                FragmentPhase::ImplementationBrief,
                "Produce the implementation brief for {objective}: evaluator order, fan-out \
                 width, and partition strategy from {topology_plan}, bounded by {budget}.",
            ),
            (
                CapabilityRole::Planner,
                FragmentPhase::EvidenceReview,
                "Review planning evidence {evidence} against {constraints}; if a risk or hint \
                 contradicts {topology_plan}, revise the plan.",
            ),
            (
                CapabilityRole::Planner,
                FragmentPhase::Repair,
                "Repair the plan from {findings} and {gate_result}: adjust {topology_plan} \
                 within {repair_scope} so the next evaluation covers the failure without \
                 widening scope.",
            ),
            (
                CapabilityRole::Planner,
                FragmentPhase::Synthesis,
                "Synthesize the planning outcome into {report}: the final {topology_plan}, \
                 what changed and why, and what remains open.",
            ),
            // Worker.
            (
                CapabilityRole::Worker,
                FragmentPhase::Grounding,
                "You are the worker for {objective}. Read {work_packet} and {artifact_paths} \
                 first; implement {acceptance_criteria} within {constraints} and budget \
                 {budget}.",
            ),
            (
                CapabilityRole::Worker,
                FragmentPhase::ArchitectureChallenge,
                "Before implementing, challenge the architecture handed over in \
                 {work_packet}: does it satisfy {acceptance_criteria} under {constraints}? \
                 Answer in one short paragraph.",
            ),
            (
                CapabilityRole::Worker,
                FragmentPhase::ImplementationBrief,
                "Implement {objective} per {topology_plan}: follow the brief in {work_packet}, \
                 stay within {constraints}, and write nothing outside {repair_scope}.",
            ),
            (
                CapabilityRole::Worker,
                FragmentPhase::EvidenceReview,
                "Check your own evidence in {artifact_paths} against {acceptance_criteria} \
                 before calling the work complete; record any gap in {evidence}.",
            ),
            (
                CapabilityRole::Worker,
                FragmentPhase::Repair,
                "Repair {findings} from {gate_result}: fix only what {repair_scope} permits, \
                 then re-run the gate; learn from {previous_attempts}.",
            ),
            (
                CapabilityRole::Worker,
                FragmentPhase::Synthesis,
                "Synthesize your implementation into {report}: what changed ({artifact_paths}), \
                 how it meets {acceptance_criteria}, and verification {evidence}.",
            ),
            // Reviewer.
            (
                CapabilityRole::Reviewer,
                FragmentPhase::Grounding,
                "You are the reviewer for {objective}. Ground your review in {work_packet}: \
                 judge {acceptance_criteria} and {constraints} against the artifacts in \
                 {artifact_paths}.",
            ),
            (
                CapabilityRole::Reviewer,
                FragmentPhase::ArchitectureChallenge,
                "Challenge the architecture decision in {work_packet}: state the strongest \
                 objection under {constraints} and the condition under which it would pass.",
            ),
            (
                CapabilityRole::Reviewer,
                FragmentPhase::ImplementationBrief,
                "Review the implementation brief for {objective}: does it give each of \
                 {acceptance_criteria} a falsifiable check? List the gaps.",
            ),
            (
                CapabilityRole::Reviewer,
                FragmentPhase::EvidenceReview,
                "Review evidence {evidence} in {artifact_paths} for {objective}: classify \
                 each finding; unknown or unclassified consequential findings fail toward \
                 human review.",
            ),
            (
                CapabilityRole::Reviewer,
                FragmentPhase::Repair,
                "Evaluate the repaired attempt {previous_attempts} against {gate_result}: \
                 classify {findings} as fixed, retry, or escalated. Judge only; do not repair.",
            ),
            (
                CapabilityRole::Reviewer,
                FragmentPhase::Synthesis,
                "Synthesize your review into {report}: verdict per {acceptance_criteria}, \
                 findings {findings}, and the decision {question} the coordinator must make.",
            ),
            // Verifier.
            (
                CapabilityRole::Verifier,
                FragmentPhase::Grounding,
                "You are the verifier for {objective}. Verify against {acceptance_criteria} \
                 and the verification steps in {work_packet}; read {artifact_paths} first.",
            ),
            (
                CapabilityRole::Verifier,
                FragmentPhase::ArchitectureChallenge,
                "Verify the architecture as implemented: run the checks in {work_packet} \
                 against {evidence}; report the first failing check and why.",
            ),
            (
                CapabilityRole::Verifier,
                FragmentPhase::ImplementationBrief,
                "Verify the implementation of {objective}: for each criterion in \
                 {acceptance_criteria} state the executable check and run it within budget \
                 {budget}.",
            ),
            (
                CapabilityRole::Verifier,
                FragmentPhase::EvidenceReview,
                "Verify evidence {evidence} in {artifact_paths}: is each claim reproducible \
                 from {gate_result}? Mark unverified claims as unverified.",
            ),
            (
                CapabilityRole::Verifier,
                FragmentPhase::Repair,
                "Re-verify after repair: re-run the gate checks {findings} addressed, confirm \
                 {previous_attempts} fixed them, and classify the outcome.",
            ),
            (
                CapabilityRole::Verifier,
                FragmentPhase::Synthesis,
                "Synthesize the verification into {report}: which of {acceptance_criteria} are \
                 verified by {evidence}, which are not, and the rollback or disable path for \
                 each regression.",
            ),
        ];
        for (role, phase, content) in entries {
            let fragment = PromptFragment {
                name: format!("{}-{}", role.as_str(), phase.as_str()),
                version: 1,
                role: *role,
                phase: *phase,
                content: (*content).to_owned(),
                tool_digest: tool_digest_for_role(*role),
                removable: true,
            };
            debug_assert!(
                fragment.validate().is_ok(),
                "default fragment {} failed validation: {:?}",
                fragment.name,
                fragment.validate().err()
            );
            library.fragments.push(fragment);
        }
        library
    }
}

/// SHA-256 over the sorted tool names of `role`'s default CROC-016
/// capability profile. Deterministic per role; changes when the profile's
/// toolset changes, which is the drift signal the coordinator compares when
/// recording tool digests. An unconfigured role hashes the empty toolset.
pub fn tool_digest_for_role(role: CapabilityRole) -> String {
    use sha2::{Digest, Sha256};
    let mut tools: Vec<String> = CapabilityProfileRegistry::default_profiles()
        .resolve(role)
        .map(|profile| profile.tools.clone())
        .unwrap_or_default();
    tools.sort();
    let mut hasher = Sha256::new();
    for tool in &tools {
        hasher.update(tool.as_bytes());
        hasher.update([0u8]);
    }
    to_hex(&hasher.finalize())
}

/// Typed errors for fragment construction and validation, mirroring the
/// CROC-016 capability profile and CROC-034 findings error conventions.
#[derive(Debug, thiserror::Error)]
pub enum FragmentError {
    #[error("fragment name must not be empty")]
    EmptyName,
    #[error("fragment content must not be empty")]
    EmptyContent,
    #[error("fragment tool_digest must not be empty")]
    EmptyToolDigest,
    #[error("invalid placeholder syntax: {0}")]
    InvalidPlaceholder(String),
    #[error("unknown placeholder `{0}`; expected one of the canonical CROC-017 placeholders")]
    UnknownPlaceholder(String),
    #[error(
        "fragment `{name}` is not removable; CROC-017 acceptance requires every fragment independently removable"
    )]
    NotRemovable { name: String },
}

/// Extracts deduplicated placeholder names from `content` in order of first
/// appearance, rejecting malformed syntax (unclosed, stray, empty, nested,
/// or non-identifier braces) and names outside [`CANONICAL_PLACEHOLDERS`].
fn placeholder_names_in(content: &str) -> Result<Vec<&str>, FragmentError> {
    let mut names: Vec<&str> = Vec::new();
    let mut open: Option<usize> = None;
    for (index, ch) in content.char_indices() {
        match ch {
            '{' => {
                if open.is_some() {
                    return Err(FragmentError::InvalidPlaceholder(format!(
                        "nested '{{' at byte {index}"
                    )));
                }
                open = Some(index);
            }
            '}' => {
                let start = open.take().ok_or_else(|| {
                    FragmentError::InvalidPlaceholder(format!("stray '}}' at byte {index}"))
                })?;
                let name = &content[start + 1..index];
                if name.is_empty() {
                    return Err(FragmentError::InvalidPlaceholder(format!(
                        "empty placeholder at byte {start}"
                    )));
                }
                if !name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_')
                {
                    return Err(FragmentError::InvalidPlaceholder(format!(
                        "placeholder `{name}` at byte {start} contains invalid characters; \
                         expected ASCII letters, digits, or '_'"
                    )));
                }
                if !CANONICAL_PLACEHOLDERS.contains(&name) {
                    return Err(FragmentError::UnknownPlaceholder(name.to_owned()));
                }
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            _ => {}
        }
    }
    if let Some(start) = open {
        return Err(FragmentError::InvalidPlaceholder(format!(
            "unclosed '{{' at byte {start}"
        )));
    }
    Ok(names)
}

/// Lowercase hex encoding of a byte slice (SHA-256 digests are 64 chars).
fn to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn default_library() -> FragmentLibrary {
        FragmentLibrary::default_library()
    }

    #[test]
    fn default_library_covers_every_role() {
        let library = default_library();
        for role in CapabilityRole::ALL {
            let matching: Vec<&PromptFragment> =
                library.fragments.iter().filter(|f| f.role == role).collect();
            assert!(!matching.is_empty(), "role {role} has no fragments");
        }
        assert_eq!(library.fragments.len(), 30);
    }

    #[test]
    fn default_library_covers_all_six_phases() {
        let library = default_library();
        for phase in FragmentPhase::ALL {
            let matching: Vec<&PromptFragment> =
                library.fragments.iter().filter(|f| f.phase == phase).collect();
            assert!(!matching.is_empty(), "phase {phase} has no fragments");
        }
    }

    #[test]
    fn default_library_is_deterministic() {
        assert_eq!(default_library(), FragmentLibrary::default_library());
    }

    #[test]
    fn default_fragment_names_and_phases_round_trip() {
        let library = default_library();
        for fragment in &library.fragments {
            let mut parts = fragment.name.split('-');
            let role = parts.next().unwrap();
            let phase = parts.next().unwrap();
            assert!(parts.next().is_none(), "name has more than two parts: {}", fragment.name);
            assert_eq!(role, fragment.role.as_str());
            assert_eq!(phase, fragment.phase.as_str());
            assert_eq!(fragment.version, 1);
        }
    }

    #[test]
    fn compose_filters_by_role_and_phase() {
        let library = default_library();
        for role in CapabilityRole::ALL {
            for phase in FragmentPhase::ALL {
                let composed = library.compose(&[role], phase);
                assert!(!composed.is_empty(), "compose({role}, {phase}) is empty");
                assert!(
                    composed.iter().all(|f| f.role == role && f.phase == phase),
                    "compose({role}, {phase}) returned a non-matching fragment"
                );
            }
        }
    }

    #[test]
    fn compose_with_multiple_roles_returns_all_matching_in_order() {
        let library = default_library();
        let roles = [CapabilityRole::Coordinator, CapabilityRole::Planner];
        for phase in FragmentPhase::ALL {
            let composed = library.compose(&roles, phase);
            assert_eq!(composed.len(), 2, "phase {phase}");
            assert!(composed
                .iter()
                .all(|f| roles.contains(&f.role) && f.phase == phase));
        }
        // Library (registration) order is preserved: role-major, phase-minor.
        let composed = library.compose(&roles, FragmentPhase::Grounding);
        assert_eq!(composed[0].name, "coordinator-grounding");
        assert_eq!(composed[1].name, "planner-grounding");
    }

    #[test]
    fn compose_with_empty_roles_is_empty() {
        let library = default_library();
        assert!(library.compose(&[], FragmentPhase::Grounding).is_empty());
    }

    #[test]
    fn library_digest_is_stable_and_order_independent() {
        let library = default_library();
        let first = library.library_digest();
        assert_eq!(first.len(), 64, "expected a sha256 hex digest");
        assert_eq!(first, library.library_digest());
        // Registration order must not affect the digest.
        let mut fragments = library.fragments.clone();
        fragments.reverse();
        let reversed = FragmentLibrary { fragments };
        assert_eq!(first, reversed.library_digest());
    }

    #[test]
    fn version_change_updates_library_digest() {
        let library = default_library();
        let before = library.library_digest();
        let mut fragments = library.fragments.clone();
        fragments[0].version = 2;
        let bumped = FragmentLibrary { fragments };
        assert_ne!(before, bumped.library_digest());
        // A content edit without a version bump also changes the digest
        // (content is part of the fingerprint).
        let mut fragments = library.fragments.clone();
        fragments[1].content.push_str(" Do not speculate.");
        let edited = FragmentLibrary { fragments };
        assert_ne!(before, edited.library_digest());
    }

    #[test]
    fn every_default_fragment_is_removable() {
        let library = default_library();
        assert!(!library.fragments.is_empty());
        for fragment in &library.fragments {
            assert!(fragment.removable, "{} is not removable", fragment.name);
            fragment.validate().unwrap();
        }
    }

    #[test]
    fn removing_one_fragment_keeps_all_others() {
        let library = default_library();
        let total = library.fragments.len();
        for index in 0..total {
            let mut fragments = library.fragments.clone();
            let removed = fragments.remove(index);
            let smaller = FragmentLibrary { fragments };
            // Every remaining fragment still composes for its own role+phase
            // and still validates.
            for fragment in &smaller.fragments {
                let composed = smaller.compose(&[fragment.role], fragment.phase);
                assert!(
                    composed.iter().any(|f| f.name == fragment.name),
                    "{} lost after removing {}",
                    fragment.name,
                    removed.name
                );
                fragment.validate().unwrap();
            }
            // Removing a fragment changes the library digest.
            assert_ne!(smaller.library_digest(), library.library_digest());
        }
    }

    #[test]
    fn every_default_fragment_has_valid_placeholder_syntax() {
        let library = default_library();
        for fragment in &library.fragments {
            let names = fragment.placeholders().unwrap();
            assert!(!names.is_empty(), "{} has no placeholders", fragment.name);
            for name in names {
                assert!(
                    CANONICAL_PLACEHOLDERS.contains(&name),
                    "{} uses unknown placeholder {name}",
                    fragment.name
                );
            }
        }
    }

    #[test]
    fn placeholders_are_deduplicated_and_in_order() {
        let library = default_library();
        let mut fragment = library.fragments[0].clone();
        fragment.content = "Do {objective} with {objective} and {budget}.".to_owned();
        let names = fragment.placeholders().unwrap();
        assert_eq!(names, vec!["objective", "budget"]);
    }

    #[test]
    fn validate_rejects_malformed_placeholder_syntax() {
        let library = default_library();
        let base = library.fragments[0].clone();
        for (content, marker) in [
            ("finish {objective", "unclosed"),
            ("finish }objective{", "stray"),
            ("finish {}", "empty"),
            ("finish {object ive}", "invalid char"),
            ("finish {{objective}}", "nested"),
        ] {
            let mut fragment = base.clone();
            fragment.content = content.to_owned();
            let error = fragment.validate().unwrap_err();
            assert!(
                matches!(error, FragmentError::InvalidPlaceholder(_)),
                "{marker}: {error}"
            );
        }
    }

    #[test]
    fn validate_rejects_unknown_placeholder() {
        let library = default_library();
        let mut fragment = library.fragments[0].clone();
        fragment.content = "Use {objective} and {not_a_placeholder}".to_owned();
        let error = fragment.validate().unwrap_err();
        assert!(matches!(
            error,
            FragmentError::UnknownPlaceholder(name) if name == "not_a_placeholder"
        ));
    }

    #[test]
    fn validate_rejects_empty_name_content_and_tool_digest() {
        let library = default_library();
        let mut fragment = library.fragments[0].clone();
        fragment.name.clear();
        assert!(matches!(fragment.validate(), Err(FragmentError::EmptyName)));
        fragment = library.fragments[0].clone();
        fragment.content.clear();
        assert!(matches!(fragment.validate(), Err(FragmentError::EmptyContent)));
        fragment = library.fragments[0].clone();
        fragment.tool_digest.clear();
        assert!(matches!(
            fragment.validate(),
            Err(FragmentError::EmptyToolDigest)
        ));
    }

    #[test]
    fn validate_rejects_non_removable_fragment() {
        let library = default_library();
        let mut fragment = library.fragments[0].clone();
        fragment.removable = false;
        assert!(matches!(
            fragment.validate(),
            Err(FragmentError::NotRemovable { .. })
        ));
    }

    #[test]
    fn tool_digest_matches_role_profile_toolset() {
        let library = default_library();
        for role in CapabilityRole::ALL {
            let expected = tool_digest_for_role(role);
            for fragment in library.fragments.iter().filter(|f| f.role == role) {
                assert_eq!(fragment.tool_digest, expected, "{}", fragment.name);
            }
        }
        // Roles with distinct toolsets get distinct digests.
        assert_ne!(
            tool_digest_for_role(CapabilityRole::Coordinator),
            tool_digest_for_role(CapabilityRole::Worker)
        );
    }

    #[test]
    fn fragment_serde_round_trip_rejects_unknown_fields() {
        let library = default_library();
        let fragment = &library.fragments[0];
        let json = serde_json::to_string(fragment).unwrap();
        let restored: PromptFragment = serde_json::from_str(&json).unwrap();
        assert_eq!(*fragment, restored);
        // deny_unknown_fields: a foreign writer cannot silently drop fields.
        let with_unknown = format!("{{\"unknown_field\": 1, {}", &json[1..]);
        assert!(serde_json::from_str::<PromptFragment>(&with_unknown).is_err());
    }
}
