# Artifact Retention and Data Controls

## Retention policy

```toml
[jobs]
artifact_retention_days = 30
completed_metadata_retention_days = 365
max_artifact_bytes_per_job = 2147483648
```

Completed job metadata and ship reports can outlive raw logs and media. Artifacts referenced by a release, unresolved decision, or active dependent job are protected from automatic deletion.

## Inspect stored data

```console
croc job artifacts <job>
croc job export <job> ./audit-copy
croc storage report
croc storage prune --dry-run
```

## Redaction

Logs and artifacts pass through redaction rules for configured secrets, tokens, authorization headers, private keys, and project-specific patterns. Redaction failures are treated as harness defects.

## Delete a job

```console
croc job delete <job> --yes
```

Deletion reports protected references and requires an explicit force option to remove evidence still referenced elsewhere.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](troubleshooting.md)
