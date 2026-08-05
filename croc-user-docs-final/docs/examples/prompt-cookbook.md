# Prompt Cookbook

You usually get the best results by describing outcome, constraints, exclusions, evidence, and approval boundaries. Let the coordinator choose roles and topology.

## Small bug

> Reproduce and fix the duplicate-save bug. Preserve the existing API and add the cheapest regression test that would have caught it.

## Ambiguous bug

> Diagnose the intermittent reconnect loop. Explore distinct hypotheses and falsify them before patching. Do not change retry policy unless the evidence requires it.

## Cross-project feature

> Across `api` and `web`, add passkey login. Preserve password login, do not change mobile yet, and verify the complete browser flow. Ask me before changing the public session contract.

## Large migration

> Migrate every crate to the new error type. Pilot two representative crates, then widen only if package tests pass. Preserve serialized compatibility and stop if integration failures exceed 10%.

## Architecture decision

> Ground the current job persistence design, produce two structurally different options for resumable remote workers, challenge both with a different model family, and recommend the smallest durable boundary. Do not implement yet.

## Review ensemble

> Review this authentication change through authorization, replay, secret leakage, logging, and backward-compatibility lenses. Reviewers must be read-only and every blocking finding needs evidence.

## UI exploration

> Explore three structurally different job-dashboard designs. Optimize for keyboard-heavy monitoring of dozens of agents, preserve current design tokens, and include responsive, empty, loading, and failure states. Compare before implementing.

## GUI chaos

> In the disposable test environment, explore onboarding as an impatient novice and as a keyboard-only user. Seek dead ends, unclear state, accidental duplicate actions, focus traps, and unsafe destructive behavior. Capture reproducible traces and do not send real email.

## Performance population search

> Optimize this parser against the provided benchmark and compatibility suite. Maintain a diverse candidate pool, retain the speed/complexity Pareto frontier, and stop after three generations without a meaningful gain.

## Budget control

> Audit every package for unsafe temporary-file handling. Use at most 32 concurrent workers and $4 total. Prefer complete coverage over duplicate review.

## Human approval boundary

> Implement and verify the change, but stop before merging. Ask me only for public API breaks, security-sensitive ambiguity, or a choice between materially different user behaviors.

---

<!-- doc-navigation -->
**Continue:** [Documentation home](../../README.md) · [CLI reference](../reference/cli.md) · [Troubleshooting](../operations/troubleshooting.md)
