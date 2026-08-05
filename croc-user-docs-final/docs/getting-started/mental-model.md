# Croc in Five Minutes

Croc lets you give one software outcome to one coordinator instead of opening and supervising several agent sessions. It inspects repositories, records what must and must not change, chooses the smallest useful execution shape, runs work in isolated Git worktrees, verifies it, and returns one concise report linked to full evidence.

For a bug fix, that may be one worker and one test. For a migration, it may be a pilot, several package workers, an integration queue, and a reviewer. For performance search, it may generate candidates only while a trustworthy benchmark continues to distinguish improvements.

## One ordinary job

```text
You describe the outcome
        ↓
Coordinator records intent, constraints, policy, and delivery target
        ↓
An isolated worker changes code
        ↓
Tests and gates run
        ↓
You inspect the diff and evidence
        ↓
Croc commits, opens a PR, merges, or stops according to policy
```

## Vocabulary

- **Adaptive job:** one task whose procedure is assembled for the situation.
- **Program job:** a durable set of independently operable units.
- **Work packet:** objective, criteria, constraints, exclusions, risk, and verification plan.
- **Gate:** a test or reviewer returning pass, repairable findings, user question, or failure.
- **Population:** independent slices or attempts, not a giant group chat.
- **Evaluator:** the test, benchmark, comparison, or human judgment that selects useful results.
- **Artifact:** durable intent, log, screenshot, finding, diff, or report.

## What it does not do

It does not create a large swarm for every task, let workers negotiate shared mutable ownership, silently merge high-risk work, route sensitive source to a forbidden provider, or treat model confidence as proof.

Next: [Installation](installation.md), [First job](first-job.md), or [Choose a journey](journeys.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
