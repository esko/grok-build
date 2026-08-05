# Workspaces, Ownership, and Integration

## Ownership rule

Every mutable file belongs to one active writer at a time. A worker receives an isolated worktree, branch, or generated-artifact directory. Parallel read-only workers may share the base repository.

## Unit leases

Program units hold a lease containing job ID, unit ID, workspace, base revision, allowed scope, and expiration. Completion is idempotent and records the resulting commit or artifact hash.

## Avoiding split-brain design

A planner may delegate implementation leaves but must not delegate the same unresolved design decision into multiple subtrees. Alternative designs are explored before ownership is assigned. Once a decision is accepted, dependent work references a stable decision artifact.

The first version should use ADR/work-packet references and tests rather than inventing compile-checked design references. Add stronger enforcement only after observing actual contradictory implementation.

## Conflict handling

Workers do not resolve collisions they did not create. A neutral integration worker receives both changes, intent artifacts, and verification commands. It may merge, ask for replanning, or reject a unit.

## Hotspot control

Track:

- writers touching each file;
- conflict count per file;
- file growth and change velocity;
- repeated reverts;
- package/crate proliferation;
- cross-unit dependencies discovered late.

When thresholds trigger, stop assigning new writes to the hotspot and ask an architecture/refactor worker to reduce the collision surface.

## Controlled cross-scope change

A worker may propose a focused change outside its assigned scope when the local task cannot be completed coherently otherwise. It must emit a `scope_exception` artifact with rationale, affected units, compatibility impact, and verification. The coordinator decides whether to serialize that change before dependent work continues.
