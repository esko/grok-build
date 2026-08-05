//! CROC-005's test-only, deterministic comparison of upstream edit primitives.

use super::HashlineEditTool;
use super::apply::{anchor_suffix, apply_edits};
use super::types::{HashlineEditErrorKind, HashlineEditInput, HashlineEditOutput, HashlineOp};
use crate::computer::local::{LocalFs, LocalTerminalBackend};
use crate::implementations::grok_build::SearchReplaceTool;
use crate::implementations::grok_build::read_file::{ReadFileInput, ReadFileTool};
use crate::implementations::grok_build::search_replace::SearchReplaceInput;
use crate::implementations::grok_build_hashline::HashlineReadTool;
use crate::implementations::grok_build_hashline::anchor::split_lines;
use crate::implementations::grok_build_hashline::config::HashlineSchemeParams;
use crate::notification::types::ToolNotificationHandle;
use crate::registry::types::{SessionContext, ToolConfig, ToolRegistryBuilder, ToolServerConfig};
use crate::types::output::{ReadFileOutput, SearchReplaceOutput};
use crate::types::resources::{Cwd, FileSystem, NotificationHandle, Params, Resources};
use crate::types::template_renderer::TemplateRenderer;
use crate::types::tool::ToolKind;
use crate::types::tool_metadata::test_ctx;
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;
use tempfile::TempDir;

const TRACE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../fixtures/croc-evaluation/hashline/seed/trace.txt"
));

#[derive(Debug, Serialize)]
struct Operation {
    tool_id: &'static str,
    kind: &'static str,
    request_bytes: usize,
    response_bytes: usize,
    schema_bytes: usize,
}

#[derive(Debug, Serialize)]
struct TraceRecord {
    mode: &'static str,
    case_id: &'static str,
    comparison: &'static str,
    outcome: &'static str,
    failure_class: Option<&'static str>,
    observed_operations: Vec<Operation>,
    observed_reads: usize,
    observed_tool_calls: usize,
    observed_edit_attempts: usize,
    retry_attempts: usize,
    operation_digest: String,
    source_digest_before: String,
    source_digest_at_edit: String,
    source_digest_after: String,
}

fn digest(value: &str) -> String {
    format!("sha256-v1:{}", xai_file_utils::sha256_hex(value.as_bytes()))
}

fn canonical_json(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::Null => "null".to_owned(),
        serde_json::Value::Bool(value) => value.to_string(),
        serde_json::Value::Number(value) => value.to_string(),
        serde_json::Value::String(value) => serde_json::to_string(value).unwrap(),
        serde_json::Value::Array(values) => format!(
            "[{}]",
            values
                .iter()
                .map(canonical_json)
                .collect::<Vec<_>>()
                .join(",")
        ),
        serde_json::Value::Object(values) => {
            let mut entries = values.iter().collect::<Vec<_>>();
            entries.sort_unstable_by(|(a, _), (b, _)| a.cmp(b));
            format!(
                "{{{}}}",
                entries
                    .into_iter()
                    .map(|(k, v)| format!(
                        "{}:{}",
                        serde_json::to_string(k).unwrap(),
                        canonical_json(v)
                    ))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        }
    }
}

fn serialized_len<T: Serialize>(value: &T) -> usize {
    serde_json::to_vec(value).unwrap().len()
}

fn test_resources(cwd: &std::path::Path) -> Resources {
    let mut resources = Resources::new();
    resources.insert(Cwd(cwd.to_path_buf()));
    resources.insert(FileSystem(Arc::new(LocalFs)));
    resources.insert(NotificationHandle(ToolNotificationHandle::noop()));
    resources.insert(Params(HashlineSchemeParams::default()));
    resources.insert(TemplateRenderer::new(
        HashMap::from([(ToolKind::Read, "read_file".to_owned())]),
        HashMap::from([(
            ToolKind::Edit,
            HashMap::from([
                ("old_string".to_owned(), "old_string".to_owned()),
                ("new_string".to_owned(), "new_string".to_owned()),
                ("replace_all".to_owned(), "replace_all".to_owned()),
            ]),
        )]),
    ));
    resources
}

fn session_context(tmp: &TempDir) -> SessionContext {
    SessionContext {
        backend: Arc::new(LocalTerminalBackend::new()),
        fs: Arc::new(LocalFs),
        cwd: tmp.path().to_path_buf(),
        session_folder: tmp.path().join("session"),
        session_env: Arc::new(HashMap::new()),
        notification_handle: ToolNotificationHandle::noop(),
        owner_session_id: None,
        subagent: None,
        parent_scheduler_handle: None,
        skills: vec![],
        state_path: tmp.path().join("state.json"),
        memory_backend: None,
        web_search_config: crate::implementations::web_search::WebSearchConfig::default(),
        web_fetch_config: crate::implementations::grok_build::web_fetch::WebFetchConfig::default(),
        lsp: None,
        image_gen_config: crate::implementations::grok_build::image_gen::ImageGenConfig::default(),
        video_gen_config: crate::implementations::grok_build::video_gen::VideoGenConfig::default(),
        app_builder_deployer_config:
            crate::implementations::grok_build::deploy_app::AppBuilderDeployerConfig::default(),
        api_key_provider: None,
        auth_provider: None,
        attribution_callback: None,
        system_reminder_tag: crate::reminders::DEFAULT_REMINDER_TAG,
    }
}

/// These are the complete model-facing definitions after registry finalization,
/// not schemas selected by hand from Rust input types.  Keep the complete wire
/// definition: type, function name, description, and parameters can each
/// change the provider-visible contract.
fn effective_catalog(ids: &[&'static str]) -> HashMap<&'static str, serde_json::Value> {
    let tmp = TempDir::new().unwrap();
    let config = ToolServerConfig {
        tools: ids.iter().map(|id| ToolConfig::from_id(*id)).collect(),
        behavior_preset: None,
    };
    assert!(config.tools.iter().all(|tool| tool.name_override.is_none()
        && tool.params_name_overrides.is_none()
        && tool.params.is_none()));
    let toolset = ToolRegistryBuilder::new()
        .finalize(config, session_context(&tmp))
        .expect("declared catalog must finalize");
    let definitions = toolset.tool_definitions();
    assert_eq!(definitions.len(), ids.len());
    ids.iter()
        .zip(definitions)
        .map(|(id, definition)| {
            let expected_name = id.rsplit(':').next().unwrap();
            let definition = serde_json::to_value(definition).unwrap();
            assert_eq!(
                definition["type"], "function",
                "registered type drifted for {id}"
            );
            assert_eq!(
                definition["function"]["name"], expected_name,
                "registered client name drifted for {id}"
            );
            assert!(
                definition["function"]["description"].is_string(),
                "registered description drifted for {id}"
            );
            assert!(
                definition["function"]["parameters"].is_object(),
                "registered parameters drifted for {id}"
            );
            (*id, definition)
        })
        .collect()
}

fn schema_digest(catalog: &HashMap<&str, serde_json::Value>, ids: &[&str]) -> String {
    digest(&canonical_json(&serde_json::Value::Object(
        ids.iter()
            .map(|id| ((*id).to_owned(), catalog[*id].clone()))
            .collect(),
    )))
}

fn operation<T: Serialize, U: Serialize>(
    tool_id: &'static str,
    kind: &'static str,
    request: &T,
    response: &U,
    catalog: &HashMap<&str, serde_json::Value>,
) -> Operation {
    Operation {
        tool_id,
        kind,
        request_bytes: serialized_len(request),
        response_bytes: serialized_len(response),
        schema_bytes: serialized_len(&catalog[tool_id]),
    }
}

fn trace_record(
    mode: &'static str,
    case_id: &'static str,
    comparison: &'static str,
    outcome: &'static str,
    failure_class: Option<&'static str>,
    before: &str,
    at_edit: &str,
    after: &str,
    observed_operations: Vec<Operation>,
) -> TraceRecord {
    let observed_reads = observed_operations
        .iter()
        .filter(|op| op.kind == "read")
        .count();
    let observed_edit_attempts = observed_operations
        .iter()
        .filter(|op| op.kind == "edit")
        .count();
    let operation_value = serde_json::to_value(&observed_operations).unwrap();
    TraceRecord {
        mode,
        case_id,
        comparison,
        outcome,
        failure_class,
        observed_tool_calls: observed_operations.len(),
        observed_reads,
        observed_edit_attempts,
        retry_attempts: observed_edit_attempts.saturating_sub(1),
        operation_digest: digest(&canonical_json(&operation_value)),
        source_digest_before: digest(before),
        source_digest_at_edit: digest(at_edit),
        source_digest_after: digest(after),
        observed_operations,
    }
}

fn anchors_for(content: &str) -> Vec<String> {
    let params = HashlineSchemeParams::default();
    let scheme = params.build_scheme().unwrap();
    scheme
        .generate_anchors(&split_lines(content))
        .iter()
        .map(|anchor| format!("{}:{}", anchor.line, anchor_suffix(anchor)))
        .collect()
}

async fn standard_read(tmp: &TempDir) -> (ReadFileInput, ReadFileOutput) {
    let input = ReadFileInput {
        path: "trace.txt".to_owned(),
        offset: None,
        limit: None,
        pages: None,
        format: None,
    };
    let output = xai_tool_runtime::Tool::run(
        &ReadFileTool,
        test_ctx(test_resources(tmp.path()).into_shared()),
        input.clone(),
    )
    .await
    .unwrap();
    (input, output)
}
async fn hashline_read(tmp: &TempDir) -> (ReadFileInput, ReadFileOutput) {
    let input = ReadFileInput {
        path: "trace.txt".to_owned(),
        offset: None,
        limit: None,
        pages: None,
        format: None,
    };
    let output = xai_tool_runtime::Tool::run(
        &HashlineReadTool,
        test_ctx(test_resources(tmp.path()).into_shared()),
        input.clone(),
    )
    .await
    .unwrap();
    (input, output)
}
async fn standard_edit(
    tmp: &TempDir,
    old: &str,
    new: &str,
) -> (SearchReplaceInput, SearchReplaceOutput) {
    let input = SearchReplaceInput {
        file_path: "trace.txt".to_owned(),
        old_string: old.to_owned(),
        new_string: new.to_owned(),
        replace_all: false,
    };
    let output = xai_tool_runtime::Tool::run(
        &SearchReplaceTool,
        test_ctx(test_resources(tmp.path()).into_shared()),
        input.clone(),
    )
    .await
    .unwrap();
    (input, output)
}
async fn hashline_edit(
    tmp: &TempDir,
    input: HashlineEditInput,
) -> (HashlineEditInput, SearchReplaceOutput) {
    let output = xai_tool_runtime::Tool::run(
        &HashlineEditTool,
        test_ctx(test_resources(tmp.path()).into_shared()),
        input.clone(),
    )
    .await
    .unwrap();
    (input, output)
}
fn write(tmp: &TempDir, source: &str) {
    std::fs::write(tmp.path().join("trace.txt"), source).unwrap();
}
fn content(tmp: &TempDir) -> String {
    std::fs::read_to_string(tmp.path().join("trace.txt")).unwrap()
}

/// `HashlineEditTool` presents typed validation failures as public
/// `SearchReplaceOutput`s.  Validate that public response first; direct
/// `apply_edits` checks below add the internal error enum only as supplemental
/// evidence for the same response classification.
fn assert_hashline_public_failure_unchanged<'a>(
    output: &'a SearchReplaceOutput,
    tmp: &TempDir,
    expected_source: &str,
) -> &'a str {
    assert_eq!(
        content(tmp),
        expected_source,
        "failed public hashline edit changed file bytes"
    );
    match output {
        SearchReplaceOutput::NoMatchesFound(error) => error.message.as_str(),
        SearchReplaceOutput::InvalidInput(message) => message.as_str(),
        SearchReplaceOutput::EditsApplied(_) => {
            panic!("public hashline edit unexpectedly succeeded")
        }
        other => panic!("unexpected public hashline failure response: {other:?}"),
    }
}

#[tokio::test]
async fn croc_005_role_catalog_evidence_is_honest() {
    let profile: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../docs/implementation/toolsets/role-profile-v1.json"
    )))
    .unwrap();
    let roles = profile["roles"].as_array().unwrap();
    for role in roles {
        assert_eq!(
            role["ordered_tool_ids"], role["allowed_tool_ids"],
            "{} ordered tools must equal policy allowance",
            role["id"]
        );
    }
    let registry = ToolRegistryBuilder::new();
    let known = registry.known_tool_ids();
    for id in [
        "GrokBuild:read_file",
        "GrokBuild:list_dir",
        "GrokBuild:grep",
        "GrokBuildHashline:hashline_read",
        "GrokBuildHashline:hashline_edit",
        "GrokBuild:run_terminal_cmd",
    ] {
        assert!(known.contains(id), "registered upstream id missing: {id}");
    }
    for id in [
        "Croc:artifact_write",
        "Croc:finding_write",
        "CrocUi:screenshot",
    ] {
        assert!(
            !known.contains(id),
            "future policy id unexpectedly registered: {id}"
        );
    }
    let explorer_ids = [
        "GrokBuild:read_file",
        "GrokBuild:list_dir",
        "GrokBuild:grep",
    ];
    let explorer_catalog = effective_catalog(&explorer_ids);
    let explorer = roles.iter().find(|role| role["id"] == "explorer").unwrap();
    assert_eq!(explorer["tool_schema_digest"]["state"], "available_subset");
    assert_eq!(
        explorer["tool_schema_digest"]["included_tool_ids"],
        serde_json::json!(explorer_ids)
    );
    assert_eq!(
        explorer["tool_schema_digest"]["digest"],
        schema_digest(&explorer_catalog, &explorer_ids)
    );
    for id in [
        "coordinator",
        "planner",
        "implementer",
        "reviewer",
        "repair",
        "ui_navigator_verifier",
    ] {
        let role = roles.iter().find(|role| role["id"] == id).unwrap();
        assert_eq!(
            role["tool_schema_digest"],
            serde_json::json!({"state":"not_available_policy_only", "digest":null, "included_tool_ids":[]})
        );
        let configs = role["allowed_tool_ids"]
            .as_array()
            .unwrap()
            .iter()
            .map(|id| ToolConfig::from_id(id.as_str().unwrap()))
            .collect();
        assert!(
            !ToolRegistryBuilder::new()
                .validate_config(&ToolServerConfig {
                    tools: configs,
                    behavior_preset: None
                })
                .is_empty(),
            "{id} must not claim a complete effective catalog before its missing/required tools are resolved"
        );
    }
}

#[tokio::test]
async fn croc_005_native_edit_trace_is_deterministic() {
    let standard_catalog = effective_catalog(&["GrokBuild:read_file", "GrokBuild:search_replace"]);
    let hashline_catalog = effective_catalog(&[
        "GrokBuildHashline:hashline_read",
        "GrokBuildHashline:hashline_edit",
    ]);
    let params = HashlineSchemeParams::default();
    let contract: serde_json::Value = serde_json::from_str(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../fixtures/croc-evaluation/hashline/trace-v1.json"
    )))
    .unwrap();
    assert_eq!(
        contract["hashline"],
        serde_json::json!({"scheme":params.scheme, "hash_len":params.hash_len, "chunk_size":params.chunk_size})
    );
    let mut records = Vec::new();

    // Pair 1: same source, no mutation.
    for (mode, is_hashline) in [("standard", false), ("hashline", true)] {
        let tmp = TempDir::new().unwrap();
        write(&tmp, TRACE);
        let (read_i, read_o) = if is_hashline {
            hashline_read(&tmp).await
        } else {
            standard_read(&tmp).await
        };
        let (edit_i, edit_o) = if is_hashline {
            let (i, o) = hashline_edit(
                &tmp,
                HashlineEditInput {
                    file_path: "trace.txt".to_owned(),
                    edits: vec![HashlineOp::Replace {
                        anchor: anchors_for(TRACE)[2].clone(),
                        end_anchor: None,
                        content: "TARGET_CHANGED".to_owned(),
                    }],
                },
            )
            .await;
            (serde_json::to_value(i).unwrap(), o)
        } else {
            let (i, o) = standard_edit(&tmp, "TARGET", "TARGET_CHANGED").await;
            (serde_json::to_value(i).unwrap(), o)
        };
        let ops = if is_hashline {
            vec![
                operation(
                    "GrokBuildHashline:hashline_read",
                    "read",
                    &read_i,
                    &read_o,
                    &hashline_catalog,
                ),
                operation(
                    "GrokBuildHashline:hashline_edit",
                    "edit",
                    &edit_i,
                    &edit_o,
                    &hashline_catalog,
                ),
            ]
        } else {
            vec![
                operation(
                    "GrokBuild:read_file",
                    "read",
                    &read_i,
                    &read_o,
                    &standard_catalog,
                ),
                operation(
                    "GrokBuild:search_replace",
                    "edit",
                    &edit_i,
                    &edit_o,
                    &standard_catalog,
                ),
            ]
        };
        assert!(matches!(edit_o, SearchReplaceOutput::EditsApplied(_)));
        records.push(trace_record(
            mode,
            "fresh_unique",
            "pairwise",
            "success",
            None,
            TRACE,
            TRACE,
            &content(&tmp),
            ops,
        ));
    }

    // Pair 2: one shared neighbour mutation after the observed initial read.
    let same = TRACE.replacen("alpha_1", "MUTATED_NEIGHBOUR", 1);
    for (mode, is_hashline) in [("standard", false), ("hashline", true)] {
        let tmp = TempDir::new().unwrap();
        write(&tmp, TRACE);
        let (read_i, read_o) = if is_hashline {
            hashline_read(&tmp).await
        } else {
            standard_read(&tmp).await
        };
        write(&tmp, &same);
        let (edit_i, edit_o) = if is_hashline {
            let (i, o) = hashline_edit(
                &tmp,
                HashlineEditInput {
                    file_path: "trace.txt".to_owned(),
                    edits: vec![HashlineOp::Replace {
                        anchor: anchors_for(TRACE)[2].clone(),
                        end_anchor: None,
                        content: "TARGET_CHANGED".to_owned(),
                    }],
                },
            )
            .await;
            (serde_json::to_value(i).unwrap(), o)
        } else {
            let (i, o) = standard_edit(&tmp, "TARGET", "TARGET_CHANGED").await;
            (serde_json::to_value(i).unwrap(), o)
        };
        let ops = if is_hashline {
            vec![
                operation(
                    "GrokBuildHashline:hashline_read",
                    "read",
                    &read_i,
                    &read_o,
                    &hashline_catalog,
                ),
                operation(
                    "GrokBuildHashline:hashline_edit",
                    "edit",
                    &edit_i,
                    &edit_o,
                    &hashline_catalog,
                ),
            ]
        } else {
            vec![
                operation(
                    "GrokBuild:read_file",
                    "read",
                    &read_i,
                    &read_o,
                    &standard_catalog,
                ),
                operation(
                    "GrokBuild:search_replace",
                    "edit",
                    &edit_i,
                    &edit_o,
                    &standard_catalog,
                ),
            ]
        };
        if is_hashline {
            let public_message = assert_hashline_public_failure_unchanged(&edit_o, &tmp, &same);
            assert!(
                public_message.contains("Anchor stale"),
                "public hashline response did not classify stale anchor: {public_message}"
            );
            let classified = apply_edits(
                &same,
                &serde_json::from_value::<HashlineEditInput>(edit_i.clone())
                    .unwrap()
                    .edits,
                std::path::Path::new("/croc-005/trace.txt"),
                params.build_scheme().unwrap().as_ref(),
            );
            assert!(
                matches!(classified.output, HashlineEditOutput::Error(ref e) if e.error == HashlineEditErrorKind::AnchorStale)
            );
            records.push(trace_record(
                mode,
                "same_chunk_intervening_mutation",
                "pairwise",
                "expected_failure",
                Some("anchor_stale"),
                TRACE,
                &same,
                &content(&tmp),
                ops,
            ));
        } else {
            assert!(matches!(edit_o, SearchReplaceOutput::EditsApplied(_)));
            records.push(trace_record(
                mode,
                "same_chunk_intervening_mutation",
                "pairwise",
                "success",
                None,
                TRACE,
                &same,
                &content(&tmp),
                ops,
            ));
        }
    }

    // Pair 3: one insertion mutation; each primitive retries from an actual second read.
    let insertion_base = (0..16)
        .map(|i| format!("unique_line_{i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let insertion_mutated = format!(
        "{}\n{}\n{}",
        (0..8)
            .map(|i| format!("unique_line_{i}"))
            .collect::<Vec<_>>()
            .join("\n"),
        (0..8)
            .map(|i| format!("inserted_{i}"))
            .collect::<Vec<_>>()
            .join("\n"),
        (8..16)
            .map(|i| format!("unique_line_{i}"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    for (mode, is_hashline) in [("standard", false), ("hashline", true)] {
        let tmp = TempDir::new().unwrap();
        write(&tmp, &insertion_base);
        let (read1_i, read1_o) = if is_hashline {
            hashline_read(&tmp).await
        } else {
            standard_read(&tmp).await
        };
        write(&tmp, &insertion_mutated);
        if is_hashline {
            let stale = HashlineEditInput {
                file_path: "trace.txt".to_owned(),
                edits: vec![HashlineOp::Replace {
                    anchor: anchors_for(&insertion_base)[12].clone(),
                    end_anchor: None,
                    content: "RECOVERED".to_owned(),
                }],
            };
            let (edit1_i, edit1_o) = hashline_edit(&tmp, stale.clone()).await;
            let public_message =
                assert_hashline_public_failure_unchanged(&edit1_o, &tmp, &insertion_mutated);
            assert!(
                public_message.contains("Anchor stale"),
                "public hashline response did not classify stale anchor: {public_message}"
            );
            let classified = apply_edits(
                &insertion_mutated,
                &stale.edits,
                std::path::Path::new("/croc-005/trace.txt"),
                params.build_scheme().unwrap().as_ref(),
            );
            let error = match classified.output {
                HashlineEditOutput::Error(e) => e,
                _ => panic!("must stale"),
            };
            assert_eq!(error.error, HashlineEditErrorKind::AnchorStale);
            let (read2_i, read2_o) = hashline_read(&tmp).await;
            assert!(error.shifted_anchor.is_some());
            let retry = HashlineEditInput {
                file_path: "trace.txt".to_owned(),
                edits: vec![HashlineOp::Replace {
                    // The preceding public hashline_read observed this exact
                    // post-mutation snapshot; derive its target anchor from
                    // the registered default scheme, not from an inferred
                    // operation count or a different corpus.
                    anchor: anchors_for(&insertion_mutated)[20].clone(),
                    end_anchor: None,
                    content: "RECOVERED".to_owned(),
                }],
            };
            let (edit2_i, edit2_o) = hashline_edit(&tmp, retry).await;
            assert!(
                matches!(edit2_o, SearchReplaceOutput::EditsApplied(_)),
                "public hashline retry failed: {edit2_o:?}"
            );
            records.push(trace_record(
                mode,
                "insert_above_bounded_recovery",
                "pairwise",
                "success",
                None,
                &insertion_base,
                &insertion_mutated,
                &content(&tmp),
                vec![
                    operation(
                        "GrokBuildHashline:hashline_read",
                        "read",
                        &read1_i,
                        &read1_o,
                        &hashline_catalog,
                    ),
                    operation(
                        "GrokBuildHashline:hashline_edit",
                        "edit",
                        &edit1_i,
                        &edit1_o,
                        &hashline_catalog,
                    ),
                    operation(
                        "GrokBuildHashline:hashline_read",
                        "read",
                        &read2_i,
                        &read2_o,
                        &hashline_catalog,
                    ),
                    operation(
                        "GrokBuildHashline:hashline_edit",
                        "edit",
                        &edit2_i,
                        &edit2_o,
                        &hashline_catalog,
                    ),
                ],
            ));
        } else {
            // This is the identical logical target/replacement used by the
            // hashline path.  Exact text survives insertion above it, so the
            // public SearchReplace call succeeds without a fabricated retry.
            let (edit_i, edit_o) = standard_edit(&tmp, "unique_line_12", "RECOVERED").await;
            assert!(matches!(edit_o, SearchReplaceOutput::EditsApplied(_)));
            records.push(trace_record(
                mode,
                "insert_above_bounded_recovery",
                "pairwise",
                "success",
                None,
                &insertion_base,
                &insertion_mutated,
                &content(&tmp),
                vec![
                    operation(
                        "GrokBuild:read_file",
                        "read",
                        &read1_i,
                        &read1_o,
                        &standard_catalog,
                    ),
                    operation(
                        "GrokBuild:search_replace",
                        "edit",
                        &edit_i,
                        &edit_o,
                        &standard_catalog,
                    ),
                ],
            ));
        }
    }

    // Pair 4: one source and one middle-chunk mutation leave two candidates.
    let chunk = (0..8).map(|i| format!("repeat_{i}")).collect::<Vec<_>>();
    let duplicate_base = [chunk.clone(), chunk.clone(), chunk].concat().join("\n");
    let mut duplicate_lines = duplicate_base
        .lines()
        .map(ToOwned::to_owned)
        .collect::<Vec<_>>();
    duplicate_lines[8] = "MUTATED_CHUNK_LINE".to_owned();
    let duplicate_mutated = duplicate_lines.join("\n");
    for (mode, is_hashline) in [("standard", false), ("hashline", true)] {
        let tmp = TempDir::new().unwrap();
        write(&tmp, &duplicate_base);
        let (read_i, read_o) = if is_hashline {
            hashline_read(&tmp).await
        } else {
            standard_read(&tmp).await
        };
        write(&tmp, &duplicate_mutated);
        let (edit_i, edit_o) = if is_hashline {
            let (i, o) = hashline_edit(
                &tmp,
                HashlineEditInput {
                    file_path: "trace.txt".to_owned(),
                    edits: vec![HashlineOp::Replace {
                        anchor: anchors_for(&duplicate_base)[10].clone(),
                        end_anchor: None,
                        content: "CHANGED".to_owned(),
                    }],
                },
            )
            .await;
            (serde_json::to_value(i).unwrap(), o)
        } else {
            let (i, o) = standard_edit(&tmp, "repeat_2", "CHANGED").await;
            (serde_json::to_value(i).unwrap(), o)
        };
        let ops = if is_hashline {
            vec![
                operation(
                    "GrokBuildHashline:hashline_read",
                    "read",
                    &read_i,
                    &read_o,
                    &hashline_catalog,
                ),
                operation(
                    "GrokBuildHashline:hashline_edit",
                    "edit",
                    &edit_i,
                    &edit_o,
                    &hashline_catalog,
                ),
            ]
        } else {
            vec![
                operation(
                    "GrokBuild:read_file",
                    "read",
                    &read_i,
                    &read_o,
                    &standard_catalog,
                ),
                operation(
                    "GrokBuild:search_replace",
                    "edit",
                    &edit_i,
                    &edit_o,
                    &standard_catalog,
                ),
            ]
        };
        if is_hashline {
            let public_message =
                assert_hashline_public_failure_unchanged(&edit_o, &tmp, &duplicate_mutated);
            assert!(
                public_message.contains("Multiple candidates"),
                "public hashline response did not classify ambiguous anchor: {public_message}"
            );
            let classified = apply_edits(
                &duplicate_mutated,
                &serde_json::from_value::<HashlineEditInput>(edit_i.clone())
                    .unwrap()
                    .edits,
                std::path::Path::new("/croc-005/trace.txt"),
                params.build_scheme().unwrap().as_ref(),
            );
            assert!(
                matches!(classified.output,HashlineEditOutput::Error(ref e) if e.error==HashlineEditErrorKind::AmbiguousAnchor)
            );
            records.push(trace_record(
                mode,
                "duplicate_nearby_candidates",
                "pairwise",
                "expected_failure",
                Some("ambiguous_anchor"),
                &duplicate_base,
                &duplicate_mutated,
                &content(&tmp),
                ops,
            ));
        } else {
            assert!(matches!(
                edit_o,
                SearchReplaceOutput::MultipleMatchesFound(_)
            ));
            records.push(trace_record(
                mode,
                "duplicate_nearby_candidates",
                "pairwise",
                "expected_failure",
                Some("multiple_exact_matches"),
                &duplicate_base,
                &duplicate_mutated,
                &content(&tmp),
                ops,
            ));
        }
    }

    // These inputs are API-specific; their rows explicitly prohibit cross-mode comparison.
    let tmp = TempDir::new().unwrap();
    write(&tmp, TRACE);
    let (i, o) = standard_edit(&tmp, "TARGET", "TARGET").await;
    assert!(matches!(o, SearchReplaceOutput::InvalidInput(_)));
    records.push(trace_record(
        "standard",
        "standard_invalid_edit_input",
        "algorithm_specific_not_comparable",
        "expected_failure",
        Some("invalid_input"),
        TRACE,
        TRACE,
        &content(&tmp),
        vec![operation(
            "GrokBuild:search_replace",
            "edit",
            &i,
            &o,
            &standard_catalog,
        )],
    ));
    let tmp = TempDir::new().unwrap();
    write(&tmp, TRACE);
    let input = HashlineEditInput {
        file_path: "trace.txt".to_owned(),
        edits: vec![HashlineOp::Replace {
            anchor: "malformed".to_owned(),
            end_anchor: None,
            content: "NO".to_owned(),
        }],
    };
    let (i, o) = hashline_edit(&tmp, input).await;
    let public_message = assert_hashline_public_failure_unchanged(&o, &tmp, TRACE);
    assert!(
        public_message.contains("Malformed anchor"),
        "public hashline response did not classify malformed anchor: {public_message}"
    );
    let classified = apply_edits(
        TRACE,
        &i.edits,
        std::path::Path::new("/croc-005/trace.txt"),
        params.build_scheme().unwrap().as_ref(),
    );
    assert!(
        matches!(classified.output,HashlineEditOutput::Error(ref e) if e.error==HashlineEditErrorKind::InvalidInput)
    );
    records.push(trace_record(
        "hashline",
        "hashline_malformed_anchor",
        "algorithm_specific_not_comparable",
        "expected_failure",
        Some("invalid_input"),
        TRACE,
        TRACE,
        &content(&tmp),
        vec![operation(
            "GrokBuildHashline:hashline_edit",
            "edit",
            &i,
            &o,
            &hashline_catalog,
        )],
    ));
    let tmp = TempDir::new().unwrap();
    write(&tmp, TRACE);
    let (i, o) = standard_edit(&tmp, "NOT_IN_FILE", "CHANGED").await;
    assert!(matches!(o, SearchReplaceOutput::NoMatchesFound(_)));
    records.push(trace_record(
        "standard",
        "standard_missing_exact_target",
        "algorithm_specific_not_comparable",
        "expected_failure",
        Some("exact_match_missing"),
        TRACE,
        TRACE,
        &content(&tmp),
        vec![operation(
            "GrokBuild:search_replace",
            "edit",
            &i,
            &o,
            &standard_catalog,
        )],
    ));
    let tmp = TempDir::new().unwrap();
    write(&tmp, TRACE);
    let input = HashlineEditInput {
        file_path: "trace.txt".to_owned(),
        edits: vec![HashlineOp::Replace {
            anchor: "999:abc:def".to_owned(),
            end_anchor: None,
            content: "NO".to_owned(),
        }],
    };
    let (i, o) = hashline_edit(&tmp, input).await;
    let public_message = assert_hashline_public_failure_unchanged(&o, &tmp, TRACE);
    assert!(
        public_message.contains("out of range"),
        "public hashline response did not classify missing anchor: {public_message}"
    );
    let classified = apply_edits(
        TRACE,
        &i.edits,
        std::path::Path::new("/croc-005/trace.txt"),
        params.build_scheme().unwrap().as_ref(),
    );
    assert!(
        matches!(classified.output,HashlineEditOutput::Error(ref e) if e.error==HashlineEditErrorKind::AnchorNotFound)
    );
    records.push(trace_record(
        "hashline",
        "hashline_out_of_range_anchor",
        "algorithm_specific_not_comparable",
        "expected_failure",
        Some("anchor_not_found"),
        TRACE,
        TRACE,
        &content(&tmp),
        vec![operation(
            "GrokBuildHashline:hashline_edit",
            "edit",
            &i,
            &o,
            &hashline_catalog,
        )],
    ));

    assert_eq!(records.len(), 12);
    println!(
        "croc-005-native-edit-trace:{}",
        serde_json::to_string(&records).unwrap()
    );
}
