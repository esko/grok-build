# CROC-074 intent — Complete first-job fixture

Status: implemented on `worktree-agent-a95ac321ac3dcf51a` (pending integration onto `croc/integration`)
Intent version: 1
Updated: 2026-08-07

## Objective

Provide the first-job fixture: a public sample repository plus a captured walkthrough that drives every C1-C3 seam from installation to cleanup, so a fresh user (and release CI) can reproduce the complete first job deterministically. The fixture is the committed sample corpus (`fixtures/croc-baselines/medium`, materialized as a real git repository) and the walkthrough is an executable transcript of headless request/response documents plus service-side observations; regenerating the transcript means re-issuing the captured requests, which the fixture test proves succeeds at every step.

## Acceptance criteria

- One end-to-end integration test exercises every seam of the first job in order: provider policy preview (CROC-070), project registration (CROC-020), intent/budget preview (CROC-030/038), `job_start` with intent (CROC-022), live status (`job_show`, CROC-022), worker diff artifact (CROC-022/060 change channel), test evidence artifact (CROC-034), gate evaluation (CROC-033 evaluator; exit 0 = pass), repair (CROC-033/035 scope-bounded auto-fix finding, retry gate), approval (CROC-036), git delivery with metadata trailers (CROC-060), completion with the 7-field ship report (CROC-024), and reconciliation cleanup with no abandoned worktrees (CROC-023).
- The job ends `Succeeded`, the delivery receipt artifact is present, and the ship report is present and points at the delivery commit.
- A second test captures the walkthrough as a transcript of `HeadlessRequest`/`HeadlessResponse` JSON documents (CROC-069) plus service-side observations; every captured request re-executes against a fresh runner and reproduces success — the property release CI regenerates the transcript from.
- The transcript covers: provider, registration, intent/budget preview, live status, diff, evidence, gate, repair, approval, delivery, report, cleanup.
- Verification is the fixture's own worker-visible test suite compiled with `rustc` (the same offline shape `fixtures/croc-baselines/scripts/verify.sh` validates); no provider or network call anywhere.

## Constraints

- Mutable scope: `crates/codegen/xai-grok-shell/src/job_lifecycle/tests/first_job_fixture_tests.rs` (new), `crates/codegen/xai-grok-shell/src/job_lifecycle/tests/mod.rs` (one registration line), and `docs/implementation/issues/CROC-074/`.
- Reuse `TestEnv`, `init_git_repo`, `register_project`, and the delivery helpers from `delivery_tests.rs`; match the CROC-004 `baseline_tests.rs` patterns for the evaluator, repair, and delivery phases.
- No new dependencies; no changes to service, store, schemas, or any seam implementation.
- Deterministic and offline: fixed fixture seed, fixed known-good patch, fixed budget numbers, no wall-clock-sensitive assertions.
- The fixture test must run in CI with `cargo test -p xai-grok-shell --lib job_lifecycle`.

## Explicit exclusions

- No new sample repository content: the sample corpus already exists (`fixtures/croc-baselines/medium`, `fixtures/croc-evaluation/seed`); this issue materializes it and walks it.
- No release-CI pipeline change in this issue: the transcript's re-issuability is proven in-process; wiring the regeneration job into release CI is a later slice.
- No provider calls, no live baselines (the CROC-004 live matrix stays deferred).
- No changes to the headless runner, supervisor, evaluator registry, executor, repair loop, delivery, or reconciliation implementations.
- Not a documentation journey (CROC-076 owns role-based docs; this fixture is the executable evidence they build on).

## Decisions

- The fixture is the committed medium corpus (`fixtures/croc-baselines/medium` + `evaluator/known-good.patch`), materialized as a git repository with the worker-visible seed only (src/, tests/, INSTRUCTIONS.md); evaluator-owned material never enters the repo.
- The gate is the fixture's `tests/visible.rs` compiled with `rustc --edition=2021 --test` and run in the repo — exit 0 = pass, harness exit 101 = fixture failure, 2/3 = harness failure. The seed deterministically fails (the merging-SKU test), the known-good patch deterministically passes.
- Repair narrative (CROC-035): the initial gate fail escalates to human review (`RepairLoopResult::Escalated`, never silent acceptance); the worker then records a scoped `auto_fix` finding, and `run_repair_loop` applies the known-good patch through the CROC-033 executor (scope-enforced), reruns the gate (exit 0 = pass), and returns `Repaired(Fixed)`.
- Diff ordering: the worker's first change (partial fix of the visible failure) is captured as `diff.patch` first; after the auto-fix repair the artifact is overwritten with the full fix, and delivery commits exactly that patch. The final diff artifact, the delivered tree, and the gate rerun agree.
- Completion (CROC-024/036): the ship report is completed with an empty `delivery_pointer`, which `complete` fills from the delivery receipt's commit SHA; approval is recorded before delivery because the default policy requires approval for consequential gates.
- The captured walkthrough stores each headless step as its raw request/response JSON documents plus a phase tag, and service-side steps as observations; re-issuing every captured request against a fresh runner is the regeneration property asserted in-test.
- Event trail assertion uses the coordinator trail (`job_created`, `job_started`, four `delivery_progress` boundaries, `job_succeeded`) — the same vocabulary `baseline_tests.rs` pins.

## Open product questions

- Whether release CI should regenerate the walkthrough transcript into `docs/generated/` (as a rendered markdown) when the CROC-073 docs generator gains a walkthrough renderer.
- Whether the fixture's partial-diff narrative should become a first-class "worker attempt" artifact kind (the diff artifact is currently last-wins).
- Whether the first-job fixture should also cover PR delivery (CROC-062) once that slice lands.
