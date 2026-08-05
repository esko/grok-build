# CROC-002 intent — Create the C1 evaluation fixture

Status: completed

Intent version: 2

Updated: 2026-08-05

## Objective

Create the smallest repeatable offline evaluation fixture that can measure a small code repair,
represent interruption/resume expectations, and prove candidate work does not modify a protected
primary checkout. The fixture is evidence infrastructure for later Croc runtime work, not a job
runtime itself.

## Acceptance criteria

- Provide one dependency-free Rust seed repository with a visible failing test and evaluator-owned
  held-out checks.
- Materialize the seed into a fresh local Git repository and a sibling candidate worktree without
  network access.
- Prove the pristine seed fails with the expected diagnostic, then prove an evaluator-owned known-
  good patch makes visible and held-out checks pass.
- Prove the held-out evaluator is not copied into the candidate repository.
- Prove the primary repository HEAD, porcelain status, and source digest are unchanged while the
  candidate has a non-empty diff limited to the intended source file.
- Define machine-readable interruption/resume and protected-checkout scenario contracts and reject
  missing, extra, duplicate, or malformed fixture/scenario definitions.
- Document exact offline verification, fixture digests, limitations, rollback, and telemetry impact.

## Constraints

- Mutable implementation scope is `fixtures/croc-evaluation/**`, this issue's intent/verification
  artifacts, and delivery status only.
- Use POSIX shell, Git, `jq`, and direct `rustc --test`; do not add a Cargo dependency or fetch from
  the network.
- Keep held-out evaluator material outside the repository shown to the fixture worker. This is a
  harness boundary, not a secrecy claim against users with access to the Croc checkout.
- Use temporary directories and sibling Git worktrees; never mutate the Croc primary checkout.
- Keep scenario schemas explicit and bounded so CROC-003 can attach telemetry without reinterpreting
  fixture intent.

## Explicit exclusions

- No Croc runtime, scheduler, job store, provider call, database, or product CLI.
- No implementation of pause/resume, delivery idempotency, or durable events; scenario files only
  state their later acceptance contracts.
- No medium, migration, optimization, multi-repository, UI, GUI-chaos, or population fixture.
- No live model baseline; repeated direct/orchestrator runs remain CROC-004.

## Decisions

- The small task repairs an `is_release_branch` predicate so only `release/<nonempty>` is accepted;
  held-out cases distinguish `release`, `release/`, and `releases/...`.
- The evaluator owns the known-good patch and held-out tests, while the materialized worker repository
  contains only task instructions, source, and visible tests.
- Scenario contracts are JSON and validated as a closed canonical set by the offline verifier.
- Rollback is deletion of fixture and issue artifacts only; no upstream runtime behavior changes.
- Acceptance required executable negative schema cases and exact ordered machine identifiers for
  scenario semantics; arbitrary non-empty prose is not a stable downstream contract.

## Open product questions

None. Any requirement for a fixture runtime or external dependency would expand the accepted
contract and requires coordinator review.

## Verification

- `jq empty fixtures/croc-evaluation/fixture-set.json` and every scenario JSON.
- `sh fixtures/croc-evaluation/scripts/verify.sh` in a clean environment.
- Verify unique IDs and exact manifest/scenario coverage.
- Verify pristine visible failure, known-good visible/held-out success, evaluator separation,
  candidate-only diff, and unchanged primary HEAD/status/digest.
- Run the verifier repeatedly to prove temporary-state independence and stable results.
