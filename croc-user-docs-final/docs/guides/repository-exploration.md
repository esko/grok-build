# Repository Exploration

Croc can use parallel explorers to map a large or unfamiliar repository without filling the coordinator's context.

## Good exploration questions

- Where is this behavior entered and where does state live?
- Which modules own validation, persistence, and error translation?
- What tests exercise the contract?
- Which packages depend on the interface?
- Are there platform-specific or feature-flagged paths?
- What similar implementation already exists?

## Partitioning

Exploration can be partitioned by package, lifecycle stage, dependency direction, platform, runtime path, tests, or configuration surface. Each explorer returns file/function pointers, claims with evidence, uncertainty, and recommended downstream scope.

## Request example

> Map how authentication state flows from HTTP entry points to persistence and session refresh. Use separate explorers for API entry, domain logic, storage, and tests. Return one deduplicated map and contradictions; do not modify code.

## When not to parallelize

A small local question is often faster with one explorer. Several workers reading the same files with the same prompt mostly increase duplicate cost. Croc measures unique evidence yield and can stop after the pilot wave.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
