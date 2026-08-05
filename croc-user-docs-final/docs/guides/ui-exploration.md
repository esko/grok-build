# Parallel UI Design Exploration

UI exploration creates several structurally different candidates in isolated branches or prototype directories and evaluates them against one product brief.

## Provide a strong brief

Include:

- primary user tasks;
- target devices and input methods;
- brand and design-system constraints;
- information that must remain visible;
- accessibility requirements;
- loading, empty, error, and offline behavior;
- success criteria.

Example:

> Redesign the job dashboard for monitoring dozens of agents. Explore three structurally different information architectures. Optimize for keyboard use and fast anomaly detection, preserve the existing design tokens, and include mobile and empty/error states. Do not implement the final version until the alternatives are compared.

## Candidate variation

Croc can assign different theses: dense operations console, progressive-disclosure timeline, project-centric board, novice-first summary, or accessibility-first keyboard flow.

## Outputs

Each candidate should include screenshots, interaction notes, rationale, rejected alternatives, task traces, accessibility checks, and known tradeoffs. A judge compares candidates criterion by criterion. Compatible strengths may be synthesized into one coherent base; incompatible interaction models are not mechanically grafted.

## Useful commands

```console
croc job start --capability ui-explore --project web "..."
croc job artifacts <job> --type screenshot
croc job show <job> --candidates
```
## Reviewing candidates

Compare responsive states, task traces, accessibility evidence, and annotations in the local gallery. Synthesis is rerun through the same checks. See [UI artifact review](ui-artifact-review.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
