# Core C1 — Verified Single-Project Delivery

## Goal

Prove Croc's smallest complete value loop without waiting for provider expansion or population features.

## Deliverables

- project registry entry and explicit working directory;
- immutable intent artifact and resolved WorkPacket;
- append-only job identity, events, materialized state, and artifact store;
- one isolated writer worktree;
- deterministic test or evaluator gate;
- typed finding and approval representation;
- commit delivery with Croc metadata;
- inspectable ship report and cleanup;
- clean-room first-job fixture.

## Exit criteria

A new user can run the documented fixture using an already-supported provider, interrupt the process after durable acceptance, resume it, inspect evidence, and deliver exactly one verified commit without direct writes to the user's checkout.
