# Pinned upstream capability inventory

Issue: CROC-001

Upstream: xAI Grok Build

Commit: `ed6d543643628663873c5de28298e022ed634238`

Inventory date: 2026-08-05

This inventory describes the checked-out source, not Croc's future-state documentation. The machine-readable companion is `upstream-manifest.json`.

## Workspace and composition root

`cargo metadata --no-deps --format-version 1` reports 81 workspace packages. The executable composition root is `xai-grok-pager-bin` at `crates/codegen/xai-grok-pager-bin`; its `xai-grok-pager` target composes the TUI with the `xai-grok-shell` runtime. Official installs rename that artifact to `grok`. Croc can add a `croc` target at this composition root without introducing another application runtime.

Source evidence:

- `Cargo.toml`
- `crates/codegen/xai-grok-pager-bin/Cargo.toml`
- `crates/codegen/xai-grok-pager-bin/src/main.rs`
- `crates/codegen/xai-grok-shell/src/lib.rs`

## Built-in orchestration and agents

Upstream includes a `grok-build-orchestrator` agent definition. Its prompt assigns planning, coordination, review, and synthesis to the coordinator while delegating modifications, deeper exploration, builds, and tests. The orchestrator has read/search, subagent, workflow, plan, web, skill/MCP, and monitoring tools and excludes direct file-write tools. Built-in `explore` and `plan` definitions enforce read-only behavior through tool allowlists. The default and hashline toolsets remain writable implementer-capable paths.

Subagent infrastructure supports foreground/background execution, cancellation tokens, `fork_context`, explicit `resume_from`, typed output schemas, worktree isolation, durable source-session reconstruction, waiting, task output, and termination. `SubagentRequest` already has an optional cwd, but workflow-spawned requests always set it to `None` at this revision.

Source evidence:

- `crates/codegen/xai-grok-agent/src/config.rs` (`ORCHESTRATOR_PROMPT_BODY`, toolset constructors, `grok_build_orchestrator`)
- `crates/codegen/xai-grok-agent/src/discovery.rs` (built-in name resolution tests)
- `crates/codegen/xai-grok-shell/src/agent/subagent/mod.rs`
- `crates/codegen/xai-grok-shell/src/agent/subagent/handle_request.rs`
- `crates/codegen/xai-grok-shell/src/session/workflow/host_service.rs`

## Workflow runtime

The in-process Rhai runtime already provides deterministic host calls, sequential and parallel agent execution, phases, structured output validation, scratch artifacts, templates, Git diffs, telemetry emission, cancellation, pause outcomes, budget queries, journaling, and replay divergence detection.

Pinned limits are:

- default agent budget: 128 logical calls;
- maximum agent budget: 1,024;
- maximum items validated in one `parallel()` call: 1,024;
- maximum concurrently executing workflow agents: 16;
- maximum attempted agent runs including one schema-contract retry: 2,048;
- maximum host calls: 10,000;
- maximum journal size: 64 MiB;
- maximum journal entries: 10,000;
- active workflow runs per session: 4.

`AgentOpts.max_output_tokens` remains parseable for compatibility but the workflow host explicitly
ignores it. Workflow scripts budget logical agent calls through the validated agent budget instead;
later Croc budget design must not mistake this field for an enforced token ceiling.

The workflow journal uses monotonic dense sequence numbers and a request hash. It heals an incomplete final JSONL record, rejects malformed complete records and symlinks, enforces restore bounds, and fails on replay divergence. Session workflow state, immutable arguments, script revisions, and materialized state use crash-conscious atomic writes. Resume rejects changed arguments or scripts and reconciles logical agent usage from the journal.

Source evidence:

- `crates/codegen/xai-workflow/src/lib.rs`
- `crates/codegen/xai-workflow/src/host.rs`
- `crates/codegen/xai-workflow/src/engine.rs`
- `crates/codegen/xai-workflow/src/journal.rs`
- `crates/codegen/xai-grok-shell/src/session/workflow/manager.rs`
- `crates/codegen/xai-grok-shell/src/session/workflow/store.rs`
- `crates/codegen/xai-grok-shell/src/session/workflow/tracker.rs`

## Reusable persistence and identity primitives

Upstream uses UUIDv7 for workflow and agent identities. It contains locked JSONL append/rewrite paths, filesystem locks, durable file and parent-directory syncs, create-new atomic artifacts, atomic replacement, and bounded restoration. These are sufficient primitives for a Croc event/job store; a database is not justified for C1.

Source evidence:

- `crates/codegen/xai-grok-shell/src/session/workflow/manager.rs` and `host_service.rs` (`Uuid::now_v7`)
- `crates/codegen/xai-grok-shell/src/session/storage/jsonl/mod.rs` (exclusive append lock and durable sync)
- `crates/codegen/xai-grok-shell/src/session/workflow/store.rs` (atomic create/replace)
- `crates/codegen/xai-file-utils/src/events/log.rs` (typed JSONL session events)
- `crates/codegen/xai-grok-shell/src/leader/lock.rs` (bounded filesystem lock acquisition)

## Worktree isolation

The workflow option `isolation_worktree` maps to `SubagentIsolationMode::Worktree`, and upstream supplies both session worktree management and the `xai-fast-worktree` crate. Upstream source includes resume-isolation and failure-cleanup tests; the local attempt to execute the focused shell test was blocked before test execution by the recorded Alpine/musl `sqlite-vec` build failure. Croc should extend the spawn boundary with registered project identity/canonical cwd rather than replace worktree management.

Source evidence:

- `crates/codegen/xai-workflow/src/host.rs`
- `crates/codegen/xai-grok-shell/src/session/workflow/host_service.rs`
- `crates/codegen/xai-grok-shell/src/session/worktree.rs`
- `crates/codegen/xai-grok-shell/src/session/worktree_pool.rs`
- `crates/codegen/xai-fast-worktree/src/api.rs`

## Hashline editing and role toolsets

Upstream implements `hashline_read`, `hashline_grep`, and atomic `hashline_edit` with chunk/content-only schemes, stale-anchor classification, bounded shifted-anchor recovery, fresh retry context, range policy, deterministic line hashing, and an offline benchmark harness. The toolset registry supports external public and internal presets and preserves provider-facing tool ordering.

This is enough to measure and select native hashline behavior; Morph or another editing protocol is not justified before CROC-005 results.

Source evidence:

- `crates/codegen/xai-grok-tools/src/implementations/grok_build_hashline/`
- `crates/codegen/xai-grok-tools/src/util/hash.rs`
- `crates/codegen/xai-grok-agent/src/config.rs`

## Providers and compaction

The sampler supports OpenAI-compatible Chat Completions, OpenAI Responses, and Anthropic Messages wire backends with streaming transforms, reasoning handling, retry classification, usage/cost data, and cache fields. The shell owns compaction triggering, cancellation, persistence, recovery, metrics, and retry/degradation behavior through the shared `xai-grok-compaction` engine. Provider expansion must preserve these semantics rather than flatten them behind a new gateway.

Source evidence:

- `crates/codegen/xai-grok-sampling-types/src/types.rs` (`ApiBackend`)
- `crates/codegen/xai-grok-sampler/src/client.rs`
- `crates/codegen/xai-grok-sampler/src/stream/`
- `crates/common/xai-grok-compaction/src/`
- `crates/codegen/xai-grok-shell/src/session/compaction.rs`

## Telemetry

Workflow scripts can emit named JSON telemetry with a replay flag. Workflow agent results already expose success, cancellation, tokens, and duration; trackers maintain counts and elapsed time. The sampling layer reports usage/cost and the telemetry crate emits structured events. CROC-003 can define a stable job envelope above these primitives without adding a dashboard or telemetry service.

Source evidence:

- `crates/codegen/xai-workflow/src/host.rs`
- `crates/codegen/xai-workflow/src/engine.rs`
- `crates/codegen/xai-grok-shell/src/session/workflow/host_service.rs`
- `crates/codegen/xai-grok-shell/src/session/workflow/tracker.rs`
- `crates/codegen/xai-grok-telemetry/src/`
- `crates/codegen/xai-grok-sampler/src/metrics.rs`

## Proven C1 gaps

The following are absent or materially insufficient at the pinned revision:

1. No Croc product binary or XDG `croc` paths exist; the composition root is branded and invoked as Grok Build.
2. No project registry maps stable IDs to canonical repository paths, branches, commands, risk, or repository-owned `.croc` policy.
3. `AgentOpts` has no project ID or cwd, and the workflow host constructs `SubagentRequest { cwd: None }`; a workflow is bound to its parent session cwd.
4. Workflow persistence is nested inside a conversation session. There is no global durable Croc job identity, append-only lifecycle event stream, owner epoch, artifact index, steering/approval state, reconciliation, or job CLI.
5. No immutable Intent/WorkPacket, typed Croc Finding/GateOutcome, DeliveryRecord, ShipReport, or approval-gated commit delivery contract exists.
6. There is no `croc.jobs_core` feature gate or clean-room first-job fixture.

These gaps justify extensions inside the existing shell/runtime and composition root. They do not justify a new scheduler, database, daemon, provider gateway, worktree engine, JSONL library, compactor, or editing protocol.

### Gap evidence

All absence probes below are scoped to runtime Rust and Cargo definitions at the pinned revision;
future-state reference packages and this implementation inventory are deliberately excluded.

| Claim | Reproducible evidence |
|---|---|
| No Croc runtime identity or C1 domain types | `rg -l -i --glob '*.rs' --glob '*.toml' 'croc|WorkPacket|ShipReport|DeliveryRecord|jobs_core|owner_epoch' Cargo.toml crates` returns no paths. |
| No project registry definition | `rg -l --glob '*.rs' 'struct ProjectRegistry|enum ProjectRegistry|type ProjectRegistry' crates` returns no paths. |
| No project/cwd fields on workflow agents | The bounded `AgentOpts` definition in `crates/codegen/xai-workflow/src/host.rs` contains neither `project_id` nor `cwd`; `host_service.rs` constructs the request with `cwd: None` at line 439 in this revision. |
| Persistence is conversation-scoped | `crates/codegen/xai-grok-shell/src/session/workflow/store.rs` roots workflow state beneath a session directory; no global job store or owner epoch appears in runtime source. |
| Existing similarly named gates are not Croc delivery gates | `ClientHookGateOutcome` in `crates/codegen/xai-grok-telemetry/src/events.rs` classifies reverse client-hook responses only; it is not the typed Croc finding/delivery contract described by the accepted plan. |

The exact commands, exit statuses, tool versions, focused tests, and namespace stderr are retained in
the CROC-001 verification record.

## Environment probe

The pinned toolchain, DotSlash, and `protoc` run successfully. Bubblewrap 0.11.0 is present, but `bwrap --unshare-user ...` fails because this kernel does not permit the required user namespace. C1 therefore uses worktree/process isolation. The limitation is deferred to the resource/sandbox scheduling milestone and is not treated as a source defect.

## Rollback

CROC-001 changes only governance, inventory, and verification artifacts. Rollback is removal of those artifacts; no upstream runtime behavior is changed.
