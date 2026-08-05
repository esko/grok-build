# Core C2 — Durable Jobs and Adaptive Ownership

## Outcome

A user can create, inspect, pause, resume, detach, reattach, and recover a local job with explicit ownership and stable artifacts.

## Included work

Registry and policy foundation; append-only events and materialized state; artifact store and report; foreground and optional detached supervisor; leases, epochs, heartbeats, and reconciliation; observer events; storage/recovery validation.

## Exit evidence

Crash/restart matrix, dual-supervisor exclusion, stale-epoch quarantine, explicit TUI-exit behavior, Herdr independence, and independently inspectable job export.
