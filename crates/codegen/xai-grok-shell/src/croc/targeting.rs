//! CROC-031: workflow project/cwd targeting at the agent spawn boundary.
//!
//! A workflow script can ask an agent to operate in a registered project by
//! setting `project_id` and/or `cwd` in the agent options map. At the spawn
//! boundary ([`crate::session::workflow::host_service`]) [`resolve_agent_target`]
//! validates the request against the project registry and materializes an
//! isolated **standalone** worktree of the registered repository:
//!
//! - the agent's working directory is inside the worktree copy, never the
//!   user's checkout (standalone mode touches nothing in the source repo);
//! - every agent gets its own worktree, so two agents — even on the same
//!   project — never share a writer;
//! - [`TargetedWorktreeGuard`] removes the worktree after success, cancel,
//!   or any early return, and removal is idempotent.
//!
//! Direct mode — no `project_id`, no `cwd` — is unchanged: the resolver
//! returns `Ok(None)` and the upstream spawn path runs untouched.

use std::path::{Path, PathBuf};

use xai_fast_worktree::{
    CreationMode, IgnoredFilesMode, WorktreeBuilder, WorktreeKind, WorkingTreeMode,
    remove_worktree,
};

use super::job_store::CrocJobPaths;
use super::project_registry::{ProjectId, ProjectRegistry, RegistryError, ResolvedProject};

/// Why an agent target could not be resolved or cleaned up.
#[derive(Debug, thiserror::Error)]
pub enum TargetingError {
    #[error("project registry error: {0}")]
    Registry(#[from] RegistryError),
    #[error("Croc data root unavailable: {0}")]
    DataRoot(#[from] super::job_store::JobStoreError),
    #[error("agent working directory must be absolute, got {0}")]
    RelativeCwd(PathBuf),
    #[error("worktree creation failed: {0}")]
    Worktree(String),
    #[error("worktree removal failed: {0}")]
    Cleanup(String),
}

/// The isolated worktree for one workflow agent, plus its resolved cwd.
///
/// The worktree is a standalone copy of the registered repository: no writes
/// ever reach the user's checkout, and there is no shared git state between
/// agents. `agent_cwd` is the exact directory the agent starts in, mapped
/// from the registry-resolved cwd into the copy.
#[derive(Debug)]
pub struct TargetedWorktree {
    worktree_path: PathBuf,
    agent_cwd: PathBuf,
    project_id: String,
}

impl TargetedWorktree {
    pub fn worktree_path(&self) -> &Path {
        &self.worktree_path
    }

    pub fn agent_cwd(&self) -> &Path {
        &self.agent_cwd
    }

    pub fn project_id(&self) -> &str {
        &self.project_id
    }

    /// Remove the worktree from disk. Idempotent: a missing worktree counts
    /// as success, so cleanup can be retried after cancel or a crash.
    pub fn cleanup(&self) -> Result<(), TargetingError> {
        remove_worktree(&self.worktree_path)
            .map_err(|error| TargetingError::Cleanup(error.to_string()))?;
        Ok(())
    }
}

/// RAII guard: removes the worktree on drop, so cleanup runs after success,
/// cancellation, and any early return from the spawn path.
#[derive(Debug)]
pub struct TargetedWorktreeGuard {
    target: Option<TargetedWorktree>,
}

impl TargetedWorktreeGuard {
    pub fn new(target: TargetedWorktree) -> Self {
        Self { target: Some(target) }
    }

    pub fn target(&self) -> Option<&TargetedWorktree> {
        self.target.as_ref()
    }

    /// Explicitly remove the worktree now. Idempotent; after success the
    /// guard has nothing left to clean up.
    pub fn cleanup(&mut self) -> Result<(), TargetingError> {
        match self.target.as_ref() {
            Some(target) => target.cleanup()?,
            None => return Ok(()),
        }
        self.target = None;
        Ok(())
    }
}

impl Drop for TargetedWorktreeGuard {
    fn drop(&mut self) {
        if let Some(target) = self.target.take()
            && let Err(error) = target.cleanup()
        {
            tracing::warn!(
                project_id = %target.project_id(),
                worktree = %target.worktree_path().display(),
                %error,
                "workflow agent worktree cleanup failed"
            );
        }
    }
}

/// Resolve the Croc data root (`$XDG_DATA_HOME/croc` or the platform data
/// root plus `croc`). Mirrors [`CrocJobPaths::from_env`] so both domains
/// share one data root.
fn croc_data_root() -> Result<PathBuf, TargetingError> {
    Ok(CrocJobPaths::from_env()?.data_dir().to_path_buf())
}

/// Resolve an agent target against the project registry and materialize the
/// isolated worktree under the Croc data root.
///
/// - `(None, None)` → `Ok(None)`: upstream direct mode, unchanged.
/// - `(Some(project_id), None)` → the registered project's root is targeted.
/// - `(Some(project_id), Some(cwd))` → `cwd` must be an absolute path inside
///   the registered project root.
/// - `(None, Some(cwd))` → `cwd` must live inside a registered repository;
///   the owning project is targeted at that subdirectory.
///
/// Blocking (worktree copy); call from `spawn_blocking` in async contexts.
pub fn resolve_agent_target(
    registry: &ProjectRegistry,
    project_id: Option<&str>,
    cwd: Option<&Path>,
) -> Result<Option<TargetedWorktree>, TargetingError> {
    resolve_agent_target_at(registry, &croc_data_root()?.join("worktrees"), project_id, cwd)
}

/// Like [`resolve_agent_target`] with an explicit worktree base directory
/// (deterministic callers and tests).
pub fn resolve_agent_target_at(
    registry: &ProjectRegistry,
    base: &Path,
    project_id: Option<&str>,
    cwd: Option<&Path>,
) -> Result<Option<TargetedWorktree>, TargetingError> {
    if let Some(cwd) = cwd
        && !cwd.is_absolute()
    {
        return Err(TargetingError::RelativeCwd(cwd.to_path_buf()));
    }
    let resolved: ResolvedProject = match (project_id, cwd) {
        (None, None) => return Ok(None),
        (Some(id), None) => {
            let id: ProjectId = id.parse()?;
            registry.show(&id)?
        }
        (Some(id), Some(cwd)) => {
            let id: ProjectId = id.parse()?;
            registry.resolve_cwd(&id, cwd)?
        }
        (None, Some(cwd)) => registry.resolve_registered_cwd(cwd)?,
    };
    let worktree_path = create_worktree(base, &resolved)?;
    let agent_cwd = map_agent_cwd(&resolved, &worktree_path);
    Ok(Some(TargetedWorktree {
        worktree_path,
        agent_cwd,
        project_id: resolved.project.id.to_string(),
    }))
}

/// Create a standalone worktree copy of the registered project. A fresh
/// destination per call (caller-provided uniqueness is guaranteed by the
/// embedded UUID), so no two agents ever share a worktree, and nothing is
/// written to the user's checkout.
fn create_worktree(base: &Path, resolved: &ResolvedProject) -> Result<PathBuf, TargetingError> {
    std::fs::create_dir_all(base).map_err(|error| {
        TargetingError::Worktree(format!("worktree base {}: {error}", base.display()))
    })?;
    let dest = base.join(format!(
        "{}-{}",
        resolved.project.id.as_str(),
        uuid::Uuid::now_v7().simple()
    ));
    WorktreeBuilder::new(&resolved.project.path, &dest)
        // Replicate the working tree exactly as-is, including local
        // modifications and untracked files.
        .working_tree_mode(WorkingTreeMode::PreserveWorkingTree)
        .ignored_files_mode(IgnoredFilesMode::Skip)
        // Standalone: an independent repository copy with its own `.git`
        // directory. Never registers a linked worktree in the source repo,
        // so the user's checkout is never written to and parallel agents
        // share no git state.
        .creation_mode(CreationMode::Standalone)
        .worktree_kind(WorktreeKind::Subagent)
        .session_id(resolved.project.id.as_str())
        .create()
        .map(|report| report.worktree_path)
        .map_err(|error| TargetingError::Worktree(error.to_string()))
}

/// Map the registry-resolved cwd (inside the user's checkout) to the same
/// relative location inside the isolated worktree copy.
fn map_agent_cwd(resolved: &ResolvedProject, worktree_path: &Path) -> PathBuf {
    match resolved.canonical_cwd.strip_prefix(&resolved.project.path) {
        Ok(relative) if !relative.as_os_str().is_empty() => worktree_path.join(relative),
        _ => worktree_path.to_path_buf(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serial_test::serial;
    use xai_grok_test_support::EnvGuard;

    use super::super::project_registry::{AddProjectRequest, CrocPaths, ProjectRisk};

    fn init_repo(path: &Path) {
        std::fs::create_dir_all(path).unwrap();
        let repo = git2::Repository::init(path).unwrap();
        std::fs::write(path.join("file.txt"), "content").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("file.txt")).unwrap();
        index.write().unwrap();
        let tree_id = index.write_tree().unwrap();
        let tree = repo.find_tree(tree_id).unwrap();
        let sig = git2::Signature::now("test", "test@example.com").unwrap();
        repo.commit(Some("HEAD"), &sig, &sig, "init", &tree, &[]).unwrap();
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

    fn base_at(temp: &tempfile::TempDir) -> PathBuf {
        temp.path().join("worktrees")
    }

    /// Worktree creation registers in the process-global worktree DB, which
    /// resolves `$GROK_HOME`. Point it at a private temp dir for the test and
    /// serialize against other env-sensitive tests in this process.
    fn grok_home_guard(temp: &tempfile::TempDir) -> EnvGuard {
        EnvGuard::set("GROK_HOME", temp.path().join("grok-home"))
    }

    #[test]
    #[serial]
    fn croc_targeting_none_uses_direct_mode() {
        let temp = tempfile::tempdir().unwrap();
        let _env = grok_home_guard(&temp);
        let repo = temp.path().join("repo");
        init_repo(&repo);
        let registry = registry_at(&temp);
        registry.add(request("repo", &repo)).unwrap();
        assert!(resolve_agent_target_at(&registry, &base_at(&temp), None, None)
            .unwrap()
            .is_none());
        assert!(
            !base_at(&temp).exists(),
            "direct mode must not create any worktree"
        );
    }

    #[test]
    #[serial]
    fn croc_targeting_valid_project_creates_isolated_worktree() {
        let temp = tempfile::tempdir().unwrap();
        let _env = grok_home_guard(&temp);
        let repo = temp.path().join("repo");
        init_repo(&repo);
        let registry = registry_at(&temp);
        registry.add(request("repo", &repo)).unwrap();

        let target = resolve_agent_target_at(&registry, &base_at(&temp), Some("repo"), None)
            .unwrap()
            .expect("registered project resolves to a worktree");
        assert_eq!(target.project_id(), "repo");
        assert_eq!(target.agent_cwd(), target.worktree_path());
        assert!(target.worktree_path().starts_with(&base_at(&temp)));

        // The worktree is a real checkout with the repo's content.
        assert_eq!(
            std::fs::read_to_string(target.worktree_path().join("file.txt")).unwrap(),
            "content"
        );
        assert!(
            git2::Repository::discover(target.worktree_path()).is_ok(),
            "worktree must be its own git repository"
        );

        // No writes in the user's checkout: no linked-worktree registration
        // and no extra files.
        assert!(
            !repo.join(".git/worktrees").exists(),
            "standalone targeting must not register a worktree in the source repo"
        );
        assert_eq!(
            std::fs::read_to_string(repo.join("file.txt")).unwrap(),
            "content"
        );

        // Cleanup removes the worktree.
        target.cleanup().unwrap();
        assert!(!target.worktree_path().exists());
    }

    #[test]
    #[serial]
    fn croc_targeting_unregistered_project_fails_clearly() {
        let temp = tempfile::tempdir().unwrap();
        let _env = grok_home_guard(&temp);
        let registry = registry_at(&temp);
        let error = resolve_agent_target_at(&registry, &base_at(&temp), Some("nope"), None)
            .unwrap_err();
        assert!(
            error.to_string().contains("not registered"),
            "clear unregistered-project error expected, got: {error}"
        );
        assert!(matches!(
            error,
            TargetingError::Registry(RegistryError::UnknownProject(_))
        ));
    }

    #[test]
    #[serial]
    fn croc_targeting_parallel_agents_get_distinct_worktrees() {
        let temp = tempfile::tempdir().unwrap();
        let _env = grok_home_guard(&temp);
        let first = temp.path().join("first");
        let second = temp.path().join("second");
        init_repo(&first);
        init_repo(&second);
        let registry = registry_at(&temp);
        registry.add(request("first", &first)).unwrap();
        registry.add(request("second", &second)).unwrap();

        let a = resolve_agent_target_at(&registry, &base_at(&temp), Some("first"), None)
            .unwrap()
            .unwrap();
        let b = resolve_agent_target_at(&registry, &base_at(&temp), Some("second"), None)
            .unwrap()
            .unwrap();
        assert_ne!(a.worktree_path(), b.worktree_path());
        assert!(a.worktree_path().exists());
        assert!(b.worktree_path().exists());

        // Even two agents on the same project never share a worktree.
        let c = resolve_agent_target_at(&registry, &base_at(&temp), Some("first"), None)
            .unwrap()
            .unwrap();
        assert_ne!(a.worktree_path(), c.worktree_path());
        assert!(c.worktree_path().exists());

        a.cleanup().unwrap();
        b.cleanup().unwrap();
        c.cleanup().unwrap();
        assert!(!a.worktree_path().exists());
        assert!(!b.worktree_path().exists());
        assert!(!c.worktree_path().exists());
    }

    #[test]
    #[serial]
    fn croc_targeting_cleanup_is_idempotent_and_guard_cleans_on_drop() {
        let temp = tempfile::tempdir().unwrap();
        let _env = grok_home_guard(&temp);
        let repo = temp.path().join("repo");
        init_repo(&repo);
        let registry = registry_at(&temp);
        registry.add(request("repo", &repo)).unwrap();

        let target = resolve_agent_target_at(&registry, &base_at(&temp), Some("repo"), None)
            .unwrap()
            .unwrap();
        let path = target.worktree_path().to_path_buf();
        target.cleanup().unwrap();
        assert!(!path.exists());
        // A second cleanup after the worktree is gone is still success.
        target.cleanup().unwrap();

        // The guard cleans up on drop, covering cancel paths and early
        // returns.
        let guard = TargetedWorktreeGuard::new(target);
        assert!(guard.target().is_some());
        drop(guard);
        assert!(!path.exists());
    }

    #[test]
    #[serial]
    fn croc_targeting_cwd_within_project_preserves_relative_directory() {
        let temp = tempfile::tempdir().unwrap();
        let _env = grok_home_guard(&temp);
        let repo = temp.path().join("repo");
        init_repo(&repo);
        std::fs::create_dir_all(repo.join("src/nested")).unwrap();
        let registry = registry_at(&temp);
        registry.add(request("repo", &repo)).unwrap();

        let cwd = repo.join("src/nested");
        let target = resolve_agent_target_at(&registry, &base_at(&temp), Some("repo"), Some(&cwd))
            .unwrap()
            .expect("cwd inside a registered project resolves");
        assert_eq!(
            target.agent_cwd(),
            target.worktree_path().join("src/nested"),
            "agent must start at the same relative location inside the worktree"
        );
        assert!(target.agent_cwd().is_dir());

        // An explicit cwd at the project root maps to the worktree root.
        let at_root =
            resolve_agent_target_at(&registry, &base_at(&temp), Some("repo"), Some(&repo))
                .unwrap()
                .unwrap();
        assert_eq!(at_root.agent_cwd(), at_root.worktree_path());

        target.cleanup().unwrap();
        at_root.cleanup().unwrap();
    }

    #[test]
    #[serial]
    fn croc_targeting_cwd_escape_and_relative_cwd_rejected() {
        let temp = tempfile::tempdir().unwrap();
        let _env = grok_home_guard(&temp);
        let repo = temp.path().join("repo");
        init_repo(&repo);
        let registry = registry_at(&temp);
        registry.add(request("repo", &repo)).unwrap();

        let outside = temp.path().join("outside");
        std::fs::create_dir(&outside).unwrap();
        assert!(matches!(
            resolve_agent_target_at(&registry, &base_at(&temp), Some("repo"), Some(&outside)),
            Err(TargetingError::Registry(RegistryError::PathEscape { .. }))
        ));

        let relative = Path::new("relative/dir");
        assert!(matches!(
            resolve_agent_target_at(&registry, &base_at(&temp), Some("repo"), Some(relative)),
            Err(TargetingError::RelativeCwd(_))
        ));
    }

    #[test]
    #[serial]
    fn croc_targeting_cwd_without_project_id_requires_registered_repo() {
        let temp = tempfile::tempdir().unwrap();
        let _env = grok_home_guard(&temp);
        let unregistered = temp.path().join("unregistered");
        init_repo(&unregistered);
        let registry = registry_at(&temp);

        let error = resolve_agent_target_at(
            &registry,
            &base_at(&temp),
            None,
            Some(&unregistered),
        )
        .unwrap_err();
        assert!(
            error.to_string().contains("not registered"),
            "cwd outside a registered repository must fail clearly, got: {error}"
        );
        assert!(matches!(
            error,
            TargetingError::Registry(RegistryError::UnregisteredRepository(_))
        ));

        // The same cwd resolves once the repo is registered.
        registry.add(request("registered", &unregistered)).unwrap();
        let target = resolve_agent_target_at(
            &registry,
            &base_at(&temp),
            None,
            Some(&unregistered),
        )
        .unwrap()
        .expect("registered repo with explicit cwd resolves");
        assert_eq!(target.project_id(), "registered");
        target.cleanup().unwrap();
    }
}
