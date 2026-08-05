# Review and Repair

## Requesting review

You can let policy select review automatically or name the risk lenses you care about:

> Review the caching change for correctness, stale-data behavior, cancellation, memory growth, and backward compatibility. Keep reviewers read-only and require evidence for blockers.

## What reviewers receive

Reviewers see the preserved intent, relevant architecture decisions, artifact or diff, and a narrow rubric. They can run read-only commands and tests where policy permits. They do not inherit the implementer's full transcript by default because that can reproduce the same assumptions.

## Finding handling

Every finding has severity, action, category, evidence, affected location, violated acceptance criterion, and permitted repair scope.

- `auto-fix` findings are objective and bounded.
- `ask-user` findings involve product choice, irreversible action, or unresolved high-risk uncertainty.
- `no-op` findings are useful observations that do not block the current objective.

## Repair

A separate repair worker receives only accepted findings and relevant evidence. It cannot broaden the change freely. After repair, the original gate reruns. If the same issue persists beyond the attempt limit, the job either escalates to a stronger model, asks the user, or fails according to policy.

## Inspecting review history

```console
croc job artifacts <job> --type findings
croc job show <job> --events | grep gate
croc job show <job> --decisions
```

The ship report distinguishes findings discovered, findings automatically repaired, findings rejected as unsupported, and unresolved items.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
