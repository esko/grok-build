# Test and Evaluation Strategy

## Testing pyramid

The project relies on deterministic verification first, recorded provider contracts second, controlled model evaluations third, and live end-to-end trials last. Model self-assessment is never the only acceptance signal.

## Unit and property tests

Cover state transitions, idempotency, budget arithmetic, reservation release, event materialization, artifact hashing, redaction, schema validation, stopping/widening policies, duplicate detection, and reducer bounds. Population decisions should be tested with synthetic result streams so ordinary CI does not invoke external models.

## Workflow-runtime tests

Verify parallel reservations, cancellation, pause/resume, journal replay, output schemas, scratch artifacts, worktree isolation, explicit project/cwd targeting, inherited delegation budgets, and maximum nesting depth. Include interrupted runs and stale/replayed host calls.

## Durable-job recovery tests

Use crash points before and after every externally visible side effect. Rebuild materialized state from `events.jsonl`, reconcile uncertain attempts, and prove that completed units are not duplicated. Test corrupted tails, partial artifact writes, old schema versions, cancellation during repair, and restart while awaiting user input.

## Provider contract tests

Maintain redacted recorded fixtures for authentication status, model discovery, streaming text/reasoning/tools, tool-result continuation, cancellation, errors, compaction, cache/usage metadata, and quota responses. Add live smoke tests behind credentials, but do not make ordinary contributor CI depend on paid providers.

Codex transplant tests must map to every donor capability. DeepSeek tests must cover thinking-mode continuity, non-null assistant content requirements, unsupported-field omission, keep-alive frames, 429/backoff behavior, and cache telemetry where exposed.

## Coordinator evaluations

Use fixture repositories and tasks that distinguish desirable adaptive behavior:

- trivial work that should remain one-worker;
- architecture work that should request a plan challenge;
- a naturally partitionable migration;
- a tightly sequential task that should not fan out;
- an ambiguous product choice that should ask the user;
- a reproducible test failure that should repair automatically;
- an infrastructure cancellation that should retry without editing code.

Score outcome, unnecessary agents, preserved exclusions, evidence quality, user interruptions, cost, and latency.

## Population experiments

For each task class, vary width, diversity, context slicing, evaluator strength, reduction topology, and model mix. Record marginal accepted yield, duplicate ratio, conflict pressure, evaluator throughput, score improvement, reducer cost, and failures found only by later waves. Publish negative results.

## UI and GUI evaluation

UI exploration uses task traces, screenshots, accessibility checks, responsive states, and explicit product criteria. GUI chaos uses disposable sandboxes, state hashes, action traces, screenshots/video, DOM/accessibility snapshots, console/network logs, invariant violations, and reproduction confidence. Safety boundary tests must prove forbidden actions are intercepted.

## Documentation tests

CI should validate local links and anchors, code fences, generated CLI/config/event references, manifest coverage, examples against current command schemas, and suspicious unfinished endings. Public docs must distinguish implemented behavior from planned or experimental features.

## Release gate

A release candidate requires:

- all deterministic suites green;
- provider contract suites green for supported adapters;
- job recovery and schema migration tests green;
- no unresolved blocker finding;
- documented performance/cost comparison against the previous release;
- an evidence-backed ship report and rollback plan;
- successful install, upgrade, downgrade, and clean-uninstall trials on supported platforms.
