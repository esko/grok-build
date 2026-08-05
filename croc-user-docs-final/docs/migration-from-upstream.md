# Migrating from Upstream Grok Build

Croc remains based on current `xai-org/grok-build`, extends the built-in orchestrator, and preserves direct single-agent use.

```console
croc version
croc migrate inspect --format json > migration-plan.json
```

Inspection reports existing config/storage, changed keys, `.croc/agents`, skills, commands, toolsets, MCP/LSP, provider auth, readable session state, files to change, backup/downgrade implications, and donor-derived Codex features. It does not modify files.

```console
croc migrate apply --backup ~/croc-backup-$(date +%Y%m%d)
croc doctor
croc models test --configured
```

## Compatibility

| Area | Behavior |
|---|---|
| Direct single-agent mode | retained |
| Built-in Grok toolsets | retained unless release notes say otherwise |
| `.croc/agents/*.md` | schema-validated support |
| Skills and slash commands | supported |
| MCP and LSP | upstream mechanisms retained |
| Provider credentials | reused when format is compatible |
| Old fixed workflow prompts | kept as content, not installed as coordinator policy automatically |
| Upstream sessions | inspection reports readability |
| Fork job store | separate from upstream conversation state |

For rollback, restore the backup and previous binary. Export fork-specific jobs before downgrade:

```console
croc job export <job> ./job-export
croc storage report
```

Each release identifies upstream commit, donor-port revisions, migration schema, and compatibility changes.

Related: [Differences](differences-from-upstream.md), [Extensions](guides/extensions.md), and [Installation](getting-started/installation.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../README.md) · [CLI reference](reference/cli.md) · [Troubleshooting](operations/troubleshooting.md)
