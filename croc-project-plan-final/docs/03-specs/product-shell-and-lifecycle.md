# Product Shell and Lifecycle Specification

The imagined user manual includes product lifecycle commands that require explicit implementation ownership.

## Command groups

- setup and diagnostics: `croc setup`, `croc doctor`;
- authentication and model discovery: `croc auth`, `croc models`;
- installation metadata: `croc version --features`, signed release assets and checksums;
- state migrations: `croc migrate inspect|apply` with backups and rollback markers;
- update workflow: `croc update check|apply` or an explicitly documented external package-manager path;
- storage lifecycle: `croc storage report|prune`, job export and deletion;
- shell integration: `croc completions <shell>`;
- generated reference: CLI, config schema, events, job states, provider capability records.

## Requirements

- every command has structured output and stable exit classes where automation is supported;
- destructive commands support dry-run or explicit confirmation;
- migrations are idempotent or reject an already-applied state safely;
- update behavior cannot bypass release signature/checksum validation;
- generated references are built from the same Rust definitions used at runtime;
- unavailable features are omitted or clearly marked by maturity rather than documented as working.
