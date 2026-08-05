# Artifacts

Artifacts keep large evidence out of conversational context while preserving auditability.

## Common types

- intent and work packet;
- repository inventory;
- design decision;
- unit brief and completion;
- test, lint, build, benchmark, or CI evidence;
- findings and repair results;
- screenshots, videos, UI state snapshots, console/network logs;
- ship report.

## Commands

```console
croc job artifacts <job>
croc job artifacts <job> --type tests
croc job artifacts <job> --type screenshot
croc job export <job> ./job-export
```

Artifacts have stable IDs, schema versions, hashes, creation metadata, and source attempts. Sensitive values are redacted before persistence.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](cli.md) · [Troubleshooting](../operations/troubleshooting.md)
