# Adaptive Jobs

Adaptive jobs are the default execution mode. The coordinator builds the smallest useful execution graph for the current task.

## Possible components

- repository grounding;
- one or more independent explorers;
- a planner and optional adversarial plan challenger;
- isolated implementation workers;
- deterministic tests and benchmarks;
- narrow reviewers;
- bounded repair;
- human decision points;
- UI or computer-use exploration.

None is mandatory merely because a task has a familiar label such as bug, feature, or refactor.

## Examples

```text
Documentation typo:
  worker → report

Small verified bug:
  worker → targeted test → report

Cross-cutting state change:
  explorers → planner → worker(s) → tests + concurrency reviewer → repair/report

Unclear intermittent failure:
  hypothesis population → falsification → root-cause judge → implementation → regression test
```

## Why this is different from workflows

A traditional workflow tells the job which phases to follow. An adaptive job preserves constraints and outcomes, then decides which operations are useful from current evidence. The recorded execution remains auditable even though it was generated dynamically.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
