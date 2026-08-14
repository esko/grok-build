//! Tests for setup, diagnostics, feature reporting, and generated
//! completions (CROC-080).
//!
//! Every test is fixture-based: temp directories, an explicit git repo, and
//! an explicit env snapshot. Nothing here touches the real user directories,
//! mutates process env, or makes a network call.

use std::path::{Path, PathBuf};

use xai_grok_config::croc_project_registry::{
    AddProjectRequest, CrocPaths, ProjectRegistry, ProjectRisk,
};

use crate::croc::job_lifecycle::setup_diagnostics::{
    DiagnosticReport, DiagnosticsInputs, EnvSnapshot, FeatureStatus, HealthStatus, ShellType,
    command_registry, generate_help, generate_shell_completions, report_features,
    run_diagnostics_with, run_setup_with,
};

fn temp_paths() -> (tempfile::TempDir, CrocPaths, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let config = CrocPaths::new(dir.path().join("xdg").join("croc"));
    let data = dir.path().join("xdg-data").join("croc");
    (dir, config, data)
}

fn init_repo(path: &Path) {
    std::fs::create_dir_all(path).unwrap();
    git2::Repository::init(path).unwrap();
}

fn clean_env() -> EnvSnapshot {
    EnvSnapshot::from_pairs(&[])
}

fn diagnostics(
    config: &CrocPaths,
    cwd: &Path,
    data_dir: &Path,
    env: &EnvSnapshot,
) -> DiagnosticReport {
    run_diagnostics_with(DiagnosticsInputs {
        paths: config,
        cwd,
        data_dir,
        env,
    })
}

// ---------------------------------------------------------------------------
// Setup
// ---------------------------------------------------------------------------

#[test]
fn setup_creates_config_and_data_dirs() {
    let (dir, config, data) = temp_paths();
    let result = run_setup_with(&config, &data);

    assert!(result.errors.is_empty(), "errors: {:?}", result.errors);
    assert_eq!(result.config_dir, config.config_dir());
    assert_eq!(result.data_dir, data);
    assert_eq!(
        result.created,
        vec![config.config_dir().to_path_buf(), data.clone()]
    );
    assert!(result.existing.is_empty());
    assert!(config.config_dir().is_dir());
    assert!(data.is_dir());
    let _ = dir;
}

#[test]
fn setup_is_idempotent_on_existing_dirs() {
    let (dir, config, data) = temp_paths();
    let first = run_setup_with(&config, &data);
    assert!(first.errors.is_empty());

    // A pre-existing file inside the config dir must survive a rerun.
    let marker = config.config_dir().join("projects.toml");
    std::fs::create_dir_all(config.config_dir()).unwrap();
    std::fs::write(&marker, "schema_version = 1\n").unwrap();

    let second = run_setup_with(&config, &data);
    assert!(second.errors.is_empty(), "errors: {:?}", second.errors);
    assert!(second.created.is_empty());
    assert_eq!(
        second.existing,
        vec![config.config_dir().to_path_buf(), data.clone()]
    );
    assert_eq!(
        std::fs::read_to_string(&marker).unwrap(),
        "schema_version = 1\n"
    );
    let _ = dir;
}

#[test]
fn setup_rejects_non_directory_config_root() {
    let (dir, config, data) = temp_paths();
    std::fs::create_dir_all(config.config_dir().parent().unwrap()).unwrap();
    std::fs::write(config.config_dir(), "not a directory").unwrap();

    let result = run_setup_with(&config, &data);
    assert_eq!(result.created.len(), 1); // only the data dir
    assert_eq!(result.errors.len(), 1);
    assert!(result.errors[0].contains("not a directory"));
    let _ = dir;
}

#[cfg(unix)]
#[test]
fn setup_rejects_symlinked_config_root() {
    use std::os::unix::fs::symlink;

    let (dir, config, data) = temp_paths();
    let real = dir.path().join("real-config");
    std::fs::create_dir_all(&real).unwrap();
    std::fs::create_dir_all(config.config_dir().parent().unwrap()).unwrap();
    symlink(&real, config.config_dir()).unwrap();

    let result = run_setup_with(&config, &data);
    assert_eq!(result.created.len(), 1); // only the data dir
    assert_eq!(result.errors.len(), 1);
    assert!(result.errors[0].contains("symlink"));
    let _ = dir;
}

// ---------------------------------------------------------------------------
// Diagnostics
// ---------------------------------------------------------------------------

#[test]
fn diagnostics_healthy_after_clean_setup() {
    let (dir, config, data) = temp_paths();
    run_setup_with(&config, &data);
    let repo = dir.path().join("repo");
    init_repo(&repo);

    let report = diagnostics(&config, &repo, &data, &clean_env());
    assert_eq!(report.overall_health, HealthStatus::Healthy);
    let names: Vec<&str> = report
        .categories
        .iter()
        .map(|category| category.name.as_str())
        .collect();
    assert_eq!(names, ["config", "git", "disk", "network"]);
    for category in &report.categories {
        assert_eq!(
            category.status,
            HealthStatus::Healthy,
            "category {}: {:?}",
            category.name,
            category.checks
        );
        assert!(
            category.checks.iter().all(|check| check.passed),
            "category {} has failing checks: {:?}",
            category.name,
            category.checks
        );
    }
    let _ = dir;
}

#[test]
fn diagnostics_detects_missing_config() {
    let (dir, config, data) = temp_paths();
    let repo = dir.path().join("repo");
    init_repo(&repo);

    let report = diagnostics(&config, &repo, &data, &clean_env());
    assert_ne!(report.overall_health, HealthStatus::Healthy);

    let config_category = report
        .categories
        .iter()
        .find(|category| category.name == "config")
        .unwrap();
    assert_ne!(config_category.status, HealthStatus::Healthy);
    let dir_check = config_category
        .checks
        .iter()
        .find(|check| check.name == "config-dir")
        .unwrap();
    assert!(!dir_check.passed);
    assert!(dir_check.detail.contains("croc setup"));

    // Both directories missing makes the disk category fully broken, which
    // drives the overall status.
    let disk_category = report
        .categories
        .iter()
        .find(|category| category.name == "disk")
        .unwrap();
    assert_eq!(disk_category.status, HealthStatus::Broken);
    assert_eq!(report.overall_health, HealthStatus::Broken);
    let _ = dir;
}

#[test]
fn diagnostics_git_category_detects_non_repo_cwd() {
    let (dir, config, data) = temp_paths();
    run_setup_with(&config, &data);
    let plain = dir.path().join("plain");
    std::fs::create_dir_all(&plain).unwrap();

    let report = diagnostics(&config, &plain, &data, &clean_env());
    let git_category = report
        .categories
        .iter()
        .find(|category| category.name == "git")
        .unwrap();
    assert_ne!(git_category.status, HealthStatus::Healthy);
    let root_check = git_category
        .checks
        .iter()
        .find(|check| check.name == "git-root")
        .unwrap();
    assert!(!root_check.passed);
    assert!(root_check.detail.contains("Git repository"));
    assert_eq!(report.overall_health, HealthStatus::Degraded);
    let _ = dir;
}

#[test]
fn diagnostics_detects_malformed_config_file_and_registry() {
    let (dir, config, data) = temp_paths();
    run_setup_with(&config, &data);
    let repo = dir.path().join("repo");
    init_repo(&repo);

    // Malformed user config TOML fails the config-file check.
    std::fs::write(config.user_config_file(), "this is not = valid = toml").unwrap();
    let report = diagnostics(&config, &repo, &data, &clean_env());
    let config_category = report
        .categories
        .iter()
        .find(|category| category.name == "config")
        .unwrap();
    let file_check = config_category
        .checks
        .iter()
        .find(|check| check.name == "config-file")
        .unwrap();
    assert!(!file_check.passed);
    assert!(file_check.detail.contains("malformed"));
    assert_eq!(config_category.status, HealthStatus::Degraded);

    // Malformed registry TOML fails the registry check.
    std::fs::write(config.registry_file(), "schema_version = 2\nproject = []\n").unwrap();
    let report = diagnostics(&config, &repo, &data, &clean_env());
    let git_category = report
        .categories
        .iter()
        .find(|category| category.name == "git")
        .unwrap();
    let registry_check = git_category
        .checks
        .iter()
        .find(|check| check.name == "registry")
        .unwrap();
    assert!(!registry_check.passed);
    assert!(registry_check.detail.contains("unreadable"));
    assert_eq!(git_category.status, HealthStatus::Degraded);
    let _ = dir;
}

#[test]
fn diagnostics_registry_detects_stale_registered_project() {
    let (dir, config, data) = temp_paths();
    run_setup_with(&config, &data);
    let repo = dir.path().join("repo");
    init_repo(&repo);

    let registry = ProjectRegistry::new(config.clone());
    registry
        .add(AddProjectRequest {
            id: "demo".parse().unwrap(),
            path: repo.clone(),
            default_branch: Some("main".to_owned()),
            risk: ProjectRisk::Medium,
        })
        .unwrap();

    // Healthy while the registered root exists.
    let report = diagnostics(&config, &repo, &data, &clean_env());
    let registry_check = report
        .categories
        .iter()
        .find(|category| category.name == "git")
        .unwrap()
        .checks
        .iter()
        .find(|check| check.name == "registry")
        .unwrap();
    assert!(registry_check.passed);

    // The registered root vanishes: the registry check fails.
    std::fs::rename(&repo, dir.path().join("moved")).unwrap();
    let report = diagnostics(&config, &dir.path().join("moved"), &data, &clean_env());
    let git_category = report
        .categories
        .iter()
        .find(|category| category.name == "git")
        .unwrap();
    let registry_check = git_category
        .checks
        .iter()
        .find(|check| check.name == "registry")
        .unwrap();
    assert!(!registry_check.passed);
    assert!(
        registry_check.detail.contains("missing"),
        "unexpected registry detail: {:?}",
        registry_check.detail
    );
    assert_eq!(git_category.status, HealthStatus::Degraded);
    let _ = dir;
}

#[test]
fn diagnostics_disk_category_detects_missing_data_dir() {
    let (dir, config, data) = temp_paths();
    run_setup_with(&config, &data);
    let repo = dir.path().join("repo");
    init_repo(&repo);

    // Healthy while both directories exist.
    let report = diagnostics(&config, &repo, &data, &clean_env());
    assert_eq!(report.overall_health, HealthStatus::Healthy);

    // The data directory disappears: disk category degrades.
    std::fs::remove_dir_all(&data).unwrap();
    let report = diagnostics(&config, &repo, &data, &clean_env());
    let disk_category = report
        .categories
        .iter()
        .find(|category| category.name == "disk")
        .unwrap();
    let data_check = disk_category
        .checks
        .iter()
        .find(|check| check.name == "data-writable")
        .unwrap();
    assert!(!data_check.passed);
    assert!(data_check.detail.contains("croc setup"));
    assert_eq!(disk_category.status, HealthStatus::Degraded);
    assert_eq!(report.overall_health, HealthStatus::Degraded);
    let _ = dir;
}

#[test]
fn diagnostics_network_category_checks_proxy_syntax() {
    let (dir, config, data) = temp_paths();
    run_setup_with(&config, &data);
    let repo = dir.path().join("repo");
    init_repo(&repo);

    // No proxy variables: healthy.
    let report = diagnostics(&config, &repo, &data, &clean_env());
    let network_category = report
        .categories
        .iter()
        .find(|category| category.name == "network")
        .unwrap();
    assert_eq!(network_category.status, HealthStatus::Healthy);

    // Well-formed proxy and NO_PROXY: healthy.
    let env = EnvSnapshot::from_pairs(&[
        ("HTTPS_PROXY", "http://proxy.example:8080"),
        ("NO_PROXY", "*.corp.example,localhost,127.0.0.1"),
    ]);
    let report = diagnostics(&config, &repo, &data, &env);
    let network_category = report
        .categories
        .iter()
        .find(|category| category.name == "network")
        .unwrap();
    assert_eq!(network_category.status, HealthStatus::Healthy);

    // Malformed proxy URL: proxy-env check fails, overall degraded.
    let env = EnvSnapshot::from_pairs(&[("HTTPS_PROXY", "not a url")]);
    let report = diagnostics(&config, &repo, &data, &env);
    let network_category = report
        .categories
        .iter()
        .find(|category| category.name == "network")
        .unwrap();
    let proxy_check = network_category
        .checks
        .iter()
        .find(|check| check.name == "proxy-env")
        .unwrap();
    assert!(!proxy_check.passed);
    assert!(proxy_check.detail.contains("HTTPS_PROXY"));
    assert_eq!(network_category.status, HealthStatus::Degraded);
    assert_eq!(report.overall_health, HealthStatus::Degraded);

    // Malformed NO_PROXY entry: no-proxy-env check fails.
    let env = EnvSnapshot::from_pairs(&[("NO_PROXY", "*.corp,localhost,bad*.host")]);
    let report = diagnostics(&config, &repo, &data, &env);
    let network_category = report
        .categories
        .iter()
        .find(|category| category.name == "network")
        .unwrap();
    let no_proxy_check = network_category
        .checks
        .iter()
        .find(|check| check.name == "no-proxy-env")
        .unwrap();
    assert!(!no_proxy_check.passed);
    assert!(no_proxy_check.detail.contains("NO_PROXY"));
    assert_eq!(network_category.status, HealthStatus::Degraded);
    let _ = dir;
}

// ---------------------------------------------------------------------------
// Feature reporting
// ---------------------------------------------------------------------------

#[test]
fn feature_report_lists_all_implemented_features() {
    let report = report_features();
    assert_eq!(report.product, "croc");
    assert!(!report.version.is_empty());
    assert!(!report.features.is_empty());

    let mut previous: Option<&str> = None;
    for feature in &report.features {
        assert!(!feature.id.is_empty(), "feature id must not be empty");
        assert_eq!(feature.status, FeatureStatus::Implemented);
        assert!(
            !feature.issue.is_empty(),
            "{} lacks issue attribution",
            feature.id
        );
        assert!(!feature.summary.is_empty());
        if let Some(previous) = previous {
            assert!(
                previous < feature.id,
                "feature ids must be deterministically ordered"
            );
        }
        previous = Some(feature.id);
    }

    let ids: Vec<&str> = report.features.iter().map(|feature| feature.id).collect();
    for expected in [
        "project-registry",
        "job-store",
        "job-lifecycle",
        "setup-diagnostics",
    ] {
        assert!(ids.contains(&expected), "missing feature {expected}");
    }
}

// ---------------------------------------------------------------------------
// Completions and help
// ---------------------------------------------------------------------------

#[test]
fn shell_completions_generate_for_bash_zsh_fish() {
    let bash = generate_shell_completions(ShellType::Bash);
    let zsh = generate_shell_completions(ShellType::Zsh);
    let fish = generate_shell_completions(ShellType::Fish);

    for (shell, script) in [
        (ShellType::Bash, bash.as_str()),
        (ShellType::Zsh, zsh.as_str()),
        (ShellType::Fish, fish.as_str()),
    ] {
        assert!(!script.is_empty(), "{shell} script must not be empty");
        assert!(script.contains("croc"), "{shell} script must name croc");
        for def in command_registry() {
            assert!(
                script.contains(def.name),
                "{shell} script must complete `{}` (generated from the registry)",
                def.name
            );
        }
    }

    // Shell-specific markers pin the generator used per shell.
    assert!(bash.contains("_croc"));
    assert!(zsh.contains("#compdef croc"));
    assert!(fish.contains("complete -c croc"));
}

#[test]
fn completions_include_every_job_subcommand() {
    let bash = generate_shell_completions(ShellType::Bash);
    let job = command_registry()
        .iter()
        .find(|def| def.name == "job")
        .unwrap();
    for subcommand in job.subcommands {
        assert!(
            bash.contains(subcommand.name),
            "bash script must complete `croc job {}`",
            subcommand.name
        );
    }
}

#[test]
fn job_subcommand_registry_matches_enum_variant_names() {
    // Pinned to the `CrocJobSubcommand` variants' serde names
    // (`#[serde(tag = "command", rename_all = "snake_case")]`); update both
    // lists together if a variant is added or renamed.
    let expected = [
        "start",
        "show",
        "pause",
        "resume",
        "cancel",
        "artifacts",
        "list",
    ];
    let job = command_registry()
        .iter()
        .find(|def| def.name == "job")
        .unwrap();
    let names: Vec<&str> = job.subcommands.iter().map(|def| def.name).collect();
    assert_eq!(names, expected);
}

#[test]
fn help_is_generated_from_command_definitions() {
    let help = generate_help();
    assert!(help.contains("croc"));
    assert!(help.contains("USAGE:"));

    for def in command_registry() {
        assert!(help.contains(def.name), "help must contain `{}`", def.name);
        assert!(
            help.contains(def.summary),
            "help must contain the summary of `{}`",
            def.name
        );
    }
    // Nested subcommands render too.
    let job = command_registry()
        .iter()
        .find(|def| def.name == "job")
        .unwrap();
    assert!(help.contains(job.subcommands[0].name));
    assert!(help.contains(job.subcommands[0].summary));
}

#[test]
fn shell_type_parse_accepts_bash_zsh_fish_only() {
    assert_eq!(ShellType::parse("bash"), Some(ShellType::Bash));
    assert_eq!(ShellType::parse("zsh"), Some(ShellType::Zsh));
    assert_eq!(ShellType::parse("fish"), Some(ShellType::Fish));
    for unsupported in ["powershell", "elvish", "nu", "BASH", ""] {
        assert_eq!(ShellType::parse(unsupported), None);
    }
    assert_eq!(ShellType::Bash.as_str(), "bash");
    assert_eq!(ShellType::Zsh.as_str(), "zsh");
    assert_eq!(ShellType::Fish.as_str(), "fish");
    assert_eq!(HealthStatus::Healthy.to_string(), "healthy");
    assert_eq!(HealthStatus::Degraded.to_string(), "degraded");
    assert_eq!(HealthStatus::Broken.to_string(), "broken");
}
