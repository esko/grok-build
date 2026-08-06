//! Croc's versioned project registry and temporary C1 feature gate.
//!
//! This module deliberately lives at the existing configuration boundary. The shell re-exports
//! it as a Croc domain surface; no service, scheduler, or second runtime owns this state.

use fs2::FileExt as _;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::thread;
use std::time::Duration;

const REGISTRY_SCHEMA_VERSION: u32 = 1;
const PROJECT_DEFAULTS_SCHEMA_VERSION: u32 = 1;
const LOCK_ATTEMPTS: usize = 50;
const LOCK_RETRY_DELAY: Duration = Duration::from_millis(20);
const MAX_PARALLEL_WRITERS: u16 = 1024;

/// Files owned by Croc beneath the platform's XDG configuration root.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CrocPaths {
    config_dir: PathBuf,
}

impl CrocPaths {
    /// Resolve `$XDG_CONFIG_HOME/croc`, or the platform config directory plus `croc`.
    pub fn from_env() -> Result<Self, RegistryError> {
        let base = match std::env::var_os("XDG_CONFIG_HOME") {
            Some(value) if !value.is_empty() => {
                let path = PathBuf::from(value);
                if !path.is_absolute() {
                    return Err(RegistryError::InvalidConfigRoot(path));
                }
                path
            }
            _ => dirs::config_dir().ok_or(RegistryError::ConfigRootUnavailable)?,
        };
        Ok(Self::new(base.join("croc")))
    }

    /// Construct explicit Croc paths. Intended for deterministic callers and tests.
    pub fn new(config_dir: PathBuf) -> Self {
        Self { config_dir }
    }

    pub fn config_dir(&self) -> &Path {
        &self.config_dir
    }

    pub fn registry_file(&self) -> PathBuf {
        self.config_dir.join("projects.toml")
    }

    pub fn registry_lock_file(&self) -> PathBuf {
        self.config_dir.join("projects.toml.lock")
    }

    pub fn user_config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }
}

/// Stable, user-chosen project identity.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize)]
#[serde(transparent)]
pub struct ProjectId(String);

impl ProjectId {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn validate(value: &str) -> bool {
        let bytes = value.as_bytes();
        (1..=63).contains(&bytes.len())
            && ascii_lowercase_or_digit(bytes[0])
            && bytes
                .iter()
                .all(|byte| ascii_lowercase_or_digit(*byte) || matches!(byte, b'.' | b'_' | b'-'))
    }
}

fn ascii_lowercase_or_digit(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit()
}

impl fmt::Display for ProjectId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for ProjectId {
    type Err = RegistryError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        if Self::validate(value) {
            Ok(Self(value.to_owned()))
        } else {
            Err(RegistryError::InvalidProjectId(value.to_owned()))
        }
    }
}

impl<'de> Deserialize<'de> for ProjectId {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let value = String::deserialize(deserializer)?;
        Self::from_str(&value).map_err(serde::de::Error::custom)
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProjectRisk {
    Low,
    #[default]
    Medium,
    High,
}

impl fmt::Display for ProjectRisk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        })
    }
}

impl FromStr for ProjectRisk {
    type Err = RegistryError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "low" => Ok(Self::Low),
            "medium" => Ok(Self::Medium),
            "high" => Ok(Self::High),
            _ => Err(RegistryError::InvalidRisk(value.to_owned())),
        }
    }
}

/// Exact process argument vector. No implicit shell is retained or executed.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub struct CommandArgv(Vec<String>);

impl CommandArgv {
    pub fn new(argv: Vec<String>) -> Result<Self, RegistryError> {
        validate_argv(&argv)?;
        Ok(Self(argv))
    }

    pub fn as_slice(&self) -> &[String] {
        &self.0
    }
}

impl<'de> Deserialize<'de> for CommandArgv {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Wire {
            Argv(Vec<String>),
            Convenience(String),
        }

        let argv = match Wire::deserialize(deserializer)? {
            Wire::Argv(argv) => argv,
            Wire::Convenience(command) => shlex::split(&command)
                .ok_or_else(|| serde::de::Error::custom("command has malformed shell quoting"))?,
        };
        CommandArgv::new(argv).map_err(serde::de::Error::custom)
    }
}

fn validate_argv(argv: &[String]) -> Result<(), RegistryError> {
    if argv.is_empty() || argv[0].is_empty() || argv.iter().any(|arg| arg.contains('\0')) {
        return Err(RegistryError::InvalidCommandArgv);
    }
    Ok(())
}

fn valid_command_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && name
            .bytes()
            .all(|byte| ascii_lowercase_or_digit(byte) || matches!(byte, b'.' | b'_' | b'-'))
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
#[serde(transparent)]
pub struct ProjectCommands(BTreeMap<String, CommandArgv>);

impl ProjectCommands {
    pub fn new(entries: BTreeMap<String, CommandArgv>) -> Result<Self, RegistryError> {
        if let Some(name) = entries.keys().find(|name| !valid_command_name(name)) {
            return Err(RegistryError::InvalidCommandName(name.clone()));
        }
        Ok(Self(entries))
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &CommandArgv)> {
        self.0.iter().map(|(name, argv)| (name.as_str(), argv))
    }

    pub fn get(&self, name: &str) -> Option<&CommandArgv> {
        self.0.get(name)
    }

    fn validate(&self) -> Result<(), RegistryError> {
        for (name, argv) in &self.0 {
            if !valid_command_name(name) {
                return Err(RegistryError::InvalidCommandName(name.clone()));
            }
            validate_argv(argv.as_slice())?;
        }
        Ok(())
    }

    fn fill_missing(&mut self, defaults: Self) {
        for (name, command) in defaults.0 {
            self.0.entry(name).or_insert(command);
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct InitialProjectPolicy {
    pub auto_merge: bool,
    pub max_parallel_writers: u16,
    pub allow_network: bool,
}

impl Default for InitialProjectPolicy {
    fn default() -> Self {
        Self {
            auto_merge: false,
            max_parallel_writers: 1,
            allow_network: false,
        }
    }
}

impl InitialProjectPolicy {
    fn validate(&self) -> Result<(), RegistryError> {
        if self.max_parallel_writers == 0 || self.max_parallel_writers > MAX_PARALLEL_WRITERS {
            return Err(RegistryError::InvalidWriterLimit(self.max_parallel_writers));
        }
        Ok(())
    }

    fn narrow(&mut self, defaults: ProjectPolicyDefaults) {
        if let Some(auto_merge) = defaults.auto_merge {
            self.auto_merge &= auto_merge;
        }
        if let Some(limit) = defaults.max_parallel_writers {
            self.max_parallel_writers = self.max_parallel_writers.min(limit);
        }
        if let Some(allow_network) = defaults.allow_network {
            self.allow_network &= allow_network;
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RegisteredProject {
    pub id: ProjectId,
    pub path: PathBuf,
    pub default_branch: String,
    #[serde(default)]
    pub risk: ProjectRisk,
    #[serde(default)]
    pub commands: ProjectCommands,
    #[serde(default)]
    pub policy: InitialProjectPolicy,
}

impl RegisteredProject {
    fn validate_stored(&self) -> Result<(), RegistryError> {
        if !self.path.is_absolute() {
            return Err(RegistryError::StoredPathNotAbsolute(self.path.clone()));
        }
        validate_branch(&self.default_branch)?;
        self.commands.validate()?;
        self.policy.validate()
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
struct RegistryDocument {
    schema_version: u32,
    #[serde(default)]
    project: Vec<RegisteredProject>,
}

impl Default for RegistryDocument {
    fn default() -> Self {
        Self {
            schema_version: REGISTRY_SCHEMA_VERSION,
            project: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ProjectPolicyDefaults {
    auto_merge: Option<bool>,
    max_parallel_writers: Option<u16>,
    allow_network: Option<bool>,
}

impl ProjectPolicyDefaults {
    fn validate(&self) -> Result<(), RegistryError> {
        if let Some(limit) = self.max_parallel_writers
            && (limit == 0 || limit > MAX_PARALLEL_WRITERS)
        {
            return Err(RegistryError::InvalidWriterLimit(limit));
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProjectDefaultsDocument {
    schema_version: u32,
    #[serde(default)]
    commands: ProjectCommands,
    #[serde(default)]
    policy: ProjectPolicyDefaults,
}

/// A validated registration plus the canonical cwd authorized for later workflow use.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ResolvedProject {
    #[serde(flatten)]
    pub project: RegisteredProject,
    pub canonical_cwd: PathBuf,
}

#[derive(Clone, Debug)]
pub struct AddProjectRequest {
    pub id: ProjectId,
    pub path: PathBuf,
    pub default_branch: Option<String>,
    pub risk: ProjectRisk,
}

/// File-backed project registry. Cloneable stores coordinate through the lock file.
#[derive(Clone, Debug)]
pub struct ProjectRegistry {
    paths: CrocPaths,
    lock_attempts: usize,
    lock_retry_delay: Duration,
}

impl ProjectRegistry {
    pub fn new(paths: CrocPaths) -> Self {
        Self {
            paths,
            lock_attempts: LOCK_ATTEMPTS,
            lock_retry_delay: LOCK_RETRY_DELAY,
        }
    }

    pub fn paths(&self) -> &CrocPaths {
        &self.paths
    }

    pub fn list(&self) -> Result<Vec<RegisteredProject>, RegistryError> {
        Ok(self.load_document()?.project)
    }

    pub fn add(&self, request: AddProjectRequest) -> Result<RegisteredProject, RegistryError> {
        let canonical_root = discover_git_root(&request.path)?;
        let default_branch = match request.default_branch {
            Some(branch) => branch,
            None => discover_default_branch(&canonical_root).unwrap_or_else(|| "main".to_owned()),
        };
        validate_branch(&default_branch)?;
        let candidate = RegisteredProject {
            id: request.id,
            path: canonical_root,
            default_branch,
            risk: request.risk,
            commands: ProjectCommands::default(),
            policy: InitialProjectPolicy::default(),
        };
        candidate.validate_stored()?;

        self.ensure_config_dir()?;
        let _lock = self.acquire_lock()?;
        let mut document = self.load_document()?;
        if document
            .project
            .iter()
            .any(|project| project.id == candidate.id)
        {
            return Err(RegistryError::DuplicateProjectId(candidate.id.to_string()));
        }
        if let Some(existing) = document
            .project
            .iter()
            .find(|project| project.path == candidate.path)
        {
            return Err(RegistryError::DuplicateProjectRoot {
                path: candidate.path.clone(),
                existing_id: existing.id.to_string(),
            });
        }
        document.project.push(candidate.clone());
        document
            .project
            .sort_by(|left, right| left.id.cmp(&right.id));
        self.write_document(&document)?;
        Ok(candidate)
    }

    pub fn show(&self, id: &ProjectId) -> Result<ResolvedProject, RegistryError> {
        let project = self.find(id)?;
        let canonical_root = validate_registered_root(&project)?;
        let project = apply_project_defaults(project, &canonical_root)?;
        Ok(ResolvedProject {
            project,
            canonical_cwd: canonical_root,
        })
    }

    pub fn resolve_cwd(
        &self,
        id: &ProjectId,
        requested_cwd: &Path,
    ) -> Result<ResolvedProject, RegistryError> {
        let project = self.find(id)?;
        let canonical_root = validate_registered_root(&project)?;
        if requested_cwd
            .components()
            .any(|component| component == std::path::Component::ParentDir)
        {
            return Err(RegistryError::LexicalParentRejected(
                requested_cwd.to_path_buf(),
            ));
        }
        let canonical_cwd = canonicalize_directory(requested_cwd)?;
        if !canonical_cwd.starts_with(&canonical_root) {
            return Err(RegistryError::PathEscape {
                root: canonical_root,
                requested: canonical_cwd,
            });
        }
        let discovered = discover_git_root(&canonical_cwd)?;
        if discovered != canonical_root {
            return Err(RegistryError::RepositoryMismatch {
                registered: canonical_root,
                discovered,
            });
        }
        let project = apply_project_defaults(project, &canonical_root)?;
        Ok(ResolvedProject {
            project,
            canonical_cwd,
        })
    }

    pub fn validate(&self, id: &ProjectId) -> Result<ResolvedProject, RegistryError> {
        self.show(id)
    }

    pub fn validate_all(&self) -> Result<Vec<ResolvedProject>, RegistryError> {
        self.list()?
            .into_iter()
            .map(|project| self.validate(&project.id))
            .collect()
    }

    /// Resolve the registered project owning `cwd`, rejecting unregistered repositories even when
    /// their names share a prefix with a registered root.
    pub fn resolve_registered_cwd(&self, cwd: &Path) -> Result<ResolvedProject, RegistryError> {
        let canonical_cwd = canonicalize_directory(cwd)?;
        let discovered_root = discover_git_root(&canonical_cwd)?;
        let project = self
            .list()?
            .into_iter()
            .find(|project| project.path == discovered_root)
            .ok_or_else(|| RegistryError::UnregisteredRepository(discovered_root.clone()))?;
        self.resolve_cwd(&project.id, &canonical_cwd)
    }

    fn find(&self, id: &ProjectId) -> Result<RegisteredProject, RegistryError> {
        self.load_document()?
            .project
            .into_iter()
            .find(|project| &project.id == id)
            .ok_or_else(|| RegistryError::UnknownProject(id.to_string()))
    }

    fn ensure_config_dir(&self) -> Result<(), RegistryError> {
        std::fs::create_dir_all(self.paths.config_dir()).map_err(|source| RegistryError::Io {
            path: self.paths.config_dir().to_path_buf(),
            source,
        })?;
        reject_symlink_or_non_directory(self.paths.config_dir())
    }

    fn load_document(&self) -> Result<RegistryDocument, RegistryError> {
        reject_config_root_if_present(self.paths.config_dir())?;
        let path = self.paths.registry_file();
        let Some(contents) = read_regular_file_if_present(&path)? else {
            return Ok(RegistryDocument::default());
        };
        let mut document: RegistryDocument =
            toml::from_str(&contents).map_err(|source| RegistryError::MalformedToml {
                path: path.clone(),
                detail: source.to_string(),
            })?;
        if document.schema_version != REGISTRY_SCHEMA_VERSION {
            return Err(RegistryError::UnsupportedSchema {
                path,
                found: document.schema_version,
                supported: REGISTRY_SCHEMA_VERSION,
            });
        }
        validate_document(&document)?;
        document
            .project
            .sort_by(|left, right| left.id.cmp(&right.id));
        Ok(document)
    }

    fn write_document(&self, document: &RegistryDocument) -> Result<(), RegistryError> {
        let contents =
            toml::to_string_pretty(document).map_err(|source| RegistryError::MalformedToml {
                path: self.paths.registry_file(),
                detail: source.to_string(),
            })?;
        crate::fs_atomic::write_atomically(&self.paths.registry_file(), &contents, Some(0o600))
            .map_err(|source| RegistryError::Io {
                path: self.paths.registry_file(),
                source,
            })
    }

    fn acquire_lock(&self) -> Result<File, RegistryError> {
        let path = self.paths.registry_lock_file();
        reject_symlink_if_present(&path)?;
        let mut options = OpenOptions::new();
        options.create(true).write(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let file = options.open(&path).map_err(|source| RegistryError::Io {
            path: path.clone(),
            source,
        })?;
        for attempt in 0..self.lock_attempts {
            match file.try_lock_exclusive() {
                Ok(()) => return Ok(file),
                Err(source) if source.kind() == io::ErrorKind::WouldBlock => {
                    if attempt + 1 < self.lock_attempts {
                        thread::sleep(self.lock_retry_delay);
                    }
                }
                Err(source) => {
                    return Err(RegistryError::Io {
                        path: path.clone(),
                        source,
                    });
                }
            }
        }
        Err(RegistryError::LockTimeout {
            path,
            attempts: self.lock_attempts,
        })
    }

    #[cfg(test)]
    fn with_lock_policy(mut self, attempts: usize, retry_delay: Duration) -> Self {
        self.lock_attempts = attempts;
        self.lock_retry_delay = retry_delay;
        self
    }
}

fn validate_document(document: &RegistryDocument) -> Result<(), RegistryError> {
    let mut ids = BTreeSet::new();
    let mut roots = BTreeMap::new();
    for project in &document.project {
        project.validate_stored()?;
        let canonical_root = validate_registered_root(project)?;
        if !ids.insert(project.id.clone()) {
            return Err(RegistryError::DuplicateProjectId(project.id.to_string()));
        }
        if let Some(existing_id) = roots.insert(canonical_root.clone(), project.id.clone()) {
            return Err(RegistryError::DuplicateProjectRoot {
                path: canonical_root,
                existing_id: existing_id.to_string(),
            });
        }
    }
    Ok(())
}

fn validate_registered_root(project: &RegisteredProject) -> Result<PathBuf, RegistryError> {
    project.validate_stored()?;
    let canonical = canonicalize_directory(&project.path)
        .map_err(|_| RegistryError::StaleProjectPath(project.path.clone()))?;
    if canonical != project.path {
        return Err(RegistryError::StaleProjectPath(project.path.clone()));
    }
    let discovered = discover_git_root(&canonical)
        .map_err(|_| RegistryError::StaleProjectPath(project.path.clone()))?;
    if discovered != canonical {
        return Err(RegistryError::StaleProjectPath(project.path.clone()));
    }
    Ok(canonical)
}

fn canonicalize_directory(path: &Path) -> Result<PathBuf, RegistryError> {
    let canonical = dunce::canonicalize(path).map_err(|source| RegistryError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let metadata = std::fs::metadata(&canonical).map_err(|source| RegistryError::Io {
        path: canonical.clone(),
        source,
    })?;
    if !metadata.is_dir() {
        return Err(RegistryError::NotDirectory(canonical));
    }
    if canonical.to_str().is_none() {
        return Err(RegistryError::NonUtf8Path(canonical));
    }
    Ok(canonical)
}

fn discover_git_root(path: &Path) -> Result<PathBuf, RegistryError> {
    let canonical = canonicalize_directory(path)?;
    let repository = git2::Repository::discover(&canonical)
        .map_err(|_| RegistryError::NotGitRepository(canonical.clone()))?;
    let workdir = repository
        .workdir()
        .ok_or_else(|| RegistryError::BareRepository(canonical.clone()))?;
    canonicalize_directory(workdir)
}

fn discover_default_branch(root: &Path) -> Option<String> {
    let repository = git2::Repository::open(root).ok()?;
    if let Ok(origin_head) = repository.find_reference("refs/remotes/origin/HEAD")
        && let Some(target) = origin_head.symbolic_target()
        && let Some(branch) = target.strip_prefix("refs/remotes/origin/")
        && validate_branch(branch).is_ok()
    {
        return Some(branch.to_owned());
    }
    let head = repository.head().ok()?;
    let branch = head.shorthand()?;
    validate_branch(branch).ok()?;
    Some(branch.to_owned())
}

fn validate_branch(branch: &str) -> Result<(), RegistryError> {
    if branch.is_empty() || !git2::Reference::is_valid_name(&format!("refs/heads/{branch}")) {
        return Err(RegistryError::InvalidDefaultBranch(branch.to_owned()));
    }
    Ok(())
}

fn apply_project_defaults(
    mut project: RegisteredProject,
    canonical_root: &Path,
) -> Result<RegisteredProject, RegistryError> {
    let croc_dir = canonical_root.join(".croc");
    if let Ok(metadata) = std::fs::symlink_metadata(&croc_dir)
        && metadata.file_type().is_symlink()
    {
        return Err(RegistryError::SymlinkRejected(croc_dir));
    }
    let path = croc_dir.join("project.toml");
    let Some(contents) = read_regular_file_if_present(&path)? else {
        return Ok(project);
    };
    let defaults: ProjectDefaultsDocument =
        toml::from_str(&contents).map_err(|source| RegistryError::MalformedToml {
            path: path.clone(),
            detail: source.to_string(),
        })?;
    if defaults.schema_version != PROJECT_DEFAULTS_SCHEMA_VERSION {
        return Err(RegistryError::UnsupportedSchema {
            path,
            found: defaults.schema_version,
            supported: PROJECT_DEFAULTS_SCHEMA_VERSION,
        });
    }
    defaults.commands.validate()?;
    defaults.policy.validate()?;
    project.commands.fill_missing(defaults.commands);
    project.policy.narrow(defaults.policy);
    project.policy.validate()?;
    Ok(project)
}

fn read_regular_file_if_present(path: &Path) -> Result<Option<String>, RegistryError> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() {
                return Err(RegistryError::SymlinkRejected(path.to_path_buf()));
            }
            if !metadata.is_file() {
                return Err(RegistryError::NotRegularFile(path.to_path_buf()));
            }
        }
        Err(source) if source.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(source) => {
            return Err(RegistryError::Io {
                path: path.to_path_buf(),
                source,
            });
        }
    }
    std::fs::read_to_string(path)
        .map(Some)
        .map_err(|source| RegistryError::Io {
            path: path.to_path_buf(),
            source,
        })
}

fn reject_symlink_if_present(path: &Path) -> Result<(), RegistryError> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            Err(RegistryError::SymlinkRejected(path.to_path_buf()))
        }
        Ok(_) => Ok(()),
        Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(RegistryError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

fn reject_symlink_or_non_directory(path: &Path) -> Result<(), RegistryError> {
    let metadata = std::fs::symlink_metadata(path).map_err(|source| RegistryError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    if metadata.file_type().is_symlink() {
        return Err(RegistryError::SymlinkRejected(path.to_path_buf()));
    }
    if !metadata.is_dir() {
        return Err(RegistryError::NotDirectory(path.to_path_buf()));
    }
    Ok(())
}

fn reject_config_root_if_present(path: &Path) -> Result<(), RegistryError> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            Err(RegistryError::SymlinkRejected(path.to_path_buf()))
        }
        Ok(metadata) if !metadata.is_dir() => Err(RegistryError::NotDirectory(path.to_path_buf())),
        Ok(_) => Ok(()),
        Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(source) => Err(RegistryError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GateSource {
    BuiltIn,
    UserConfig,
    ProjectConfig,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct JobsCoreGate {
    pub enabled: bool,
    pub source: GateSource,
}

impl JobsCoreGate {
    pub fn load(paths: &CrocPaths, cwd: &Path) -> Result<Self, RegistryError> {
        reject_config_root_if_present(paths.config_dir())?;
        let mut decision = Self {
            enabled: false,
            source: GateSource::BuiltIn,
        };
        if let Some(enabled) = read_jobs_core_setting(&paths.user_config_file())? {
            decision = Self {
                enabled,
                source: GateSource::UserConfig,
            };
        }
        if let Ok(root) = discover_git_root(cwd) {
            let croc_dir = root.join(".croc");
            if let Ok(metadata) = std::fs::symlink_metadata(&croc_dir)
                && metadata.file_type().is_symlink()
            {
                return Err(RegistryError::SymlinkRejected(croc_dir));
            }
            if let Some(enabled) = read_jobs_core_setting(&croc_dir.join("config.toml"))? {
                decision = Self {
                    enabled,
                    source: GateSource::ProjectConfig,
                };
            }
        }
        Ok(decision)
    }

    pub fn require_enabled(&self) -> Result<(), RegistryError> {
        if self.enabled {
            Ok(())
        } else {
            Err(RegistryError::JobsCoreDisabled)
        }
    }
}

fn read_jobs_core_setting(path: &Path) -> Result<Option<bool>, RegistryError> {
    let Some(contents) = read_regular_file_if_present(path)? else {
        return Ok(None);
    };
    let root: toml::Value =
        toml::from_str(&contents).map_err(|source| RegistryError::MalformedToml {
            path: path.to_path_buf(),
            detail: source.to_string(),
        })?;
    let Some(croc) = root.get("croc") else {
        return Ok(None);
    };
    let Some(table) = croc.as_table() else {
        return Err(RegistryError::InvalidJobsCoreSetting(path.to_path_buf()));
    };
    let Some(value) = table.get("jobs_core") else {
        return Ok(None);
    };
    value
        .as_bool()
        .map(Some)
        .ok_or_else(|| RegistryError::InvalidJobsCoreSetting(path.to_path_buf()))
}

#[derive(Debug, thiserror::Error)]
pub enum RegistryError {
    #[error("Croc configuration root is unavailable")]
    ConfigRootUnavailable,
    #[error("XDG_CONFIG_HOME must be absolute, got {0}")]
    InvalidConfigRoot(PathBuf),
    #[error("invalid project ID `{0}`; expected [a-z0-9][a-z0-9._-]{{0,62}}")]
    InvalidProjectId(String),
    #[error("invalid project risk `{0}`; expected low, medium, or high")]
    InvalidRisk(String),
    #[error("invalid default branch `{0}`")]
    InvalidDefaultBranch(String),
    #[error("invalid command argument vector")]
    InvalidCommandArgv,
    #[error("invalid command name `{0}`")]
    InvalidCommandName(String),
    #[error("max_parallel_writers must be between 1 and {MAX_PARALLEL_WRITERS}, got {0}")]
    InvalidWriterLimit(u16),
    #[error("project ID `{0}` is already registered")]
    DuplicateProjectId(String),
    #[error("project root {path} is already registered as `{existing_id}`")]
    DuplicateProjectRoot { path: PathBuf, existing_id: String },
    #[error("project `{0}` is not registered")]
    UnknownProject(String),
    #[error("Git repository is not registered: {0}")]
    UnregisteredRepository(PathBuf),
    #[error("path is not a directory: {0}")]
    NotDirectory(PathBuf),
    #[error("path is not a Git repository: {0}")]
    NotGitRepository(PathBuf),
    #[error("bare Git repositories cannot be registered: {0}")]
    BareRepository(PathBuf),
    #[error("project path is not valid UTF-8: {0:?}")]
    NonUtf8Path(PathBuf),
    #[error("stored project path is not absolute: {0}")]
    StoredPathNotAbsolute(PathBuf),
    #[error("registered project path is missing, moved, or no longer its Git root: {0}")]
    StaleProjectPath(PathBuf),
    #[error("requested cwd contains a lexical `..` component: {0}")]
    LexicalParentRejected(PathBuf),
    #[error("requested cwd {requested} escapes registered root {root}")]
    PathEscape { root: PathBuf, requested: PathBuf },
    #[error("requested cwd resolves to Git root {discovered}, not registered root {registered}")]
    RepositoryMismatch {
        registered: PathBuf,
        discovered: PathBuf,
    },
    #[error("symlinked Croc state or policy file is rejected: {0}")]
    SymlinkRejected(PathBuf),
    #[error("expected regular file: {0}")]
    NotRegularFile(PathBuf),
    #[error("unsupported schema version {found} in {path}; supported version is {supported}")]
    UnsupportedSchema {
        path: PathBuf,
        found: u32,
        supported: u32,
    },
    #[error("malformed TOML in {path}: {detail}")]
    MalformedToml { path: PathBuf, detail: String },
    #[error("invalid croc.jobs_core setting in {0}; expected a boolean")]
    InvalidJobsCoreSetting(PathBuf),
    #[error("Croc jobs core is disabled; set `croc.jobs_core = true` in Croc configuration")]
    JobsCoreDisabled,
    #[error("timed out acquiring project-registry lock {path} after {attempts} attempts")]
    LockTimeout { path: PathBuf, attempts: usize },
    #[error("I/O error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;

    fn init_repo(path: &Path) {
        std::fs::create_dir_all(path).unwrap();
        git2::Repository::init(path).unwrap();
    }

    fn registry_at(temp: &tempfile::TempDir) -> ProjectRegistry {
        ProjectRegistry::new(CrocPaths::new(temp.path().join("xdg/croc")))
    }

    fn request(id: &str, path: &Path) -> AddProjectRequest {
        AddProjectRequest {
            id: id.parse().unwrap(),
            path: path.to_path_buf(),
            default_branch: Some("main".to_owned()),
            risk: ProjectRisk::Medium,
        }
    }

    #[test]
    fn croc_project_registry_paths_with_spaces_and_argv_roundtrip() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repository with spaces");
        init_repo(&repo);
        std::fs::create_dir_all(repo.join("src/nested")).unwrap();
        std::fs::create_dir_all(repo.join(".croc")).unwrap();
        std::fs::write(
            repo.join(".croc/project.toml"),
            r#"schema_version = 1
[commands]
test = "cargo test --workspace"
lint = ["cargo", "clippy", "--workspace", "--", "-D", "warnings"]
[policy]
max_parallel_writers = 1
allow_network = false
"#,
        )
        .unwrap();

        let registry = registry_at(&temp);
        let added = registry
            .add(request("space-repo", &repo.join("src")))
            .unwrap();
        assert_eq!(added.path, dunce::canonicalize(&repo).unwrap());
        let resolved = registry
            .resolve_cwd(&"space-repo".parse().unwrap(), &repo.join("src/nested"))
            .unwrap();
        assert_eq!(resolved.project.id.as_str(), "space-repo");
        assert_eq!(
            resolved.canonical_cwd,
            dunce::canonicalize(repo.join("src/nested")).unwrap()
        );
        assert_eq!(
            resolved.project.commands.get("test").unwrap().as_slice(),
            ["cargo", "test", "--workspace"]
        );
        assert_eq!(
            resolved.project.commands.get("lint").unwrap().as_slice(),
            ["cargo", "clippy", "--workspace", "--", "-D", "warnings"]
        );

        let stored = std::fs::read_to_string(registry.paths().registry_file()).unwrap();
        assert!(stored.contains("schema_version = 1"));
        assert!(stored.contains("repository with spaces"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(
                std::fs::metadata(registry.paths().registry_file())
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn croc_project_registry_rejects_duplicate_ids_and_roots() {
        let temp = tempfile::tempdir().unwrap();
        let first = temp.path().join("first");
        let second = temp.path().join("second");
        init_repo(&first);
        init_repo(&second);
        let registry = registry_at(&temp);
        registry.add(request("api", &first)).unwrap();
        assert!(matches!(
            registry.add(request("api", &second)),
            Err(RegistryError::DuplicateProjectId(_))
        ));
        assert!(matches!(
            registry.add(request("other", &first)),
            Err(RegistryError::DuplicateProjectRoot { .. })
        ));
        assert_eq!(registry.list().unwrap().len(), 1);
    }

    #[test]
    fn croc_project_registry_rejects_missing_non_git_bare_and_stale_paths() {
        let temp = tempfile::tempdir().unwrap();
        let registry = registry_at(&temp);
        let missing = temp.path().join("missing");
        assert!(matches!(
            registry.add(request("missing", &missing)),
            Err(RegistryError::Io { .. })
        ));
        let plain = temp.path().join("plain");
        std::fs::create_dir(&plain).unwrap();
        assert!(matches!(
            registry.add(request("plain", &plain)),
            Err(RegistryError::NotGitRepository(_))
        ));
        let bare = temp.path().join("bare.git");
        git2::Repository::init_bare(&bare).unwrap();
        assert!(matches!(
            registry.add(request("bare", &bare)),
            Err(RegistryError::BareRepository(_))
        ));

        let repo = temp.path().join("stale");
        init_repo(&repo);
        registry.add(request("stale", &repo)).unwrap();
        std::fs::rename(&repo, temp.path().join("moved")).unwrap();
        assert!(matches!(
            registry.validate(&"stale".parse().unwrap()),
            Err(RegistryError::StaleProjectPath(_))
        ));
    }

    #[test]
    fn croc_project_registry_rejects_escape_neighbor_and_prefix_collision() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        let neighbor = temp.path().join("repo-other");
        init_repo(&repo);
        init_repo(&neighbor);
        let registry = registry_at(&temp);
        registry.add(request("repo", &repo)).unwrap();

        for outside in [&neighbor, temp.path()] {
            assert!(matches!(
                registry.resolve_cwd(&"repo".parse().unwrap(), outside),
                Err(RegistryError::PathEscape { .. })
            ));
        }
        assert!(matches!(
            registry.resolve_cwd(&"repo".parse().unwrap(), &repo.join("../repo-other")),
            Err(RegistryError::LexicalParentRejected(_))
        ));
        std::fs::create_dir(repo.join("sub")).unwrap();
        assert!(matches!(
            registry.resolve_cwd(&"repo".parse().unwrap(), &repo.join("sub/../sub")),
            Err(RegistryError::LexicalParentRejected(_))
        ));
        assert!(matches!(
            registry.resolve_registered_cwd(&neighbor),
            Err(RegistryError::UnregisteredRepository(_))
        ));

        let nested = repo.join("vendor/nested");
        init_repo(&nested);
        assert!(matches!(
            registry.resolve_cwd(&"repo".parse().unwrap(), &nested),
            Err(RegistryError::RepositoryMismatch { .. })
        ));
    }

    #[cfg(unix)]
    #[test]
    fn croc_project_registry_rejects_symlink_escape_and_symlinked_policy() {
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        let outside = temp.path().join("outside");
        init_repo(&repo);
        std::fs::create_dir(&outside).unwrap();
        symlink(&outside, repo.join("escape")).unwrap();
        let registry = registry_at(&temp);
        registry.add(request("repo", &repo)).unwrap();
        assert!(matches!(
            registry.resolve_cwd(&"repo".parse().unwrap(), &repo.join("escape")),
            Err(RegistryError::PathEscape { .. })
        ));

        std::fs::create_dir(repo.join("real-croc")).unwrap();
        std::fs::write(repo.join("real-croc/project.toml"), "schema_version = 1\n").unwrap();
        symlink(repo.join("real-croc"), repo.join(".croc")).unwrap();
        assert!(matches!(
            registry.show(&"repo".parse().unwrap()),
            Err(RegistryError::SymlinkRejected(_))
        ));
    }

    #[test]
    fn croc_project_registry_defaults_only_fill_and_narrow() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        init_repo(&repo);
        let registry = registry_at(&temp);
        registry.add(request("repo", &repo)).unwrap();

        let mut document = registry.load_document().unwrap();
        document.project[0].commands = ProjectCommands::new(BTreeMap::from([(
            "test".to_owned(),
            CommandArgv::new(vec!["global-test".to_owned()]).unwrap(),
        )]))
        .unwrap();
        document.project[0].policy = InitialProjectPolicy {
            auto_merge: false,
            max_parallel_writers: 8,
            allow_network: true,
        };
        registry.write_document(&document).unwrap();

        std::fs::create_dir(repo.join(".croc")).unwrap();
        std::fs::write(
            repo.join(".croc/project.toml"),
            r#"schema_version = 1
[commands]
test = ["repo-test"]
lint = ["repo-lint", "--strict"]
[policy]
auto_merge = true
max_parallel_writers = 2
allow_network = false
"#,
        )
        .unwrap();
        let resolved = registry.show(&"repo".parse().unwrap()).unwrap();
        assert_eq!(
            resolved.project.commands.get("test").unwrap().as_slice(),
            ["global-test"]
        );
        assert_eq!(
            resolved.project.commands.get("lint").unwrap().as_slice(),
            ["repo-lint", "--strict"]
        );
        assert!(!resolved.project.policy.auto_merge);
        assert_eq!(resolved.project.policy.max_parallel_writers, 2);
        assert!(!resolved.project.policy.allow_network);

        std::fs::write(
            repo.join(".croc/project.toml"),
            "schema_version = 1\nid = 'forbidden'\n",
        )
        .unwrap();
        assert!(matches!(
            registry.show(&"repo".parse().unwrap()),
            Err(RegistryError::MalformedToml { .. })
        ));
    }

    #[test]
    fn croc_project_registry_rejects_bad_ids_commands_and_schema() {
        for invalid in ["", "API", "-api", "api/name", &"a".repeat(64)] {
            assert!(matches!(
                invalid.parse::<ProjectId>(),
                Err(RegistryError::InvalidProjectId(_))
            ));
        }
        for invalid in [Vec::new(), vec![String::new()], vec!["bad\0arg".to_owned()]] {
            assert!(CommandArgv::new(invalid).is_err());
        }

        let temp = tempfile::tempdir().unwrap();
        let registry = registry_at(&temp);
        std::fs::create_dir_all(registry.paths().config_dir()).unwrap();
        std::fs::write(
            registry.paths().registry_file(),
            "schema_version = 2\nproject = []\n",
        )
        .unwrap();
        assert!(matches!(
            registry.list(),
            Err(RegistryError::UnsupportedSchema { .. })
        ));
    }

    #[test]
    fn croc_project_registry_rejects_unknown_and_noncanonical_hand_edits_on_list() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        init_repo(&repo);
        let registry = registry_at(&temp);
        registry.add(request("repo", &repo)).unwrap();
        let original = std::fs::read_to_string(registry.paths().registry_file()).unwrap();

        let unknown = original.replacen(
            "schema_version = 1\n",
            "schema_version = 1\nunexpected = true\n",
            1,
        );
        std::fs::write(registry.paths().registry_file(), unknown).unwrap();
        assert!(matches!(
            registry.list(),
            Err(RegistryError::MalformedToml { .. })
        ));

        let canonical = dunce::canonicalize(&repo).unwrap();
        let noncanonical = temp.path().join("repo/../repo");
        let restored = original.replacen(
            &format!("path = {:?}", canonical.to_str().unwrap()),
            &format!("path = {:?}", noncanonical.to_str().unwrap()),
            1,
        );
        assert_ne!(restored, original);
        std::fs::write(registry.paths().registry_file(), restored).unwrap();
        assert!(matches!(
            registry.list(),
            Err(RegistryError::StaleProjectPath(_))
        ));
    }

    #[test]
    fn croc_project_registry_corruption_is_not_overwritten() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        init_repo(&repo);
        let registry = registry_at(&temp);
        std::fs::create_dir_all(registry.paths().config_dir()).unwrap();
        let corrupt = "this is not = valid = toml";
        std::fs::write(registry.paths().registry_file(), corrupt).unwrap();
        assert!(matches!(
            registry.add(request("repo", &repo)),
            Err(RegistryError::MalformedToml { .. })
        ));
        assert_eq!(
            std::fs::read_to_string(registry.paths().registry_file()).unwrap(),
            corrupt
        );
    }

    #[test]
    fn croc_project_registry_lock_timeout_is_bounded_and_preserves_state() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        init_repo(&repo);
        let registry = registry_at(&temp).with_lock_policy(2, Duration::ZERO);
        registry.ensure_config_dir().unwrap();
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(registry.paths().registry_lock_file())
            .unwrap();
        lock.lock_exclusive().unwrap();
        assert!(matches!(
            registry.add(request("repo", &repo)),
            Err(RegistryError::LockTimeout { attempts: 2, .. })
        ));
        assert!(!registry.paths().registry_file().exists());
    }

    #[test]
    fn croc_project_registry_concurrent_adds_do_not_lose_updates() {
        let temp = tempfile::tempdir().unwrap();
        let first = temp.path().join("first");
        let second = temp.path().join("second");
        init_repo(&first);
        init_repo(&second);
        let registry = registry_at(&temp);
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(3));
        let handles: Vec<_> = [("first", first), ("second", second)]
            .into_iter()
            .map(|(id, path)| {
                let registry = registry.clone();
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    barrier.wait();
                    registry.add(request(id, &path))
                })
            })
            .collect();
        barrier.wait();
        for handle in handles {
            handle.join().unwrap().unwrap();
        }
        let projects = registry.list().unwrap();
        assert_eq!(
            projects
                .iter()
                .map(|project| project.id.as_str())
                .collect::<Vec<_>>(),
            ["first", "second"]
        );
    }

    #[test]
    fn croc_jobs_core_gate_applies_builtin_user_and_project_precedence() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        init_repo(&repo);
        let paths = CrocPaths::new(temp.path().join("xdg/croc"));
        assert_eq!(
            JobsCoreGate::load(&paths, &repo).unwrap(),
            JobsCoreGate {
                enabled: false,
                source: GateSource::BuiltIn,
            }
        );
        std::fs::create_dir_all(paths.config_dir()).unwrap();
        std::fs::write(paths.user_config_file(), "[croc]\njobs_core = true\n").unwrap();
        assert_eq!(
            JobsCoreGate::load(&paths, &repo).unwrap(),
            JobsCoreGate {
                enabled: true,
                source: GateSource::UserConfig,
            }
        );
        std::fs::create_dir(repo.join(".croc")).unwrap();
        std::fs::write(
            repo.join(".croc/config.toml"),
            "[croc]\njobs_core = false\n",
        )
        .unwrap();
        let gate = JobsCoreGate::load(&paths, &repo).unwrap();
        assert_eq!(gate.source, GateSource::ProjectConfig);
        assert!(matches!(
            gate.require_enabled(),
            Err(RegistryError::JobsCoreDisabled)
        ));
    }

    #[test]
    fn croc_jobs_core_gate_rejects_malformed_setting() {
        let temp = tempfile::tempdir().unwrap();
        let paths = CrocPaths::new(temp.path().join("xdg/croc"));
        std::fs::create_dir_all(paths.config_dir()).unwrap();
        std::fs::write(paths.user_config_file(), "[croc]\njobs_core = 'yes'\n").unwrap();
        assert!(matches!(
            JobsCoreGate::load(&paths, temp.path()),
            Err(RegistryError::InvalidJobsCoreSetting(_))
        ));
    }

    #[cfg(unix)]
    #[test]
    fn croc_project_registry_and_gate_reject_symlinked_xdg_croc_root_on_reads() {
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        let actual = temp.path().join("actual-croc");
        std::fs::create_dir(&actual).unwrap();
        std::fs::write(actual.join("projects.toml"), "schema_version = 1\n").unwrap();
        std::fs::write(actual.join("config.toml"), "[croc]\njobs_core = true\n").unwrap();
        let xdg = temp.path().join("xdg");
        std::fs::create_dir(&xdg).unwrap();
        let linked = xdg.join("croc");
        symlink(&actual, &linked).unwrap();
        let paths = CrocPaths::new(linked);
        let registry = ProjectRegistry::new(paths.clone());
        assert!(matches!(
            registry.list(),
            Err(RegistryError::SymlinkRejected(_))
        ));
        assert!(matches!(
            JobsCoreGate::load(&paths, temp.path()),
            Err(RegistryError::SymlinkRejected(_))
        ));
    }

    #[test]
    fn croc_project_registry_atomic_write_ignores_unpublished_temporary_file() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        init_repo(&repo);
        let registry = registry_at(&temp);
        registry.add(request("repo", &repo)).unwrap();
        let authoritative = std::fs::read_to_string(registry.paths().registry_file()).unwrap();
        let mut tmp =
            File::create(registry.paths().config_dir().join("projects.toml.fake.tmp")).unwrap();
        tmp.write_all(b"schema_version = ").unwrap();
        assert_eq!(registry.list().unwrap().len(), 1);
        assert_eq!(
            std::fs::read_to_string(registry.paths().registry_file()).unwrap(),
            authoritative
        );
    }
}
