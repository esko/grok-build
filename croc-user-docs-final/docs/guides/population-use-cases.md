# Elastic Population Use Cases

Croc does not have a recommended universal agent count. It chooses a population from natural work units, uncertainty, evaluator strength, write contention, provider capacity, budget, and marginal accepted yield.

## Repository mapping

Use explorers across packages, services, APIs, platform branches, tests, or dependencies. The result is a deduplicated subsystem map with evidence pointers rather than a wall of search output.

Prompt example:

> Map authentication across the API, web app, and mobile SDK. Trace session creation, refresh, revocation, storage, tests, and trust boundaries. Use parallel explorers where the repositories separate naturally; return one evidence-backed map and contradictions.

## Large migrations

A planner defines one transformation and verification contract. Workers own independent packages or call-site groups. Deterministic tests filter units before neutral integration.

> Migrate all packages from the old error type to the new typed error API. Preserve public error codes and serialized payloads. Pilot two packages, then widen only while integration remains clean.

## Debugging by hypothesis and falsification

Agents generate distinct causes with predicted observations. Later agents try to disprove them through traces, tests, history, or controlled experiments.

> Investigate the intermittent wake crash. Generate nonduplicate hypotheses across power state, modem driver, PCIe, firmware, network manager, and kernel timing. For each, name a falsifying experiment. Run the safest experiments and rank only evidence-supported causes.

## Test and edge-case generation

Partition by state transition, input boundary, platform, error path, serialization format, or trust boundary. Workers should produce executable tests, fuzz seeds, or reproduction scripts.

> Find meaningful missing tests in the job-recovery state machine. Focus on crash points, duplicate events, partial artifacts, cancellation, and schema upgrades. Run every proposed test and keep only valid additions.

## Candidate and performance search

Generate diverse implementations when an objective evaluator can score them. Croc may retain, mutate, or combine winning families until the score plateaus.

> Optimize the parser hot path against `bench/parser.json`. Preserve exact behavior and memory safety. Explore structurally different approaches, benchmark every candidate, and keep the smallest verified improvement.

## Review ensembles

Use narrow reviewers for correctness, security, concurrency, compatibility, resource lifecycle, performance, test sufficiency, and intent consistency. Population size grows with risk and unresolved disagreement, not raw diff size.

> Review the authentication change with independent security, compatibility, concurrency, and failure-recovery lenses. Require a concrete path and evidence for every blocker. Repair accepted objective findings and rerun the originating checks.

## UI design exploration

Create separate structural concepts for navigation, density, responsive behavior, accessibility, novice/expert balance, and error states. Compare user tasks rather than voting on visual taste.

> Explore four structurally different dashboards for supervising dozens of jobs. Preserve design tokens, optimize keyboard anomaly detection, include mobile and empty/error states, and compare task traces before selecting a base.

## GUI chaos testing

Use varied personas and action policies to seek crashes, loops, confusing feedback, duplicate submissions, focus traps, stale-session problems, destructive-action weaknesses, and accessibility defects. Navigation and anomaly verification are separated.

> In the disposable billing sandbox, explore keyboard-only, small-screen, slow-network, rapid-submit, and stale-session behavior. Never complete a real purchase. Return only reproducible unique defects with traces and evidence.

## Security sweeps

Partition by trust boundary, endpoint, input source, privilege transition, dependency, unsafe operation, or secret flow. Unsupported suspicions remain hypotheses.

## Compatibility matrices

Use one worker per meaningful combination of producer/consumer version, browser, platform, schema revision, feature flag, or deployment topology when environments can run independently.

## Backlog triage

Parallel agents can reproduce and classify issues before implementation: duplicate, obsolete, blocked, safe mechanical, architecture-dependent, or product-decision-required. The output is an executable frontier, not automatic mass editing.

## Harness self-improvement

Prompt fragments, tool descriptions, routing rules, repair policies, and compaction summaries can be generated in parallel and tested against a held-out suite. Only measured general improvements are retained.

## When not to widen

Stay narrow when the task is tightly sequential, mutable state is shared, verification is subjective or weak, every worker would read identical context, reducers are saturated, or one architecture decision would resolve the remaining uncertainty more directly.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
