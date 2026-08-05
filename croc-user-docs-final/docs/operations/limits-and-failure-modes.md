# Limits and Failure Modes

Elastic populations are powerful because inference is cheap and parallel, but the limiting resources become decomposition quality, evaluator throughput, integration capacity, sandbox capacity, and coordinator attention.

## More agents can make work worse

Croc stays narrow when work is tightly sequential, every attempt shares the same bad premise, workers need the same mutable files, verification cannot distinguish quality, or reducer/integration cost exceeds useful generation.

The population ceiling is a safety limit, not a target. A job allowed 1,024 agent calls may correctly use one.

## Duplicate or converged workers

When later workers repeat the same files, hypotheses, or candidate shape, the controller can diversify briefs, repartition context, or stop widening. Inspect:

```console
croc job show <job> --population
croc job show <job> --events
```

## Conflict and hotspot pressure

The controller tracks collision rate, writers per file, churn, package proliferation, and neutral-integration backlog. It can narrow concurrency, serialize a hotspot, request a decomposition, or pause for an architecture decision.

## Weak evaluator

Candidate search should not scale aggressively without a reliable score or evidence contract. Improve tests, benchmarks, properties, compatibility oracles, task traces, or human criteria first.

## Shared bad premise

A pilot wave, independent plan challenge, and contradictory-evidence search reduce the risk that a large population multiplies the same mistake. Steering can amend intent and invalidate dependent units:

```console
croc job steer <job> "The storage format must remain readable by version 2 clients. Invalidate work that assumes a flag day."
```

## Infrastructure versus code failure

Cancelled CI, provider outages, flaky runners, disk exhaustion, and sandbox startup failures are classified before repair agents edit code. Croc retries known transient states within policy and preserves evidence when the cause remains uncertain.

## Repair exhaustion

Repair is bounded by gate. When findings do not shrink, changes oscillate, or the attempt budget is exhausted, the job stops automatic repair and returns the remaining evidence. It does not silently waive the gate.

## Provider drift or quota exhaustion

Native adapters classify auth, quota, model-catalog, streaming, tool-protocol, and provider-outage failures. Policy may pause, wait for capacity, or use a compatible fallback profile while preserving job identity and completed evidence.

## Restart uncertainty

If the process stops around an external side effect, recovery reconciles events with worktrees, provider sessions, test artifacts, and side-effect receipts. An unprovable action becomes `uncertain`; Croc does not guess and repeat it blindly.

## Context loss

Intent, exclusions, decisions, and verification obligations are durable artifacts rather than conversational memory. Long outputs remain in artifact storage and are referenced by digest after compaction.

## GUI sandbox escape

GUI chaos testing requires disposable accounts, reset commands, network and action restrictions, and no production credentials. A forbidden action cancels the trajectory and produces a security event.

## Cost control

Set hard limits and let progressive widening decide how much of them to use:

```console
croc job start \
  --max-agents 96 \
  --max-concurrency 24 \
  --max-cost 5.00 \
  --max-duration 45m \
  "..."
```

You can stop widening without cancelling completed work:

```console
croc job steer <job> "Finish the current wave, then stop widening and synthesize."
```

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](troubleshooting.md)
