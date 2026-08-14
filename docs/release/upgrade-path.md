# Upgrade Path: Grok Build → Croc

Croc is built on the current `xai-org/grok-build` as its permanent
upstream (ADR-0001) and extends the built-in orchestrator rather than
replacing it (ADR-0002). Upgrading to Croc is therefore mostly additive:
Grok Build's direct single-agent mode, toolsets, sessions, and provider
auth keep working, and Croc adds a gated, durable job layer on top. This
page is the release migration record; the tracked upstream commit and
compatibility notes for each release are part of the release process
(`docs/implementation/status.md` records the fork point, and
`croc-project-plan-final/docs/05-delivery/upstream-maintenance.md`
defines the maintenance strategy).

## 1. What is preserved

| Area | Behavior after upgrading |
|---|---|
| Direct single-agent mode | retained unchanged |
| Built-in Grok toolsets and hashline editing | retained; upstream primitives are preferred over new ones (ADR-0007) |
| `.grok` content (agents, skills, commands, toolsets, config) | **preserved; no rename or migration** unless a release explicitly migrates it |
| MCP and LSP configuration | upstream mechanisms retained |
| Provider credentials and auth | reused when the format is compatible; provider-native semantics (reasoning replay, cache, usage reporting) are preserved (ADR-0006) |
| Session state and conversations | readable; the Croc job store is separate from upstream conversation state |

## 2. What is new

- **`croc.jobs_core` runtime gate** — a new setting, default `false`.
  Every `croc projects` and `croc job` command fails closed while the gate
  is off; nothing upstream changes when it is off. Enable it per project
  (`.croc/config.toml`) or per user (`$XDG_CONFIG_HOME/croc/config.toml`).
- **Project registry** — `$XDG_CONFIG_HOME/croc/projects.toml`
  (`schema_version = 1`), managed by `croc projects add|list|show|validate`.
- **Durable job store** — append-only event log per job
  (`$XDG_DATA_HOME/croc/jobs/<job-id>/events.jsonl`, fsynced before
  success), separate from upstream session state; job lifecycle commands
  (`croc job start|show|pause|resume|cancel|artifacts|list`) plus the
  coordinator tools (`job_steer`, `job_approve`, `job_complete`,
  `job_ship_report`).
- **Artifacts and handoffs** — work packets (v1), ship reports (v1),
  approvals, steers, gate results; see the generated
  [config](../generated/config-reference.md) and
  [events](../generated/events-reference.md) references.
- **Per-project agent targeting** — workflow agents can target a
  registered project (`project_id`/`cwd`); each agent runs in its own
  isolated standalone worktree, never in your checkout.

## 3. Upgrading

1. **Back up first.** Copy the state you care about before first run:
   `$XDG_CONFIG_HOME/croc` (registry and gate config), the project
   `.croc/` directories, and — if you have jobs — `$XDG_DATA_HOME/croc`.
   The job store is versioned (`schema_version = 1`); unsupported
   versions fail closed rather than being half-read.
2. **Build or install the release binary.** `cargo build -p
   xai-grok-pager-bin` from the release tag; the binary is
   `target/debug/xai-grok-pager` (invoked as `croc`).
3. **Run your existing Grok Build workflow unchanged.** Direct
   single-agent mode and provider auth are untouched.
4. **Enable the gate** where you want Croc commands:
   `.croc/config.toml` or `$XDG_CONFIG_HOME/croc/config.toml` with
   `[croc] jobs_core = true`.
5. **Register your projects** and start a first job; the
   [user guide](user-guide.md) walks through it.
6. **Verify.** `croc projects validate --all`, the fixture verifier
   (`sh fixtures/croc-evaluation/scripts/verify.sh`), and the release
   checklist (`cargo test -p xai-grok-shell --lib job_lifecycle`,
   `cargo test -p xai-grok-docs-gen`).

## 4. Rollback

Rollback is deletion, not migration:

- Disable the gate (remove `jobs_core = true` or delete the config lines)
  and every Croc command stops responding; upstream behavior is
  unchanged.
- Delete `$XDG_DATA_HOME/croc` and `$XDG_CONFIG_HOME/croc` to remove
  Croc-owned state; registry, job logs, and artifacts are all Croc-owned
  and are never mixed into upstream files. Restore your pre-upgrade
  backup if you want the pre-Croc config state back.
- The release docs themselves (`docs/release/`), the release checklist
  module, and the `croc.jobs_core` gate can be removed without any
  migration — nothing upstream consumes them.
- A release can be withdrawn when a core invariant — intent, ownership,
  evidence, policy, or recovery — cannot be restored safely
  (`croc-project-plan-final/docs/05-delivery/release-strategy.md`).

## 5. Compatibility and maintenance

- Croc follows the upstream maintenance strategy: stable releases require
  passing scheduled compatibility CI, an owned patch inventory, and a
  documented tracked-upstream commit; prefer deleting local code when
  upstream provides the equivalent primitive.
- Feature maturity is explicit: `experimental` (opt-in, budgets,
  schema may change), `preview` (documented, recovery tested, migrations
  required for persisted changes), `stable` (compatibility policy and
  generated reference apply) — see `release-tiers.md`.
- Donor code (Open Grok is a one-time donor, never the effective
  upstream) is recorded with revision, paths, deviations, and deletion
  conditions under `docs/ports/open-grok/` when introduced.

## 6. Related

- [Differences from upstream](../../croc-user-docs-final/docs/differences-from-upstream.md):
  the product-plan reference catalogues the full intended surface; the
  [generated references](../generated/) are the byte-exact record of what
  this release implements.
- [Release checklist](RELEASE-CHECKLIST.md) — the gates every release
  must pass, including migration backup, upgrade, and rollback
  documentation.
