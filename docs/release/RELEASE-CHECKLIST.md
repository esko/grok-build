# Croc Release Checklist

The human-facing checklist for shipping a Croc release. The executable
mirror is `job_lifecycle::release_checklist::verify_release_readiness()`
(a release fails if it reports unverified items), and the release-strategy
gates are defined in
`croc-project-plan-final/docs/05-delivery/release-strategy.md`. Run the
executable gate from the repository root:

```sh
cargo test -p xai-grok-shell --lib job_lifecycle        # includes release_checklist_tests
cargo test -p xai-grok-docs-gen                          # generated references are byte-exact (CROC-073)
```

## docs

- [ ] `docs/release/user-guide.md` exists and a fresh user can complete a
      first multi-project job from it alone (clean-environment run).
- [ ] `docs/release/config-reference.md` exists and matches the generated
      config reference (`docs/generated/config-reference.md`).
- [ ] `docs/release/examples.md` exists; every example is runnable offline
      against the committed fixtures.
- [ ] `docs/release/upgrade-path.md` exists with backup, upgrade, and
      rollback documentation.
- [ ] Generated reference layer (`docs/generated/`) is present and
      drift-free (`cargo test -p xai-grok-docs-gen`).
- [ ] Issue intents (`docs/implementation/issues/`) are current for every
      feature in the release; capability maturity is labeled
      implemented/experimental/postponed.

## tests

- [ ] Full fixture suite and selected provider contract tests pass.
- [ ] Restart, cancellation, lease, and side-effect reconciliation tests
      pass (job store replay and recovery).
- [ ] Release checklist tests pass, including the clean-tree readiness
      gate (`release_checklist_tests`).
- [ ] Generated references drift gate passes (`xai-grok-docs-gen`).
- [ ] Cost ceilings and runaway-population tests pass for included
      experimental features (none in this release).

## security

- [ ] Secret redaction, policy, path, port, account, and sandbox
      isolation tests pass.
- [ ] The `croc.jobs_core` gate fails closed; documented in
      `user-guide.md` and `config-reference.md`.
- [ ] Symlink rejection and unknown-artifact preservation verified.
- [ ] Credential-shaped keys rejected in event payloads.
- [ ] Security review completed; findings recorded in the ship report.

## compat

- [ ] Upgrade path documents migration backup, upgrade steps, and
      supported rollback.
- [ ] `.grok` content is preserved — no rename or migration unless
      explicitly in scope.
- [ ] Tracked upstream commit and fork point documented
      (`docs/implementation/status.md`); no unowned fork patches or
      unexplained upstream compatibility failures.
- [ ] Comparison against stock upstream and project-level success/kill
      review completed.
- [ ] Compatibility CI green; upstream maintenance strategy followed.

## Release procedure

1. Run the executable gate: `cargo test -p xai-grok-shell --lib
   job_lifecycle` — all items must verify.
2. Run the fixture verifier: `sh fixtures/croc-evaluation/scripts/verify.sh`.
3. Run the drift gate: `cargo test -p xai-grok-docs-gen`.
4. Record the tracked upstream commit, compatibility notes, and any
   migrations in the release notes and `docs/implementation/status.md`.
5. A release can be withdrawn when a core invariant — intent, ownership,
   evidence, policy, or recovery — cannot be restored safely.

Related: [user guide](user-guide.md) · [config reference](config-reference.md) ·
[examples](examples.md) · [upgrade path](upgrade-path.md).
