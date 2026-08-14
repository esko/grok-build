# CROC-076 intent — Role-based documentation journeys

Status: implemented on `croc/integration`
Intent version: 1
Updated: 2026-08-07

## Objective

Add guided, role-based documentation journeys at `docs/journeys/` for new users, upstream migrants, program operators, population experimenters, UI/QA, security, automation, and extension authors. Each journey is a navigation layer over the existing documentation (generated C1 reference, preserved user-docs package, ADRs, and specs), not a re-write of it: it names prerequisites, a concrete outcome, ordered steps, the next journey to take, and related reference material. Every journey ends at an operational result — a verified artifact, a durable state, or a decision record — never at an open-ended suggestion. A fresh user completes their first job using only commands documented in the linked references.

## Acceptance criteria

- Eight journey files exist under `docs/journeys/`, one per role: `new-user.md`, `upstream-migrant.md`, `program-operator.md`, `population-experimenter.md`, `ui-qa.md`, `security.md`, `automation.md`, `extension-author.md`.
- Every journey file carries the required template fields: title, `**Role:**`, `**Prerequisites:**`, `**Outcome:**`, `## Steps`, `## Next Steps`, `## Related Reference`.
- No journey ends before an operational result: the final step of every journey names a durable artifact, verified state, or decision record (first verified commit plus ship report; migration backup plus clean `croc doctor`; program frontier with prioritized units; scored Pareto frontier with an accept/stop decision; gallery annotations with a selected base; triaged findings with a rerun gate outcome; terminal-state headless job with a consumed event stream; a validated extension exercised in a completed job).
- The new-user journey uses only documented commands: every command in its steps appears in `docs/generated/cli-reference.md`, `docs/generated/tutorial.md`, or the linked `croc-user-docs-final` getting-started docs (`installation.md`, `choose-a-provider.md`, `quickstart.md`, `first-job.md`).
- `docs/journeys/VERIFICATION.md` records a per-journey checklist confirming template fields, operational-result ending, and the new-user command whitelist, with the concrete checks run.

## Constraints

- Pure documentation. No Rust, no generated-file edits: `docs/generated/**` is owned by `xai-grok-docs-gen` (CROC-073) and must not be hand-edited here.
- Mutable scope is `docs/journeys/**` and `docs/implementation/issues/CROC-076/`. Do not modify `croc-user-docs-final/**` or `croc-project-plan-final/**` (preserved reference packages).
- Journeys reference existing material by relative link: `docs/generated/**`, `croc-user-docs-final/docs/**`, and `croc-project-plan-final/docs/**` (ADRs and specs). Content is linked, not duplicated, to keep one writer per artifact and avoid drift.
- Canonical command vocabulary for implemented C1 behavior is `docs/generated/cli-reference.md` (projects add/list/show/validate, job start/show/pause/resume/cancel/artifacts/list, gate config). Future-state commands (supervisor, program units, events follow, migrate, models) are used only where documented in `croc-user-docs-final` and are the journey's contract for those roles.
- Keep one writer per artifact; no parallel documentation structure in another location.

## Explicit exclusions

- No Rust code, no CLI changes, no generator changes, no fixture changes (CROC-074 owns the first-job fixture; CROC-076 only links it).
- No edits to `croc-user-docs-final/docs/getting-started/journeys.md` or any other preserved-package file; whether that index is regenerated from `docs/journeys/` later is an open question.
- No telemetry or CI-gate work; a future release-R1 CI could byte-check these files, but that is not this slice.
- No product-behavior claims beyond what the linked references state; journeys do not invent capabilities.

## Decisions

| ID | Text | Source | Rationale |
|---|---|---|---|
| DEC-1 | Journey files live at `docs/journeys/<role>.md`; role names match the CROC-076 backlog list | coordinator | One file per role keeps the template check mechanical and mirrors the backlog's role enumeration |
| DEC-2 | Journeys are a navigation layer: steps link to existing docs instead of restating them; each journey opens with the required template fields and closes with an explicit operational-result step | coordinator | Avoids content drift from the source docs; the checklist can verify the template and the ending mechanically |
| DEC-3 | The new-user journey's command whitelist is `docs/generated/cli-reference.md` plus the linked getting-started docs | coordinator | CROC-073 made the generated reference the CI-verified source of command truth; C1 tutorial commands are fixture-runnable without provider calls |
| DEC-4 | Each journey's final step names a durable artifact or decision record, so "no journey ends before an operational result" is checkable | coordinator | The acceptance criterion is otherwise unverifiable; naming the artifact (ship report, backup, frontier, gallery decision, gate result, event stream) makes it executable |
| DEC-5 | Future-state capabilities are presented as the journey's contract for that role and labeled as such where gated; every such journey still ends in an operational result achievable with documented commands at the point of the journey | coordinator | Preserves the future-state user contract without overclaiming implemented behavior, per PLAN.md's authority note |

## Open product questions

- Whether `croc-user-docs-final/docs/getting-started/journeys.md` should be regenerated from `docs/journeys/` (or replaced by a link to it) once release R1 CI exists.
- Whether release-R1 CI should fail on a template check for `docs/journeys/**` (e.g., a byte-check or a markdown lint), mirroring the CROC-073 drift gate.
- Whether journeys should gain a `## Troubleshooting` section per role when CROC-080's `croc doctor` categories are fixture-tested.

## Risk

- **Level:** Low — documentation only; no checkout writes, no provider calls, no runtime impact.
- **Rationale:** Adds a navigation layer over existing reference packages; the only failure mode is stale links or commands, mitigated by the command-whitelist check on the new-user journey and the per-journey checklist in `VERIFICATION.md`.
- **Blast radius:** `docs/journeys/**`, `docs/implementation/issues/CROC-076/`.

## Verification

- All eight journey files exist and contain the required template fields (checked in `docs/journeys/VERIFICATION.md`).
- Every journey's final step names an operational result (artifact, state, or decision record).
- Every command in `new-user.md` appears in `docs/generated/cli-reference.md`, `docs/generated/tutorial.md`, or the linked getting-started docs.
- All relative links in journey files resolve to existing files (checked against the integrated tree; `docs/generated/**` and CROC-073/074 artifacts land there with CROC-073/074).
- `git diff --check` clean. No `cargo test` — documentation-only slice.

## Telemetry

- None. Future: journey-completion and command-drift signals could feed release-R1 documentation health, out of scope here.

## Rollback / disable path

- Delete `docs/journeys/**` and `docs/implementation/issues/CROC-076/`. No code, configuration, or gate references these files; nothing else is affected.
