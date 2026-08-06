//! Croc C1 project-registry commands.

use anyhow::Result;
use clap::{Subcommand, ValueEnum};
use serde::Serialize;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use xai_grok_shell::croc::project_registry::{
    AddProjectRequest, CrocPaths, JobsCoreGate, ProjectId, ProjectRegistry, ProjectRisk,
    RegisteredProject, ResolvedProject,
};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, ValueEnum)]
pub enum ProjectOutputFormat {
    #[default]
    Text,
    Json,
}

#[derive(Debug, clap::Args, Clone)]
pub struct ProjectsArgs {
    /// Output format.
    #[arg(long, value_enum, default_value_t, global = true)]
    format: ProjectOutputFormat,
    #[command(subcommand)]
    command: ProjectsCommand,
}

#[derive(Debug, Subcommand, Clone)]
enum ProjectsCommand {
    /// Register a local Git project.
    Add {
        id: String,
        path: PathBuf,
        /// Override the detected default branch.
        #[arg(long)]
        default_branch: Option<String>,
        /// Project risk classification.
        #[arg(long, value_parser = ["low", "medium", "high"], default_value = "medium")]
        risk: String,
    },
    /// List registered projects.
    List,
    /// Show one project with effective repository defaults.
    Show { id: String },
    /// Validate one project, the current repository, or all projects.
    Validate {
        #[arg(conflicts_with = "all")]
        id: Option<String>,
        #[arg(long)]
        all: bool,
    },
}

pub fn run(args: ProjectsArgs) -> Result<()> {
    let paths = CrocPaths::from_env()?;
    let cwd = std::env::current_dir()?;
    let mut stdout = std::io::stdout().lock();
    run_with(args, paths, &cwd, &mut stdout)
}

fn run_with(
    args: ProjectsArgs,
    paths: CrocPaths,
    cwd: &Path,
    output: &mut dyn std::io::Write,
) -> Result<()> {
    JobsCoreGate::load(&paths, cwd)?.require_enabled()?;
    let registry = ProjectRegistry::new(paths);
    match args.command {
        ProjectsCommand::Add {
            id,
            path,
            default_branch,
            risk,
        } => {
            let path = if path.is_absolute() {
                path
            } else {
                cwd.join(path)
            };
            let project = registry.add(AddProjectRequest {
                id: id.parse()?,
                path,
                default_branch,
                risk: risk.parse()?,
            })?;
            render_added(output, args.format, &project)?;
        }
        ProjectsCommand::List => render_list(output, args.format, &registry.list()?)?,
        ProjectsCommand::Show { id } => {
            let id: ProjectId = id.parse()?;
            render_resolved(output, args.format, "project", &registry.show(&id)?)?;
        }
        ProjectsCommand::Validate { id, all } => {
            let projects = if all {
                registry.validate_all()?
            } else if let Some(id) = id {
                vec![registry.validate(&id.parse()?)?]
            } else {
                vec![registry.resolve_registered_cwd(cwd)?]
            };
            render_validated(output, args.format, &projects)?;
        }
    }
    Ok(())
}

#[derive(Serialize)]
struct Added<'a> {
    status: &'static str,
    project: &'a RegisteredProject,
}

fn render_added(
    output: &mut dyn std::io::Write,
    format: ProjectOutputFormat,
    project: &RegisteredProject,
) -> Result<()> {
    match format {
        ProjectOutputFormat::Json => write_json(
            output,
            &Added {
                status: "added",
                project,
            },
        ),
        ProjectOutputFormat::Text => {
            writeln!(output, "added\t{}\t{}", project.id, project.path.display())?;
            Ok(())
        }
    }
}

fn render_list(
    output: &mut dyn std::io::Write,
    format: ProjectOutputFormat,
    projects: &[RegisteredProject],
) -> Result<()> {
    match format {
        ProjectOutputFormat::Json => write_json(output, projects),
        ProjectOutputFormat::Text => {
            writeln!(output, "ID\tPATH\tDEFAULT_BRANCH\tRISK")?;
            for project in projects {
                writeln!(
                    output,
                    "{}\t{}\t{}\t{}",
                    project.id,
                    project.path.display(),
                    project.default_branch,
                    project.risk
                )?;
            }
            Ok(())
        }
    }
}

fn render_resolved(
    output: &mut dyn std::io::Write,
    format: ProjectOutputFormat,
    label: &'static str,
    resolved: &ResolvedProject,
) -> Result<()> {
    match format {
        ProjectOutputFormat::Json => write_json(output, resolved),
        ProjectOutputFormat::Text => {
            writeln!(output, "{label}\t{}", resolved.project.id)?;
            writeln!(output, "path\t{}", resolved.project.path.display())?;
            writeln!(output, "cwd\t{}", resolved.canonical_cwd.display())?;
            writeln!(
                output,
                "default_branch\t{}",
                resolved.project.default_branch
            )?;
            writeln!(output, "risk\t{}", resolved.project.risk)?;
            writeln!(
                output,
                "policy.auto_merge\t{}",
                resolved.project.policy.auto_merge
            )?;
            writeln!(
                output,
                "policy.max_parallel_writers\t{}",
                resolved.project.policy.max_parallel_writers
            )?;
            writeln!(
                output,
                "policy.allow_network\t{}",
                resolved.project.policy.allow_network
            )?;
            for (name, command) in resolved.project.commands.iter() {
                writeln!(
                    output,
                    "command.{name}\t{}",
                    serde_json::to_string(command.as_slice())?
                )?;
            }
            Ok(())
        }
    }
}

#[derive(Serialize)]
struct Validation<'a> {
    valid: bool,
    projects: &'a [ResolvedProject],
}

fn render_validated(
    output: &mut dyn std::io::Write,
    format: ProjectOutputFormat,
    projects: &[ResolvedProject],
) -> Result<()> {
    match format {
        ProjectOutputFormat::Json => write_json(
            output,
            &Validation {
                valid: true,
                projects,
            },
        ),
        ProjectOutputFormat::Text => {
            for resolved in projects {
                writeln!(
                    output,
                    "valid\t{}\t{}",
                    resolved.project.id,
                    resolved.canonical_cwd.display()
                )?;
            }
            Ok(())
        }
    }
}

fn write_json(output: &mut dyn std::io::Write, value: &impl Serialize) -> Result<()> {
    serde_json::to_writer_pretty(&mut *output, value)?;
    writeln!(output)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::cli::{Command, PagerArgs};

    fn enabled_paths(temp: &tempfile::TempDir) -> CrocPaths {
        let paths = CrocPaths::new(temp.path().join("xdg/croc"));
        std::fs::create_dir_all(paths.config_dir()).unwrap();
        std::fs::write(paths.user_config_file(), "[croc]\njobs_core = true\n").unwrap();
        paths
    }

    fn parse_croc(
        argv: impl IntoIterator<Item = &'static str>,
    ) -> std::result::Result<PagerArgs, clap::Error> {
        PagerArgs::try_parse_for_binary(
            "croc",
            argv.into_iter().map(std::ffi::OsString::from).collect(),
        )
    }

    #[test]
    fn croc_projects_cli_parses_ready_commands_and_rejects_future_commands() {
        for argv in [
            vec!["croc", "projects", "add", "api", "."],
            vec!["croc", "projects", "list", "--format", "json"],
            vec!["croc", "projects", "show", "api"],
            vec!["croc", "projects", "validate", "--all"],
        ] {
            assert!(parse_croc(argv).is_ok());
        }
        assert!(parse_croc(["croc", "projects", "remove", "api"]).is_err());
        assert!(parse_croc(["croc", "projects", "policy", "api"]).is_err());
        assert!(parse_croc(["croc", "projects", "validate", "api", "--all"]).is_err());
    }

    #[test]
    fn croc_projects_cli_gate_blocks_before_registry_write() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo");
        std::fs::create_dir(&repo).unwrap();
        git2::Repository::init(&repo).unwrap();
        let paths = CrocPaths::new(temp.path().join("xdg/croc"));
        let args = ProjectsArgs {
            format: ProjectOutputFormat::Text,
            command: ProjectsCommand::Add {
                id: "repo".to_owned(),
                path: repo,
                default_branch: Some("main".to_owned()),
                risk: "medium".to_owned(),
            },
        };
        let mut output = Vec::new();
        assert!(run_with(args, paths.clone(), temp.path(), &mut output).is_err());
        assert!(!paths.registry_file().exists());
        assert!(output.is_empty());
    }

    #[test]
    fn croc_projects_cli_add_list_show_validate_are_deterministic() {
        let temp = tempfile::tempdir().unwrap();
        let repo = temp.path().join("repo with spaces");
        std::fs::create_dir(&repo).unwrap();
        git2::Repository::init(&repo).unwrap();
        let paths = enabled_paths(&temp);

        let mut added = Vec::new();
        run_with(
            ProjectsArgs {
                format: ProjectOutputFormat::Json,
                command: ProjectsCommand::Add {
                    id: "repo".to_owned(),
                    path: repo.clone(),
                    default_branch: Some("main".to_owned()),
                    risk: "high".to_owned(),
                },
            },
            paths.clone(),
            temp.path(),
            &mut added,
        )
        .unwrap();
        let added: serde_json::Value = serde_json::from_slice(&added).unwrap();
        assert_eq!(added["status"], "added");
        assert_eq!(added["project"]["id"], "repo");

        let mut listed = Vec::new();
        run_with(
            ProjectsArgs {
                format: ProjectOutputFormat::Text,
                command: ProjectsCommand::List,
            },
            paths.clone(),
            temp.path(),
            &mut listed,
        )
        .unwrap();
        assert_eq!(
            String::from_utf8(listed).unwrap(),
            format!(
                "ID\tPATH\tDEFAULT_BRANCH\tRISK\nrepo\t{}\tmain\thigh\n",
                dunce::canonicalize(&repo).unwrap().display()
            )
        );

        for command in [
            ProjectsCommand::Show {
                id: "repo".to_owned(),
            },
            ProjectsCommand::Validate {
                id: Some("repo".to_owned()),
                all: false,
            },
            ProjectsCommand::Validate {
                id: None,
                all: false,
            },
            ProjectsCommand::Validate {
                id: None,
                all: true,
            },
        ] {
            let mut output = Vec::new();
            run_with(
                ProjectsArgs {
                    format: ProjectOutputFormat::Json,
                    command,
                },
                paths.clone(),
                &repo,
                &mut output,
            )
            .unwrap();
            let value: serde_json::Value = serde_json::from_slice(&output).unwrap();
            assert!(value.is_object());
        }
    }

    #[test]
    fn croc_projects_cli_does_not_change_direct_command_parsing() {
        assert!(matches!(
            PagerArgs::try_parse_for_binary(
                "grok",
                ["grok", "agent", "stdio"]
                    .into_iter()
                    .map(std::ffi::OsString::from)
                    .collect()
            )
            .unwrap()
            .command,
            Some(Command::Agent(_))
        ));
        assert!(
            PagerArgs::try_parse_for_binary(
                "agent",
                ["agent", "stdio"]
                    .into_iter()
                    .map(std::ffi::OsString::from)
                    .collect()
            )
            .is_ok()
        );
        assert!(
            PagerArgs::try_parse_for_binary(
                "grok",
                ["grok"].into_iter().map(std::ffi::OsString::from).collect()
            )
            .is_ok()
        );
    }
}
