# TUI Reference

The TUI centers the coordinator while keeping jobs and evidence one command away.

## Common commands

```text
/projects                 registered and current projects
/jobs                     active and recent jobs
/status [job]             state, current work, gates, budget
/steer <instruction>      amend the active job intent
/pause                    pause active job
/resume                   resume active job
/cancel                   cancel active job
/approve [choice]         answer a pending decision
/artifacts [type]         inspect evidence
/budget                    current and projected usage
/model                     coordinator and role profiles
```

## Status view

The status view separates:

- objective and active constraints;
- current job state;
- project/worktree ownership;
- population width and rolling concurrency;
- agents by role/model/status;
- gates, findings, and repair attempts;
- token, cache, cost, and time budgets;
- pending human decision.

## Drill-down

Select a reducer, worker, gate, or artifact to inspect details. Large leaf populations remain collapsed by default. Raw model reasoning is not presented as evidence; tool actions, outputs, artifacts, and recorded decisions are.

## Multiple jobs

The coordinator can switch active conversational focus without stopping background jobs. `/jobs` shows which job receives unqualified steering commands. Use explicit job IDs when several jobs are waiting for decisions.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](cli.md) · [Troubleshooting](../operations/troubleshooting.md)
