# CROC-004 intent — Capture baseline runs

Status: offline harness verified on Darwin 1.94.0; live evidence deferred pending explicit authority

Intent version: 1

Updated: 2026-08-06

## Objective

Build a deterministic, auditable harness for repeated stock Grok Build direct-agent and built-in
orchestrator baselines, add the missing medium and interruption/recovery workloads required by M0,
and capture versioned outcome, latency, usage, cost, topology, and harness-health evidence. Offline
verification proves the harness; only real provider runs may satisfy the live baseline gate.

## Acceptance criteria

- A separate `fixtures/croc-baselines/` corpus contains a dependency-free cross-module Rust medium
  fixture with worker-visible instructions/tests and evaluator-owned held-out checks.
- The interruption fixture starts a stock direct-agent run in a fresh candidate worktree, observes a
  real tool boundary, interrupts the process, resumes the exact recorded session, and evaluates the
  final candidate. It measures stock session continuity and does not claim Croc job replay exists.
- The predeclared live matrix contains exactly twelve trials: stock direct × small × three, stock
  direct × medium × three, built-in orchestrator × medium × three, and stock direct
  interruption/resume × three. Start and resume are phases of one interruption trial.
- Every trial uses a fresh isolated candidate worktree and verifies that the protected primary
  checkout is unchanged.
- Run records include fixture, prompt, evaluator and config digests; repetition and phase; requested
  and resolved model; non-secret provider/auth kind; binary version, SHA-256 and source label; fork
  revision and host fingerprint; redacted trace/stderr artifacts; wall duration and first-tool
  latency; exit/signal; held-out outcome; native usage/cost; tool failures; attempts; retries; and
  observed subagent topology.
- Provider, auth, model-catalog, binary-build, namespace, timeout, and malformed-trace failures are
  classified as harness or infrastructure outcomes and never silently attributed to candidate code.
- Deterministic synthetic traces validate schemas, redaction, usage mapping, incomplete costs,
  failure classification, interruption control flow, artifact containment/digests, and three clean
  dry-run materializations. Synthetic records cannot be counted as live baselines.
- Live runs are opt-in, bounded, make no automatic retry, and refuse to start without an explicit
  model, time/turn ceilings, spend authorization, provider-call authorization, and an accepted
  credential/session persistence mode.
- The capture hypothesis is that the stock configurations can produce twelve valid,
  provenance-complete trial bundles under the declared matrix. The capture threshold is all twelve
  bundles passing harness validation; this baseline makes no comparative winner claim.

## Constraints

- Mutable writer scope is `fixtures/croc-baselines/**`,
  `docs/implementation/baselines/runs/**`, this issue's verification artifact, and files explicitly
  listed in its commit. Do not change `fixtures/croc-evaluation/**` or production Rust crates.
- Use the existing CROC-002 small fixture and CROC-003 envelope semantics without changing their
  accepted contracts. Add medium/recovery material in the new baseline corpus.
- Stock direct configuration selects `grok-build` with subagents disabled; stock orchestrator
  configuration selects `grok-build-orchestrator`. Both use explicit cwd/model, streaming JSON,
  disabled memory/web-search/auto-update/leader behavior, and fixed turn/time ceilings.
- The installed binary may be used only with recorded version and digest. Because it is not built
  from the pinned fork point, label it `released-stock-unpinned`; do not report it as the pinned
  upstream binary.
- Preserve native cache buckets. Normalize prompt tokens as uncached input + cache read + cache
  creation, cached prompt as cache read, and total as prompt + completion. Retain cache creation as a
  separate value.
- Report cost ticks only when positive and complete. Zero, omitted, or partial cost becomes
  `not_reported`, never an assertion that the call was free.
- Redact secrets before persisting traces. Record auth kind and credential-source class only; never
  copy tokens, session credentials, request authorization fields, or environment values.
- Stock Grok may refresh OAuth/session credentials and persists sessions beneath `GROK_HOME`.
  Therefore a live run must either use an isolated trial home with a non-persisted credential source,
  or have explicit authority to use and mutate the existing host auth/session store. Never copy or
  symlink the host auth cache into a fixture, trial home, or artifact bundle.
- Stock Grok has no hard per-run dollar-budget control and `--max-turns` does not bound subagent
  calls. A dollar amount is an authorization/stop threshold checked between trials, not a guaranteed
  enforcement ceiling. Refuse live execution when the user requires a hard ceiling that the provider
  account or an external control does not enforce.

## Explicit exclusions

- No provider adapter, model-selection policy, pricing inference, or credential mutation.
- No claim that synthetic traces, dry runs, or a locally released binary are pinned live baseline
  results.
- No Croc job store, durable replay, coordinator runtime, delivery behavior, or public CLI change.
- No automatic retry of billable trials and no widening beyond the twelve-trial matrix without a new
  intent decision.
- No repair of the upstream `sqlite-vec`/musl build failure or unavailable Bubblewrap namespaces as
  part of this issue.

## Decisions

- CROC-004 owns live stock-agent measurement. CROC-005 owns deterministic editing/toolset
  measurement and must not write these run artifacts.
- Offline harness proof and live evidence are separate acceptance states. The issue may integrate a
  verified offline harness while remaining open for the authorized twelve-trial run.
- Each interruption repetition has `start` and `resume` phases linked by one trial ID and exact
  session identity; it counts once in the matrix.
- Raw stdout JSONL and stderr are retained only as redacted, digest-addressed artifacts. Derived
  records cite their content digests.
- Rollback is deletion of the baseline corpus/harness and run evidence; CROC-002 and CROC-003 remain
  independently executable.

## Open product questions

- Which model, credential/session persistence mode, and maximum authorized billable spend/time may
  be used for the twelve live trials? Until the user authorizes concrete limits and acknowledges that
  the dollar stop threshold is checked only between trials, live execution remains deferred and M0
  does not claim its live exit criterion is green.

## Verification

- Validate manifests, result schemas, matrix cardinality, artifact containment/digests, redaction,
  provenance, and no-secret environment capture.
- Exercise synthetic good, missing-cost, partial-cost, tool-failure, malformed-trace,
  infrastructure-failure, and interrupted/resumed traces.
- Materialize three isolated dry runs and require byte-identical canonical metadata except for
  explicitly excluded runtime observations.
- Run the unchanged CROC-002 and CROC-003 verifiers and `git diff --check`.
- For live closure, execute the predeclared matrix within the authorized bounds and validate all
  twelve result bundles; do not substitute mocks or partial repetitions.
