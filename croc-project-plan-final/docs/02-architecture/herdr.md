# Herdr Integration

Herdr is the terminal multiplexer and visibility surface. It is not the scheduler, source of truth, or provider router.

## Events

Croc emits lifecycle events such as:

- `job.created`
- `job.state_changed`
- `agent.spawned`
- `agent.activity`
- `population.widened`
- `gate.failed`
- `repair.started`
- `job.awaiting_user`
- `job.completed`
- `job.failed`

## Suggested terminal layout

- Pane 1: interactive coordinator.
- Pane 2: job/workflow dashboard.
- Optional panes: user-selected worker or application under test.

The system should not open one pane per leaf worker by default. Large populations remain summarized, with drill-down on demand.

## Integration boundary

Herdr subscribes to events or invokes read-only status commands. Job correctness cannot depend on a Herdr process being present.
