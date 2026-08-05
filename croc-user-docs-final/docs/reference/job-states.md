# Job and Unit States

## Durable job phases

- `created`: identity and initial intent recorded.
- `grounding`: projects, constraints, policy, and evidence inspected.
- `ready`: work packet exists.
- `running`: agents or commands active.
- `awaiting_user`: decision or approval required.
- `paused`: no new dispatch.
- `verifying`: evaluators and gates running.
- `repairing`: accepted findings repaired within policy.
- `integrating`: candidates combined or rebased.
- `delivering`: commit, PR, CI, or merge reconciled.
- `completed`: target, report, and evidence exist.
- `failed`: cannot continue under current intent/policy.
- `cancelled`: user or policy stopped the job.

## Derived status

- `interrupted`: nonterminal job with no valid owner. The durable phase is unchanged.

## Program unit states

`blocked`, `queued`, `leased`, `running`, `verifying`, `completed`, `integration_queued`, `integrated`, `delivered`, `awaiting_user`, `failed`, `skipped`, `invalidated`.

Completed means local acceptance passed; it may not be integrated.

Related: [Program operations](../guides/program-operations.md), [Recovery](../operations/recovery.md), and [Supervisor](../operations/job-supervisor.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](cli.md) · [Troubleshooting](../operations/troubleshooting.md)
