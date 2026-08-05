# Durable Job Supervisor

## Problem

Persistence alone does not define who owns execution, whether work continues after the TUI closes, or how multiple clients avoid double dispatch.

## Decision

The `croc` binary contains the supervisor and supports three explicit modes:

1. **Foreground:** the TUI owns scheduling. Exit pauses dispatch after safe boundaries unless configured otherwise.
2. **Detached local supervisor:** the same binary continues selected jobs as the current user.
3. **Attach/resume:** TUI or CLI attaches to the detached supervisor or acquires an interrupted job after reconciliation.

Detached operation is optional; no separately installed orchestration service is required.

## Single ownership

A job has one dispatch owner. Ownership combines a local lock, durable lease, monotonic epoch, heartbeat events, and reconciliation on takeover. Results from an old epoch are quarantined until compared with current state and cannot advance the frontier automatically.

Multiple clients may observe and submit commands. Only the owner dispatches workers. Read-only Herdr and event consumers never need ownership.

## Exit policy

Users choose `pause`, `detach`, `cancel-active`, or `prompt`. Closing a terminal must never imply background continuation when none exists.

## Responsibilities

The supervisor reconciles events and materialized state, schedules units under policy and resource limits, renews leases, cancels invalidated work, classifies failures, writes artifacts, performs bounded retry, recovers side effects idempotently, and stops on missing evidence or approval. It executes coordinator-authored work packets; it is not a second reasoning agent.

## Restart recovery

Startup validates event sequence, artifacts, worktrees, branches, provider attempts, external side effects, processes, ports, browser contexts, and account pools. It classifies pending actions as replay-safe, reconcile-first, or user-required before advancing the lease epoch.

`interrupted` is a derived display status for a nonterminal job with no live owner; the durable phase remains unchanged.

## Security and observability

The local control socket is user-only by default. Detached workers receive scoped credential references rather than the supervisor's whole environment. Status exposes supervisor identity, PID, version, owned jobs, lease epochs, active resources, provider backoff, queued approvals, and the last reconciliation result.

## Non-goals

Distributed consensus, multi-host scheduling, mandatory system daemons, and a remote multi-user control plane are out of the first release.
