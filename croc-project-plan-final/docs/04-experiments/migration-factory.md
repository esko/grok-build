# Experiment: Migration Factory

## Pattern

A strong planner defines one transformation, invariants, examples, forbidden changes, partitions, and verification commands. Cheap workers apply it to independent scopes. Deterministic checks gate each unit. Integration workers resolve only cross-unit effects.

## Candidate migrations

- API version upgrades;
- error-type changes;
- framework or test-runner migration;
- sync-to-async conversion;
- configuration-schema change;
- dependency replacement;
- generated client regeneration and call-site adaptation.

## Controls

- one worktree per unit;
- no overlapping files unless explicitly serialized;
- pilot units before widening;
- unit-level tests before integration;
- failed unit patterns amend future briefs;
- final cross-project compatibility gate.

## Metrics

Units completed per cost, first-pass verification, integration failures, duplicate edits, worker escalation rate, and manual intervention.
