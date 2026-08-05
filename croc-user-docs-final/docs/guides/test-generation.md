# Test Generation and Coverage Discovery

Cheap workers are useful for broad test-gap discovery when the repository has deterministic execution and clear behavioral boundaries.

## Coverage discovery

Partition reviewers by module, state-machine transition, public API, error path, platform, serializer, or trust boundary. Require each proposed gap to identify the behavior, why existing tests miss it, and the cheapest reliable test shape.

## Test-writing wave

Only accepted gaps proceed to writable workers. Generated tests must fail against the unpatched defect or otherwise demonstrate new behavioral coverage. Tests that merely mirror implementation details are rejected.

## Adversarial inputs

Population workers can generate boundary values, malformed payloads, sequence permutations, failure injection, interrupted operations, stale data, concurrency schedules, and round-trip properties. Deterministic execution filters invalid ideas.

## Request example

> Audit the parser for missing behavioral tests. Partition by grammar feature and error recovery. Rank gaps by risk, write tests only for accepted gaps, and require every new regression test to fail on the pre-change revision.

## Metrics

Track accepted unique gaps, pre-change failure proof, flaky-test rate, mutation or property coverage where available, runtime cost, and defects found—not only line coverage.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
