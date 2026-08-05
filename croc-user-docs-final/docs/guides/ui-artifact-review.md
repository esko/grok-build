# Reviewing UI Candidates

```console
croc job show <job> --candidates
croc job artifacts <job> --open
```

The localhost gallery shows each viable candidate across desktop, tablet, and mobile viewports. Model identity is hidden by default.

Compare task completion traces, screenshots/recordings, responsive states, accessibility evidence, console/network errors, known deviations, implementation diff, and verification. A visually attractive screenshot is not sufficient if the flow or accessibility fails.

Click or select to create annotations tied to candidate, route, viewport, and step. You can select one base, reject all, request new directions, submit pairwise preferences, or name traits from several candidates. Croc synthesizes them into one coherent result rather than merging branches mechanically, then reruns the same checks.

Related: [UI exploration](ui-exploration.md), [GUI chaos](gui-chaos-testing.md), and [Artifacts](../reference/artifacts.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
