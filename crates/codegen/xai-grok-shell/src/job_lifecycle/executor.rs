//! CROC-033 typed execution primitives: running evaluator and repair
//! commands for a job.
//!
//! This module is the bridge between the CROC-034 domain types
//! (`GateResult`, `Finding`) and the CROC-035 repair loop on one side, and
//! actually running commands on the other:
//!
//! - [`run_evaluator`] runs one evaluator command in the job's cwd and
//!   turns the process outcome into a validated [`GateResult`]: exit 0 →
//!   `pass`, any other exit → `fail` carrying the reason (stderr when
//!   non-empty, else the exit code) and the CROC-034 fail-outcome blocker
//!   finding, with the CROC-037 infrastructure classification applied via
//!   [`GateResult::annotate_infrastructure_failure`] so a transient
//!   infrastructure failure is never mislabeled as a code defect.
//! - [`run_repair`] runs a repair command, detects which working-tree
//!   paths the command changed via a before/after content-hash snapshot
//!   (deterministic, no git dependency), and enforces the
//!   `permitted_repair_scope` convention with the shared scope checker
//!   [`super::repair_loop::check_paths_in_scope`] — an out-of-scope change
//!   is a hard rejection, never a silent trim.
//!
//! Both primitives run with a bounded timeout and fail closed on expiry;
//! neither ever invokes a shell implicitly — the command is an exact argv
//! vector, matching the registry's `CommandArgv` convention. Spawn,
//! timeout, and I/O failures are [`ExecutorError`]s; a command that *ran*
//! is never an error, its outcome is the returned record (for evaluators,
//! the produced `GateResult`).

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use xai_grok_config::croc_job_store::JobId;

use super::findings::{
    Finding, FindingAction, FindingCategory, FindingSeverity, FindingStatus, GateOutcome,
    GateResult,
};
use super::repair_loop::{RepairError, check_paths_in_scope};
use super::service::fnv1a_hex;
use super::types::now_ms;

/// Bounded wait for one evaluator command. Test suites and builds are
/// slow, but unbounded waits are not observable; 600s covers a
/// slow-but-live command and still fails closed.
pub const EVALUATOR_TIMEOUT: Duration = Duration::from_secs(600);

/// Bounded wait for one repair command; same rationale as
/// [`EVALUATOR_TIMEOUT`].
pub const REPAIR_TIMEOUT: Duration = Duration::from_secs(600);

/// Poll interval while waiting for a command to exit.
const POLL_INTERVAL: Duration = Duration::from_millis(25);

/// Result of running a single evaluator command (CROC-033). The
/// `gate_result` is validated-ready: a `fail` outcome already carries its
/// blocker finding and the CROC-037 infrastructure annotation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EvaluationRun {
    /// The program that ran (`command[0]`).
    pub evaluator: String,
    /// Canonical gate name (e.g. `tests`, `build`).
    pub gate_name: String,
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    /// Wall time of the run in milliseconds.
    pub duration_ms: u64,
    /// The produced gate result (exit 0 → pass, nonzero → fail).
    pub gate_result: GateResult,
}

/// Result of running a single repair command (CROC-033): the detected
/// changed paths (repo-relative, sorted) and the raw process outcome.
/// Every listed path lies within the findings' `permitted_repair_scope`
/// union; an out-of-scope change never appears here (the run fails closed
/// instead).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepairRun {
    /// Repo-relative paths created, modified, or deleted by the command.
    pub changed_paths: Vec<String>,
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    /// Wall time of the run in milliseconds.
    pub duration_ms: u64,
}

/// Execution failures fail toward review: every variant is typed and
/// carries enough context for the coordinator to decide the next step.
/// A command that *ran* (any exit code) is never an error — its outcome
/// is the returned record.
#[derive(Debug, thiserror::Error)]
pub enum ExecutorError {
    #[error("command must not be empty")]
    EmptyCommand,
    #[error("repair requires a non-empty permitted repair scope")]
    EmptyRepairScope,
    #[error(
        "changed path '{path}' is outside the permitted repair scope; allowed scope: {allowed:?}"
    )]
    ScopeViolation { path: String, allowed: Vec<String> },
    #[error("command `{program}` timed out after {timeout_secs}s")]
    Timeout { program: String, timeout_secs: u64 },
    #[error("failed to spawn `{program}`: {source}")]
    Spawn {
        program: String,
        #[source]
        source: std::io::Error,
    },
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("repair scope check failed: {0}")]
    ScopeCheck(String),
}

/// Runs an evaluator command and produces a validated-ready [`GateResult`]
/// (CROC-033). Exit 0 → `pass` with no findings; any nonzero exit →
/// `fail` with the CROC-037 infrastructure classification applied.
/// Bounded by [`EVALUATOR_TIMEOUT`]; a spawn/timeout/I/O failure is an
/// [`ExecutorError`], a command that ran (any exit code) is a successful
/// [`EvaluationRun`].
pub fn run_evaluator(
    job_id: &JobId,
    cwd: &Path,
    command: &[String],
    gate_name: &str,
    evaluator_version: &str,
) -> Result<EvaluationRun, ExecutorError> {
    run_evaluator_with_timeout(
        job_id,
        cwd,
        command,
        gate_name,
        evaluator_version,
        EVALUATOR_TIMEOUT,
    )
}

/// [`run_evaluator`] with an explicit timeout bound. `pub(crate)`: the
/// service seam is the public surface; the injectable bound is what keeps
/// the timeout testable in milliseconds.
pub(crate) fn run_evaluator_with_timeout(
    job_id: &JobId,
    cwd: &Path,
    command: &[String],
    gate_name: &str,
    evaluator_version: &str,
    timeout: Duration,
) -> Result<EvaluationRun, ExecutorError> {
    let started = Instant::now();
    let output = run_command(cwd, command, timeout)?;
    let duration_ms = started.elapsed().as_millis() as u64;
    let gate_result =
        evaluate_exit(output.exit_code, &output.stderr, gate_name, evaluator_version);
    tracing::debug!(
        job_id = %job_id,
        gate = gate_name,
        exit_code = output.exit_code,
        duration_ms,
        "evaluator command finished",
    );
    Ok(EvaluationRun {
        evaluator: command[0].clone(),
        gate_name: gate_name.to_string(),
        exit_code: output.exit_code,
        stdout: output.stdout,
        stderr: output.stderr,
        duration_ms,
        gate_result,
    })
}

/// Runs a repair command within the permitted scope (CROC-033). Detects
/// the changed working-tree paths via a before/after content-hash snapshot
/// (no git dependency, deterministic in any directory) and enforces the
/// scope with the shared checker: an out-of-scope change is a hard
/// rejection, never a silent trim. An empty (or whitespace-only)
/// permitted scope is rejected before the command runs — fail-closed, no
/// side effects. Bounded by [`REPAIR_TIMEOUT`].
pub fn run_repair(
    job_id: &JobId,
    cwd: &Path,
    command: &[String],
    permitted_scope: &[String],
) -> Result<RepairRun, ExecutorError> {
    run_repair_with_timeout(job_id, cwd, command, permitted_scope, REPAIR_TIMEOUT)
}

/// [`run_repair`] with an explicit timeout bound; see
/// [`run_evaluator_with_timeout`].
pub(crate) fn run_repair_with_timeout(
    job_id: &JobId,
    cwd: &Path,
    command: &[String],
    permitted_scope: &[String],
    timeout: Duration,
) -> Result<RepairRun, ExecutorError> {
    // Fail closed before any side effect: a repair with no declared scope
    // could change anything (CROC-035 scope rule).
    if !permitted_scope.iter().any(|entry| !entry.trim().is_empty()) {
        return Err(ExecutorError::EmptyRepairScope);
    }
    let before = snapshot_tree(cwd)?;
    let output = run_command(cwd, command, timeout)?;
    let after = snapshot_tree(cwd)?;
    let changed_paths = diff_snapshots(&before, &after);
    // Scope enforcement before anything is recorded: an out-of-scope change
    // is a hard rejection, never silently trimmed.
    enforce_scope(permitted_scope, &changed_paths)?;
    tracing::debug!(
        job_id = %job_id,
        changed = changed_paths.len(),
        exit_code = output.exit_code,
        duration_ms = output.duration_ms,
        "repair command finished",
    );
    Ok(RepairRun {
        changed_paths,
        exit_code: output.exit_code,
        stdout: output.stdout,
        stderr: output.stderr,
        duration_ms: output.duration_ms,
    })
}

// ---------------------------------------------------------------------------
// Command execution
// ---------------------------------------------------------------------------

/// Raw output of one command.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CommandOutput {
    exit_code: i32,
    stdout: String,
    stderr: String,
    duration_ms: u64,
}

/// Runs `command` in `cwd` with a bounded timeout: no shell, stdin
/// closed, stdout/stderr piped and drained concurrently on reader threads
/// (a pipe that fills while the poll loop waits would deadlock a
/// long-output command before the timeout could kill it). Polls `try_wait`
/// until exit or the deadline, then kills the child and fails closed.
fn run_command(
    cwd: &Path,
    command: &[String],
    timeout: Duration,
) -> Result<CommandOutput, ExecutorError> {
    if command.is_empty() || command[0].trim().is_empty() {
        return Err(ExecutorError::EmptyCommand);
    }
    let mut child = Command::new(&command[0])
        .args(&command[1..])
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|source| ExecutorError::Spawn {
            program: command[0].clone(),
            source,
        })?;
    let mut stdout_pipe = child.stdout.take().expect("stdout is piped");
    let mut stderr_pipe = child.stderr.take().expect("stderr is piped");
    let stdout_thread = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stdout_pipe.read_to_end(&mut bytes);
        bytes
    });
    let stderr_thread = thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = stderr_pipe.read_to_end(&mut bytes);
        bytes
    });
    let started = Instant::now();
    let deadline = started + timeout;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => {
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(ExecutorError::Timeout {
                        program: command[0].clone(),
                        timeout_secs: timeout.as_secs(),
                    });
                }
                thread::sleep(POLL_INTERVAL);
            }
            Err(source) => {
                return Err(ExecutorError::Spawn {
                    program: command[0].clone(),
                    source,
                });
            }
        }
    };
    let stdout_bytes = stdout_thread.join().unwrap_or_default();
    let stderr_bytes = stderr_thread.join().unwrap_or_default();
    Ok(CommandOutput {
        exit_code: status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&stdout_bytes).into_owned(),
        stderr: String::from_utf8_lossy(&stderr_bytes).into_owned(),
        duration_ms: started.elapsed().as_millis() as u64,
    })
}

/// Turns a process exit into a validated-ready [`GateResult`]: exit 0 →
/// `pass` with no findings; any nonzero exit → `fail` carrying the reason
/// (stderr when non-empty, else the exit code) and the CROC-034
/// fail-outcome blocker finding (`severity = high`, `action = no_op` —
/// the executor cannot decide repair scope), with the CROC-037
/// infrastructure annotation applied when the reason classifies as
/// infrastructure.
fn evaluate_exit(exit_code: i32, stderr: &str, gate_name: &str, evaluator_version: &str) -> GateResult {
    if exit_code == 0 {
        return GateResult {
            gate_name: gate_name.to_string(),
            outcome: GateOutcome::Pass,
            findings: Vec::new(),
            evaluator_version: evaluator_version.to_string(),
            evaluated_at_ms: now_ms(),
        };
    }
    let reason = stderr.trim();
    let reason = if reason.is_empty() {
        format!("evaluator exited with code {exit_code}")
    } else {
        reason.to_string()
    };
    let mut result = GateResult {
        gate_name: gate_name.to_string(),
        outcome: GateOutcome::Fail(reason.clone()),
        findings: vec![Finding {
            id: "evaluator-exit-1".to_string(),
            severity: FindingSeverity::High,
            action: FindingAction::NoOp,
            category: FindingCategory::Other("evaluator_exit".to_string()),
            description: format!("Evaluator exited with code {exit_code}; the gate failed"),
            evidence: reason.clone(),
            affected_location: None,
            violated_criterion: None,
            permitted_repair_scope: Vec::new(),
            status: FindingStatus::Open,
        }],
        evaluator_version: evaluator_version.to_string(),
        evaluated_at_ms: now_ms(),
    };
    // CROC-037: a fail whose reason classifies as infrastructure gets the
    // infrastructure blocker (action no_op, never auto-fixed).
    result.annotate_infrastructure_failure();
    result
}

// ---------------------------------------------------------------------------
// Repair change detection and scope enforcement
// ---------------------------------------------------------------------------

/// One entry in a working-tree snapshot: enough to detect any change to a
/// path's type or content deterministically (mtime-independent).
#[derive(Debug, Clone, PartialEq, Eq)]
enum SnapshotEntry {
    Dir,
    /// FNV-1a content hash, hex-encoded.
    File(String),
    /// Link target.
    Symlink(String),
}

/// Snapshots every path under `root`, keyed repo-relative (`/`-separated).
/// `.git` is excluded: the repair scope convention covers working-tree
/// paths, and git's own metadata churns on every git operation. Symlinks
/// are recorded by target and never followed (no cycles). Fail-closed on
/// an unreadable entry.
fn snapshot_tree(root: &Path) -> Result<BTreeMap<String, SnapshotEntry>, ExecutorError> {
    let mut snapshot = BTreeMap::new();
    walk(root, root, &mut snapshot)?;
    Ok(snapshot)
}

fn walk(
    root: &Path,
    dir: &Path,
    snapshot: &mut BTreeMap<String, SnapshotEntry>,
) -> Result<(), ExecutorError> {
    let entries =
        std::fs::read_dir(dir).map_err(|source| ExecutorError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
    for entry in entries {
        let entry = entry.map_err(|source| ExecutorError::Io {
            path: dir.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if entry.file_name() == ".git" {
            continue;
        }
        let relative = relative_path(root, &path);
        let metadata =
            std::fs::symlink_metadata(&path).map_err(|source| ExecutorError::Io {
                path: path.clone(),
                source,
            })?;
        let file_type = metadata.file_type();
        if file_type.is_dir() {
            snapshot.insert(relative.clone(), SnapshotEntry::Dir);
            walk(root, &path, snapshot)?;
        } else if file_type.is_symlink() {
            let target = std::fs::read_link(&path).map_err(|source| ExecutorError::Io {
                path: path.clone(),
                source,
            })?;
            snapshot.insert(relative, SnapshotEntry::Symlink(target.to_string_lossy().into_owned()));
        } else {
            let contents = std::fs::read(&path).map_err(|source| ExecutorError::Io {
                path: path.clone(),
                source,
            })?;
            snapshot.insert(relative, SnapshotEntry::File(fnv1a_hex(&contents)));
        }
    }
    Ok(())
}

/// The `root`-relative path of `path` as a `/`-separated string.
fn relative_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .map(|relative| {
            relative
                .components()
                .map(|component| component.as_os_str().to_string_lossy())
                .collect::<Vec<_>>()
                .join("/")
        })
        .unwrap_or_else(|_| path.to_string_lossy().into_owned())
}

/// Paths (repo-relative, sorted) whose type or content changed between the
/// two snapshots. Created, deleted, and modified paths are all reported.
fn diff_snapshots(
    before: &BTreeMap<String, SnapshotEntry>,
    after: &BTreeMap<String, SnapshotEntry>,
) -> Vec<String> {
    let mut changed: Vec<String> = Vec::new();
    for (path, entry) in after {
        if before.get(path) != Some(entry) {
            changed.push(path.clone());
        }
    }
    for path in before.keys() {
        if !after.contains_key(path) {
            changed.push(path.clone());
        }
    }
    changed.sort();
    changed
}

/// Enforces the permitted repair scope over the detected changed paths via
/// the shared CROC-035 checker, mapped onto the executor's error type.
/// The pre-check already rejected an empty scope, so
/// `MissingRepairScope` here is defensive (fail closed regardless).
fn enforce_scope(permitted_scope: &[String], changed_paths: &[String]) -> Result<(), ExecutorError> {
    check_paths_in_scope(permitted_scope, changed_paths).map_err(|error| match error {
        RepairError::ScopeViolation { path, allowed } => {
            ExecutorError::ScopeViolation { path, allowed }
        }
        RepairError::MissingRepairScope => ExecutorError::EmptyRepairScope,
        other => ExecutorError::ScopeCheck(other.to_string()),
    })
}
