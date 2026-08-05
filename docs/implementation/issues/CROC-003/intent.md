# CROC-003 intent — Define the telemetry envelope

Status: completed

Intent version: 2

Updated: 2026-08-05

## Objective

Define and mechanically validate a versioned, fixture-backed Croc run envelope that records
outcome, latency, usage, cost, harness failures/retries, delivery state, and artifact pointers.
This issue establishes the measurement contract needed by later baselines without claiming that a
durable job store, live provider run, or product telemetry exporter exists.

## Acceptance criteria

- One CROC-002 fixture invocation produces a machine-readable envelope and a referenced verification
  artifact in a caller-provided output bundle.
- The envelope records subject/run identity, provenance, deterministic outcome, latency, token and
  cost metrics, tool failures, retry arithmetic, delivery state, and content-addressed artifacts.
- Every measured value distinguishes reported, synthetic, and not-reported states; unavailable data
  is never silently encoded as zero.
- Synthetic observations are explicitly labeled and cannot be mistaken for CROC-004 live baseline
  measurements.
- Artifact paths are relative, cannot escape the bundle, resolve to regular files, and match their
  SHA-256 digests; artifact IDs are unique.
- Two clean emissions produce byte-identical envelopes and verification artifacts.
- Unknown fields are accepted for forward-reader compatibility, while unknown consequential enums,
  malformed metrics, invalid retry arithmetic, unsafe paths, and invalid delivery combinations fail
  closed.

## Constraints

- Mutable implementation scope is `fixtures/croc-evaluation/**`,
  `docs/implementation/telemetry/**`, this issue's verification artifact, and delivery status.
- Use POSIX shell, Git, `jq`, `sha256sum`, and the existing offline fixture; add no Cargo or external
  dependency and make no network or provider call.
- Preserve upstream integer cost ticks exactly: one USD is 10,000,000,000 ticks.
- Preserve later mappings to upstream `AgentResult`, workflow JSON telemetry, sampler usage/cost, and
  cache/reasoning semantics without coupling this fixture artifact to the external telemetry exporter.
- Write generated artifacts only beneath a caller-provided output directory and use atomic temporary
  files where a partial envelope could otherwise appear valid.

## Explicit exclusions

- No production dashboard, external telemetry export, OTLP integration, or remote service.
- No durable `events.jsonl`, job identity/ownership, event materializer, database, or job CLI.
- No live model measurement, provider adapter, model pricing inference, or paid call.
- No commit/PR/merge delivery; the fixture envelope must report `none` / `not_attempted`.
- No reinterpretation of CROC-002's repair or scenario contracts.

## Decisions

- Envelope schema version 1 is a stable JSON artifact with a documented field contract and a strict
  local validator rather than a new Rust runtime type before the job module exists.
- Fixture metrics use fixed synthetic observations so repeated output is deterministic; CROC-004
  owns real direct/orchestrator measurements.
- Metric values use discriminated state/value objects. `not_reported` requires `null`; reported or
  synthetic values require non-negative numbers.
- Artifact references contain ID, kind, relative path, media type, and SHA-256. Paths with absolute
  roots, `..`, missing targets, non-regular files, or digest mismatch are rejected.
- Delivery mode is `none`, status is `not_attempted`, and commit is `null` until CROC-060.
- Rollback is deletion of telemetry fixture/docs and restoration of the CROC-002-only verifier.
- Tool failures are typed, attempt-correlated records. The bounded `tool_unclassified` class
  preserves unfamiliar errors and requires later consequential handling to route them to review.
- Normalized token totals and cached-prompt subset relationships are enforced by the validator.

## Open product questions

None. Persisting this envelope as a durable job event or widening its public guarantees belongs to
CROC-021 and requires the corresponding accepted runtime design.

## Verification

- Run the unchanged CROC-002 verifier.
- Emit two clean bundles, compare envelopes and referenced artifacts byte-for-byte, and validate both.
- Exercise malformed version/outcome, metric state/value mismatches, negative cost ticks, retry
  arithmetic, unsafe and duplicate artifact references, digest mismatch, and invalid delivery.
- Prove an unknown extra field is ignored but unknown consequential enum values are rejected.
- Inspect scripts for absence of network, Cargo, provider/model, and upstream-export commands.
