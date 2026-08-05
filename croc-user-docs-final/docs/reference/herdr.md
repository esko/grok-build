# Herdr Integration

Herdr provides terminal layout and visibility. Croc remains the scheduler and source of truth.

## Recommended layout

- Coordinator pane.
- Job and population dashboard pane.
- Optional selected worker or app-under-test pane.

Large populations are summarized by state, model, project, cost, and current gate. Croc does not open a pane for every leaf worker.

## Configure

```toml
[herdr]
enabled = true
emit_jsonl = "~/.local/state/croc/events.jsonl"
```

Herdr can consume the event stream or call read-only status commands. Stopping Herdr does not stop or corrupt jobs.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](cli.md) · [Troubleshooting](../operations/troubleshooting.md)
