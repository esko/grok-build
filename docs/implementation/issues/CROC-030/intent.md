# CROC-030 Intent — WorkPacket and Intent Artifacts

## Objective
Implement the stable coordinator → worker handoff contract: `WorkPacket`, `Intent`, `Amendment`, and derived `UnitBrief` on Darwin. The objective describes observable behavior, not a diff. Every handoff preserves exclusions and all first-class fields; no silent drops.

## Acceptance Criteria
- `WorkPacket` schema_version=1 includes: job_id, objective, acceptance_criteria (non-empty), constraints, explicit_exclusions (first-class), decisions{id,text,source}, open_product_questions, projects[{id,revision,scope}], risk{level,rationale,blast_radius}, verification[{kind,value}], execution_hints{partitionability,sequential_dependency,evaluator_strength,suggested_roles}, budgets{max_cost_usd,max_agents,max_wall_seconds}.
- `Intent` artifact is versioned identically to `WorkPacket` (schema_version=1) with fields: objective, criteria, constraints, exclusions, decisions, risk, verification, budgets; WorkPacket is derived from Intent via grounding.
- `Amendment` appends decisions and explicitly lists invalidated_units; applying it extends decisions on both Intent and WorkPacket without silent stale units.
- `UnitBrief` is a derived reduction: worker receives only the slice it needs (objective, criteria, constraints, exclusions, decisions, verification, budgets) — not the entire packet (no projects, no open questions, no blast_radius passthrough beyond risk rationale).
- Constraints and explicit_exclusions survive every fixture handoff (JSON round-trip, Intent→WorkPacket→UnitBrief, amendment).
- Unknown JSON fields are rejected (`deny_unknown_fields`) at every struct boundary — no silent drop.
- Budgets enforce max_cost_usd > 0, max_agents > 0, max_wall_seconds > 0; empty objective/criteria/verification are rejected with typed errors.
- Deterministic fixture: explicit exclusion `do not modify lib.rs` survives round-trip; simulated worker that drops it is detectably divergent.

## Constraints
- No provider calls, no new dependencies.
- Keep disjoint from CROC-024 files: do not touch `job_lifecycle/ship_report.rs` or service succeed/fail wiring.
- In-process Rust only; use existing Grok crates.
- Every retry/budget path bounded and observable; durable transitions idempotent.

## Explicit Exclusions
- Do not modify `crates/codegen/xai-grok-shell/src/job_lifecycle/ship_report.rs` or service succeed/fail wiring (owned by CROC-024).
- Do not add provider adapters, model catalog changes, or workflow scheduler changes.
- Do not introduce a new editing protocol; use existing hashline primitives.
- Do not persist WorkPacket outside the job artifact store and in-memory grounding path in this slice.
- Do not modify `lib.rs` beyond the `croc_work_packet` re-export (no unrelated refactors).

## Decisions
| ID | Text | Source | Rationale |
|---|---|---|---|
| DEC-1 | Use `deny_unknown_fields` on every packet/intent/amendment/brief struct | coordinator | Prevents silent field loss on handoff; matches spec rule "exclusions survive every handoff" |
| DEC-2 | Intent and WorkPacket share `WORK_PACKET_SCHEMA_VERSION=1` | coordinator | Single version gate simplifies replay and forward-reader logic |
| DEC-3 | Budgets are `{max_cost_usd: f64, max_agents: u32, max_wall_seconds: u64}` | coordinator | Matches spec; f64 finite check prevents NaN/inf budgets |
| DEC-4 | Decisions are `{id,text,source}` with `source ∈ {user, coordinator, policy, other}` | coordinator | Spec shape; `other` via `#[serde(other)]` preserves forward compat without deny_unknown_fields violation on known variants |
| DEC-5 | `UnitBrief` is a distinct type with no `projects`/`open_product_questions`/`blast_radius` fields | coordinator | Enforces "worker receives only needed slice" at the type level; cannot accidentally depend on packet-only fields |

## Open Product Questions
- None for this slice. Future: evaluator_strength calibration vs population policy (CROC-040).

## Risk
- **Level:** Low — isolated to `xai-grok-config` and a new `xai-grok-shell/src/croc/intent.rs` module; no checkout writes, no provider calls.
- **Rationale:** Additive schema; existing job store and ship report untouched.
- **Blast radius:** `xai-grok-config`, `xai-grok-shell` (new `croc::intent` module only).

## Verification
- `cargo test -p xai-grok-config --lib croc_work_packet` — 24 tests (empty objective/criteria/verification, zero budgets, unknown field reject, exclusion survival, temptation fixture, intent round-trip, amendment, unit brief).
- `cargo test -p xai-grok-config --lib` — 238 passed.
- `cargo test -p xai-grok-shell --lib croc::intent` — grounding and amendment tests.
- `rustfmt --check` and `git diff --check` clean.

## Execution Hints
- partitionability: high, sequential_dependency: low, evaluator_strength: strong, suggested_roles: [worker, reviewer]

## Budgets
- max_cost_usd: 5, max_agents: 8, max_wall_seconds: 7200

## Telemetry
- No new telemetry in this slice; future: emit packet/brief digests and amendment invalidation counts.

## Rollback / Disable
- Delete `croc/intent.rs` and revert `croc_work_packet.rs` to minimal type; `Intent`/`Amendment`/`UnitBrief` are additive and unused outside grounding path.
