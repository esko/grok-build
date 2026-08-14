# Security Journey — Evidence-Required Security Review

**Role:** security

**Prerequisites:** the [New User Journey](new-user.md) completed (register, start, inspect, ship report), a registered project whose risk policy and permissions you can configure, a reproduction environment for any claimed exploit, and a clean separation between reviewers and repair writers (see [ADR-0011](../../croc-project-plan-final/docs/06-adrs/ADR-0011-separate-reviewers-from-repair-writers.md)). Reviewers do not modify code during review.

**Outcome:** one change is reviewed through narrow, evidence-required lenses per trust boundary, objective findings are triaged, blockers are repaired by a separate worker, the security gate reruns, and ambiguous high-risk findings are escalated to a human — with the gate outcome recorded in the job.

## Steps

1. **Partition by trust boundary.** Read [Security review](../../croc-user-docs-final/docs/guides/security-review.md) and enumerate the boundaries your change touches: inputs, authentication, authorization, secret handling, file formats, network endpoints, privilege transitions, unsafe code, dependency boundaries, concurrency.
2. **Configure policy before routing.** Ensure project policy enforces provider, project, and tool limits before any job routes to a provider (see [ADR-0020](../../croc-project-plan-final/docs/06-adrs/ADR-0020-enforce-project-provider-and-tool-policy-before-routing.md), the [Project policy spec](../../croc-project-plan-final/docs/03-specs/project-policy.md), and [Team and permissions](../../croc-user-docs-final/docs/operations/team-and-permissions.md)). Extensions cannot grant themselves providers, tools, network, secrets, or writable paths beyond this policy.
3. **Request lens-based review.** Use the request pattern from [Security review](../../croc-user-docs-final/docs/guides/security-review.md) — one lens per request, blocking findings require a concrete path or reproduction attempt, and no code is modified during review:
   > Review the token-issuance change. Use separate lenses for authorization bypass, secret leakage, replay, logging, and backward compatibility. Every blocking finding needs a concrete path or reproduction attempt. Do not modify code during review.
4. **Triage the findings.** Sort findings by severity (info|low|medium|high|critical) and outcome (auto-fix, ask-user, no-op), accept only objective findings with evidence, and reject or defer unsubstantiated ones. Unknown or unclassified consequential findings fail toward human review, never silent acceptance. The typed finding vocabulary and gate outcomes are defined in the [Findings and gates spec](../../croc-project-plan-final/docs/03-specs/findings-and-gates.md) and the [FINDING.md template](../../croc-project-plan-final/templates/FINDING.md).
5. **Repair with a separate worker.** Accepted objective findings go to a repair worker with a bounded repair scope; the original security gate then reruns against the repaired code (see [Review and repair](../../croc-user-docs-final/docs/guides/review-and-repair.md) and ADR-0011). High-risk ambiguous findings surface to you after the bounded repair policy is exhausted — they are not auto-resolved.
6. **Read the gate outcome.** Confirm the job recorded the gate result — gate name, outcome, findings, evaluator version, evaluation time — in its artifacts (same `croc job artifacts <job>` surface as the new-user journey). Infrastructure failures (cancelled CI, flaky infrastructure, provider outage, environment exhaustion) are classified separately from code defects and never trigger code repair (CROC-037 classification in the [Findings and gates spec](../../croc-project-plan-final/docs/03-specs/findings-and-gates.md)).

**Operational result:** the job's artifacts contain a gate result recording pass, or a fail with blocking findings plus either a verified fix or a human-assigned owner for each deferred item — a reviewable security decision, not a chat thread.

## Next Steps

- Enforce the same gate headlessly in CI: see the [Automation Journey](automation.md).
- Audit provider exposure and retention before migrating: see the [Upstream Migrant Journey](upstream-migrant.md) and [Privacy and retention](../../croc-user-docs-final/docs/operations/privacy-and-retention.md).
- Review UI candidates' trust boundaries: see the [UI/QA Journey](ui-qa.md).

## Related Reference

- [Security review](../../croc-user-docs-final/docs/guides/security-review.md)
- [Review and repair](../../croc-user-docs-final/docs/guides/review-and-repair.md)
- [Security and privacy reference](../../croc-user-docs-final/docs/reference/security-and-privacy.md)
- [Team and permissions](../../croc-user-docs-final/docs/operations/team-and-permissions.md)
- [Privacy and retention](../../croc-user-docs-final/docs/operations/privacy-and-retention.md)
- [Provider capabilities](../../croc-user-docs-final/docs/reference/provider-capabilities.md)
- [ADR-0011 — separate reviewers from repair writers](../../croc-project-plan-final/docs/06-adrs/ADR-0011-separate-reviewers-from-repair-writers.md)
- [ADR-0020 — enforce policy before routing](../../croc-project-plan-final/docs/06-adrs/ADR-0020-enforce-project-provider-and-tool-policy-before-routing.md)
- [Findings and gates spec](../../croc-project-plan-final/docs/03-specs/findings-and-gates.md)
- [Project policy spec](../../croc-project-plan-final/docs/03-specs/project-policy.md)
