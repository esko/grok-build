# Resource Scheduler Specification

`ResourceRequest` covers provider slots, CPU weight, memory/disk, worktrees, ports, browsers, app instances, exclusive keys, pool leases, network policy, and sandbox profile.

Hard resources are leased atomically or the unit remains queued. Leases record job, unit, attempt, supervisor epoch, expiry, and cleanup state. Policy caps unverified candidates, reducer queue, integration queue, and artifact bytes. Telemetry exposes wait, run time, utilization, lease/cleanup failure, exhaustion, and admission reason.
