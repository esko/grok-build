# CROC-072 intent — Define extension surfaces

Status: implemented on `worktree-agent-a359f8e1468ceec6b` (pending merge to `croc/integration`)
Intent version: 1
Updated: 2026-08-07

## Objective

Document and validate the Croc extension surfaces: agents, skills, prompt
fragments, evaluators, gates, profiles, toolsets, hooks, and optional CLI
adapters. Every extension has a schema, a discovery method, a permission
request, and an example. Extensions can never expand project policy or tool
access, and existing upstream agents and skills remain compatible (their
schemas and tools keep validating).

This slice delivers the declarative surface registry
(`job_lifecycle::extension_surface`) plus the fail-closed validation of a
surface's permissions against the CROC-070 project policy and of
upstream-format agent/skill definitions. It is the reference the user-facing
`croc-user-docs-final/docs/guides/extensions.md` guide describes, and the
authoritative answer to "what may an extension ask for, and what will be
denied".

## Acceptance criteria

- `ExtensionManifest` documents all 8 core surface types — `agent`, `skill`,
  `prompt-fragment`, `evaluator`, `gate`, `profile`, `toolset`, `hook` — each
  with a `schema_version`, a `DiscoveryMethod` (`Registry`, `Directory`,
  `TraitImpl`), a non-empty permission list, and an inline JSON `example`.
- `default_manifest()` returns exactly those 8 surfaces, and every default
  surface validates under the fail-closed default `ProjectPolicy`
  (`ProjectPolicy::default()`).
- `validate_extension(surface, policy)` fails closed: any permission the
  policy does not grant is `ExtensionError::PolicyDenied`; any permission
  outside the canonical vocabulary is `ExtensionError::UnknownPermission`
  (unclassified permissions are never silently accepted); a malformed name,
  `schema_version == 0`, or a non-JSON example is rejected.
- Extensions cannot expand project policy or tool access: a surface
  requesting `network`, `source:export`, `log:content`, a denied or
  not-allowed `provider:<ns>`, or a `tool:<name>` outside the policy's
  `allowed_tools` is denied by `validate_extension`; an agent or skill whose
  declared tools or model provider exceed the policy is denied by
  `validate_agent_definition` / `validate_skill_definition`.
- Existing upstream agents and skills have compatibility tests: upstream-
  format definitions (markdown frontmatter with `name`/`description`/
  `tools`/`allowed-tools`, plus tolerated extra upstream fields) parse and
  validate; the manifest names those tests in `compatibility_tests`, and
  every entry is a valid Rust identifier.
- `ExtensionSurface` round-trips through JSON unchanged with
  `deny_unknown_fields` (a forward or foreign writer cannot silently drop
  fields), matching the sibling module conventions (CROC-016/017/034/065/070).

## Constraints

- Mutable scope: `crates/codegen/xai-grok-shell/src/job_lifecycle/extension_surface.rs`
  (new), `…/mod.rs`, `…/tests/extension_surface_tests.rs` (new),
  `…/tests/mod.rs`, and `docs/implementation/issues/CROC-072/`.
- Reads the CROC-016/017/025/034/035/065/070 domain modules
  (`capability_profile`, `prompt_fragments`, `evaluator_registry`, `findings`,
  `observer`, `repair_loop`, `project_policy`); this worktree carries
  read-only copies of the five self-contained modules it compiles against
  (`capability_profile`, `prompt_fragments`, `evaluator_registry`, `findings`,
  `project_policy`). No schema of those modules changes here.
- No new dependencies: the agent/skill frontmatter parser is a minimal
  strict parser inside `extension_surface.rs` (the upstream format subset the
  compatibility tests need); no YAML crate is added. `serde`, `serde_json`,
  `thiserror`, `regex`, and `sha2` are existing crate dependencies.
- Permission vocabulary maps 1:1 onto the CROC-070 `ProjectPolicy`
  dimensions; empty allowlists keep the CROC-070 unconstrained semantics
  (empty `allowed_tools`/`allowed_providers` deny nothing).
- `deny_unknown_fields` + `Debug`/`Clone`/`PartialEq` + `thiserror`
  conventions match the sibling modules; every error is typed and
  deterministic.
- Verification: `cargo test -p xai-grok-shell --lib job_lifecycle -j1`.

## Explicit exclusions

- No runtime extension loading or dispatch: nothing here loads
  `.croc/agents/*.md` or `SKILL.md` files into the coordinator; the surfaces
  are the schema/discovery/permission reference and validation gate that a
  later loading slice (and `croc migrate inspect`) will use.
- No changes to the scouted domain modules' schemas (`CapabilityProfile`,
  `PromptFragment`, `EvaluatorSpec`, `GateResult`, `ProjectPolicy`,
  `LifecycleObserver`), to `JobLifecycleService`, or to the CROC-021 store.
- No evaluator engine, gate runner, or repair wiring (later steps per
  CROC-065/033/035).
- No headless interface implementation (CROC-069); the optional CLI-adapter
  surface is documented here but excluded from the default manifest (see
  Decisions and Open product questions).
- No provider capability matrix (CROC-075); a `model` field on an agent or
  skill is only checked for its provider part against provider policy.

## Decisions

- **8 core surfaces in `default_manifest()`**: `agent` (Directory —
  `.croc/agents/*.md`, upstream `.grok/agents/` compatible), `skill`
  (Directory — `SKILL.md`, upstream `.grok/skills/`/`.claude/skills/`
  compatible), `prompt-fragment` (Registry — CROC-017 `FragmentLibrary`),
  `evaluator` (Registry — CROC-065 `EvaluatorRegistry`), `gate` (Registry —
  a named gate with its evaluators; CROC-034 `GateResult` vocabulary), `profile`
  (Registry — CROC-016 `CapabilityProfileRegistry`), `toolset` (Registry —
  named tool presets), `hook` (TraitImpl — CROC-025 `LifecycleObserver`).
  The objective's "optional CLI adapters" (CROC-069/ADR-0019) are the
  documented optional 9th surface, deliberately not in the default manifest;
  the acceptance test says "all 8 surface types".
- **Permission vocabulary** (canonical, fail closed on anything else):
  `provider:<ns>` (not denied and, if the allowlist is non-empty, listed),
  `tool:<name>` (empty allowlist unconstrained, else listed), `network`
  (`network_allowed`), `source:export` (`source_can_leave_repo`),
  `log:content` (`allows_content_in_logs`), `log:metadata`
  (`allows_metadata_in_logs`). `secret:*` or any other permission is
  `UnknownPermission` — the CROC-070 policy has no secret grant, so no
  extension can request one. The default manifest surfaces request only what
  the fail-closed default policy grants (`provider:xai`, job tools, `log:metadata`),
  so `default_manifest()` surfaces all validate under
  `ProjectPolicy::default()`.
- **Surface examples are stable literal JSON** that must parse as JSON and
  (for `profile`, `evaluator`, `prompt-fragment`) must deserialize into the
  real CROC-016/065/017 types with `deny_unknown_fields` — a schema-drift test
  keeps the documentation honest.
- **Agent/skill compatibility**: a minimal strict frontmatter parser
  (`---` delimited, `key: value` scalars and `key:` + `  - item` lists,
  quoted values stripped, duplicate keys rejected, unknown keys tolerated so
  upstream files with extra fields keep validating). `name` (when present)
  must be 1–64 chars of `[a-z0-9-]` starting/ending alphanumeric; `description`
  optional (upstream falls back to the body); declared `tools`/`allowed-tools`
  must be within policy `allowed_tools`; a `model` with a `provider/` prefix
  must pass provider policy. Missing frontmatter, unclosed frontmatter, or
  malformed lines fail closed.
- **Compatibility test names are data**: `ExtensionManifest.compatibility_tests`
  lists the test function names (`compat_*`) that prove upstream agent/skill
  compatibility; `is_valid_rust_identifier` enforces identifier syntax
  (ASCII alnum/underscore, no leading digit, no Rust keyword).
- `schema_version` starts at 1 for every surface and must be >= 1.

## Open product questions

- Should the optional `cli-adapter` surface join `default_manifest()` once
  CROC-069 headless interfaces land, or stay opt-in? (Task acceptance counts
  "all 8 surface types"; the issue objective lists CLI adapters — resolved
  here as optional + documented, flagged for the coordinator.)
- Should agent/skill file loading (directory scan + this validation) be wired
  into the coordinator in a later slice, and should `croc migrate inspect`
  consume `compatibility_tests`?
- Should the `hook` surface ever request `log:content` (content-carrying
  observers), or stay metadata-only by default?
- Is a bare `model: <id>` without a provider prefix on an agent/skill
  acceptable (accepted here; resolution is CROC-075's provider matrix)?
