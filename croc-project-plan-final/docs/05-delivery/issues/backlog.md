# Implementation Backlog

This file is the complete capability map, not a claim that every issue is implementation-ready. Issues are refined immediately before their milestone. The executable first slice is defined in [implementation-ready-core-slice.md](implementation-ready-core-slice.md). Acceptance criteria remain normative.

## CROC-001 — Inventory upstream capabilities

**Track:** Foundation M0

Document exact upstream commit, crates, tools, workflow limits, and gaps.

**Acceptance criteria**

- Baseline is source-linked; every claimed gap has a reproduction or code pointer.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-002 — Create evaluation fixture repository

**Track:** Foundation M0

Build small, medium, migration, optimization, UI, and recovery fixtures.

**Acceptance criteria**

- Fixtures run offline where possible and expose held-out checks.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-003 — Define telemetry envelope

**Track:** Foundation M0

Specify outcome, economics, harness, and coordination metrics.

**Acceptance criteria**

- One run produces machine-readable metrics and artifact pointers.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-004 — Capture baseline runs

**Track:** Foundation M0

Run stock single-agent and orchestrator configurations.

**Acceptance criteria**

- At least three repeated runs per core fixture with versioned results.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-005 — Baseline hashline and role toolsets

**Track:** Foundation M0

Measure upstream hashline editing and define minimal role-specific toolsets before adding alternative edit or context machinery.

**Acceptance criteria**

- Hashline success, stale-anchor retry, token use, and failure modes are benchmarked against the standard path.
- Coordinator, explorer, planner, implementer, reviewer, repair, and UI roles have explicit allow/deny tool tests.
- Prompt/tool ordering and output budgets are recorded for provider cache and reliability baselines.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-010 — Establish remote and donor policy

**Track:** Provider P1

Configure upstream/origin/donor and contributor documentation.

Record the reviewed fork design map separately from the Open Grok code-donor
ledger. Forge, Agent TUI, Legion, Hyper, and grok-pi remain read-only design
references until a bounded issue authorizes a specific transplant.

**Acceptance criteria**

- No donor history is merged wholesale; donor is clearly read-only.
- The reviewed fork/design map names each reference, snapshot, reusable idea,
  explicit exclusion, and downstream issue without widening the product
  contract.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-011 — Create Open Grok port ledger

**Track:** Provider P1

Add source/destination/deviation/test/delete-condition records.

**Acceptance criteria**

- Every transplanted feature has a ledger entry.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-012 — Port Codex OAuth and identity

**Track:** Provider P1

Transplant authentication and provider identity behavior.

**Acceptance criteria**

- Interactive login and token refresh are contract-tested.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-013 — Port Codex model catalog and Responses transport

**Track:** Provider P1

Add live discovery, stream continuation, cancellation, and usage.

**Acceptance criteria**

- Recorded fixtures cover stream events, retries, and continuation.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-014 — Port Codex compaction and Code Mode

**Track:** Provider P1

Integrate remote compaction and coding-specific execution behavior.

**Acceptance criteria**

- Long-session fixture survives compaction without losing task intent.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-015 — Implement DeepSeek V4 adapter

**Track:** Provider P1

Support Flash/Pro, thinking tool continuity, usage, cache, and rate limits.

**Acceptance criteria**

- Long thinking-mode tool fixture has no protocol 400s and reports usage.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-016 — Add capability profiles

**Track:** Provider P1

Resolve coordinator, planner, worker, reviewer, and verifier profiles.

**Acceptance criteria**

- Profiles are configurable and persisted with resolved model identity.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-017 — Implement prompt-fragment and stable-prefix library

**Track:** Provider P1

Add concise, versioned role prompt fragments derived from measured pstack principles without importing fixed workflows.

**Acceptance criteria**

- Fragments cover grounding, architecture challenge, implementation briefs, evidence review, repair, and synthesis.
- The coordinator composes only needed fragments and records prompt/tool digests.
- DeepSeek and Codex profiles preserve stable provider prefixes and tool ordering where beneficial.
- A/B fixtures show the effect of each fragment, and every fragment is independently removable.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-020 — Implement project registry

**Track:** Core C1

Add global and repository-owned project configuration.

**Acceptance criteria**

- Projects can be added, inspected, validated, and referenced by ID.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-021 — Implement event-sourced job store

**Track:** Core C1

Persist events, materialized state, attempts, and artifacts.

**Acceptance criteria**

- State rebuild and corruption tests pass.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-022 — Add job lifecycle commands and tools

**Track:** Core C1

Expose start/status/steer/pause/resume/cancel/approve/artifacts.

**Acceptance criteria**

- CLI and coordinator tools share one implementation and schemas.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-023 — Implement startup reconciliation

**Track:** Core C2

Recover interrupted jobs and worktrees idempotently.

**Acceptance criteria**

- Kill-and-restart fixture does not repeat completed side effects.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-024 — Implement ship report

**Track:** Core C1

Produce concise outcome, verification, risk, fixes, and unresolved items.

**Acceptance criteria**

- Completed jobs always have a versioned report.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-025 — Emit observer lifecycle events

**Track:** Core C2

Provide stable event stream for Herdr and other read-only consumers.

**Acceptance criteria**

- Observer absence never affects job correctness.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-030 — Implement WorkPacket and intent artifacts

**Track:** Core C1

Create schema, amendments, and derived unit briefs.

**Acceptance criteria**

- Constraints and exclusions survive all fixture handoffs.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-031 — Add workflow project/cwd targeting

**Track:** Core C1

Allow workflow-spawned agents to operate in explicit projects.

**Acceptance criteria**

- Parallel agents can safely target different registered repos.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-032 — Implement adaptive topology planner

**Track:** Core C2

Generate the minimum execution graph from packet and policy.

**Acceptance criteria**

- Small fixture uses no needless planner/reviewer; complex fixture does.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-033 — Add execution primitives

**Track:** Core C2

Implement partition, sample, reduce, verify, repair, falsify, and pause.

**Acceptance criteria**

- Each primitive has deterministic tests and bounded outputs.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-034 — Implement typed findings and gate outcomes

**Track:** Core C1

Normalize deterministic and model reviewer results.

**Acceptance criteria**

- Invalid actions fail safely; evidence is required for blockers.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-035 — Implement read-only review and repair loop

**Track:** Core C2

Separate judging from writing and rerun originating gates.

**Acceptance criteria**

- Repair is bounded, observable, and cannot bypass the gate.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-036 — Implement approval policy

**Track:** Core C2

Map risk and finding actions to auto-complete or user decision.

**Acceptance criteria**

- High-risk ambiguity cannot silently complete.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-037 — Classify infrastructure failures before repair

**Track:** Core C2

Distinguish cancelled CI, flaky infrastructure, provider outages, and environment exhaustion from reproducible code defects.

**Acceptance criteria**

- Deterministic retry policy runs before any code-repair agent for known infrastructure states.
- Fixtures prove cancelled CI and provider outages do not trigger unrelated edits.
- Uncertain failures preserve evidence and surface a focused status rather than a fabricated diagnosis.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-038 — Enforce bounded delegation and inherited budgets

**Track:** Core C2

Limit agent depth and ensure descendants cannot reset or expand parent budgets.

**Acceptance criteria**

- Default topology is coordinator to leaf, with at most one optional workstream-lead layer.
- Depth, agent, token, cost, and time budgets are inherited and tested across nested calls.
- Unrestricted recursion and toolset escalation are rejected deterministically.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-040 — Implement population policy engine

**Track:** Experimental E1

Select initial width, widening, and stopping from metrics.

**Acceptance criteria**

- Synthetic policy tests cover saturation, contention, and budgets.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-041 — Implement rolling dispatcher and reservations

**Track:** Experimental E1

Reserve agent and provider capacity without launching blindly.

**Acceptance criteria**

- Cancellation releases reservations and no budget is overspent.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-042 — Implement hierarchical reduction

**Track:** Experimental E1

Reduce large result sets with bounded fan-in and evidence preservation.

**Acceptance criteria**

- Coordinator never receives unbounded raw worker reports.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-043 — Implement duplicate and contradiction detection

**Track:** Experimental E1

Track semantically duplicate findings/work and conflicting claims.

**Acceptance criteria**

- Population telemetry reports useful unique yield.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-044 — Run DeepSeek scaling study

**Track:** Experimental E1

Evaluate widths and variation strategies across task classes.

**Acceptance criteria**

- Report identifies task-conditioned policies, not one magic number.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-045 — Add hotspot and architecture-health controls

**Track:** Experimental E1

Detect contested files, megafiles, proliferation, and churn.

**Acceptance criteria**

- Policy can pause new writes and request refactoring/integration.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-046 — Run population use-case pilots

**Track:** Experimental E1

Validate elastic populations across distinct shapes rather than optimizing only one benchmark.

**Acceptance criteria**

- At minimum, repository intelligence, migration, hypothesis/falsification, review, and scoreable candidate-search pilots are run.
- UI exploration and GUI chaos are prepared for M5 with sandbox/evaluator capacity measured.
- Results report marginal accepted yield, duplication, evaluator saturation, integration pressure, and simpler baselines.
- Negative results narrow or remove policy rather than adding permanent ceremony.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-050 — Implement UI exploration artifacts

**Track:** Experimental E2

Support isolated UI concepts, screenshots, rationales, and task scoring.

**Acceptance criteria**

- At least one UI fixture produces comparable candidate evidence.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-051 — Implement GUI chaos navigator

**Track:** Experimental E2

Drive disposable app environments with varied personas and policies.

**Acceptance criteria**

- Action traces, state hashes, and reset behavior are reproducible.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-052 — Implement independent GUI verifier

**Track:** Experimental E2

Separate navigation from anomaly attribution and severity.

**Acceptance criteria**

- Known defects are reported rather than dismissed as agent mistakes.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-053 — Implement state abstraction and novelty control

**Track:** Experimental E2

Avoid equivalent-state loops while preserving failure diversity.

**Acceptance criteria**

- Exploration coverage and unique defect yield improve over random baseline.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-054 — Complete program job frontier

**Track:** Core C3

Add durable unit queue, leases, rolling integration, and invalidation.

**Acceptance criteria**

- Large migration resumes and lands units continuously.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-055 — Integrate Herdr status surface

**Track:** Release R1

Render coordinator, job, population, gate, and approval state.

**Acceptance criteria**

- Leaf-worker noise is hidden by default with drill-down available.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-056 — Security and redaction hardening

**Track:** Core C3

Audit credentials, artifacts, capabilities, and destructive UI actions.

**Acceptance criteria**

- Threat-model tests and secret-redaction fixtures pass.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-057 — Release documentation and migration

**Track:** Release R1

Publish user docs, config reference, examples, and upgrade path.

**Acceptance criteria**

- A fresh user completes first multi-project job from docs alone.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.

## CROC-058 — Add documentation traceability and completeness checks

**Track:** Release R1

Keep architecture decisions, specifications, CLI/configuration reference, examples, and issue delivery synchronized.

**Acceptance criteria**

- CI checks links, anchors, code fences, generated command/config references, manifest coverage, and suspicious unfinished endings.
- Every accepted ADR maps to implementation issues and verification evidence.
- Public documentation distinguishes implemented, experimental, and postponed capabilities.
- Relevant tests, telemetry, documentation, and rollback/disable path are included.


## Operational completion and delivery

## CROC-060 — Implement Git delivery state machine

**Track:** Core C1
**Dependencies:** CROC-021, CROC-023, CROC-031, CROC-034, CROC-036

Implement durable worktree, branch, commit, integration, push, PR, CI, merge, and cleanup states.

**Acceptance criteria**

- A sample job reaches a review-ready PR without modifying the user's primary checkout.
- Repeated branch, push, PR, and merge requests are idempotent.
- Recovery tests interrupt before and after every side-effect boundary.
- Policy can stop at artifacts, commit, PR, or approved merge.

## CROC-061 — Add neutral integration and hotspot control

**Track:** Core C3
**Dependencies:** CROC-041, CROC-045, CROC-060

Create a dedicated integrator, conflict evidence packet, path-hotspot telemetry, and writer admission pause.

**Acceptance criteria**

- Leaf workers cannot resolve unfamiliar concurrent changes opportunistically.
- Hotspot thresholds stop new writers and trigger decomposition or integration.
- Fixtures cover compatible edits, semantic conflicts, and human branch changes.

## CROC-062 — Add PR, CI, and merge adapters

**Track:** Core C3
**Dependencies:** CROC-060

Implement repository-host boundaries, durable PR markers, CI classification, review status, and merge-policy enforcement.

**Acceptance criteria**

- PR create/update is idempotent.
- Cancelled and infrastructure CI do not dispatch source repair.
- Branch protection, required checks, configured reviewers, findings, and Croc approval all gate merge.

## CROC-063 — Implement foreground and detached supervisor modes

**Track:** Core C2
**Dependencies:** CROC-021, CROC-022, CROC-023

Add ownership leases, epochs, heartbeats, local control socket, detach/attach, safe shutdown, and takeover reconciliation.

**Acceptance criteria**

- TUI exit follows configured pause, detach, cancel-active, or prompt policy.
- Two supervisors cannot dispatch the same job.
- Stale-epoch output is quarantined.
- Detached mode uses the same binary and remains optional.

## CROC-064 — Expose program unit operations

**Track:** Core C3
**Dependencies:** CROC-054, CROC-063

Implement unit listing, inspection, priority, retry, skip, invalidation, integration, and partial delivery.

**Acceptance criteria**

- Operations are event-sourced and preserve attempts.
- Premise changes invalidate downstream units without deleting evidence.
- Partial delivery requires an amended deliverable and normal gates.

## CROC-065 — Implement evaluator registry and results

**Track:** Experimental E1
**Dependencies:** CROC-023, CROC-034

Add versioned command/native/model evaluator definitions, typed results, evidence, trust, and environment fingerprints.

**Acceptance criteria**

- Evaluator failure is distinct from candidate failure.
- Results record candidate digest, resources, raw samples, environment, and evaluator version.
- Project and user definitions resolve deterministically.

## CROC-066 — Add evaluator calibration and anti-gaming controls

**Track:** Experimental E1
**Dependencies:** CROC-065

Implement known-good/bad calibration, noise estimation, held-out evaluators, meaningful-improvement thresholds, and fixed selection protocols.

**Acceptance criteria**

- Automatic widening is refused when calibration is unreliable.
- Noisy metrics use repeated measurements and confidence-aware selection.
- Selection protocol is recorded before results.
- A fixture detects visible-score improvement with held-out regression.

## CROC-067 — Implement local resource and sandbox scheduler

**Track:** Experimental E1
**Dependencies:** CROC-022, CROC-040

Schedule CPU, memory, disk, worktrees, ports, browsers, app instances, account pools, network, and sandboxes.

**Acceptance criteria**

- Hard leases are atomic and recoverable.
- Resource exhaustion queues work instead of triggering source repair.
- Backpressure limits evaluator, reducer, and integration backlog.
- Restart reconciles leaked resources.

## CROC-068 — Add browser and application-instance pools

**Track:** Experimental E2
**Dependencies:** CROC-052, CROC-053, CROC-067

Provide isolated browser profiles, dynamic ports, readiness probes, accounts, reset verification, and artifact paths.

**Acceptance criteria**

- Parallel workers cannot share cookies, ports, accounts, or output paths accidentally.
- Failed reset prevents reuse.
- Action, duration, network, and destructive-operation budgets are enforced.

## CROC-069 — Implement stable headless interfaces

**Track:** Core C3
**Dependencies:** CROC-021, CROC-025, CROC-063

Expose JSON/JSONL schemas, exit codes, idempotency keys, request documents, and resumable events.

**Acceptance criteria**

- Machine stdout contains no prose.
- Event followers resume and deduplicate.
- A CI fixture starts, observes, approves, delivers, and exports a job without TUI.
- Schema and command documentation is generated from source.

## CROC-070 — Enforce project provider, tool, network, and secret policy

**Track:** Core C2
**Dependencies:** CROC-015, CROC-016, CROC-020, CROC-038

Filter capability before routing and pass only scoped credentials.

**Acceptance criteria**

- A denied provider cannot be selected as fallback.
- Dry run explains controlling policy without sending source.
- Child processes do not inherit unrelated credentials.
- Source, logs, screenshots, and secrets can have separate rules.

## CROC-071 — Add local UI artifact gallery

**Track:** Experimental E2
**Dependencies:** CROC-050, CROC-051, CROC-056

Serve published visual evidence and record annotations, pairwise preferences, rubric scores, and selected bases.

**Acceptance criteria**

- Gallery cannot access unpublished paths.
- Candidate identity can be blinded.
- Human decisions become durable evaluator artifacts.
- Responsive, trace, accessibility, and implementation evidence can be compared together.

## CROC-072 — Define extension surfaces

**Track:** Core C3
**Dependencies:** CROC-017, CROC-065, CROC-069, CROC-070

Document and validate agents, skills, prompt fragments, evaluators, gates, profiles, toolsets, hooks, and optional CLI adapters.

**Acceptance criteria**

- Each extension has schema, discovery, permissions, and example.
- Extensions cannot expand project policy or tool access.
- Existing upstream agents and skills have compatibility tests.

## CROC-073 — Generate reference documentation from source

**Track:** Core C1
**Dependencies:** CROC-069

Generate CLI, config, events, states, and schema reference from Rust definitions.

**Acceptance criteria**

- CI detects command, flag, state, or field drift.
- Examples run against a fixture binary.
- Provider/profile vocabulary is canonical.

## CROC-074 — Build the complete first-job fixture

**Track:** Core C1
**Dependencies:** CROC-060, CROC-063, CROC-069, CROC-073

Create a public sample repository and captured walkthrough from installation to cleanup.

**Acceptance criteria**

- Covers provider, registration, intent/budget preview, live status, diff, evidence, repair, approval, delivery, report, and cleanup.
- The transcript is regenerated in release CI.

## CROC-075 — Publish provider authentication and capability matrix

**Track:** Release R1
**Dependencies:** CROC-012, CROC-013, CROC-015, CROC-016

Normalize API key, OAuth/subscription, endpoint, catalog, tools, vision, compaction, usage, concurrency, price, and fallback behavior.

**Acceptance criteria**

- Pricing is labeled provider-reported, configured, cached, or unknown.
- Unknown price cannot satisfy a hard cost ceiling without a configured bound.
- Generic local/OpenAI-compatible behavior is explicit.
- Reproducible profiles pin provider/model/behavior versions.

## CROC-076 — Add role-based documentation journeys

**Track:** Release R1
**Dependencies:** CROC-073, CROC-074

Create guided paths for new users, upstream migrants, program operators, population experimenters, UI/QA, security, automation, and extension authors.

**Acceptance criteria**

- Every primary guide has prerequisites, outcome, next step, and related reference.
- No journey ends before an operational result.
- A fresh user completes the first job without undocumented commands.


## CROC-080 — Implement setup, diagnostics, and generated completions

**Track:** Release R1

Own `croc setup`, `croc doctor`, feature reporting, and shell completion generation.

**Acceptance criteria**

- Clean-environment setup and every diagnostic category are fixture-tested.
- Completions and help are generated from runtime command definitions.

## CROC-081 — Implement signed release and update lifecycle

**Track:** Release R1

Define release assets, checksums/signatures, version metadata, and the supported update path.

**Acceptance criteria**

- Tampered assets fail verification; package-manager and self-update behavior are unambiguous.

## CROC-082 — Implement state migrations and rollback markers

**Track:** Release R1

Own `croc migrate inspect|apply`, backups, integrity checks, and downgrade documentation.

**Acceptance criteria**

- Repeated migration is safe; interrupted migration recovers or stops with actionable state.

## CROC-083 — Implement storage lifecycle and auditable deletion

**Track:** Release R1

Own storage report/prune, job export, retention, and deletion semantics.

**Acceptance criteria**

- Dry-run is exact; delivered Git objects are never mistaken for disposable Croc artifacts.

## CROC-084 — Add scheduled upstream compatibility CI

**Track:** Release R1

Run stock-upstream, Croc-disabled, and Croc-core fixtures against the tracked upstream and candidate updates.

**Acceptance criteria**

- Reports identify changed seams, duplicate local patches, schema drift, and compatibility failures.

## CROC-085 — Maintain the fork patch inventory and divergence budget

**Track:** Release R1

Generate a patch inventory with owner, crate/path, evidence, disable path, and deletion condition.

**Acceptance criteria**

- Unowned or stale compatibility shims block stable release; maintenance metrics are included in release review.

## CROC-086 — Add project-level product evaluation dashboard

**Track:** Every release

Compare Croc against stock baselines and publish success, regression, and kill-criterion evidence.

**Acceptance criteria**

- Release review can identify features that should be promoted, redesigned, or deleted.
