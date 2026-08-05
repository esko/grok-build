# Work Packets and Preserved Intent

A work packet is the grounded contract for a job. It prevents objectives and exclusions from being diluted through repeated agent summaries.

## Contents

- observable objective;
- acceptance criteria;
- constraints and explicit exclusions;
- user and architecture decisions;
- project revisions and scope;
- risk and blast radius;
- verification methods;
- budgets and approval policy;
- execution hints such as partitionability and evaluator strength.

Workers receive smaller unit briefs derived from the packet. Reviewers compare results against the original intent rather than inventing their own preferred product direction.

## Steering

Steering creates a new version:

```console
croc job steer <job> "The old JSON field must remain readable for two releases, not one."
```

The previous packet remains available for audit, and conflicting pending units are invalidated explicitly.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
