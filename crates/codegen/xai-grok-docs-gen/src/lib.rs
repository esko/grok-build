//! Croc reference documentation generator — CROC-073 (C1 subset).
//!
//! Generates CLI/config/events/states/schema reference from the Rust
//! definitions listed in the implementation-ready core slice:
//! - `croc_project_registry` (add/list/show/validate)
//! - `croc_job_store` (JobCreated..JobFailed, JobState)
//! - `job_lifecycle` CLI (`start/show/pause/resume/cancel/artifacts` + coordinator `steer`/`approve`)
//! - `ShipReport` schema v1 (CROC-024 seam, rendered by `job_lifecycle::ship_report`)
//! - `WorkPacket` schema v1 (`croc_work_packet`)

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use xai_grok_config::croc_job_store::{JOB_EVENT_SCHEMA_VERSION, JOB_STATE_SCHEMA_VERSION};
use xai_grok_config::croc_work_packet::WORK_PACKET_SCHEMA_VERSION;

pub use xai_grok_config::croc_job_store::{JobEventType, JobState};

pub const PROJECT_REGISTRY_COMMANDS: &[(&str, &str)] = &[
    (
        "add",
        "Register a local Git project (id, path, --default-branch, --risk)",
    ),
    ("list", "List registered projects"),
    (
        "show",
        "Show one project with effective repository defaults",
    ),
    (
        "validate",
        "Validate one project, the current repository, or --all",
    ),
];

pub const JOB_LIFECYCLE_COMMANDS: &[(&str, &str, &[&str])] = &[
    (
        "start",
        "Create and start a Croc job (name, intent, parameters)",
        &["name", "intent", "parameters"],
    ),
    (
        "show",
        "Show a job's materialized state and lifecycle views",
        &["job_id"],
    ),
    ("pause", "Pause a running job", &["job_id", "reason"]),
    ("resume", "Resume a paused job", &["job_id"]),
    (
        "cancel",
        "Cancel a job from any non-terminal state",
        &["job_id", "reason"],
    ),
    (
        "artifacts",
        "List a job's artifacts (optional --kind filter)",
        &["job_id", "kind"],
    ),
    ("list", "List all jobs with current state", &[]),
    (
        "steer",
        "Record a coordinator steer instruction durably (coordinator tool)",
        &["job_id", "instruction"],
    ),
    (
        "approve",
        "Record an approval artifact for a job (coordinator tool)",
        &["job_id", "approver"],
    ),
];

pub const JOB_EVENT_TYPES: &[(&str, &str)] = &[
    ("job_created", "JobCreated — initial durable acceptance"),
    (
        "ownership_acquired",
        "OwnershipAcquired — fencing epoch bump",
    ),
    (
        "delivery_progress",
        "DeliveryProgress — CROC-060 delivery side-effect boundary (state-neutral)",
    ),
    ("job_started", "JobStarted — carries name/intent/parameters"),
    ("job_paused", "JobPaused — reason in payload"),
    ("job_resumed", "JobResumed — empty payload"),
    ("job_cancelled", "JobCancelled — reason in payload"),
    ("job_succeeded", "JobSucceeded — result_summary"),
    ("job_failed", "JobFailed — error + optional exit_code"),
];

pub const JOB_STATES: &[(&str, &str, bool)] = &[
    ("created", "Created — job accepted, not yet running", false),
    ("running", "Running — active execution", false),
    ("paused", "Paused — durable but suspended", false),
    ("cancelled", "Cancelled — terminal", true),
    ("succeeded", "Succeeded — terminal", true),
    ("failed", "Failed — terminal", true),
];

pub const SHIP_REPORT_SCHEMA_VERSION: u32 = 1;
pub const SHIP_REPORT_FIELDS: &[(&str, &str, &str)] = &[
    ("schema_version", "u32", "Must be 1"),
    ("outcome", "string", "What the job accomplished"),
    ("behavior_change", "string", "What changed and what did not"),
    ("verification", "string", "How the job proved its claims"),
    ("risk", "string", "What remains uncertain or risky"),
    ("findings", "string", "Defects found and repaired"),
    ("unresolved_items", "string", "What remains open"),
    (
        "delivery_pointer",
        "string",
        "Where the delivered work lives",
    ),
];

pub const WORK_PACKET_FIELDS: &[(&str, &str, &str)] = &[
    ("schema_version", "u32", "Must be 1"),
    (
        "objective",
        "string",
        "Non-empty — what the worker must achieve",
    ),
    (
        "acceptance_criteria",
        "string[]",
        "At least one non-empty criterion",
    ),
    (
        "constraints",
        "string[]",
        "Invariants the worker must respect",
    ),
    ("exclusions", "string[]", "Explicit non-goals"),
    (
        "decisions",
        "Decision[]",
        "Coordinator decisions (question/choice/rationale)",
    ),
    ("risk", "RiskLevel", "low | medium | high"),
    ("verification", "string[]", "At least one verification step"),
    (
        "budgets",
        "Budgets",
        "max_tool_calls, max_wall_clock_secs > 0",
    ),
];

#[derive(Debug, Clone)]
pub struct GeneratedFile {
    pub relative_path: PathBuf,
    pub content: String,
}

pub fn generate_all() -> Vec<GeneratedFile> {
    let mut files = Vec::new();
    files.push(cli_json());
    files.push(cli_markdown());
    files.push(config_json());
    files.push(config_markdown());
    files.push(events_json());
    files.push(events_markdown());
    files.push(states_json());
    files.push(states_markdown());
    files.push(ship_report_json());
    files.push(ship_report_markdown());
    files.push(work_packet_json());
    files.push(work_packet_markdown());
    files.push(tutorial_markdown());
    files.push(readme_markdown());
    files.push(manifest_json(&files));
    files
}

pub fn write_all(out_dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let files = generate_all();
    let mut written = Vec::new();
    for file in &files {
        let dest = out_dir.join(&file.relative_path);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&dest, &file.content)?;
        written.push(dest);
    }
    Ok(written)
}

#[derive(Serialize)]
struct CliReference {
    schema_version: u32,
    generator: String,
    project_registry: CliCommandGroup,
    job_lifecycle: CliCommandGroup,
}

#[derive(Serialize)]
struct CliCommandGroup {
    description: String,
    commands: Vec<CliCommand>,
}

#[derive(Serialize)]
struct CliCommand {
    name: String,
    description: String,
    required_params: Vec<String>,
}

fn cli_json() -> GeneratedFile {
    let reference = CliReference {
        schema_version: 1,
        generator: "xai-grok-docs-gen".to_string(),
        project_registry: CliCommandGroup {
            description: "croc projects — CROC-020 project registry (gated by croc.jobs_core)".to_string(),
            commands: PROJECT_REGISTRY_COMMANDS
                .iter()
                .map(|(name, desc)| CliCommand {
                    name: name.to_string(),
                    description: desc.to_string(),
                    required_params: match *name {
                        "add" => vec!["id".to_string(), "path".to_string()],
                        "list" => vec![],
                        "show" => vec!["id".to_string()],
                        "validate" => vec![],
                        _ => vec![],
                    },
                })
                .collect(),
        },
        job_lifecycle: CliCommandGroup {
            description: "croc job — CROC-022 job lifecycle (gated by croc.jobs_core; steer/approve are coordinator tools)".to_string(),
            commands: JOB_LIFECYCLE_COMMANDS
                .iter()
                .map(|(name, desc, params)| CliCommand {
                    name: name.to_string(),
                    description: desc.to_string(),
                    required_params: params.iter().map(|s| s.to_string()).collect(),
                })
                .collect(),
        },
    };
    let mut json = serde_json::to_string_pretty(&reference).expect("serialize cli reference");
    json.push('\n');
    GeneratedFile {
        relative_path: PathBuf::from("cli-reference.json"),
        content: json,
    }
}

fn cli_markdown() -> GeneratedFile {
    let mut md = String::new();
    md.push_str("# CLI Reference — C1\n\n> Generated from Rust definitions by `xai-grok-docs-gen`. Do not edit by hand; CI fails on drift (`cargo test -p xai-grok-docs-gen`).\n\nGate: every `croc projects` and `croc job` command requires `croc.jobs_core = true` (user `$XDG_CONFIG_HOME/croc/config.toml` or project `.croc/config.toml`; built-in default is disabled).\n\n## croc projects — project registry (CROC-020)\n\n| Command | Description |\n|---|---|\n");
    for (name, desc) in PROJECT_REGISTRY_COMMANDS {
        md.push_str(&format!("| `croc projects {}` | {} |\n", name, desc));
    }
    md.push_str("\n### Examples\n\n```sh\n# Enable the C1 gate (project-local override wins over user config):\nmkdir -p .croc && printf '[croc]\\njobs_core = true\\n' > .croc/config.toml\n\n# Register the fixture repository (path may contain spaces — quoted as one argv):\ncargo run -p xai-grok-pager-bin -- croc projects add demo \"fixtures/croc-evaluation/seed\" --risk low\ncargo run -p xai-grok-pager-bin -- croc projects list --format json\ncargo run -p xai-grok-pager-bin -- croc projects show demo --format json\ncargo run -p xai-grok-pager-bin -- croc projects validate --all --format json\n```\n\n## croc job — job lifecycle (CROC-022)\n\n| Command | Description | Required params |\n|---|---|---|\n");
    for (name, desc, params) in JOB_LIFECYCLE_COMMANDS {
        let params_str = if params.is_empty() {
            "—".to_string()
        } else {
            params.join(", ")
        };
        md.push_str(&format!(
            "| `croc job {}` | {} | {} |\n",
            name, desc, params_str
        ));
    }
    md.push_str("\nNotes:\n\n- `steer` and `approve` are coordinator tools (`job_steer`, `job_approve`) sharing the same `JobLifecycleService`; they are not `croc job` CLI subcommands but are documented here as part of the C1 lifecycle surface.\n- `artifacts` lists `artifacts/<kind>.json` under the job directory; `list` enumerates all jobs.\n- Every transition is fsynced by the CROC-021 store before the CLI/tool reports success.\n\n### Examples\n\n```sh\n# Start a job (idempotent key derived from CLI pid + timestamp; coordinator uses tool:job_start:<uuid>):\ncargo run -p xai-grok-pager-bin -- croc job start --name \"demo-fix\" --intent \"Apply evaluator patch in worktree\" --format json\ncargo run -p xai-grok-pager-bin -- croc job show <job-id> --format json\ncargo run -p xai-grok-pager-bin -- croc job pause <job-id> --reason \"awaiting review\" --format json\ncargo run -p xai-grok-pager-bin -- croc job resume <job-id> --format json\ncargo run -p xai-grok-pager-bin -- croc job cancel <job-id> --reason \"superseded\" --format json\ncargo run -p xai-grok-pager-bin -- croc job artifacts <job-id> --format json\n```\n");
    GeneratedFile {
        relative_path: PathBuf::from("cli-reference.md"),
        content: md,
    }
}

fn config_json() -> GeneratedFile {
    let mut doc: BTreeMap<String, Value> = BTreeMap::new();
    doc.insert("schema_version".to_string(), Value::from(1));
    doc.insert("generator".to_string(), Value::from("xai-grok-docs-gen"));
    doc.insert(
        "registry_file".to_string(),
        Value::from("$XDG_CONFIG_HOME/croc/projects.toml (or $HOME/.config/croc/projects.toml)"),
    );
    doc.insert(
        "project_id_pattern".to_string(),
        Value::from("[a-z0-9][a-z0-9._-]{0,62}"),
    );
    doc.insert("fields".to_string(), serde_json::json!([
            {"name": "id", "type": "ProjectId", "description": "Stable identity; unique across registry; immutable via add"},
            {"name": "path", "type": "PathBuf", "description": "Canonical non-bare Git worktree root; unique; spaces allowed; descendant resolves to worktree root"},
            {"name": "default_branch", "type": "string", "description": "Valid branch name; discoverable from HEAD or fallback to main"},
            {"name": "risk", "type": "ProjectRisk", "values": ["low", "medium", "high"], "default": "medium"},
            {"name": "commands", "type": "BTreeMap<string, CommandArgv>", "description": "Exact argv arrays; TOML string convenience via shlex on read; never implicit shell"},
            {"name": "policy", "type": "InitialProjectPolicy", "fields": ["auto_merge: bool (default false)", "max_parallel_writers: u16 (default 1)", "allow_network: bool (default false)"]}
        ]));
    doc.insert("repository_defaults".to_string(), serde_json::json!({"file": ".croc/project.toml","schema_version": 1,"rules": "May add missing command defaults and only narrow policy (booleans AND, writers min); cannot change id/path/branch/risk; deny_unknown_fields"}));
    doc.insert("gate".to_string(), serde_json::json!({"key": "croc.jobs_core","type": "bool","default": false,"precedence": "project .croc/config.toml overrides user $XDG_CONFIG_HOME/croc/config.toml overrides built-in","enforcement": "Every croc projects/job command fails closed when disabled"}));
    let mut json = serde_json::to_string_pretty(&doc).expect("serialize config reference");
    json.push('\n');
    GeneratedFile {
        relative_path: PathBuf::from("config-reference.json"),
        content: json,
    }
}

fn config_markdown() -> GeneratedFile {
    let mut md = String::new();
    md.push_str("# Config Reference — C1\n\n> Generated from `xai_grok_config::croc_project_registry` by `xai-grok-docs-gen`. Do not edit by hand.\n\n## Registry file\n\n- `$XDG_CONFIG_HOME/croc/projects.toml` (falls back to platform config dir + `croc`)\n- `schema_version = 1` — unsupported versions fail closed\n- Cross-process `fs2` exclusive lock over read-validate-write; `fs_atomic::write_atomically` publish\n\n```toml\nschema_version = 1\n\n[[project]]\nid = \"api\"\npath = \"/work/acme-api\"\ndefault_branch = \"main\"\nrisk = \"medium\"\n\n[project.commands]\ntest = [\"cargo\", \"test\", \"--workspace\"]\n\n[project.policy]\nauto_merge = false\nmax_parallel_writers = 1\nallow_network = false\n```\n\n## Fields\n\n| Field | Type | Notes |\n|---|---|---|\n| `id` | `ProjectId` | `[a-z0-9][a-z0-9._-]{0,62}`, unique, immutable via `add` |\n| `path` | `PathBuf` | Canonical non-bare Git worktree root; unique; spaces allowed; descendant → worktree root; bare/non-repo rejected |\n| `default_branch` | `string` | Discoverable HEAD or explicit or `main` fallback; existence not required |\n| `risk` | `ProjectRisk` | `low`/`medium`/`high` (default `medium`) |\n| `commands` | `BTreeMap<string, CommandArgv>` | Exact argv arrays; TOML string via `shlex` on read; empty argv invalid |\n| `policy` | `InitialProjectPolicy` | `auto_merge=false`, `max_parallel_writers=1`, `allow_network=false` (conservative defaults) |\n\n## Repository defaults — `.croc/project.toml`\n\n- `schema_version = 1`\n- May add missing command defaults (global wins) and only narrow policy (`&&` for bools, `min` for writers)\n- Cannot change `id`, `path`, `default_branch`, `risk`; `deny_unknown_fields`\n\n```toml\nschema_version = 1\n\n[commands]\nlint = [\"cargo\", \"clippy\", \"--workspace\"]\n\n[policy]\nmax_parallel_writers = 1\nallow_network = false\n```\n\n## Gate — `croc.jobs_core`\n\n- TOML key `croc.jobs_core: bool`, default `false`\n- Precedence: project `.croc/config.toml` overrides user `$XDG_CONFIG_HOME/croc/config.toml` overrides built-in\n- Every `croc projects`/`croc job` command checks `JobsCoreGate::load(...).require_enabled()` and fails closed when disabled\n- No Cargo feature gate; runtime setting only\n");
    GeneratedFile {
        relative_path: PathBuf::from("config-reference.md"),
        content: md,
    }
}

fn events_json() -> GeneratedFile {
    let mut doc: BTreeMap<String, Value> = BTreeMap::new();
    doc.insert("schema_version".to_string(), Value::from(1));
    doc.insert("generator".to_string(), Value::from("xai-grok-docs-gen"));
    doc.insert(
        "job_event_schema_version".to_string(),
        Value::from(JOB_EVENT_SCHEMA_VERSION),
    );
    doc.insert(
        "event_types".to_string(),
        Value::Array(
            JOB_EVENT_TYPES
                .iter()
                .map(|(name, desc)| serde_json::json!({"name": name, "description": desc}))
                .collect(),
        ),
    );
    doc.insert("event_fields".to_string(), serde_json::json!([
            {"name": "schema_version", "type": "u32", "description": "Must be JOB_EVENT_SCHEMA_VERSION (1)"},
            {"name": "job_id", "type": "JobId (uuid v7)", "description": "Job identity"},
            {"name": "sequence", "type": "u64", "description": "Monotonic from 1, gap-free"},
            {"name": "recorded_at_ms", "type": "u64", "description": "Millis since Unix epoch"},
            {"name": "event_type", "type": "JobEventType", "description": "One of the 9 variants above (snake_case serde)"},
            {"name": "actor", "type": "Actor { kind, id }", "description": "kind: coordinator|worker|user|system; id: 1..128 chars"},
            {"name": "idempotency_key", "type": "string", "description": "1..256 chars; duplicate returns AlreadyApplied without second write"},
            {"name": "owner_epoch", "type": "u64", "description": "Fencing token; stale epoch rejected"},
            {"name": "payload", "type": "Map<string, Value>", "description": "Typed per event_type; credential-shaped keys rejected"},
            {"name": "unknown", "type": "BTreeMap<string, Value>", "description": "Flattened unknown top-level fields preserved for forward reader"}
        ]));
    let mut json = serde_json::to_string_pretty(&doc).expect("serialize events reference");
    json.push('\n');
    GeneratedFile {
        relative_path: PathBuf::from("events-reference.json"),
        content: json,
    }
}

fn events_markdown() -> GeneratedFile {
    let mut md = String::new();
    md.push_str("# Events Reference — C1\n\n");
    md.push_str(&format!("> Generated from `xai_grok_config::croc_job_store` (JOB_EVENT_SCHEMA_VERSION={}) by `xai-grok-docs-gen`. Do not edit by hand.\n\n", JOB_EVENT_SCHEMA_VERSION));
    md.push_str("## JobEvent\n\nStored as one JSON object per line in `$XDG_DATA_HOME/croc/jobs/<job-id>/events.jsonl` (append-only, `sync_data` fsynced before success). `job.json` is a rebuildable cache.\n\n| Field | Type | Notes |\n|---|---|---|\n| `schema_version` | `u32` | Must be `1` |\n| `job_id` | `JobId` (uuid v7) | |\n| `sequence` | `u64` | Monotonic from 1, no gaps |\n| `recorded_at_ms` | `u64` | Millis since epoch |\n| `event_type` | `JobEventType` | `snake_case` serde |\n| `actor` | `Actor { kind, id }` | `kind` in `coordinator`/`worker`/`user`/`system`; `id` 1..128 chars |\n| `idempotency_key` | `string` | 1..256 chars; duplicate is `AlreadyApplied` |\n| `owner_epoch` | `u64` | Fencing; stale rejected |\n| `payload` | `Map<string, Value>` | Typed per `event_type`; credential-shaped keys rejected |\n| `unknown` | `BTreeMap<string, Value>` | `#[serde(flatten)]` preserved for forward reader |\n\n## Event types\n\n| Wire name | Variant | Payload |\n|---|---|---|\n");
    for (wire, desc) in JOB_EVENT_TYPES {
        let payload = match *wire {
            "job_created" => "{}",
            "ownership_acquired" => "{}",
            "delivery_progress" => "`stage`, `branch?`, `commit_sha?`, `worktree_path?`, `error?`",
            "job_started" => "`name`, `intent`, `parameters`",
            "job_paused" => "`reason`",
            "job_resumed" => "{}",
            "job_cancelled" => "`reason`",
            "job_succeeded" => "`result_summary`",
            "job_failed" => "`error`, `exit_code?`",
            _ => "",
        };
        md.push_str(&format!("| `{}` | {} | {} |\n", wire, desc, payload));
    }
    md.push_str("\n## Recovery\n\n- Torn tail only: whitespace-only unterminated tail truncated; complete-but-unterminated final line kept; unparseable final line torn and truncated. Mid-file torn line is corruption (fail closed).\n- `job.json` regenerated from `events.jsonl` when stale; log is authoritative.\n");
    GeneratedFile {
        relative_path: PathBuf::from("events-reference.md"),
        content: md,
    }
}

fn states_json() -> GeneratedFile {
    let mut doc: BTreeMap<String, Value> = BTreeMap::new();
    doc.insert("schema_version".to_string(), Value::from(1));
    doc.insert("generator".to_string(), Value::from("xai-grok-docs-gen"));
    doc.insert(
        "job_state_schema_version".to_string(),
        Value::from(JOB_STATE_SCHEMA_VERSION),
    );
    doc.insert("states".to_string(), Value::Array(JOB_STATES.iter().map(|(name, desc, terminal)| serde_json::json!({"name": name, "description": desc, "terminal": terminal})).collect()));
    let mut json = serde_json::to_string_pretty(&doc).expect("serialize states reference");
    json.push('\n');
    GeneratedFile {
        relative_path: PathBuf::from("states-reference.json"),
        content: json,
    }
}

fn states_markdown() -> GeneratedFile {
    let mut md = String::new();
    md.push_str("# States Reference — C1\n\n");
    md.push_str(&format!("> Generated from `xai_grok_config::croc_job_store::JobState` (JOB_STATE_SCHEMA_VERSION={}) by `xai-grok-docs-gen`. Do not edit by hand.\n\n", JOB_STATE_SCHEMA_VERSION));
    md.push_str("| Wire name | Variant | Terminal | Description |\n|---|---|---|---|\n");
    for (name, desc, terminal) in JOB_STATES {
        md.push_str(&format!(
            "| `{}` | {} | {} | |\n",
            name,
            desc.split(" — ").next().unwrap_or(name),
            if *terminal { "yes" } else { "no" }
        ));
    }
    md.push_str("\nMaterialized `job.json` (cache, rebuildable): `schema_version`, `job_id`, `state`, `last_sequence`, `owner_epoch`, `created_at_ms`, `updated_at_ms`.\n\nTransition view (`job_lifecycle::types::transition_accepted`) agrees with the store for every (state, transition) pair — asserted by `transition_view_agrees_with_store`.\n");
    GeneratedFile {
        relative_path: PathBuf::from("states-reference.md"),
        content: md,
    }
}

fn ship_report_json() -> GeneratedFile {
    let mut doc: BTreeMap<String, Value> = BTreeMap::new();
    doc.insert(
        "schema_version".to_string(),
        Value::from(SHIP_REPORT_SCHEMA_VERSION),
    );
    doc.insert("generator".to_string(), Value::from("xai-grok-docs-gen"));
    doc.insert("artifact".to_string(), Value::from("ship_report.md"));
    doc.insert("fields".to_string(), Value::Array(SHIP_REPORT_FIELDS.iter().map(|(name, ty, desc)| serde_json::json!({"name": name, "type": ty, "description": desc})).collect()));
    doc.insert("render".to_string(), Value::from("render_markdown() emits 7 seam sections plus Report schema version header; deny_unknown_fields"));
    let mut json = serde_json::to_string_pretty(&doc).expect("serialize ship report");
    json.push('\n');
    GeneratedFile {
        relative_path: PathBuf::from("schemas/ship-report-v1.json"),
        content: json,
    }
}

fn ship_report_markdown() -> GeneratedFile {
    let mut md = String::new();
    md.push_str("# Ship Report — Schema v1\n\n> Generated from `xai_grok_shell::croc::job_lifecycle::ship_report::ShipReport` (SHIP_REPORT_SCHEMA_VERSION=1) by `xai-grok-docs-gen`. Do not edit by hand.\n\nArtifact: `<job-dir>/artifacts/ship_report.md` (canonical name `ship_report.md`). JSON form is the same 7 fields plus `schema_version`.\n\n| Field | Type | Notes |\n|---|---|---|\n");
    for (name, ty, desc) in SHIP_REPORT_FIELDS {
        md.push_str(&format!("| `{}` | `{}` | {} |\n", name, ty, desc));
    }
    md.push_str("\nAll 7 seam fields must be non-empty after trim; `deny_unknown_fields`; unsupported `schema_version` fails closed.\n\n## Markdown rendering\n\n```markdown\n# Ship Report\n\nReport schema version: 1\n\n## Outcome\n\n...\n\n## Behavior Change\n\n...\n\n## Verification\n\n...\n\n## Risk\n\n...\n\n## Findings\n\n...\n\n## Unresolved Items\n\n...\n\n## Delivery Pointer\n\n...\n```\n");
    GeneratedFile {
        relative_path: PathBuf::from("schemas/ship-report-v1.md"),
        content: md,
    }
}

fn work_packet_json() -> GeneratedFile {
    let mut doc: BTreeMap<String, Value> = BTreeMap::new();
    doc.insert(
        "schema_version".to_string(),
        Value::from(WORK_PACKET_SCHEMA_VERSION),
    );
    doc.insert("generator".to_string(), Value::from("xai-grok-docs-gen"));
    doc.insert("fields".to_string(), Value::Array(WORK_PACKET_FIELDS.iter().map(|(name, ty, desc)| serde_json::json!({"name": name, "type": ty, "description": desc})).collect()));
    doc.insert("validation".to_string(), Value::from("objective non-empty; acceptance_criteria >=1 non-empty; verification >=1 non-empty; decisions: question/choice/rationale non-empty; budgets max_* >0; deny_unknown_fields; unsupported schema_version fails closed"));
    let mut json = serde_json::to_string_pretty(&doc).expect("serialize work packet");
    json.push('\n');
    GeneratedFile {
        relative_path: PathBuf::from("schemas/work-packet-v1.json"),
        content: json,
    }
}

fn work_packet_markdown() -> GeneratedFile {
    let mut md = String::new();
    md.push_str("# Work Packet — Schema v1\n\n");
    md.push_str(&format!("> Generated from `xai_grok_config::croc_work_packet::WorkPacket` (WORK_PACKET_SCHEMA_VERSION={}) by `xai-grok-docs-gen`. Do not edit by hand.\n\n", WORK_PACKET_SCHEMA_VERSION));
    md.push_str("| Field | Type | Notes |\n|---|---|---|\n");
    for (name, ty, desc) in WORK_PACKET_FIELDS {
        md.push_str(&format!("| `{}` | `{}` | {} |\n", name, ty, desc));
    }
    md.push_str("\nValidation: objective non-empty; `acceptance_criteria` ≥1 non-empty; `verification` ≥1 non-empty; each `Decision { question, choice, rationale }` non-empty; `Budgets { max_tool_calls, max_wall_clock_secs }` >0; `deny_unknown_fields`; unsupported `schema_version` fails closed.\n\n```json\n{\n  \"schema_version\": 1,\n  \"objective\": \"Implement the Croc work packet type\",\n  \"acceptance_criteria\": [\"round trip preserves all fields\"],\n  \"constraints\": [\"no new dependencies\"],\n  \"exclusions\": [\"do not modify lib.rs\"],\n  \"decisions\": [{\"question\": \"...\", \"choice\": \"...\", \"rationale\": \"...\"}],\n  \"risk\": \"medium\",\n  \"verification\": [\"cargo test -p xai-grok-config\"],\n  \"budgets\": {\"max_tool_calls\": 80, \"max_wall_clock_secs\": 1200}\n}\n```\n");
    GeneratedFile {
        relative_path: PathBuf::from("schemas/work-packet-v1.md"),
        content: md,
    }
}

fn tutorial_markdown() -> GeneratedFile {
    let mut md = String::new();
    md.push_str("# Tutorial — First Croc Job (C1)\n\n> Generated by `xai-grok-docs-gen`. Every command below is runnable against the `fixtures/croc-evaluation` small fixture and the `croc` binary built from this workspace (`cargo run -p xai-grok-pager-bin -- croc ...`). No provider calls.\n\n## Prerequisites\n\n```sh\ncargo build -p xai-grok-pager-bin\n# The binary is `target/debug/xai-grok-pager` (also aliased as `croc` when invoked as `cargo run -p xai-grok-pager-bin -- croc ...`)\n# Enable the C1 gate for this tutorial (project-local override):\nmkdir -p /tmp/croc-tutorial && cd /tmp/croc-tutorial\nmkdir -p .croc && printf '[croc]\\njobs_core = true\\n' > .croc/config.toml\n```\n\n## 1. Verify the fixture\n\n```sh\nenv -i PATH=\"$PATH\" HOME=\"$HOME\" TMPDIR=\"${TMPDIR:-/tmp}\" sh \"$WORKSPACE/fixtures/croc-evaluation/scripts/verify.sh\"\n# Asserts the manifest, scenario contracts, and that the primary checkout stays unchanged after patching a worktree.\n```\n\n## 2. Register the fixture as a Croc project\n\n```sh\nWORKSPACE=\"/path/to/grok-build\"  # or $(git rev-parse --show-toplevel)\nXDG_CONFIG_HOME=\"/tmp/croc-config\" XDG_DATA_HOME=\"/tmp/croc-data\" \\\n  cargo run -p xai-grok-pager-bin -- croc projects add demo \"$WORKSPACE/fixtures/croc-evaluation/seed\" --risk low\nXDG_CONFIG_HOME=\"/tmp/croc-config\" cargo run -p xai-grok-pager-bin -- croc projects list --format json\nXDG_CONFIG_HOME=\"/tmp/croc-config\" cargo run -p xai-grok-pager-bin -- croc projects show demo --format json\nXDG_CONFIG_HOME=\"/tmp/croc-config\" cargo run -p xai-grok-pager-bin -- croc projects validate --all --format json\n```\n\nPaths containing spaces are quoted as one argv and resolve to the canonical worktree root; try:\n\n```sh\nmkdir -p \"/tmp/my project/seed\" && cp -r fixtures/croc-evaluation/seed/. \"/tmp/my project/seed/\"\n(cd \"/tmp/my project/seed\" && git init -q && git add -A && git commit -qm init)\nXDG_CONFIG_HOME=\"/tmp/croc-config\" cargo run -p xai-grok-pager-bin -- croc projects add \"spaced\" \"/tmp/my project/seed\" --risk low\n```\n\n## 3. Start and observe a job\n\n```sh\nXDG_CONFIG_HOME=\"/tmp/croc-config\" XDG_DATA_HOME=\"/tmp/croc-data\" \\\n  cargo run -p xai-grok-pager-bin -- croc job start --name \"demo-fix\" --intent \"Apply evaluator patch in worktree\" --format json\n# → { \"job_id\": \"...\", \"state\": \"running\", ... }\nXDG_CONFIG_HOME=\"/tmp/croc-config\" XDG_DATA_HOME=\"/tmp/croc-data\" \\\n  cargo run -p xai-grok-pager-bin -- croc job show <job-id> --format json\n# → { \"state\": \"running\", \"event_count\": 2, \"metadata\": { \"name\": \"demo-fix\" }, ... }\n```\n\n## 4. Pause, resume, and artifacts\n\n```sh\nXDG_CONFIG_HOME=\"/tmp/croc-config\" XDG_DATA_HOME=\"/tmp/croc-data\" \\\n  cargo run -p xai-grok-pager-bin -- croc job pause <job-id> --reason \"awaiting review\" --format json\nXDG_CONFIG_HOME=\"/tmp/croc-config\" XDG_DATA_HOME=\"/tmp/croc-data\" \\\n  cargo run -p xai-grok-pager-bin -- croc job resume <job-id> --format json\nXDG_CONFIG_HOME=\"/tmp/croc-config\" XDG_DATA_HOME=\"/tmp/croc-data\" \\\n  cargo run -p xai-grok-pager-bin -- croc job artifacts <job-id> --format json\n```\n\n## 5. Steer and approve (coordinator tools)\n\nSteer/approve are coordinator tools (`job_steer`, `job_approve`) sharing the same `JobLifecycleService`. In the TUI they appear as native tools; from the CLI they are exercised via the same service:\n\n```json\n// job_steer params\n{ \"job_id\": \"<job-id>\", \"instruction\": \"Prefer minimal patch; keep evaluator/ outside seed\" }\n// job_approve params\n{ \"job_id\": \"<job-id>\", \"approver\": \"croc\" }\n```\n\n## 6. Ship report and work packet\n\nSchemas are in `docs/generated/schemas/ship-report-v1.json` and `docs/generated/schemas/work-packet-v1.json`. A completed job's `ship_report.md` artifact renders the 7 seam fields; a work packet is the coordinator→worker handoff (objective, criteria, constraints, exclusions, decisions, risk, verification, budgets).\n\n## 7. Regenerate and verify\n\n```sh\ncargo run -p xai-grok-docs-gen\ncargo test -p xai-grok-docs-gen  # fails on drift (byte-equal check)\n```\n");
    GeneratedFile {
        relative_path: PathBuf::from("tutorial.md"),
        content: md,
    }
}

fn readme_markdown() -> GeneratedFile {
    let mut md = String::new();
    md.push_str("# Generated Reference — C1\n\n> Generated by `xai-grok-docs-gen` from Rust definitions. Do not edit by hand; CI verifies `cargo test -p xai-grok-docs-gen` (byte-equal drift check).\n\n| Document | JSON | Description |\n|---|---|---|\n| [CLI reference](cli-reference.md) | [cli-reference.json](cli-reference.json) | `croc projects` (add/list/show/validate) + `croc job` (start/show/pause/resume/cancel/artifacts/list + steer/approve tools) |\n| [Config reference](config-reference.md) | [config-reference.json](config-reference.json) | Project registry file, fields, repository defaults, `croc.jobs_core` gate |\n| [Events reference](events-reference.md) | [events-reference.json](events-reference.json) | `JobEvent` fields and 9 `JobEventType` variants (JOB_EVENT_SCHEMA_VERSION=1) |\n| [States reference](states-reference.md) | [states-reference.json](states-reference.json) | 6 `JobState` variants (JOB_STATE_SCHEMA_VERSION=1) |\n| [Ship report v1](schemas/ship-report-v1.md) | [schemas/ship-report-v1.json](schemas/ship-report-v1.json) | CROC-024 completion report (7 seam fields) |\n| [Work packet v1](schemas/work-packet-v1.md) | [schemas/work-packet-v1.json](schemas/work-packet-v1.json) | CROC-030 handoff record |\n| [Tutorial](tutorial.md) | — | First-job walkthrough against `fixtures/croc-evaluation` |\n\nRegenerate:\n\n```sh\ncargo run -p xai-grok-docs-gen\ncargo test -p xai-grok-docs-gen\n```\n");
    GeneratedFile {
        relative_path: PathBuf::from("README.md"),
        content: md,
    }
}

fn manifest_json(files: &[GeneratedFile]) -> GeneratedFile {
    let mut manifest: BTreeMap<String, Value> = BTreeMap::new();
    manifest.insert("schema_version".to_string(), Value::from(1));
    manifest.insert("generator".to_string(), Value::from("xai-grok-docs-gen"));
    manifest.insert(
        "files".to_string(),
        Value::Array(
            files
                .iter()
                .filter(|f| f.relative_path != PathBuf::from("manifest.json"))
                .map(|f| Value::from(f.relative_path.display().to_string()))
                .collect(),
        ),
    );
    let mut json = serde_json::to_string_pretty(&manifest).expect("serialize manifest");
    json.push('\n');
    GeneratedFile {
        relative_path: PathBuf::from("manifest.json"),
        content: json,
    }
}

pub fn expected_job_state_wires() -> Vec<&'static str> {
    JOB_STATES.iter().map(|(name, _, _)| *name).collect()
}

pub fn expected_job_event_wires() -> Vec<&'static str> {
    JOB_EVENT_TYPES.iter().map(|(name, _)| *name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn job_state_wires_match_runtime() {
        let states = [
            JobState::Created,
            JobState::Running,
            JobState::Paused,
            JobState::Cancelled,
            JobState::Succeeded,
            JobState::Failed,
        ];
        let wires: Vec<String> = states
            .iter()
            .map(|s| {
                serde_json::to_string(s)
                    .unwrap()
                    .trim_matches('"')
                    .to_string()
            })
            .collect();
        assert_eq!(wires, expected_job_state_wires());
    }
    #[test]
    fn job_event_wires_match_runtime() {
        let events = [
            JobEventType::JobCreated,
            JobEventType::OwnershipAcquired,
            JobEventType::DeliveryProgress,
            JobEventType::JobStarted,
            JobEventType::JobPaused,
            JobEventType::JobResumed,
            JobEventType::JobCancelled,
            JobEventType::JobSucceeded,
            JobEventType::JobFailed,
        ];
        let wires: Vec<String> = events
            .iter()
            .map(|e| {
                serde_json::to_string(e)
                    .unwrap()
                    .trim_matches('"')
                    .to_string()
            })
            .collect();
        assert_eq!(wires, expected_job_event_wires());
    }
    #[test]
    fn schema_versions_match_runtime() {
        assert_eq!(JOB_EVENT_SCHEMA_VERSION, 1);
        assert_eq!(JOB_STATE_SCHEMA_VERSION, 1);
        assert_eq!(WORK_PACKET_SCHEMA_VERSION, 1);
        assert_eq!(SHIP_REPORT_SCHEMA_VERSION, 1);
    }
    #[test]
    fn generate_is_deterministic() {
        let first = generate_all();
        let second = generate_all();
        assert_eq!(first.len(), second.len());
        for (a, b) in first.iter().zip(second.iter()) {
            assert_eq!(a.relative_path, b.relative_path);
            assert_eq!(
                a.content,
                b.content,
                "drift at {}",
                a.relative_path.display()
            );
        }
    }
}
