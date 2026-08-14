# Extension Author Journey — Building Extensions

**Role:** extension-author

**Prerequisites:** the [New User Journey](new-user.md) completed (register, start, inspect, ship report), knowledge of the project policy for the repository you will extend, and the content you want to package (an agent definition, skill, evaluator, or gate). Extensions cannot grant themselves providers, tools, network, secrets, or writable paths beyond project policy — that boundary is enforced before routing (see [ADR-0020](../../croc-project-plan-final/docs/06-adrs/ADR-0020-enforce-project-provider-and-tool-policy-before-routing.md)).

**Outcome:** one extension — an `.croc` agent, skill/command, or versioned evaluator or gate — passes project-policy validation, is exercised inside a real job, and its gate outcome is recorded in that job's artifacts.

## Steps

1. **Read the supported surfaces.** See [Extending Croc](../../croc-user-docs-final/docs/guides/extensions.md): `.croc/agents/*.md`, skills and slash commands, coordinator-selected prompt fragments, model profiles/endpoints, evaluator definitions, gates, public/internal toolset presets, observer hooks, and optional subprocess adapters. Keep pstack-style material as small fragments — grounding, architecture challenge, adversarial review, evidence review, synthesis — not mandatory workflow families. Existing upstream agents and skills remain supported when their schemas and tools are compatible; `croc migrate inspect` reports differences.
2. **Author the extension.** For an evaluator, follow [Authoring a trustworthy evaluator](../../croc-user-docs-final/docs/guides/evaluator-authoring.md) — separate validity from optimization, declare the runner and resources, and version it:
   ```toml
   [evaluators.bundle-size]
   version = "1.0.0"
   kind = "scalar"
   command = "./scripts/measure-bundle {candidate}"
   metric = "bytes"
   direction = "minimize"
   ```
   For agents and skills, follow the schema-validated `.croc/agents/*.md` format and the [Project registry reference](../../croc-user-docs-final/docs/reference/project-registry.md). Evaluators are versioned, first-class artifacts (see [ADR-0017](../../croc-project-plan-final/docs/06-adrs/ADR-0017-make-evaluators-first-class-versioned-artifacts.md) and the [Evaluators spec](../../croc-project-plan-final/docs/03-specs/evaluators.md)).
3. **Validate against policy.** Confirm the extension is accepted by project policy before any job uses it — the registry validation reports effective repository defaults and policy (see the [Project policy spec](../../croc-project-plan-final/docs/03-specs/project-policy.md) and the [configuration reference](../generated/config-reference.md)):
   ```sh
   croc projects validate --all
   ```
4. **Exercise it in a real job.** Start a job that uses the extension (an evaluator in the request, or the agent in the coordinator's toolset). Verify the extension was actually invoked — the job artifacts and the run's evidence show it.
5. **Calibrate before widening.** If the extension is an evaluator or gate, establish its reliability on a known corpus before letting it widen a population or gate deliveries; automatic widening happens only after calibration (see [Population policy spec](../../croc-project-plan-final/docs/03-specs/population-policy.md) and the [Population Experimenter Journey](population-experimenter.md)).
6. **Read the gate outcome.** If your extension is a gate, confirm the job recorded the gate result — gate name, outcome, findings, evaluator version, evaluation time — in its artifacts (see the [Findings and gates spec](../../croc-project-plan-final/docs/03-specs/findings-and-gates.md) and the [Security Journey](security.md)).

**Operational result:** the extension passed `croc projects validate`, was invoked in a completed job whose ship report and (where applicable) gate result reference it — or, if it did not calibrate, you have explicit calibration evidence that it must not widen yet. Either way the extension's behavior is evidence-backed, not assumed.

## Next Steps

- Turn a calibrated evaluator into a population search: see the [Population Experimenter Journey](population-experimenter.md).
- Port extensions across an upstream migration and confirm compatibility: see the [Upstream Migrant Journey](upstream-migrant.md).
- Keep extensions working headlessly: see the [Automation Journey](automation.md).

## Related Reference

- [Extending Croc](../../croc-user-docs-final/docs/guides/extensions.md)
- [Authoring a trustworthy evaluator](../../croc-user-docs-final/docs/guides/evaluator-authoring.md)
- [Project registry reference](../../croc-user-docs-final/docs/reference/project-registry.md)
- [Provider capabilities](../../croc-user-docs-final/docs/reference/provider-capabilities.md)
- [Differences from upstream](../../croc-user-docs-final/docs/differences-from-upstream.md)
- [Evaluators spec](../../croc-project-plan-final/docs/03-specs/evaluators.md)
- [Project policy spec](../../croc-project-plan-final/docs/03-specs/project-policy.md)
- [Config reference](../generated/config-reference.md)
- [ADR-0017 — evaluators as versioned artifacts](../../croc-project-plan-final/docs/06-adrs/ADR-0017-make-evaluators-first-class-versioned-artifacts.md)
