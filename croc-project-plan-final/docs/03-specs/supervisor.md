# Supervisor Specification

Modes are `foreground`, `detached`, and `attach`. Active job ownership stores supervisor ID, lease epoch, expiry, and last heartbeat sequence.

Rules:

- one supervisor dispatches a job;
- acquiring ownership increments epoch;
- attempts record launch epoch;
- old-epoch completion is quarantined;
- read-only clients do not acquire ownership.

Commands:

```text
croc supervisor start [--detach]
croc supervisor status [--format json]
croc supervisor stop [--pause-jobs|--cancel-active]
croc supervisor attach
croc job detach <job>
```

`interrupted` is a derived display state. Shutdown stops dispatch, drains/cancels by policy, flushes events/artifacts, releases resources, and removes live ownership. Abrupt exit is handled by lease expiry and reconciliation.
