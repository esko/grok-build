# CROC-020 intent — Implement the project registry

Status: candidate reviewed; composition verification blocked by host limitations

Intent version: 2

Updated: 2026-08-06

## Objective

Add Croc's smallest durable project registry to the existing in-process Rust composition. A
registered project has a stable ID, canonical Git worktree root, default branch, risk level,
argument-vector commands, and initial data-only policy fields. Expose the gated
`croc projects add|list|show|validate` surface without changing upstream direct-agent behavior.

## Acceptance criteria

- Croc reads and writes schema-version-1 project registrations at
  `$XDG_CONFIG_HOME/croc/projects.toml`, falling back to the platform XDG configuration root when
  `XDG_CONFIG_HOME` is unset.
- Project IDs match `[a-z0-9][a-z0-9._-]{0,62}` and are unique. Canonical Git roots are also
  unique; a conflicting ID or root is rejected rather than silently changed.
- Registration accepts a repository root or descendant, resolves it to the canonical non-bare Git
  worktree root, supports paths containing spaces, and records a valid default branch and risk.
- Resolution returns the registered project ID, canonical root, and canonical requested cwd. It
  rejects missing or stale roots, unregistered projects, every explicit `..` component, symlink
  escapes, sibling prefix collisions, and cwd values whose discovered Git worktree is not the
  registered repository.
- Commands are represented internally and on canonical writes as exact argument arrays. A TOML
  convenience string is accepted through bounded shell-word parsing, but commands are never
  executed by this issue and never retain an implicit shell.
- An optional schema-version-1 `.croc/project.toml` may add missing command defaults and may only
  narrow the global initial policy. It cannot change project ID, path, default branch, or risk.
- Registry mutations hold a bounded cross-process exclusive lock over the complete
  read-validate-write transaction, reject corrupt or unsupported state, and publish with the
  existing atomic-write primitive. Lock failure is consequential and fails closed.
- `croc projects add|list|show|validate` is available only when the runtime setting
  `croc.jobs_core` is enabled. The built-in default is disabled; project `.croc/config.toml`
  overrides user `$XDG_CONFIG_HOME/croc/config.toml` for this flag.
- Text output is deterministic, and `--format json` emits stable machine-readable output. Project
  commands return before provider, agent, or interactive pager startup.
- Existing `grok`/`agent` CLI parsing and direct execution remain unchanged. A `croc` binary is
  produced from the same composition-root source without renaming upstream crates or `.grok`
  content.

## Schema

The global registry is a TOML document:

```toml
schema_version = 1

[[project]]
id = "api"
path = "/work/acme-api"
default_branch = "main"
risk = "medium"

[project.commands]
test = ["cargo", "test", "--workspace"]

[project.policy]
auto_merge = false
max_parallel_writers = 1
allow_network = false
```

`risk` is `low`, `medium`, or `high`. The three policy fields are registration metadata only in
CROC-020. Their defaults are deliberately conservative: no auto-merge, one writer, and no network.

Repository-owned defaults use the following narrow schema:

```toml
schema_version = 1

[commands]
lint = ["cargo", "clippy", "--workspace"]

[policy]
max_parallel_writers = 1
allow_network = false
```

Global commands win and repository commands only fill absent command names. Repository policy is
monotone: booleans combine with logical AND and writer capacity uses the smaller value.

## Constraints

- Keep project registry behavior in-process Rust and expose it through the existing shell/runtime
  and pager composition. Do not create a scheduler, service, database, or parallel runtime.
- Reuse workspace `dunce`, `git2`, `serde`, `toml`, `shlex`, `fs2`, and
  `xai_grok_config::fs_atomic`; add no third-party dependency.
- Keep one writer in `/home/esko/.local/share/croc/worktrees/CROC-020` on
  `croc/issue/CROC-020`. Do not touch the primary checkout or CROC-004 worktree.
- Treat the registry and repository-default files as consequential policy input: symlinked files,
  malformed documents, unknown fields, unsupported schema versions, and invalid values fail closed.
- Preserve paths as platform paths internally. JSON/text rendering may use lossless platform path
  serialization only where supported; non-UTF-8 project roots are rejected with a typed error.
- All retry loops are bounded and observable. Registry mutation must not proceed after failure to
  acquire the cross-process lock.

## Explicit exclusions

- No workflow `AgentOpts`, `SubagentRequest`, host-service spawn, worktree ownership, or spawn-event
  changes. CROC-031 owns end-to-end project/cwd recording and isolated writer proof.
- No job/event/artifact store, lifecycle command, WorkPacket, gate evaluator, approval object, ship
  report, or delivery state machine.
- No provider routing, secret/tool/network enforcement, UI launch/reset execution, full ADR-0020
  policy engine, or configuration-explain system.
- No `projects remove` or `projects policy`; those future CLI contracts are not part of the ready C1
  command subset.
- No remote operation, provider call, push, pull request, merge, release publication, `.grok`
  migration, or upstream crate rename.
- No repair of the unchanged upstream `sqlite-vec`/musl build failure.

## Decisions

- CROC-020 owns a reusable resolved-project API and tests that every resolution contains project ID
  plus canonical cwd. The issue wording that every *spawn* records those fields is completed in
  CROC-031, whose declared target seam is the workflow spawn boundary and which depends on this
  registry.
- The registry uses a dedicated `projects.toml` rather than editing the general user configuration.
  This isolates concurrent registry read-modify-write and preserves unrelated configuration.
- IDs and canonical roots are immutable through `add`; duplicate IDs and duplicate roots are
  errors, including exact repeats. A future explicit update/remove operation must own changes.
- A descendant supplied to `add` registers the discovered Git worktree root. Bare repositories and
  non-repositories are rejected. Detached or unborn repositories use an explicitly supplied branch,
  a discoverable HEAD branch, or the conservative `main` fallback; branch existence is not required
  so empty repositories can be registered.
- Exact argument arrays are canonical. A string form is a read-only convenience parsed with the
  existing `shlex` dependency and serialized back as an array. Empty commands are invalid.
- Registry state and repository defaults deny unknown fields. A newer schema fails with a specific
  unsupported-version error instead of being reinterpreted. Forward migration belongs to storage
  hardening, not silent schema acceptance.
- Every registry read revalidates stored roots as canonical, live, non-bare Git worktree roots. This
  makes stale and hand-edited noncanonical registrations fail closed even on `list`, and canonical
  roots are the basis of duplicate detection.
- The executable-specific parser exposes `projects` only under `croc`; actual `grok` and `agent`
  parsing hide and reject it. Project commands dispatch synchronously before pager, telemetry,
  leader, provider, or Tokio-runtime startup.
- `croc.jobs_core` is a runtime TOML key, not a Cargo feature. Project configuration can disable a
  user-enabled gate as well as enable a user-disabled gate. This temporary gate defaults false until
  CROC-074 accepts the complete first-job fixture.
- Initial policy values are stored and narrowed but not enforced. This makes the C1 schema usable
  without pre-accepting the proposed ADR-0020 routing engine.
- Rollback is removal of the Croc registry/CLI modules and `croc` binary target. Since the gate is
  disabled by default and no job state consumes registrations yet, rollback requires no migration.

## Open product questions

None for this issue. Project-provider/tool policy resolution, registration updates/removal, worktree
targeting, and enabling `croc.jobs_core` by default remain assigned to later ready issues.

## Verification

- Run focused registry tests covering paths with spaces, duplicate IDs/roots, missing/non-Git/stale
  paths, symlink and lexical escapes, neighboring and prefix-collision repositories, exact argv
  round trips, repository-default narrowing, corruption, locking, and atomic preservation.
- Run focused gate tests for built-in, user, and project precedence plus malformed/symlinked config.
- Run pager parser/dispatch tests for the four C1 commands, formats, invalid combinations, the gate,
  and command completion before runtime startup.
- Run existing direct CLI parser regressions and the narrow configuration crate suite.
- Record the known `sqlite-vec`/musl composition-test limitation if it prevents execution before the
  Croc tests start; do not report an infrastructure failure as a product test pass.
