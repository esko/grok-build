# Experiment: Parallel UI Design Exploration

## Motivation

UI work contains several parallelizable dimensions: information architecture, visual hierarchy, interaction flow, responsive behavior, accessibility, empty/error states, and persona-specific needs. Independent branches can explore these without mutating the same artifact.

## Shape

1. Create one product brief with user tasks, constraints, brand boundaries, target devices, accessibility requirements, and measurable success criteria.
2. Spawn independent concept workers with deliberately different design theses rather than minor stylistic variation.
3. Give each worker its own branch or prototype directory.
4. Run task-based evaluators and persona reviewers against every candidate.
5. Select a coherent base and manually synthesize only compatible strengths.
6. Verify the synthesized version again.

## Variation axes

- navigation model;
- density and progressive disclosure;
- keyboard-first versus pointer-first flow;
- mobile-first versus desktop-first layout;
- novice versus expert persona;
- low-vision and screen-reader behavior;
- latency/offline/error states;
- internationalization and long text.

## Evidence

Each candidate returns screenshots, a short rationale, rejected alternatives, task traces, accessibility results, and known tradeoffs. The judge scores concrete criteria rather than aesthetics alone.

## Risks

Many candidates can converge on superficial trends. Force structural diversity, hide other candidates during generation, and include current-product constraints. Do not graft incompatible interaction models into one incoherent UI.
