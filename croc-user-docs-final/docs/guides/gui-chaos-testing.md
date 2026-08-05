# GUI Chaos and Exploratory Testing

GUI chaos testing asks computer-use agents to explore a running application, seek surprising states, and report reproducible defects or UX gaps.

## Configure the sandbox

A project can declare launch, seed, reset, and base URL commands. Use disposable accounts and test data. Never point chaos workers at production.

```toml
[project.ui]
launch = "just dev"
base_url = "http://127.0.0.1:3000"
seed = "just seed-e2e"
reset = "just reset-e2e"
```

## Request examples

> Explore onboarding as an impatient new user. Look for dead ends, unclear feedback, double-submit problems, focus traps, and destructive actions without adequate confirmation.

> Run keyboard-only and small-viewport chaos exploration over billing settings. Do not complete real purchases. Capture every unique failure with a minimal trace.

## How it works

Navigators use varied personas and action policies. An independent verifier judges whether an observed behavior is a product defect, UX gap, or agent mistake. State abstraction prevents endless repetition of equivalent screens. The system captures screenshots/video, DOM or accessibility snapshots, network and console logs, and exact actions.

## Results

A defect includes starting state, persona, action sequence, expected invariant, observed outcome, reproduction confidence, severity, and evidence. State coverage and code coverage are reported separately from unique defect yield.

## Safety flags

```console
croc job start --capability gui-chaos --sandbox ui-test   --forbid "purchase,delete-account,send-email" "..."
```
## Environment requirements

Parallel chaos workers require isolated browsers, ports, app instances, accounts, artifact paths, reset verification, and action budgets. Resource failure is not a code defect. See [Resource scheduling](../operations/resource-scheduling.md).

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
