# Upstream Maintenance Strategy

Croc is a maintained fork of `xai-org/grok-build`, not a permanent divergence snapshot. Maintenance cost is a product constraint.

## Remotes and branches

- `upstream`: `xai-org/grok-build`, authoritative source history;
- `origin`: Croc repository;
- `donor/open-grok`: read-only provenance source used only for documented transplants;
- release branches: cut from a tested Croc integration commit and never used as the upstream merge target.

## Compatibility CI

A scheduled workflow runs at least weekly and on every upstream-tracking update:

1. build and test stock upstream at the tracked commit;
2. build Croc with fork features disabled;
3. run direct-mode compatibility fixtures;
4. run Croc core fixtures;
5. compare generated CLI/config schemas and tool manifests;
6. report upstream conflicts, removed seams, duplicated local patches, and changed provider contracts.

## Patch inventory

Every fork patch belongs to one of these groups:

- product identity and packaging;
- project/job/artifact core;
- delivery and policy;
- provider transplant or adapter;
- experimental capability;
- temporary upstream compatibility shim.

The inventory records owner, touched crates, upstream issue/PR when applicable, test fixture, disable path, and deletion condition. Unowned patches block stable release.

## Divergence budget

Track at minimum:

- number of fork-only Rust modules and changed upstream files;
- recurring rebase conflicts by path;
- compatibility-shim count and age;
- test failures caused by upstream change;
- time spent per upstream update;
- local code deleted because upstream gained an equivalent capability.

A feature is reconsidered when its rolling maintenance cost exceeds its verified user value or when it repeatedly requires invasive changes to unstable upstream internals.

## Rebase cadence

- security and protocol fixes: integrate promptly;
- ordinary upstream updates: evaluate weekly and batch when safe;
- before every Croc preview/stable release: rebase or document why the tracked commit is intentionally pinned;
- after a large upstream redesign: freeze feature work until compatibility evidence is restored.

## Upstream replacement rule

When upstream adds an equivalent primitive, prefer deleting Croc code. A port ledger or ADR records why any local replacement remains necessary.
