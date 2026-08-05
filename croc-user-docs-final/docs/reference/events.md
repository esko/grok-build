# Lifecycle Events

Croc emits structured events for TUI views, Herdr, logs, and custom observers.

Common events include:

```text
job.created
job.state_changed
job.steered
agent.spawned
agent.activity
unit.completed
population.widened
population.stopped
gate.finding
gate.completed
repair.started
job.awaiting_user
job.completed
job.failed
```

Events are append-only within a job and include sequence, timestamp, actor, type, schema version, and payload. Observers must ignore unknown fields and event types.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](cli.md) · [Troubleshooting](../operations/troubleshooting.md)
