# Implementation-Ready Core Slice

The full backlog is a capability map. The issues below are the executable sequence for the first Croc vertical slice. Their identifiers and scope match the canonical backlog; each may still be split into smaller PRs.

## CROC-001 — Inventory upstream capabilities

**Depends on:** none  
**Target seams:** workspace root, existing CI, `xai-grok-agent`, `xai-workflow`, hashline crates  
**Non-goals:** provider transplant or new runtime behavior  
**Fixture:** direct-small and built-in-orchestrator-medium  
**Evidence:** tracked upstream SHA, source-linked gap inventory, tool/workflow manifest  
**Rollback:** documentation and fixtures only

## CROC-002 — Create the evaluation fixture repository

**Depends on:** CROC-001  
**Target seams:** dedicated fixtures and held-out checks  
**Required fixtures for C1:** one small code change, interruption/replay, protected checkout, deterministic pass/fail  
**Non-goals:** full population, GUI, and multi-repository suite  
**Evidence:** repeatable offline execution and held-out result  
**Rollback:** fixture-only

## CROC-003 — Define the telemetry envelope

**Depends on:** CROC-001–CROC-002  
**Target seams:** event fields, artifact pointers, outcome/economics metrics  
**Evidence:** one fixture emits stable machine-readable outcome, latency, token/cost, tool failure, retry, and delivery records  
**Non-goals:** production dashboard

## CROC-005 — Baseline hashline and role toolsets

**Depends on:** CROC-001–CROC-003  
**Target seams:** upstream hashline and toolset presets  
**Evidence:** standard-versus-hashline measurements; coordinator/explorer/implementer/reviewer allow-deny tests  
**Non-goals:** Morph Fast Apply or a new editing runtime

## CROC-020 — Implement the project registry

**Depends on:** CROC-001, CROC-003  
**Target seams:** new Croc project-registry module and canonical path resolution  
**Schema:** project ID, path, default branch, risk, commands, initial policy fields  
**Fixture:** repository path containing spaces plus an unregistered neighboring repository  
**Evidence:** every spawn records project ID and canonical cwd; path escapes fail closed  
**Feature flag:** `croc.jobs_core`

## CROC-021 — Implement event-sourced job store

**Depends on:** CROC-003  
**Target seams:** new local job module; no database dependency  
**Schema:** job ID, monotonic sequence, event version, idempotency key, owner epoch  
**Evidence:** replay equivalence, torn-write fixture, duplicate-request fixture  
**Migration:** schema version 1 with explicit forward reader

## CROC-022 — Add job lifecycle commands and tools

**Depends on:** CROC-020–CROC-021  
**Target seams:** `croc job start|show|pause|resume|cancel|artifacts` and coordinator tools  
**Artifacts:** intent, WorkPacket, diff, test evidence, finding, approval, ship report  
**Evidence:** durable acceptance precedes asynchronous success; commands read the same materialized state  
**Non-goals:** detached supervisor and multi-project programs

## CROC-024 — Implement the ship report

**Depends on:** CROC-022  
**Target seams:** artifact renderer and final coordinator response  
**Evidence:** outcome, behavior change, verification, risk, findings, unresolved items, delivery pointer  
**Non-goals:** raw transcript dump

## CROC-030 — Implement WorkPacket and intent artifacts

**Depends on:** CROC-020–CROC-022  
**Target seams:** coordinator grounding output and workflow arguments  
**Fixture:** explicit exclusion that a worker is tempted to reverse  
**Evidence:** objective, criteria, constraints, exclusions, decisions, risk, verification and budgets survive every handoff  
**Non-goals:** generic prompt-only complexity classifier

## CROC-031 — Add workflow project/cwd targeting

**Depends on:** CROC-020, CROC-030  
**Target seams:** workflow `AgentOpts`/spawn boundary and existing worktree support  
**Evidence:** one isolated writer; no writes in the user's checkout; cleanup after success/cancel  
**Rollback:** upstream direct mode is unchanged

## CROC-034 — Implement typed findings and gate outcomes

**Depends on:** CROC-022, CROC-031  
**Target seams:** deterministic command/evaluator gate and finding schema  
**Fixture:** pass, deterministic code failure, transient infrastructure failure  
**Evidence:** `auto-fix`, `ask-user`, and `no-op`; infrastructure failure does not trigger code repair

## CROC-060 — Implement the Git delivery state machine through commit

**Depends on:** CROC-024, CROC-034  
**Target seams:** delivery module, approval policy, Git receipts  
**Non-goals:** PR, CI, merge, and force-push  
**Evidence:** commit includes Croc job/unit/intent/evidence metadata; rerun is idempotent; user checkout remains unchanged

## CROC-073 — Generate reference documentation from source

**Depends on:** the command/config/event definitions included in C1  
**Target seams:** build-time docs generator  
**Evidence:** tutorial commands and schemas are rejected by CI when they drift from runtime definitions

## CROC-074 — Build the complete first-job fixture

**Depends on:** CROC-060, CROC-073  
**Evidence:** a clean environment follows the future user journey to a verified commit, interrupts and resumes the job, and observes the documented artifacts  
**Release gate:** required for core preview
