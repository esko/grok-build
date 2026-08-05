# Product Release Tiers

## Core preview

Required capabilities:

- C1 verified single-project journey;
- durable local state and restart inspection;
- isolated writer and deterministic gate;
- commit delivery;
- one supported provider configuration;
- generated command/config references for included commands;
- clean-room tutorial.

The preview is not blocked by complete Codex, DeepSeek, multi-project, population, UI, or detached-supervisor work.

## First stable release

Adds:

- C2 and C3 core behavior;
- multi-project targeting;
- foreground and detached ownership;
- PR/CI delivery and policy-aware approvals;
- headless JSON/JSONL and resumable event stream;
- selected native Codex and DeepSeek profiles;
- project provider/tool/data policy;
- migrations, installer, updater, storage lifecycle, completions, and compatibility CI.

## Experimental feature set

These ship behind explicit opt-in and hard budgets:

- elastic populations and population search;
- UI exploration and artifact gallery;
- GUI chaos testing;
- architecture-health automation;
- external coding-CLI adapters;
- optional external optimization APIs.

Each experimental feature must define calibration, telemetry, a disable path, schema maturity, and evidence required for promotion. Lack of verified value is a reason to remove it.
