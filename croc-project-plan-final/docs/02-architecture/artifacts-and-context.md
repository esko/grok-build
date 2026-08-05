# Artifacts and Context Management

## Principle

Agents exchange typed artifacts and references, not full transcripts.

## Core artifacts

- `Intent`: objective, acceptance criteria, constraints, exclusions, decisions.
- `WorkPacket`: grounded task contract and execution hints.
- `Inventory`: repository/subsystem map with evidence pointers.
- `DesignDecision`: selected boundary and rejected alternatives.
- `UnitBrief`: one independently owned work item.
- `FindingSet`: normalized gate output.
- `ExperimentResult`: method, metrics, evidence, and verdict.
- `ShipReport`: user-facing completion summary.

## Storage

Large outputs live under the job artifact directory. Agent results include a digest, schema version, compact summary, and artifact references. Logs, screenshots, videos, traces, and full test output are files, not prompt payloads.

## Context assembly

Role-specific context should be minimal:

- explorer: intent, target scope, repository access, output schema;
- planner: intent, inventory, architecture constraints, decision history;
- worker: unit brief, required interfaces, examples, verification command;
- reviewer: intent, diff/artifact, relevant design decisions, rubric;
- coordinator: summaries, contradictions, decisions, budgets, and user state.

## Field guide

A bounded project-local field guide may capture surprising reusable facts discovered by agents. It must have a strict line or token budget, source pointers, freshness metadata, and pruning. It is not a transcript archive or free-form memory dump.
