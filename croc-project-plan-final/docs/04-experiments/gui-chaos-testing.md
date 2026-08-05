# Experiment: GUI Chaos and Exploratory Testing

## Goal

Use populations of computer-use agents to discover defects and UX gaps by interacting with a running application under varied personas, goals, and action policies.

## Why random clicking is not enough

Pure randomness reaches shallow states and produces irreproducible noise. Effective chaos exploration combines stochastic action with state abstraction, testing intents, invariant checks, and novelty search.

## Architecture

- **Navigator:** chooses actions and seeks new or suspicious states.
- **Observer/verifier:** independently judges whether behavior is anomalous, preventing the navigator from dismissing product defects as its own execution failure.
- **State index:** hashes functional UI state to avoid repeatedly exploring equivalent screens.
- **Invariant monitor:** checks crashes, console errors, data loss, focus traps, inaccessible controls, destructive actions, navigation loops, and inconsistent feedback.
- **Reducer:** deduplicates traces by state/action/outcome and causal signature.

## Population personas

- impatient novice;
- keyboard-only expert;
- screen-reader/low-vision proxy;
- intermittent network user;
- repeated back/forward navigator;
- double-click or rapid-submit user;
- destructive-action boundary tester;
- stale-session user;
- very small or very large viewport;
- malformed or extreme input user.

## Metrics

Track state coverage, action-transition coverage, invariant violations, reproducible defects, severity, unique failure signatures, and human-confirmed UX gaps. Code coverage alone is insufficient and may correlate weakly with failure discovery.

## Safety

Use disposable accounts and seeded data. Block production endpoints. Define forbidden actions and reset the environment between trajectories. Capture screenshots/video, DOM/accessibility snapshots, console/network logs, and exact actions.

## Deliverable

A typed defect includes starting state, persona/policy, action sequence, expected invariant, observed result, reproduction confidence, evidence artifacts, and suggested severity.
