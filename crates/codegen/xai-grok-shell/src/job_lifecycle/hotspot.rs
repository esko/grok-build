//! CROC-045 hotspot and architecture-health controls.
//!
//! Detects contested files, megafiles, proliferation, and churn from
//! file-level metrics so policy can pause new writes and request
//! refactoring/integration. [`evaluate_hotspots`] is the deterministic
//! core for that decision: given the run's per-file metrics and the
//! configured thresholds it classifies every hot file and reduces the
//! whole run to one [`HotspotAction`] the caller (the coordinator or an
//! executor) enforces.
//!
//! The module is pure (no I/O, no provider calls) and deterministic:
//! identical inputs always produce the identical health report. The
//! action is a *report*, never a side effect — `PauseNewWrites`,
//! `RequestRefactoring`, and `Warn` name what the caller should do
//! (matching the CROC-070 `PolicyEvaluation` fail-closed convention), so
//! this slice never silently accepts or silently blocks a write on its
//! own.
//!
//! Classification is conservative and threshold-based:
//! - `Megafile` — `line_count` exceeds `megafile_lines` (default 1000);
//!   drives `PauseNewWrites` (a file that large needs integration work
//!   before more writes land in it).
//! - `HighChurn` — `change_count` meets `high_churn_min_changes` (default
//!   5); drives `RequestRefactoring` (the same file is rewritten
//!   repeatedly, so the write loop should refactor instead of rewrite).
//! - `Contested` — `writer_count` meets `contested_min_writers` (default
//!   2); drives `Warn` (multiple agents touching one file races).
//! - `Proliferating` — the run touches more than
//!   `proliferation_new_files` files (default 10); drives `Warn` (the
//!   file set is growing faster than integration can keep up).
//!
//! Per-file precedence is fixed so one file yields exactly one class: a
//! file that is both a megafile and contested is a `Megafile`, because
//! the strongest class carries the strongest action (`PauseNewWrites` >
//! `RequestRefactoring` > `Warn`).

use serde::{Deserialize, Serialize};

/// Per-file metrics of a run, the input record of the classifier. `path`
/// is the file's repository-relative path; `change_count` is the number
/// of recent writes/churn this run observed; `writer_count` is the
/// number of distinct agents that touched the file; `finding_count` is
/// the number of findings referencing the file (carried as data for
/// callers — it is deliberately not a classifier input, so a finding-rich
/// file cannot flip a policy decision by itself).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileMetrics {
    pub path: String,
    pub line_count: usize,
    pub change_count: usize,
    /// Distinct agents touching this file.
    pub writer_count: usize,
    /// Findings referencing this file.
    pub finding_count: usize,
}

/// The hotspot classes CROC-045 detects. One file yields exactly one
/// class (fixed precedence: `Megafile` > `HighChurn` > `Contested`); the
/// set-level `Proliferating` class yields one summary entry per run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HotspotClass {
    /// Multiple distinct agents writing one file (churn usually
    /// accompanies it, but the criterion is the writer count).
    Contested,
    /// `line_count` exceeds `megafile_lines`.
    Megafile,
    /// The run's file set exceeds `proliferation_new_files`.
    Proliferating,
    /// The same file rewritten `high_churn_min_changes` times or more.
    HighChurn,
}

/// Policy thresholds for the classifier. Every default is a documented
/// constant; [`HotspotThresholds::default`] carries the fail-safe
/// defaults (a megafile pauses writes, two writers warn).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct HotspotThresholds {
    /// `line_count` above this classifies a file `Megafile` (default
    /// 1000). Strictly greater than — a file of exactly the threshold is
    /// not a megafile.
    pub megafile_lines: usize,
    /// `writer_count` at or above this classifies a file `Contested`
    /// (default 2).
    pub contested_min_writers: usize,
    /// `change_count` at or above this classifies a file `HighChurn`
    /// (default 5).
    pub high_churn_min_changes: usize,
    /// A run touching more files than this classifies as `Proliferating`
    /// (default 10). Strictly greater than — a run touching exactly the
    /// threshold is not proliferating.
    pub proliferation_new_files: usize,
}

impl Default for HotspotThresholds {
    fn default() -> Self {
        Self {
            megafile_lines: 1000,
            contested_min_writers: 2,
            high_churn_min_changes: 5,
            proliferation_new_files: 10,
        }
    }
}

/// The reduced policy verdict of one health evaluation. The strongest
/// condition present wins: `PauseNewWrites` > `RequestRefactoring` >
/// `Warn` > `Allow`. The verdict is a report the caller enforces — this
/// module never pauses or blocks anything itself (DEC-9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HotspotAction {
    /// No hotspot detected; new writes may proceed.
    Allow,
    /// A contested file or a proliferating file set; the caller should
    /// surface it (and coordinate writers) before continuing.
    Warn,
    /// A megafile is present; the caller should pause new writes into it
    /// and require refactoring/integration first.
    PauseNewWrites,
    /// A file is rewritten frequently; the caller should request
    /// refactoring instead of another rewrite.
    RequestRefactoring,
}

/// The health report of one evaluation: every hotspot detected (sorted by
/// path, deterministic) plus the reduced policy action.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArchitectureHealth {
    /// Detected hotspots as `(path, class, metrics)`. File entries are
    /// sorted by path; a `Proliferating` summary entry, when present, is
    /// appended after them with the [`PROLIFERATION_MARKER_PATH`] path.
    pub hotspots: Vec<(String, HotspotClass, FileMetrics)>,
    pub policy_action: HotspotAction,
}

/// Marker path of the set-level proliferation summary entry. Not a real
/// file path; it names the whole file set so the
/// `(String, HotspotClass, FileMetrics)` entry shape stays uniform
/// (CROC-045 DEC-6).
pub const PROLIFERATION_MARKER_PATH: &str = "<file-set>";

/// Evaluates the run's file metrics against the thresholds and returns
/// the architecture health: every hotspot detected plus the strongest
/// policy action. Pure and deterministic — identical inputs always
/// produce the identical report (fixed per-file precedence and a stable
/// path sort).
///
/// Per-file classification order is fixed (DEC-4):
/// 1. `Megafile` — `line_count > megafile_lines`;
/// 2. `HighChurn` — `change_count >= high_churn_min_changes`;
/// 3. `Contested` — `writer_count >= contested_min_writers`.
///
/// A file matching no class is healthy and never appears. Proliferation
/// is evaluated on the set: `file_metrics.len() > proliferation_new_files`
/// appends one `Proliferating` summary entry (DEC-6). `policy_action` is
/// the strongest action across all entries (DEC-5).
pub fn evaluate_hotspots(
    file_metrics: &[FileMetrics],
    thresholds: &HotspotThresholds,
) -> ArchitectureHealth {
    let mut hotspots: Vec<(String, HotspotClass, FileMetrics)> = Vec::new();
    for metrics in file_metrics {
        if let Some(class) = classify_file(metrics, thresholds) {
            hotspots.push((metrics.path.clone(), class, metrics.clone()));
        }
    }
    // Stable path sort: the report is independent of caller input order.
    hotspots.sort_by(|left, right| left.0.cmp(&right.0));
    if file_metrics.len() > thresholds.proliferation_new_files {
        hotspots.push((
            PROLIFERATION_MARKER_PATH.to_string(),
            HotspotClass::Proliferating,
            proliferation_summary(file_metrics),
        ));
    }
    let policy_action = strongest_action(&hotspots);
    ArchitectureHealth {
        hotspots,
        policy_action,
    }
}

/// Classifies one file, or `None` when it matches no class. Order is the
/// fixed precedence: `Megafile` (strongest action) first, then
/// `HighChurn`, then `Contested` (weakest).
fn classify_file(metrics: &FileMetrics, thresholds: &HotspotThresholds) -> Option<HotspotClass> {
    if metrics.line_count > thresholds.megafile_lines {
        return Some(HotspotClass::Megafile);
    }
    if metrics.change_count >= thresholds.high_churn_min_changes {
        return Some(HotspotClass::HighChurn);
    }
    if metrics.writer_count >= thresholds.contested_min_writers {
        return Some(HotspotClass::Contested);
    }
    None
}

/// The strongest action across all hotspot entries; an empty report is
/// `Allow`.
fn strongest_action(hotspots: &[(String, HotspotClass, FileMetrics)]) -> HotspotAction {
    let mut action = HotspotAction::Allow;
    for (_, class, _) in hotspots {
        action = stronger(action, class_action(*class));
    }
    action
}

/// The action a class drives.
fn class_action(class: HotspotClass) -> HotspotAction {
    match class {
        HotspotClass::Megafile => HotspotAction::PauseNewWrites,
        HotspotClass::HighChurn => HotspotAction::RequestRefactoring,
        HotspotClass::Contested | HotspotClass::Proliferating => HotspotAction::Warn,
    }
}

/// The stronger of two actions (ties keep `left`).
fn stronger(left: HotspotAction, right: HotspotAction) -> HotspotAction {
    if action_rank(right) > action_rank(left) {
        right
    } else {
        left
    }
}

fn action_rank(action: HotspotAction) -> u8 {
    match action {
        HotspotAction::Allow => 0,
        HotspotAction::Warn => 1,
        HotspotAction::RequestRefactoring => 2,
        HotspotAction::PauseNewWrites => 3,
    }
}

/// The set-level summary metrics for a `Proliferating` entry: the marker
/// path, summed lines/changes/findings, and the max writer count across
/// the run's files (DEC-6).
fn proliferation_summary(file_metrics: &[FileMetrics]) -> FileMetrics {
    FileMetrics {
        path: PROLIFERATION_MARKER_PATH.to_string(),
        line_count: file_metrics.iter().map(|metrics| metrics.line_count).sum(),
        change_count: file_metrics
            .iter()
            .map(|metrics| metrics.change_count)
            .sum(),
        writer_count: file_metrics
            .iter()
            .map(|metrics| metrics.writer_count)
            .max()
            .unwrap_or(0),
        finding_count: file_metrics
            .iter()
            .map(|metrics| metrics.finding_count)
            .sum(),
    }
}
