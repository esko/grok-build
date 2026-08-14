# UI/QA Journey — Exploring and Reviewing UI Candidates

**Role:** ui-qa

**Prerequisites:** the [New User Journey](new-user.md) completed (register, start, inspect, ship report), a product brief with primary user tasks and success criteria, and a repository containing the UI to explore. UI exploration is an optional capability behind its gate (see [ADR-0013](../../croc-project-plan-final/docs/06-adrs/ADR-0013-add-ui-exploration-and-gui-chaos-as-optional-capabilities.md)) and is not required for core delivery.

**Outcome:** several structurally different UI candidates are generated from one brief, compared in the localhost gallery across viewports, annotated with your decisions, and one base candidate is selected (or new directions requested) with the same checks rerun on the result.

## Steps

1. **Write a strong brief.** Follow the checklist in [Parallel UI design exploration](../../croc-user-docs-final/docs/guides/ui-exploration.md): primary user tasks, target devices and input methods, brand and design-system constraints, information that must stay visible, accessibility requirements, and loading/empty/error/offline behavior, plus success criteria. Example framing from the guide: "Redesign the job dashboard for monitoring dozens of agents. Explore three structurally different information architectures. Optimize for keyboard use and fast anomaly detection… Do not implement the final version until the alternatives are compared."
2. **Start the exploration job.** Use the brief as the job intent. Croc assigns different theses per candidate (dense operations console, progressive-disclosure timeline, project-centric board, novice-first summary, accessibility-first keyboard flow) so the alternatives are genuinely structural, not cosmetic.
3. **List the candidates.** When candidates are ready:
   ```sh
   croc job show <job> --candidates
   ```
4. **Open the gallery.** The localhost gallery shows each viable candidate across desktop, tablet, and mobile viewports, with model identity hidden by default:
   ```sh
   croc job artifacts <job> --open
   ```
   See [Reviewing UI candidates](../../croc-user-docs-final/docs/guides/ui-artifact-review.md) and the [UI gallery spec](../../croc-project-plan-final/docs/03-specs/ui-gallery.md) (ADR-0021).
5. **Compare evidence, not screenshots.** Check task-completion traces, screenshots/recordings, responsive states, accessibility evidence, console/network errors, known deviations, the implementation diff, and verification. A visually attractive screenshot is not sufficient if the flow or accessibility fails.
6. **Annotate and decide.** Add annotations tied to candidate, route, viewport, and step. Submit pairwise preferences, reject all, request new directions, or name traits from several candidates and select one base. Croc synthesizes the decision into one coherent result rather than merging branches mechanically.
7. **Rerun the same checks.** The synthesized result goes through the identical verification — plus optional [GUI chaos testing](../../croc-user-docs-final/docs/guides/gui-chaos-testing.md) for state-hash and reproduction artifacts.

**Operational result:** the job's artifacts contain an annotated decision record naming the selected base candidate (or an evidence-backed rejection with new directions), and the rerun verification evidence for that result — a reviewable UI decision, not a preference.

## Next Steps

- Put accepted UI work through delivery: see the [Program Operator Journey](program-operator.md).
- Review the UI's trust boundaries and secret handling: see the [Security Journey](security.md).
- Automate the rerun checks in CI: see the [Automation Journey](automation.md).

## Related Reference

- [Parallel UI design exploration](../../croc-user-docs-final/docs/guides/ui-exploration.md)
- [Reviewing UI candidates](../../croc-user-docs-final/docs/guides/ui-artifact-review.md)
- [GUI chaos testing](../../croc-user-docs-final/docs/guides/gui-chaos-testing.md)
- [UI gallery spec](../../croc-project-plan-final/docs/03-specs/ui-gallery.md)
- [ADR-0013 — UI exploration as optional capability](../../croc-project-plan-final/docs/06-adrs/ADR-0013-add-ui-exploration-and-gui-chaos-as-optional-capabilities.md)
- [ADR-0021 — local UI artifact gallery](../../croc-project-plan-final/docs/06-adrs/ADR-0021-add-a-local-ui-artifact-gallery.md)
- [Artifacts reference](../../croc-user-docs-final/docs/reference/artifacts.md)
