# CROC-070 intent — Enforce project provider, tool, network, and secret policy

Status: implemented (worktree `agent-af52177cf515b4fa3`)
Intent version: 1
Updated: 2026-08-07

## Objective

Filter capability before routing and pass only scoped credentials. The project's policy (allowed/denied providers, tool allowlist, network gate, secret rules, source/log policies) is evaluated against the routing request — requested provider plus the `CapabilityProfile` (CROC-016) that would serve it — before any dispatch; a denied provider cannot be selected as a fallback, dry run explains the controlling policy without sending source content, child processes do not inherit unrelated credentials, and source, logs, and secrets carry separate rules.

## Acceptance criteria

- Allowed provider passes: `evaluate_provider_policy` returns `passed` with no violations when the requested provider and the capability's bound provider are both allowed.
- Denied provider rejected: a provider on `denied_providers` is a violation even when it is also allowlisted (deny wins), and a capability whose `ModelIdentity.provider` is denied cannot be used — the fallback selection fails closed.
- Tool not in allowlist is a violation: every tool in `capability.tools` must be in `allowed_tools` (when the allowlist is non-empty); a tool outside it yields a `ToolNotAllowed` violation.
- Network disabled blocks: `evaluate_network_policy` reports `NetworkBlocked` when `network_allowed` is false (the fail-closed default, matching the registry's `allow_network = false` default).
- Dry run explains without blocking: `JobLifecycleService::enforce_project_policy(..., dry_run: true)` returns `Ok` with the violations and a `dry_run_explanation` naming the controlling policy; the explanation never contains source content, log content, or secret values. With `dry_run: false` the same request fails closed with `JobLifecycleError::Policy`.
- Secret pattern detected is redacted: `redact_secrets` replaces `Redact` rule matches with `[REDACTED]`, records `Block` rule hits (redacting them too, defense in depth), and records `Warn` rule hits without modifying the text; an invalid pattern fails closed with `PolicyError::InvalidSecretPattern`.
- Child processes do not inherit unrelated credentials: `scope_child_environment` drops environment variables whose names carry credential tokens (`token`, `key`, `secret`, `password`, `credential`, `auth` as `_`/`-`/`.`-separated case-insensitive components) unless the variable is on the caller's scoped allowlist; non-credential variables (e.g. `PATH`, `HOME`) always pass through.
- Source, logs, and secrets have separate rules: `source_can_leave_repo`, `log_policy`, and `secret_redaction_rules` are independent policy dimensions with their own accessors and behavior.

## Constraints

- Mutable scope: `crates/codegen/xai-grok-shell/src/job_lifecycle/{project_policy.rs (new), mod.rs, service.rs, types.rs, tests/project_policy_tests.rs (new), tests/mod.rs}` and `docs/implementation/issues/CROC-070/`.
- Reuse the CROC-016 types unchanged: `CapabilityProfile`, `ModelIdentity` (`capability.model.provider` is the capability's bound provider); the profile registry itself is not modified.
- Reuse the CROC-020 registry view: `ProjectPolicy::from_registry_policy` maps the existing `InitialProjectPolicy.allow_network` onto `network_allowed`; the registry schema (`xai-grok-config`) is not modified.
- Match the established module conventions: `deny_unknown_fields` on serde structs, `Debug`/`Clone`/`PartialEq`, `thiserror` for `PolicyError`, error mapping through a transparent `JobLifecycleError::Policy` variant (pattern parity with `Budget`, `Repair`, `Executor`, `Pr`, `Calibration`).
- Every decision function is pure and deterministic: fixed violation order (provider denied → provider not allowed → tools in profile order), exact-match provider/tool comparison (no normalization), and injected inputs only (no wall clock, no network).
- Secret patterns are `regex` (already a workspace dependency of the shell); no new dependencies.
- Like every other service entry point, `enforce_project_policy` gates on `croc.jobs_core` (CROC-020).

## Explicit exclusions

- No routing: there is no dispatch/router in the codebase yet (CROC-016: "dispatch enforcement is owned by later issues (CROC-070 routing/policy, CROC-075 provider capability matrix)"). This slice provides the enforcement seam and the pure policy functions the future router composes; nothing dispatches yet.
- No provider adaptation: no API-key resolution, no credential stores, no provider catalog (CROC-075), no changes to `xai-workflow`, `xai-grok-agent`, or provider adapters.
- No executor wiring: the CROC-033 `run_command` in `executor.rs` still inherits the full parent environment; `scope_child_environment` is the pure, tested primitive the process-launch seam will apply. Rewiring `run_evaluator`/`run_repair` signatures is a later slice with its own verification (their env behavior is CROC-033's boundary).
- No screenshots rule: the prescribed `ProjectPolicy` shape carries source, log, and secret dimensions; screenshots are governed as content by `LogPolicy` (a screenshot is content under `ContentOnly`/`MetadataOnly`). A dedicated artifact-level screenshot rule is an open question below.
- No config surface change: provider/tool/secret policy fields are not added to `InitialProjectPolicy`/`projects.toml` in this slice (schema version and migration out of scope); `ProjectPolicy` values are constructed explicitly or from `from_registry_policy`, and the serde surface exists for a future persisted policy document.
- No change to CROC-021 store events, CROC-020 gate semantics, CROC-030 `Budgets`, or the capability profile registry.
- No coordinator tool or CLI surface changes; the service method is the seam.

## Decisions

- **Empty allowlists are unconstrained; denials always apply.** A non-empty `allowed_providers` restricts routing to exactly those providers; an empty list does not restrict (the CROC-016 default profiles bind every role to `xai`, and a project without a configured provider policy must keep working). `denied_providers` always blocks, and deny wins over allow — an explicit denial can never be overridden by an allowlist (the "denied provider cannot be selected as fallback" criterion). Same semantics for `allowed_tools`.
- **The capability's bound provider is checked, not just the requested provider.** `evaluate_provider_policy` evaluates both `requested_provider` and `capability.model.provider`, deduplicating identical violations. A capability bound to a denied/not-allowed provider is unusable for the project, so a fallback profile can never smuggle in a denied provider.
- **Deterministic violation order.** Provider-denied (requested, then capability) → provider-not-allowed (requested, then capability) → tools in `capability.tools` order. Identical (kind, detail) violations are emitted once.
- **Fail-closed defaults.** `ProjectPolicy::default()` is `network_allowed: false`, `source_can_leave_repo: false`, `log_policy: MetadataOnly` — the restrictive posture matching the registry's `allow_network = false` default. `from_registry_policy` inherits `network_allowed` from the registry and keeps the rest restrictive.
- **`LogPolicy` ladder.** `Full` allows content and metadata; `ContentOnly` allows content but no metadata; `MetadataOnly` allows metadata only. Accessors `allows_content_in_logs`, `allows_source_in_logs` (Full only), `allows_metadata_in_logs`, `allows_secrets_in_logs` (Full only) encode the "separate rules for source, logs, and secrets" criterion.
- **Secrets fail closed on invalid rules.** `redact_secrets` returns `Err(PolicyError::InvalidSecretPattern)` for a rule that is not a valid regex — a malformed policy rule must be reported, never silently skipped (AGENTS.md: unknown or unclassified consequential findings fail toward human review).
- **Credential env detection is component-based.** An env var is credential-carrying when any `_`/`-`/`.`-separated, case-insensitive name component is in {token, key, secret, password, credential, auth}. `OPENAI_API_KEY` and `AWS_SECRET_ACCESS_KEY` match; `MONKEY` and `KEYBOARD_LAYOUT` do not (substring matching would false-positive). Non-credential variables always pass through, so a scoped child keeps `PATH`/`HOME`/locale.
- **Service wiring mirrors the pure function.** `enforce_project_policy(policy, requested_provider, capability, dry_run)` evaluates, and fails closed with `PolicyError::Blocked { evaluation }` (carrying the typed evaluation) unless `dry_run`; dry run returns `Ok` with the same evaluation so the explanation is identical in both modes. Gated on `croc.jobs_core` like every service operation (CROC-022: one implementation for CLI and coordinator tools).
- **Exact match, no normalization.** Provider and tool names compare exactly (case-sensitive), matching the `ModelIdentity.provider` namespace convention (`"anthropic"`, `"xai"`, `"deepseek"`). Name normalization is a later concern, not this slice.

## Open product questions

- Whether a dedicated artifact-level screenshot rule belongs on `ProjectPolicy` (the backlog's "screenshots can have separate rules" is currently served by `LogPolicy` treating screenshots as content).
- Where the per-project policy document lives (`.croc/project.toml` `[policy]` extension vs. a new file), and how a schema version bump migrates `projects.toml` — the serde surface in this slice is ready for either.
- How `scope_child_environment`'s scoped credential allowlist is derived from the selected provider's identity (CROC-075 provider auth matrix).
- Whether provider-name matching should normalize (case/aliases) once a provider catalog exists.

## Risk

- **Level:** Low — additive module plus one service method and one error variant; no existing behavior changes (nothing calls `enforce_project_policy` yet; `executor.rs` env behavior is untouched).
- **Blast radius:** `xai-grok-shell` (`job_lifecycle/project_policy.rs`, `mod.rs`, `service.rs`, `types.rs`, `tests/`).
- **Failure mode:** the enforcement seam is inert until the router calls it, so a latent bug in evaluation semantics would surface at first routing — covered by the pure-function tests in this slice.

## Verification

- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` — includes the new `project_policy_tests` (provider allow/deny, fallback denial, tool allowlist, network gate, dry run via the service with the gate enabled/disabled, secret redaction/block/warn, env scoping, serde round-trips, invalid-regex fail-closed).
- `cargo build -p xai-grok-shell`.
- `rustfmt --check` and `git diff --check` clean.

## Execution Hints

- partitionability: high, sequential_dependency: low, evaluator_strength: strong, suggested_roles: [worker, reviewer]

## Budgets

- max_cost_usd: 5, max_agents: 4, max_wall_seconds: 3600

## Telemetry

- No new telemetry in this slice; future: per-project policy denials (provider/tool/network/secret) as lifecycle events once the router consumes the seam.

## Rollback / Disable

- Revert `job_lifecycle/project_policy.rs` plus the `JobLifecycleError::Policy` variant, the `mod.rs`/`tests/mod.rs` registrations, and the `enforce_project_policy` method. The slice is additive and unused by any runtime path until routing lands, so the revert is a pure deletion.
