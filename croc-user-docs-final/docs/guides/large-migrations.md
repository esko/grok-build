# Large Migrations

Large migrations are ideal for a strong-plan/cheap-worker structure because one precise transformation can be amortized across many independent units.

## Request template

> Migrate every package from `LegacyError` to `AppError`. Preserve wire-format compatibility, do not change public error messages, pilot two packages first, then widen. Run package tests before integration and stop if integration failures exceed 10%.

## What Croc does

1. Grounds the dependency graph and compatibility boundary.
2. Creates a design decision and examples.
3. Partitions packages with non-overlapping ownership.
4. Runs pilot units.
5. Widens a rolling worker window when verification succeeds.
6. Learns from repeated failure patterns by amending future briefs.
7. Integrates through a neutral worker and runs cross-package checks.

## Useful controls

```console
croc job start --mode program --max-concurrency 24 --max-cost 20 "..."
croc job show <job> --frontier
croc job steer <job> "Pause widening; integration failures are increasing."
```

## Good partitions

Packages, services, endpoints, generated clients, test suites, platform targets, or independent call-site groups. Avoid partitions that share the same core files.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
