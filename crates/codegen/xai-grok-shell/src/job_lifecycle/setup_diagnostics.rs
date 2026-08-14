//! Croc setup, diagnostics, feature reporting, and generated completions
//! (CROC-080).
//!
//! The clap wiring for `croc setup`, `croc doctor`, `croc features`, and
//! `croc completions` lives in the pager (owned by CROC-020); this module is
//! the domain surface the CLI builds on, mirroring [`super::cli_commands`].
//!
//! Completions and help are generated from one runtime command registry
//! ([`command_registry`]); adding a command updates that table and help plus
//! all three shell scripts follow. Every diagnostic check is deterministic
//! under explicit inputs ([`DiagnosticsInputs`]) so each category is
//! fixture-tested; the production entry points resolve cwd, data dir, and the
//! environment from the process.

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use xai_grok_config::croc_job_store::CrocJobPaths;
use xai_grok_config::croc_project_registry::{CrocPaths, JobsCoreGate, ProjectRegistry};

/// Result of [`run_setup`]: which directories were created, which already
/// existed, and any per-path errors (setup never fails outright).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct SetupResult {
    pub config_dir: PathBuf,
    pub data_dir: PathBuf,
    pub created: Vec<PathBuf>,
    pub existing: Vec<PathBuf>,
    pub errors: Vec<String>,
}

/// Full health report: one category per environment dimension plus the
/// aggregated overall status.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DiagnosticReport {
    pub categories: Vec<DiagnosticCategory>,
    pub overall_health: HealthStatus,
}

/// One diagnostic dimension (config, git, disk, network).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DiagnosticCategory {
    pub name: String,
    pub status: HealthStatus,
    pub checks: Vec<DiagnosticCheck>,
}

/// One named check with a deterministic pass/fail and human detail.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct DiagnosticCheck {
    pub name: String,
    pub passed: bool,
    pub detail: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HealthStatus {
    Healthy,
    Degraded,
    Broken,
}

impl HealthStatus {
    /// Category aggregation: all passed is Healthy, all failed is Broken,
    /// otherwise Degraded.
    fn from_checks(checks: &[DiagnosticCheck]) -> Self {
        let failed = checks.iter().filter(|check| !check.passed).count();
        if failed == 0 {
            Self::Healthy
        } else if failed == checks.len() {
            Self::Broken
        } else {
            Self::Degraded
        }
    }

    /// Overall aggregation: any Broken wins, then any Degraded, else Healthy.
    fn combine(self, other: Self) -> Self {
        if self == Self::Broken || other == Self::Broken {
            Self::Broken
        } else if self == Self::Degraded || other == Self::Degraded {
            Self::Degraded
        } else {
            Self::Healthy
        }
    }
}

impl fmt::Display for HealthStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Healthy => "healthy",
            Self::Degraded => "degraded",
            Self::Broken => "broken",
        })
    }
}

/// Deterministic environment inputs for [`run_diagnostics_with`].
///
/// Production code builds these from the process environment; tests build
/// them from temp directories, an explicit git repo, and a fixed env snapshot
/// so every diagnostic category is fixture-tested.
#[derive(Clone, Debug)]
pub struct DiagnosticsInputs<'a> {
    pub paths: &'a CrocPaths,
    pub cwd: &'a Path,
    pub data_dir: &'a Path,
    pub env: &'a EnvSnapshot,
}

/// An explicit snapshot of process environment variables. The network checks
/// read this rather than the live environment so fixture tests never mutate
/// process env.
#[derive(Clone, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct EnvSnapshot(Vec<(String, String)>);

impl EnvSnapshot {
    /// Snapshot the current process environment (lossy for non-UTF-8 values).
    pub fn process() -> Self {
        Self(
            std::env::vars_os()
                .map(|(key, value)| {
                    (
                        key.to_string_lossy().into_owned(),
                        value.to_string_lossy().into_owned(),
                    )
                })
                .collect(),
        )
    }

    /// Build a snapshot from explicit pairs (tests).
    pub fn from_pairs(pairs: &[(&str, &str)]) -> Self {
        Self(
            pairs
                .iter()
                .map(|(key, value)| (key.to_string(), value.to_string()))
                .collect(),
        )
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(candidate, _)| candidate == key)
            .map(|(_, value)| value.as_str())
    }
}

// ---------------------------------------------------------------------------
// Setup
// ---------------------------------------------------------------------------

/// Create Croc's configuration and data directories, resolving the data
/// directory from the environment. Resolution failures are recorded in
/// `errors`, never fatal.
pub fn run_setup(paths: &CrocPaths) -> SetupResult {
    let mut errors = Vec::new();
    let data_dir = match CrocJobPaths::from_env() {
        Ok(job_paths) => job_paths.data_dir().to_path_buf(),
        Err(error) => {
            errors.push(format!(
                "could not resolve the Croc data directory: {error}"
            ));
            PathBuf::new()
        }
    };
    run_setup_impl(paths, &data_dir, errors)
}

/// Create Croc's configuration and data directories under explicit paths
/// (tests and embedders). Idempotent: a second run reports both directories
/// as existing and adds no errors.
pub fn run_setup_with(paths: &CrocPaths, data_dir: &Path) -> SetupResult {
    run_setup_impl(paths, data_dir, Vec::new())
}

fn run_setup_impl(paths: &CrocPaths, data_dir: &Path, mut errors: Vec<String>) -> SetupResult {
    let config_dir = paths.config_dir().to_path_buf();
    let mut created = Vec::new();
    let mut existing = Vec::new();
    ensure_directory(&config_dir, &mut created, &mut existing, &mut errors);
    if !data_dir.as_os_str().is_empty() {
        ensure_directory(data_dir, &mut created, &mut existing, &mut errors);
    }
    SetupResult {
        config_dir,
        data_dir: data_dir.to_path_buf(),
        created,
        existing,
        errors,
    }
}

/// Create one directory unless it already exists; symlinked and non-directory
/// targets fail into `errors` (same posture as the project registry).
fn ensure_directory(
    dir: &Path,
    created: &mut Vec<PathBuf>,
    existing: &mut Vec<PathBuf>,
    errors: &mut Vec<String>,
) {
    match std::fs::symlink_metadata(dir) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                errors.push(format!("{} is a symlink; rejected", dir.display()));
                return;
            }
            if !metadata.is_dir() {
                errors.push(format!("{} exists but is not a directory", dir.display()));
                return;
            }
            existing.push(dir.to_path_buf());
        }
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
            match std::fs::create_dir_all(dir) {
                Ok(()) => created.push(dir.to_path_buf()),
                Err(source) => errors.push(format!("could not create {}: {source}", dir.display())),
            }
        }
        Err(source) => errors.push(format!("could not inspect {}: {source}", dir.display())),
    }
}

// ---------------------------------------------------------------------------
// Diagnostics
// ---------------------------------------------------------------------------

/// Run diagnostics against environment-resolved inputs: the process cwd, the
/// environment data directory, and the process environment.
pub fn run_diagnostics(paths: &CrocPaths) -> DiagnosticReport {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::new());
    let data_dir = CrocJobPaths::from_env()
        .map(|job_paths| job_paths.data_dir().to_path_buf())
        .unwrap_or_default();
    let env = EnvSnapshot::process();
    run_diagnostics_with(DiagnosticsInputs {
        paths,
        cwd: &cwd,
        data_dir: &data_dir,
        env: &env,
    })
}

/// Run diagnostics against explicit deterministic inputs (tests and
/// embedders).
pub fn run_diagnostics_with(inputs: DiagnosticsInputs<'_>) -> DiagnosticReport {
    let categories = vec![
        config_category(inputs.paths, inputs.cwd),
        git_category(inputs.paths, inputs.cwd),
        disk_category(inputs.paths, inputs.data_dir),
        network_category(inputs.env),
    ];
    let overall_health = categories
        .iter()
        .map(|category| category.status)
        .fold(HealthStatus::Healthy, HealthStatus::combine);
    DiagnosticReport {
        categories,
        overall_health,
    }
}

fn category(name: &str, checks: Vec<DiagnosticCheck>) -> DiagnosticCategory {
    let status = HealthStatus::from_checks(&checks);
    DiagnosticCategory {
        name: name.to_string(),
        status,
        checks,
    }
}

fn check(name: &str, passed: bool, detail: String) -> DiagnosticCheck {
    DiagnosticCheck {
        name: name.to_string(),
        passed,
        detail,
    }
}

fn describe(result: Result<String, String>) -> (bool, String) {
    match result {
        Ok(detail) => (true, detail),
        Err(detail) => (false, detail),
    }
}

fn config_category(paths: &CrocPaths, cwd: &Path) -> DiagnosticCategory {
    let config_dir = paths.config_dir();

    let dir_state = match std::fs::symlink_metadata(config_dir) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            Err("config directory is a symlink; rejected".to_string())
        }
        Ok(metadata) if !metadata.is_dir() => Err(format!(
            "config directory {} exists but is not a directory",
            config_dir.display()
        )),
        Ok(_) => Ok("config directory present".to_string()),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
            Err("config directory does not exist; run `croc setup`".to_string())
        }
        Err(source) => Err(format!(
            "could not inspect config directory {}: {source}",
            config_dir.display()
        )),
    };
    let (dir_passed, dir_detail) = describe(dir_state);

    let file_state = match std::fs::read_to_string(paths.user_config_file()) {
        Ok(contents) => match toml::from_str::<toml::Value>(&contents) {
            Ok(_) => Ok("user config file parses as TOML".to_string()),
            Err(error) => Err(format!(
                "user config file {} is malformed: {error}",
                paths.user_config_file().display()
            )),
        },
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
            Ok("no user config file".to_string())
        }
        Err(source) => Err(format!(
            "could not read user config file {}: {source}",
            paths.user_config_file().display()
        )),
    };
    let (file_passed, file_detail) = describe(file_state);

    let gate_state = match JobsCoreGate::load(paths, cwd) {
        Ok(gate) => Ok(format!(
            "croc.jobs_core is {}",
            if gate.enabled { "enabled" } else { "disabled" }
        )),
        Err(error) => Err(format!("croc.jobs_core setting is invalid: {error}")),
    };
    let (gate_passed, gate_detail) = describe(gate_state);

    category(
        "config",
        vec![
            check("config-dir", dir_passed, dir_detail),
            check("config-file", file_passed, file_detail),
            check("gate", gate_passed, gate_detail),
        ],
    )
}

fn git_category(paths: &CrocPaths, cwd: &Path) -> DiagnosticCategory {
    let root_state = discover_git_root(cwd);
    let (root_passed, root_detail) = describe(root_state);

    let registry_state = match ProjectRegistry::new(paths.clone()).list() {
        Err(error) => Err(format!("project registry is unreadable: {error}")),
        Ok(projects) => {
            let stale: Vec<String> = projects
                .iter()
                .filter(|project| !project.path.is_dir())
                .map(|project| project.id.to_string())
                .collect();
            if stale.is_empty() {
                Ok(format!(
                    "{} project(s) registered, all paths present",
                    projects.len()
                ))
            } else {
                Err(format!(
                    "registered projects with missing paths: {}",
                    stale.join(", ")
                ))
            }
        }
    };
    let (registry_passed, registry_detail) = describe(registry_state);

    category(
        "git",
        vec![
            check("git-root", root_passed, root_detail),
            check("registry", registry_passed, registry_detail),
        ],
    )
}

fn discover_git_root(cwd: &Path) -> Result<String, String> {
    let repository = git2::Repository::discover(cwd)
        .map_err(|error| format!("cwd is not inside a Git repository: {error}"))?;
    match repository.workdir() {
        Some(workdir) => Ok(format!("Git worktree at {}", workdir.display())),
        None => Err("Git repository is bare; a worktree is required".to_string()),
    }
}

fn disk_category(paths: &CrocPaths, data_dir: &Path) -> DiagnosticCategory {
    let config_state = writable_probe(paths.config_dir(), "config");
    let (config_passed, config_detail) = describe(config_state);

    let data_state = if data_dir.as_os_str().is_empty() {
        Err("data directory could not be resolved".to_string())
    } else {
        writable_probe(data_dir, "data")
    };
    let (data_passed, data_detail) = describe(data_state);

    category(
        "disk",
        vec![
            check("config-writable", config_passed, config_detail),
            check("data-writable", data_passed, data_detail),
        ],
    )
}

/// Deterministic writability probe: create and remove a unique file inside
/// the directory. A missing directory fails with a setup hint.
fn writable_probe(dir: &Path, label: &str) -> Result<String, String> {
    let metadata = match std::fs::symlink_metadata(dir) {
        Ok(metadata) => metadata,
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!(
                "{label} directory {} does not exist; run `croc setup`",
                dir.display()
            ));
        }
        Err(source) => {
            return Err(format!(
                "could not inspect {label} directory {}: {source}",
                dir.display()
            ));
        }
    };
    if metadata.file_type().is_symlink() {
        return Err(format!(
            "{label} directory {} is a symlink; rejected",
            dir.display()
        ));
    }
    if !metadata.is_dir() {
        return Err(format!(
            "{label} path {} exists but is not a directory",
            dir.display()
        ));
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    let probe = dir.join(format!(".croc-write-probe-{}-{nanos}", std::process::id()));
    match std::fs::File::create(&probe) {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            Ok(format!("{label} directory {} is writable", dir.display()))
        }
        Err(source) => Err(format!(
            "{label} directory {} is not writable: {source}",
            dir.display()
        )),
    }
}

fn network_category(env: &EnvSnapshot) -> DiagnosticCategory {
    let proxy_keys = [
        "HTTPS_PROXY",
        "https_proxy",
        "HTTP_PROXY",
        "http_proxy",
        "ALL_PROXY",
        "all_proxy",
    ];
    let proxy_vars: Vec<(String, String)> = proxy_keys
        .iter()
        .filter_map(|key| {
            env.get(key)
                .map(|value| (key.to_string(), value.to_string()))
        })
        .collect();
    let proxy_state = if proxy_vars.is_empty() {
        Ok("no proxy variables set".to_string())
    } else {
        let malformed: Vec<String> = proxy_vars
            .iter()
            .filter(|(_, value)| !valid_proxy_url(value))
            .map(|(key, value)| format!("{key}={value}"))
            .collect();
        if malformed.is_empty() {
            let keys = proxy_vars
                .iter()
                .map(|(key, _)| key.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            Ok(format!("proxy variables parse as http(s) URLs: {keys}"))
        } else {
            Err(format!(
                "malformed proxy variables: {}",
                malformed.join(", ")
            ))
        }
    };
    let (proxy_passed, proxy_detail) = describe(proxy_state);

    let no_proxy_state = match env.get("NO_PROXY").or_else(|| env.get("no_proxy")) {
        None => Ok("no NO_PROXY variable set".to_string()),
        Some(value) if value.trim().is_empty() => Ok("NO_PROXY set but empty".to_string()),
        Some(value) => {
            let entries: Vec<&str> = value
                .split(|c| c == ',' || c == ' ')
                .filter(|entry| !entry.is_empty())
                .collect();
            let malformed: Vec<&str> = entries
                .iter()
                .filter(|entry| !valid_no_proxy_entry(entry))
                .copied()
                .collect();
            if malformed.is_empty() {
                Ok(format!("NO_PROXY lists {} host pattern(s)", entries.len()))
            } else {
                Err(format!(
                    "malformed NO_PROXY entries: {}",
                    malformed.join(", ")
                ))
            }
        }
    };
    let (no_proxy_passed, no_proxy_detail) = describe(no_proxy_state);

    category(
        "network",
        vec![
            check("proxy-env", proxy_passed, proxy_detail),
            check("no-proxy-env", no_proxy_passed, no_proxy_detail),
        ],
    )
}

/// Syntax check only: an http(s) URL with a non-empty host. Proxy
/// reachability is deliberately never probed (fixture-testing constraint).
fn valid_proxy_url(value: &str) -> bool {
    let Some(rest) = value
        .strip_prefix("http://")
        .or_else(|| value.strip_prefix("https://"))
    else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("");
    !host.is_empty() && !host.contains(char::is_whitespace)
}

/// Syntax check for one NO_PROXY entry: no whitespace, slash, or comma; a
/// leading wildcard is allowed only as `*.domain` or `.domain`.
fn valid_no_proxy_entry(entry: &str) -> bool {
    if entry.is_empty()
        || entry.contains(char::is_whitespace)
        || entry.contains('/')
        || entry.contains(',')
    {
        return false;
    }
    if let Some(rest) = entry.strip_prefix("*.") {
        !rest.is_empty() && !rest.contains('*')
    } else if entry.starts_with('.') {
        entry.len() > 1 && !entry.contains('*')
    } else {
        !entry.contains('*')
    }
}

// ---------------------------------------------------------------------------
// Feature reporting
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FeatureReport {
    pub product: &'static str,
    pub version: &'static str,
    pub features: Vec<FeatureEntry>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct FeatureEntry {
    pub id: &'static str,
    pub name: &'static str,
    pub status: FeatureStatus,
    pub issue: &'static str,
    pub summary: &'static str,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeatureStatus {
    Implemented,
}

/// The implemented Croc domain surfaces, with issue attribution. Only
/// implemented surfaces are listed; planned features are not advertised.
/// Kept sorted by id so reports are deterministic.
const IMPLEMENTED_FEATURES: &[FeatureEntry] = &[
    FeatureEntry {
        id: "job-lifecycle",
        name: "Job lifecycle",
        status: FeatureStatus::Implemented,
        issue: "CROC-022",
        summary: "Job commands and coordinator tools over one shared service and schema",
    },
    FeatureEntry {
        id: "job-store",
        name: "Job store",
        status: FeatureStatus::Implemented,
        issue: "CROC-021",
        summary: "Event-sourced durable job state with replay, idempotency, and owner epochs",
    },
    FeatureEntry {
        id: "project-registry",
        name: "Project registry",
        status: FeatureStatus::Implemented,
        issue: "CROC-020",
        summary: "Versioned project registration with locking, validation, and the jobs_core gate",
    },
    FeatureEntry {
        id: "setup-diagnostics",
        name: "Setup and diagnostics",
        status: FeatureStatus::Implemented,
        issue: "CROC-080",
        summary: "croc setup, doctor-style diagnostics, feature reporting, and generated completions",
    },
    FeatureEntry {
        id: "ship-report",
        name: "Ship report",
        status: FeatureStatus::Implemented,
        issue: "CROC-022",
        summary: "Versioned ship report schema and markdown renderer",
    },
];

/// Report the implemented Croc features and the runtime version.
pub fn report_features() -> FeatureReport {
    FeatureReport {
        product: "croc",
        version: xai_grok_version::VERSION,
        features: IMPLEMENTED_FEATURES.to_vec(),
    }
}

// ---------------------------------------------------------------------------
// Command registry, help, and completions
// ---------------------------------------------------------------------------

/// One command in the runtime `croc` command registry. Completions and help
/// are generated from this table; the pager's clap surface (CROC-020) will
/// consume it when wiring `croc ...` commands.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CommandDef {
    pub name: &'static str,
    pub summary: &'static str,
    pub subcommands: &'static [CommandDef],
}

const COMPLETION_SHELLS: &[CommandDef] = &[
    CommandDef {
        name: "bash",
        summary: "Generate a bash completion script",
        subcommands: &[],
    },
    CommandDef {
        name: "zsh",
        summary: "Generate a zsh completion script",
        subcommands: &[],
    },
    CommandDef {
        name: "fish",
        summary: "Generate a fish completion script",
        subcommands: &[],
    },
];

const JOB_SUBCOMMANDS: &[CommandDef] = &[
    CommandDef {
        name: "start",
        summary: "Create and start a job",
        subcommands: &[],
    },
    CommandDef {
        name: "show",
        summary: "Show a job's materialized state",
        subcommands: &[],
    },
    CommandDef {
        name: "pause",
        summary: "Pause a running job",
        subcommands: &[],
    },
    CommandDef {
        name: "resume",
        summary: "Resume a paused job",
        subcommands: &[],
    },
    CommandDef {
        name: "cancel",
        summary: "Cancel a job from any non-terminal state",
        subcommands: &[],
    },
    CommandDef {
        name: "artifacts",
        summary: "List a job's artifacts",
        subcommands: &[],
    },
    CommandDef {
        name: "list",
        summary: "List all jobs with current state",
        subcommands: &[],
    },
];

const ROOT_COMMANDS: &[CommandDef] = &[
    CommandDef {
        name: "setup",
        summary: "Create Croc's configuration and data directories",
        subcommands: &[],
    },
    CommandDef {
        name: "doctor",
        summary: "Run environment diagnostics and print a health report",
        subcommands: &[],
    },
    CommandDef {
        name: "features",
        summary: "List implemented Croc features",
        subcommands: &[],
    },
    CommandDef {
        name: "completions",
        summary: "Generate shell completion scripts",
        subcommands: COMPLETION_SHELLS,
    },
    CommandDef {
        name: "help",
        summary: "Show help generated from the command registry",
        subcommands: &[],
    },
    CommandDef {
        name: "job",
        summary: "Manage Croc jobs",
        subcommands: JOB_SUBCOMMANDS,
    },
];

/// The runtime command definitions for the `croc` command surface.
pub fn command_registry() -> &'static [CommandDef] {
    ROOT_COMMANDS
}

/// Render `croc help` from the command registry.
pub fn generate_help() -> String {
    let mut out = String::new();
    out.push_str("croc — Croc build agent CLI\n\nUSAGE:\n  croc <command> [args]\n\nCOMMANDS:\n");
    render_commands(&mut out, ROOT_COMMANDS, 2);
    out
}

fn render_commands(out: &mut String, commands: &[CommandDef], depth: usize) {
    let indent = "  ".repeat(depth);
    let width = commands.iter().map(|def| def.name.len()).max().unwrap_or(0);
    for def in commands {
        out.push_str(&indent);
        out.push_str(&format!("{0:<1$}  {2}\n", def.name, width, def.summary));
        if !def.subcommands.is_empty() {
            render_commands(out, def.subcommands, depth + 1);
        }
    }
}

impl CommandDef {
    /// Mechanical projection of one registry entry into a clap command tree.
    fn to_clap(&self) -> clap::Command {
        let mut command = clap::Command::new(self.name).about(self.summary);
        for subcommand in self.subcommands {
            command = command.subcommand(subcommand.to_clap());
        }
        command
    }
}

/// The shells whose completion scripts `croc completions` can generate.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ShellType {
    Bash,
    Zsh,
    Fish,
}

impl ShellType {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "bash" => Some(Self::Bash),
            "zsh" => Some(Self::Zsh),
            "fish" => Some(Self::Fish),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::Zsh => "zsh",
            Self::Fish => "fish",
        }
    }
}

impl fmt::Display for ShellType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl From<ShellType> for clap_complete::Shell {
    fn from(value: ShellType) -> Self {
        match value {
            ShellType::Bash => clap_complete::Shell::Bash,
            ShellType::Zsh => clap_complete::Shell::Zsh,
            ShellType::Fish => clap_complete::Shell::Fish,
        }
    }
}

/// The `croc` command tree as a clap command, projected from the registry.
/// Side-effect free, like the pager's completions command.
fn clap_command() -> clap::Command {
    let mut root = clap::Command::new("croc")
        .version(xai_grok_version::VERSION)
        .about("Croc build agent CLI")
        // `help` is a registry command rendered from the same definitions;
        // keep clap from auto-adding a second one.
        .disable_help_subcommand(true);
    for def in ROOT_COMMANDS {
        root = root.subcommand(def.to_clap());
    }
    root
}

/// Generate the completion script for one shell, from the command registry.
pub fn generate_shell_completions(shell: ShellType) -> String {
    let mut command = clap_command();
    let mut buffer = Vec::new();
    let shell: clap_complete::Shell = shell.into();
    clap_complete::generate(shell, &mut command, "croc", &mut buffer);
    // clap_complete output is generated from Rust strings, so this is
    // unreachable in practice; fall back to the raw bytes rather than panic.
    String::from_utf8(buffer).unwrap_or_default()
}
