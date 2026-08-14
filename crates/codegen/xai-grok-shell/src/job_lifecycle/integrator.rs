//! CROC-061 neutral integration and writer admission control.
//!
//! A leaf worker never resolves unfamiliar concurrent changes
//! opportunistically (git-delivery-lifecycle.md invariant 3: "Workers do
//! not resolve conflicts involving unfamiliar work. A neutral integrator
//! receives both candidates and the shared intent."). Instead the worker
//! records a typed [`ConflictEvidence`] packet — its own changes, the
//! concurrent changes, and the shared base revision — and the neutral
//! [`Integrator`] decides what the integration may do:
//!
//! ```text
//! conflicts            → Reject (evidence to human review)
//! hotspot / capacity   → Pause (stop new writers) or Decompose
//! else                 → Proceed
//! ```
//!
//! The decision is deterministic and fail-closed, in fixed precedence
//! (DEC-7): `Reject` > hotspot pause/decompose > capacity pause >
//! `Proceed`. `Reject` is the only decision that blocks with evidence —
//! a packet the integrator cannot prove safe (an evidence gap on a
//! `Compatible` claim) rejects toward human review rather than being
//! guessed (DEC-3, AGENTS.md). The module is pure, like `hotspot.rs`,
//! `dispatcher.rs`, and `dedup.rs`: no I/O, no provider calls, no
//! wall-clock input — identical inputs always produce the identical
//! decision. Enforcement (gating actual merges, reservation grants, or
//! file writes) lands with the executor/coordinator loop, never here.

use serde::{Deserialize, Serialize};

use super::hotspot::{ArchitectureHealth, HotspotAction, HotspotClass};

/// A conflict evidence packet: what one writer changed, what a concurrent
/// writer changed, and the shared base both diverged from. Produced by the
/// writer's diff tooling, consumed by [`Integrator::evaluate`] as data —
/// this module never diff-trees or merges anything itself.
///
/// `our_changes` and `their_changes` are summaries of the changed lines or
/// hunks on each side (e.g. `"-/42: guard is empty"`). An empty list on
/// either side is an evidence gap: with `require_evidence` (fixed `true`
/// by spec) the packet cannot be proven safe and rejects (DEC-3).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConflictEvidence {
    /// The conflicted file's repository-relative path.
    pub path: String,
    /// The base revision both writers diverged from.
    pub base_sha: String,
    /// This side's changes to the file (hunks/lines), or empty for an
    /// evidence gap.
    pub our_changes: Vec<String>,
    /// The concurrent side's changes to the file, or empty for an evidence
    /// gap.
    pub their_changes: Vec<String>,
    /// How the two sides relate at this path.
    pub conflict_type: ConflictType,
}

/// How the two sides relate at one path. `Compatible` is the only type the
/// integrator may pass; everything else rejects with the evidence packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictType {
    /// Both sides changed disjoint regions; safe to merge.
    Compatible,
    /// The same logic changed differently on both sides.
    Semantic,
    /// The same lines changed on both sides.
    Textual,
    /// The file was moved, deleted, or renamed on one side.
    Structural,
}

/// The neutral integrator: decides whether an integration may proceed,
/// pause, decompose, or must reject. Pure and deterministic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Integrator {
    /// Whether a non-`Allow` CROC-045 health report pauses new writers
    /// (and a high-churn report requests decomposition). Default `true`
    /// (fail closed); `false` makes hotspots advisory only.
    pub pause_on_hotspots: bool,
    /// Whether an evidence-gapped `Compatible` packet rejects instead of
    /// passing. Fixed `true` by spec (DEC-3); kept as a field so a future
    /// policy relaxation can be explicit rather than silent.
    pub require_evidence: bool,
    /// Admission ceiling: `evaluate` pauses when `active_writers` reaches
    /// this many. The coordinator derives it from the CROC-040 population
    /// policy width (the same ceiling CROC-041 reservations enforce at
    /// spawn time).
    pub max_concurrent_writers: usize,
}

/// The integrator's verdict on one integration attempt. A report, never a
/// side effect: the caller (executor/coordinator loop) enforces it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum IntegrationDecision {
    /// No blocking conflict, no active hotspot pause, writer capacity
    /// available: the integration may proceed (e.g. into CROC-060
    /// delivery).
    Proceed,
    /// Stop new writers now. `hotspot_paths` names the files the caller
    /// must pause writers on (empty for the pure capacity pause, DEC-6).
    Pause {
        reason: String,
        hotspot_paths: Vec<String>,
    },
    /// The hotspot policy requests refactoring instead of another rewrite:
    /// decompose the work before more writes (DEC-5).
    Decompose { reason: String },
    /// The evidence shows a real conflict (or an unprovable packet): block
    /// the integration and send the evidence to human review (DEC-2,
    /// DEC-3).
    Reject { evidence: ConflictEvidence },
}

impl Default for Integrator {
    /// Fail-closed defaults: hotspots pause, evidence is always required,
    /// and one writer at a time is the safest admission ceiling.
    fn default() -> Self {
        Self {
            pause_on_hotspots: true,
            require_evidence: true,
            max_concurrent_writers: 1,
        }
    }
}

impl Integrator {
    /// An integrator with the fail-closed defaults and an explicit writer
    /// admission ceiling.
    pub fn new(max_concurrent_writers: usize) -> Self {
        Self {
            max_concurrent_writers,
            ..Self::default()
        }
    }

    /// Decides one integration attempt. Deterministic: identical inputs
    /// always produce the identical decision.
    ///
    /// Fixed evaluation order (DEC-7), most consequential first:
    /// 1. **Conflict evidence** — the first blocking conflict by sorted
    ///    path (DEC-4) → `Reject` with its packet. A conflict is blocking
    ///    when its type is not `Compatible` (DEC-2), or when it is
    ///    `Compatible` but the packet has an evidence gap and
    ///    `require_evidence` (DEC-3).
    /// 2. **Hotspot policy** — when `pause_on_hotspots` and the CROC-045
    ///    report is not `Allow`: `PauseNewWrites` → `Pause` naming the
    ///    megafile path(s), `RequestRefactoring` → `Decompose`, `Warn` →
    ///    `Pause` naming the contested path(s) and/or the `<file-set>`
    ///    marker (DEC-5, DEC-8).
    /// 3. **Writer capacity** — `active_writers >= max_concurrent_writers`
    ///    → `Pause` with a capacity reason (DEC-6).
    /// 4. Otherwise → `Proceed`.
    pub fn evaluate(
        &self,
        hotspot_health: &ArchitectureHealth,
        conflicts: &[ConflictEvidence],
        active_writers: usize,
    ) -> IntegrationDecision {
        if let Some(blocking) = self.first_blocking_conflict(conflicts) {
            return IntegrationDecision::Reject {
                evidence: blocking.clone(),
            };
        }

        if self.pause_on_hotspots {
            match hotspot_health.policy_action {
                HotspotAction::Allow => {}
                HotspotAction::PauseNewWrites => {
                    return IntegrationDecision::Pause {
                        reason: "hotspot policy pauses new writes: megafile present".to_string(),
                        hotspot_paths: hotspot_paths_for(hotspot_health),
                    };
                }
                HotspotAction::RequestRefactoring => {
                    return IntegrationDecision::Decompose {
                        reason: "hotspot policy requests decomposition: high-churn file"
                            .to_string(),
                    };
                }
                HotspotAction::Warn => {
                    return IntegrationDecision::Pause {
                        reason: "hotspot policy pauses new writers: contested file(s) or proliferating file set"
                            .to_string(),
                        hotspot_paths: hotspot_paths_for(hotspot_health),
                    };
                }
            }
        }

        if active_writers >= self.max_concurrent_writers {
            return IntegrationDecision::Pause {
                reason: format!(
                    "writer capacity exhausted: {active_writers} of {} writers active",
                    self.max_concurrent_writers
                ),
                hotspot_paths: Vec::new(),
            };
        }

        IntegrationDecision::Proceed
    }

    /// The first blocking conflict by sorted `path`, then `base_sha`
    /// (DEC-4) — deterministic regardless of caller input order.
    fn first_blocking_conflict<'a>(
        &self,
        conflicts: &'a [ConflictEvidence],
    ) -> Option<&'a ConflictEvidence> {
        let mut candidates: Vec<&ConflictEvidence> =
            conflicts.iter().filter(|conflict| self.blocks(conflict)).collect();
        candidates.sort_by(|left, right| {
            left.path
                .cmp(&right.path)
                .then_with(|| left.base_sha.cmp(&right.base_sha))
        });
        candidates.into_iter().next()
    }

    /// Whether one packet blocks the integration. A non-`Compatible` type
    /// always blocks (DEC-2); a `Compatible` packet blocks when its
    /// evidence is incomplete and `require_evidence` (DEC-3) — the
    /// integrator cannot prove a safe merge from a one-sided packet.
    fn blocks(&self, conflict: &ConflictEvidence) -> bool {
        match conflict.conflict_type {
            ConflictType::Compatible => {
                self.require_evidence && !has_evidence(conflict)
            }
            ConflictType::Semantic | ConflictType::Textual | ConflictType::Structural => true,
        }
    }
}

/// Whether both sides of the packet carry change summaries.
fn has_evidence(conflict: &ConflictEvidence) -> bool {
    !conflict.our_changes.is_empty() && !conflict.their_changes.is_empty()
}

/// The paths of the hotspot entries whose class drives the report's
/// reduced `policy_action`, sorted by path (DEC-8). Mirrors CROC-045's
/// class→action mapping (Megafile → `PauseNewWrites`, HighChurn →
/// `RequestRefactoring`, Contested/Proliferating → `Warn`) so the pause
/// names exactly the files the caller must stop writers on — including the
/// `<file-set>` marker when the set itself is proliferating.
fn hotspot_paths_for(health: &ArchitectureHealth) -> Vec<String> {
    let mut paths: Vec<String> = health
        .hotspots
        .iter()
        .filter(|(_, class, _)| class_drives_action(*class, health.policy_action))
        .map(|(path, _, _)| path.clone())
        .collect();
    paths.sort();
    paths.dedup();
    paths
}

/// Whether the class is the one that drives the reduced action.
fn class_drives_action(class: HotspotClass, action: HotspotAction) -> bool {
    match (class, action) {
        (HotspotClass::Megafile, HotspotAction::PauseNewWrites) => true,
        (HotspotClass::HighChurn, HotspotAction::RequestRefactoring) => true,
        (
            HotspotClass::Contested | HotspotClass::Proliferating,
            HotspotAction::Warn,
        ) => true,
        _ => false,
    }
}
