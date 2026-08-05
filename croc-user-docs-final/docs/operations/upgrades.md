# Upgrades and Compatibility

## Upgrade

```console
croc update check
croc update apply
croc doctor
```

Source installations update through Git and Cargo according to the project's release notes.

## Before upgrading

- pause critical active jobs or confirm the release supports live-state migration;
- back up `~/.local/share/croc/jobs`;
- export important completed jobs;
- read persisted-schema, provider, and configuration migration notes.

## Job-store migrations

Migrations are versioned and transactional. Croc keeps a backup or rollback marker until the upgraded store passes integrity checks. A release that cannot read the previous stable schema must provide an explicit offline migration command.

## Provider changes

Model names, prices, limits, and protocol behavior can change independently of Croc. Run `croc models test --configured` after upgrading and inspect live provider metadata.

## Upstream rebases

Croc tracks current xAI Grok Build. Release notes distinguish upstream changes from fork-specific coordinator, job, provider, and population changes.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](troubleshooting.md)
