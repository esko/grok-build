# Release Strategy

## Compatibility and maintenance

Croc follows the [upstream maintenance strategy](upstream-maintenance.md). Stable release requires passing scheduled compatibility CI, an owned patch inventory, and a documented tracked-upstream commit. Prefer deleting local code when upstream provides an equivalent primitive.

## Feature maturity

- `experimental`: explicit opt-in, telemetry and hard budgets required, schema may change;
- `preview`: documented, recovery tested, migrations required for persisted changes;
- `stable`: compatibility policy and generated reference apply.

The exact product boundaries are in [release tiers](release-tiers.md).

## Release gates

- full fixture suite and selected provider contract tests;
- restart, cancellation, lease, and side-effect reconciliation tests;
- cost ceiling and runaway-population tests for included experimental features;
- secret redaction, policy, path, port, account, and sandbox isolation tests;
- generated CLI/config/event references match runtime definitions;
- clean-environment first-job tutorial;
- comparison against stock upstream and project-level success/kill review;
- migration backup, upgrade, and supported rollback documentation;
- no unowned fork patches or unexplained upstream compatibility failures.

## Rollback

Croc must be able to disable elastic populations, UI/GUI experiments, advanced gates, and optional adapters while retaining ordinary coordinator and worker behavior. Job-store migrations require backup and downgrade notes. A release can be withdrawn when a core invariant—intent, ownership, evidence, policy, or recovery—cannot be restored safely.
