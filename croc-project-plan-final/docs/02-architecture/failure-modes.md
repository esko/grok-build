# Failure Modes and Control Responses

This document defines predictable ways the system can fail and the control that should respond. The goal is not to eliminate every failure; it is to prevent silent corruption, runaway cost, incoherent integration, and false claims of completion.

## Shared bad premise

**Symptom:** many agents produce consistent but wrong work because the original decomposition or assumption was incorrect.

**Controls:** pilot waves, independent plan challenge, contradictory-evidence search, held-out evaluators, and the ability to invalidate downstream units after an intent or decision amendment.

## Duplicate population collapse

**Symptom:** additional workers repeat the same files, hypotheses, or candidate shape.

**Controls:** diversify briefs and context slices, track semantic novelty, stop widening when marginal accepted yield falls below threshold, and prefer natural partitions over repeated identical prompts.

## Integration storm

**Symptom:** conflict count, hotspot fan-in, duplicate modules, or cross-scope edits rise faster than verified progress.

**Controls:** one writer per workspace, a neutral integrator, serialized hotspot work, architecture-health telemetry, and automatic narrowing or pause when integration capacity becomes the bottleneck.

## Planner over-decomposition

**Symptom:** a planner creates excessive units, coordination overhead, or ambiguous boundaries.

**Controls:** pilot one unit, compare coordination cost with expected work, cap unit count, require explicit acceptance and verification per unit, and allow the coordinator to collapse the plan.

## Sequential-task parallelization

**Symptom:** workers block on one another, operate on stale state, or produce incompatible intermediate assumptions.

**Controls:** detect sequential dependencies in the `WorkPacket`, keep the chain serial, and parallelize only independent evidence gathering or verification around it.

## Weak evaluator

**Symptom:** many candidates are produced, but the system cannot reliably distinguish good from plausible-looking output.

**Controls:** do not widen implementation search aggressively. Improve the executable oracle, use smaller design exploration with explicit tradeoff judgment, or surface the decision to a human.

## Reviewer correlation

**Symptom:** several reviewers agree because they share the same model, context, rubric, or mistaken premise.

**Controls:** decorrelate model family, context slice, evidence view, and review lens; require concrete evidence; track support diversity rather than raw vote count.

## Repair loop oscillation

**Symptom:** repair workers alternate between fixes, reintroduce prior defects, or consume budget without reducing findings.

**Controls:** rerun the originating gate, compare finding IDs and evidence, cap attempts per gate, retain previous patches, and escalate when the accepted finding set does not shrink.

## Infrastructure failure misclassified as code failure

**Symptom:** an agent edits code in response to a cancelled CI run, provider outage, flaky environment, or exhausted disk.

**Controls:** classify deterministic infrastructure states first, retry cancelled or known-flaky checks within policy, capture environment evidence, and invoke a repair agent only when a reproducible code-related failure remains.

## Provider protocol drift

**Symptom:** tool turns, reasoning content, streaming, compaction, auth, model metadata, or usage reporting breaks after a service change.

**Controls:** recorded contract fixtures, live smoke tests, capability metadata, provider-specific error classes, feature flags, and a fallback model/profile that does not corrupt job continuity.

## Restart ambiguity

**Symptom:** the process stops after an external side effect but before the completion event is recorded.

**Controls:** idempotency keys, append-only events, startup reconciliation, side-effect receipts, and explicit `uncertain` state when the effect cannot be proven safely.

## Context loss

**Symptom:** compaction or long execution drops an exclusion, architectural decision, or verification obligation.

**Controls:** immutable intent and decision artifacts, derived briefs, artifact references, long-session fixtures, and ship-report checks that map every acceptance criterion to evidence.

## GUI chaos escapes its sandbox

**Symptom:** a navigator reaches production, sends a message, purchases an item, deletes real data, or exposes secrets.

**Controls:** disposable environment, isolated credentials, network allowlist, forbidden-action interception, seeded reset, destructive-action confirmation tests, and immediate cancellation on boundary violation.

## Runaway population cost

**Symptom:** provider spend, token use, latency, or reducer load grows without proportional accepted value.

**Controls:** hard budgets, reservations, rolling waves, evaluator-capacity accounting, marginal-yield stopping, and user steering that can narrow or stop after the current wave.

## False completion

**Symptom:** workers report success while acceptance criteria, tests, integration, or user-visible behavior remain unverified.

**Controls:** typed gate outcomes, evidence-required findings, criterion-to-evidence traceability, read-only final review for consequential work, and ship reports that state unresolved uncertainty explicitly.
