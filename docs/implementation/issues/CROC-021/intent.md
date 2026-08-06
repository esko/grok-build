# CROC-021 intent — Implement the event-sourced job store

Status: draft; implementation not started

Intent version: 1

Updated: 2026-08-06

## Objective

Add Croc's smallest durable, dependency-free job store to the existing in-process Rust composition.
A job owns an append-only `events.jsonl`, a materialized `job.json` that is rebuildable from those
events alone, a monotonic sequence, an explicit per-event schema version, an idempotency key that
makes duplicate requests a no-op, and an owner epoch that prevents a stale writer from mutating
state it no longer owns. Recovery from a torn final record is deterministic and never silently
discards a complete event.

## Acceptance criteria

- Job state lives under `$XDG_DATA_HOME/croc/jobs/<job-id>/`, falling back to the platform data
  root plus `croc` when `XDG_DATA_HOME` is unset, matching the accepted job-store specification.
- `events.jsonl` is append-only. An appended event is durable before the append is reported as
  successful, and the fsync policy is documented rather than assumed.
- Every event carries job ID, sequence, timestamp, type, schema version, actor, idempotency key,
  owner epoch, and payload. Sequence values start at 1 and increase by exactly 1 with no gaps.
- Replay equivalence: rebuilding from `events.jsonl` alone reproduces `job.json` byte-for-byte.
  A deleted or stale `job.json` is regenerated from the log; the log is authoritative.
- Torn write: a truncated or non-terminated final line is recognized as an incomplete append,
  is excluded from replay, and is discarded exactly once on the next append. A torn record in any
  position other than the final line is corruption and fails closed.
- Duplicate request: appending an event whose idempotency key was already accepted returns the
  original committed sequence without writing a second record.
- Owner epoch: acquiring ownership increments the epoch. An append carrying a superseded epoch is
  rejected with a typed stale-owner error and writes nothing.
- Schema version 1 with an explicit forward reader: unknown object fields are accepted and
  preserved, while an unknown event type, unknown consequential enum value, or unsupported event
  schema version fails closed with a typed error.
- No database, network call, provider call, or new runtime is introduced.

## Schema

`events.jsonl` holds one JSON object per line, newline-terminated:

```json
{
  "schema_version": 1,
  "job_id": "0198f2c1-...-...",
  "sequence": 1,
  "recorded_at": "2026-08-06T09:15:04.221Z",
  "event_type": "job_created",
  "actor": {"kind": "coordinator", "id": "croc"},
  "idempotency_key": "start:0198f2c1",
  "owner_epoch": 1,
  "payload": {}
}
```

`job.json` is the materialized projection and is never the source of truth:

```json
{
  "schema_version": 1,
  "job_id": "0198f2c1-...-...",
  "state": "running",
  "last_sequence": 7,
  "owner_epoch": 1,
  "created_at": "2026-08-06T09:15:04.221Z",
  "updated_at": "2026-08-06T09:19:44.010Z"
}
```

## Constraints

- Keep the job store in-process Rust at the existing configuration boundary, mirroring where
  CROC-020 placed the project registry. Do not create a scheduler, service, database, or parallel
  runtime.
- Reuse the existing upstream atomic-write, locking, and identifier primitives:
  `xai_grok_config::fs_atomic::write_atomically`, the workspace `fs2` advisory lock, and
  `uuid::Uuid::now_v7()`. Add no third-party dependency beyond workspace entries already declared
  for this workspace.
- Match the torn-tail recovery semantics already proven in
  `crates/codegen/xai-workflow/src/journal.rs`. Do not invent a different recovery rule.
- Keep one writer in `/home/esko/.local/share/croc/worktrees/CROC-021` on `croc/issue/CROC-021`.
  Do not touch the primary checkout, the CROC-004 worktree, or the CROC-020 worktree.
- Treat every persisted record as consequential input: symlinked state, malformed JSON, unknown
  event types, unsupported versions, sequence gaps, and mid-file torn records fail closed.
- Every retry loop is bounded and observable. Every durable transition is idempotent.
- Secrets are never persisted; payloads carrying credential-shaped keys are rejected, not redacted.

## Explicit exclusions

- No job lifecycle CLI, coordinator tool, or `croc job` command surface. CROC-022 owns those.
- No WorkPacket, intent artifact, finding, gate outcome, approval object, or ship report.
  CROC-024, CROC-030, and CROC-034 own them.
- No startup reconciliation or interrupted-worktree recovery; CROC-023 owns that.
- No workflow spawn, `AgentOpts`, or project/cwd targeting; CROC-031 owns that.
- No delivery state machine, commit, PR, or merge.
- No shell re-export. `crates/codegen/xai-grok-shell/src/croc/mod.rs` has a single owner in the
  CROC-020 candidate; the job-store re-export is deferred to whichever candidate lands second.
- No dependency on the CROC-020 project registry. A job does not yet reference a project ID.
- No retention, compaction, or deletion policy from the job-store specification.

## Decisions

- The event log is authoritative and `job.json` is a cache. This is what makes replay equivalence
  testable and makes a lost or stale materialization a recoverable condition rather than data loss.
- Torn-tail recovery is restricted to the final line. Any other malformed line is corruption. A
  writer that crashes mid-append can only damage the tail, so accepting damage elsewhere would
  convert silent corruption into silent acceptance.
- The idempotency key is compared against keys already present in the log, so deduplication
  survives a process restart without a side index that could itself drift.
- The owner epoch is persisted in the log rather than only in a lock file, so a stale writer is
  rejected on evidence that survives lock loss.
- Unknown fields are captured rather than dropped, so a forward reader can round-trip a record
  written by a newer version without corrupting it. Unknown *event types* still fail closed,
  because acting on an event whose meaning is unknown is a consequential decision.
- The append-only log is a new record type rather than a reuse of `xai_workflow::journal::Journal`.
  That journal is the closest upstream primitive and its recovery algorithm is adopted verbatim in
  spirit, but its `JournalEntry {seq, kind, req_hash, result, at_ms}` shape carries none of a job
  event's identity fields, and its `replay` contract returns a cached workflow result rather than a
  job transition. Storing a job event inside its `result` value would abuse the type. Taking the
  dependency would also invert crate layering: `xai-grok-config` is a leaf configuration crate and
  `xai-workflow` pulls in Rhai and Tokio. ADR-0008 already decided that workflow journals alone do
  not provide durable job identity, so a job-level log is the accepted design, not a parallel one.
- The three recovery outcomes are taken directly from `journal.rs`: a whitespace-only unterminated
  tail is truncated away; a complete-but-unterminated final line is valid and gains its newline; an
  unparseable final line is a torn write and is truncated back to the last complete record. A
  complete line that fails to parse anywhere in the file is corruption and is a hard error.
- Durability is asymmetric and deliberate. Every event append is `sync_data`-fsynced before it is
  reported successful, because the log is authoritative. The materialized `job.json` is published
  with the existing `write_atomically`, which performs no fsync; that is acceptable precisely
  because a lost or stale materialization is rebuildable from the log.
- The owner epoch is genuinely new. The codebase has no fencing-token or lease primitive today:
  `LeaderLock` is PID-plus-flock mutual exclusion with no monotonic counter, and the scheduler's
  `SchedulerVersion {generation, revision}` orders its own events rather than arbitrating ownership.
  The epoch is therefore introduced here, with the `fs2` advisory lock retained for mutual exclusion
  and the epoch providing the durable evidence that survives lock loss.
- Job IDs are `uuid::Uuid::now_v7()`, matching every other identifier in the workspace, so job
  directories sort in creation order without a separate index.
- Rollback is deletion of the job-store module and its tests. Nothing consumes job state yet and
  the CROC-020 gate remains disabled by default, so rollback requires no migration.

## Known integration touchpoints with the CROC-020 candidate

Both candidates add `dirs` and `fs2` as `{ workspace = true }` entries to
`crates/codegen/xai-grok-config/Cargo.toml`, and both add one `pub mod` line to
`crates/codegen/xai-grok-config/src/lib.rs`. The additions are textually adjacent and semantically
identical, so whichever candidate lands second resolves them by deduplication rather than by
redesign. No other file is touched by both.

## Open product questions

- Whether `job.json` should be written on every append or only at safe checkpoints. The first
  implementation writes it on every append for simplicity; a checkpoint policy needs measured
  evidence and belongs to storage hardening rather than this issue.

## Verification

- Focused unit tests covering append/replay equivalence, sequence monotonicity and gap rejection,
  torn-tail recovery and mid-file corruption, duplicate idempotency keys across a reopened store,
  owner-epoch supersession, forward-reader unknown fields, unknown event type rejection, symlink
  rejection, and job directories under paths containing spaces.
- The narrow configuration-crate suite, formatting, and `git diff --check`.
- Record the known `sqlite-vec`/musl composition limitation if it prevents any broader target from
  building; do not report an infrastructure failure as a product test pass.
