# Multi-Project Work

## Register projects

```console
croc projects add api ~/src/acme-api
croc projects add web ~/src/acme-web
croc projects add infra ~/src/acme-infra
```

Inspect effective commands and policy:

```console
croc projects show api
croc projects validate --all
```

## Start a cross-project job

```console
croc job start --project api --project web   "Add organization-scoped API tokens. Keep personal tokens working and do not change infrastructure yet."
```

## Coordination

The work packet pins repository revisions and shared decisions. Each project gets isolated workers. Cross-project contracts are decided before implementation leaves diverge. Compatibility gates can run consumers against a producer branch before integration.

## Avoiding accidental scope

Name exclusions plainly:

> Change `api` and `web`; inspect `infra` for compatibility but do not modify it.

Read-only project access and writable project scope are separate in the work packet.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
