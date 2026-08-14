# Population Experimenter Journey — Tuning a Population Search

**Role:** population-experimenter

**Prerequisites:** the [New User Journey](new-user.md) completed (register, start, inspect, ship report), a benchmark or full compatibility suite that can score candidates cheaply and reliably, an evaluator script that exits non-zero for invalid candidates, and budget authority for a bounded search run. Population work is an experimental capability behind its gate (see [ADR-0010](../../croc-project-plan-final/docs/06-adrs/ADR-0010-scale-populations-by-marginal-verified-yield.md) and [ADR-0018](../../croc-project-plan-final/docs/06-adrs/ADR-0018-schedule-real-resources-not-agent-counts.md)) — do not begin it to unblock core delivery.

**Outcome:** one bounded population search produces a scored candidate frontier with a documented accept, widen, or stop decision, and the accepted candidate's verification evidence and gate outcome live in the job artifacts.

## Steps

1. **Know the policy.** Read [Elastic populations](../../croc-user-docs-final/docs/concepts/elastic-populations.md) and the [Population policy spec](../../croc-project-plan-final/docs/03-specs/population-policy.md): populations scale by *marginal verified yield*, and widening is calibrated, never automatic.
2. **Author the evaluator first.** Follow [Authoring a trustworthy evaluator](../../croc-user-docs-final/docs/guides/evaluator-authoring.md). Separate validity from optimization — a fast incorrect candidate is invalid, not second best — declare the runner and resources, and make the evaluator deterministic:
   ```toml
   [evaluators.kernel-speed]
   version = "1.0.0"
   kind = "multi-objective"

   [[evaluators.kernel-speed.constraints]]
   metric = "correct_cases"
   op = "eq"
   value = 1000

   [[evaluators.kernel-speed.objectives]]
   metric = "median_us"
   direction = "minimize"
   minimum_improvement = 0.02
   ```
   Evaluators are versioned, first-class artifacts (see [ADR-0017](../../croc-project-plan-final/docs/06-adrs/ADR-0017-make-evaluators-first-class-versioned-artifacts.md)).
3. **Check good targets.** Confirm the problem fits: algorithm/data-structure choices, kernels, SQL, parsers, scheduling policies, prompts — anything where many candidates can be generated independently and scored cheaply (see [Performance and population search](../../croc-user-docs-final/docs/guides/population-search.md) for the full list and anti-patterns).
4. **Draft a bounded search request.** Follow the request pattern in [Performance and population search](../../croc-user-docs-final/docs/guides/population-search.md) — name the evaluator, demand diversity, keep the Pareto frontier, and stop after N generations without meaningful improvement. The stopping rule is part of the request, so the search is bounded and observable.
5. **Run the search.** Start the job with the request; monitor candidates and the frontier as the search progresses. Watch marginal verified yield — each generation must add verified value or the search stops (ADR-0010).
6. **Inspect the gate outcome.** When the search finishes, the job holds the typed findings and the per-gate result — outcome, findings, evaluator version, and evaluation time (see [Findings and gates spec](../../croc-project-plan-final/docs/03-specs/findings-and-gates.md) and [Quality gates](../../croc-user-docs-final/docs/concepts/quality-gates.md)). Read them from the job artifacts with `croc job artifacts <job>`.
7. **Decide and record.** Accept the best candidate (attach its verification evidence), widen with a newly calibrated evaluator, or stop and keep the frontier. Record the decision and its rationale in the job's findings so the outcome is reviewable.

**Operational result:** a Pareto-filtered frontier exists in the job artifacts, the gate result records a pass or a documented decision, and the accepted candidate (or the stop decision) is attached to verification evidence — the search is reproducible from its request and evaluator version.

## Next Steps

- Package your evaluator as a reusable extension or gate: see the [Extension Author Journey](extension-author.md).
- Ship accepted candidates through a program: see the [Program Operator Journey](program-operator.md).
- If candidates are UI designs, review them in the gallery instead: see the [UI/QA Journey](ui-qa.md).

## Related Reference

- [Performance and population search](../../croc-user-docs-final/docs/guides/population-search.md)
- [Population use cases](../../croc-user-docs-final/docs/guides/population-use-cases.md)
- [Authoring a trustworthy evaluator](../../croc-user-docs-final/docs/guides/evaluator-authoring.md)
- [Elastic populations (concept)](../../croc-user-docs-final/docs/concepts/elastic-populations.md)
- [Resource scheduling](../../croc-user-docs-final/docs/operations/resource-scheduling.md)
- [ADR-0010 — scale by marginal verified yield](../../croc-project-plan-final/docs/06-adrs/ADR-0010-scale-populations-by-marginal-verified-yield.md)
- [Population policy spec](../../croc-project-plan-final/docs/03-specs/population-policy.md)
- [Findings and gates spec](../../croc-project-plan-final/docs/03-specs/findings-and-gates.md)
