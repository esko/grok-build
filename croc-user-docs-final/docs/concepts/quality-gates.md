# Quality Gates and Automatic Repair

Croc separates judging from editing.

## Gate sources

- tests, builds, linters, type checks, benchmarks, compatibility suites;
- security and policy checks;
- UI traces, screenshots, accessibility and console/network checks;
- read-only model reviewers with narrow rubrics.

## Outcomes

- **Pass:** continue or complete.
- **Auto-fix:** objective, evidenced finding within allowed repair scope.
- **Ask user:** product choice, irreversible action, policy ambiguity, or high-risk uncertainty.
- **No-op:** observation that does not block the objective.
- **Fail:** unrecoverable infrastructure or gate failure.

## Repair loop

A separate repair worker receives accepted findings. The original gate reruns after repair. Limits prevent endless review/fix cycles.

## Why reviewers are read-only

A reviewer that edits while judging can hide what it found and effectively approve itself. Separate roles preserve evidence and make failure patterns measurable.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
