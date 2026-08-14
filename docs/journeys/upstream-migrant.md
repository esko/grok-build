# Upstream Migrant Journey — From Grok Build to Croc

**Role:** upstream-migrant

**Prerequisites:** an existing Grok Build installation with configuration and provider credentials you want to keep, Git 2.35 or newer, and write access to the machine running the migration. If you have not used Croc before, first complete the [New User Journey](new-user.md) steps 1–3 (install, provider, gate) — migration inspection itself does not modify files.

**Outcome:** a reviewed migration plan, a backed-up apply that reuses your existing config and credentials, a clean `croc doctor`, and your first job running under Croc — with the compatibility table confirmed against your own setup.

## Steps

1. **Understand what changed.** Read [Differences from upstream](../../croc-user-docs-final/docs/differences-from-upstream.md) and the compatibility table in [Migrating from upstream Grok Build](../../croc-user-docs-final/docs/migration-from-upstream.md). Direct single-agent mode, built-in Grok toolsets, `.croc/agents/*.md`, skills, slash commands, and MCP/LSP are retained; the fork job store is separate from upstream conversation state.
2. **Confirm the baseline.** Run `croc version` and check the pinned fork point against the release notes (see [ADR-0001](../../croc-project-plan-final/docs/06-adrs/ADR-0001-use-current-xai-grok-build-as-permanent-upstream.md)).
3. **Inspect, do not mutate.** Produce a plan and read it end to end — it reports changed config keys, `.croc/agents`, skills, commands, toolsets, MCP/LSP, provider auth, readable session state, files to change, and backup/downgrade implications:
   ```sh
   croc migrate inspect --format json > migration-plan.json
   ```
4. **Apply with a backup.** Only after reviewing the plan:
   ```sh
   croc migrate apply --backup ~/croc-backup-$(date +%Y%m%d)
   ```
   The backup makes the apply reversible; keep it until you have verified the migrated install.
5. **Verify the migrated install.** Diagnostics must come back clean, and your provider credentials must still work (reused when the format is compatible):
   ```sh
   croc doctor
   croc models test --configured
   ```
6. **Run a short job to confirm behavior.** Complete the [New User Journey](new-user.md) steps 4–8 (register, start, inspect, ship report) on a small repository. Confirm provider-native behavior — reasoning-content replay, cache behavior, usage reporting, and stream continuity — matches your expectations (see [ADR-0006](../../croc-project-plan-final/docs/06-adrs/ADR-0006-preserve-provider-native-behavior.md)).

**Operational result:** `migration-plan.json` and the dated backup directory exist, `croc doctor` is clean, and one job completed with its ship report under Croc — your migrated install is producing verified work, and nothing was changed without a backup.

## Next Steps

- Port your own agents and skills into extensions: see the [Extension Author Journey](extension-author.md) (`.croc/agents/*.md` remain schema-validated).
- Wire the migrated install into CI: see the [Automation Journey](automation.md).
- For multi-repository work after migrating, see the [Program Operator Journey](program-operator.md).

## Related Reference

- [Migrating from upstream Grok Build](../../croc-user-docs-final/docs/migration-from-upstream.md)
- [Differences from upstream](../../croc-user-docs-final/docs/differences-from-upstream.md)
- [CLI reference](../../croc-user-docs-final/docs/reference/cli.md) — `migrate inspect|apply`, `doctor`, `models` commands
- [Upgrades](../../croc-user-docs-final/docs/operations/upgrades.md)
- [ADR-0001 — current upstream as permanent upstream](../../croc-project-plan-final/docs/06-adrs/ADR-0001-use-current-xai-grok-build-as-permanent-upstream.md)
- [ADR-0023 — Croc product identity](../../croc-project-plan-final/docs/06-adrs/ADR-0023-use-croc-product-identity.md)
- [New User Journey](new-user.md)
