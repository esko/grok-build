# Program Unit Specification

A `UnitRecord` stores ID, program/project, work-packet reference, dependencies, priority, criticality, state, lease, attempts, candidate, verification, and integration state.

```text
croc job units list <job> [--state STATE] [--project ID]
croc job units show <job> <unit>
croc job units retry <job> <unit> [--profile PROFILE]
croc job units skip <job> <unit> --reason TEXT
croc job units priority <job> <unit> <value>
croc job units invalidate <job> <unit> [--downstream]
croc job units integrate <job> <unit>...
```

Mutations append events and preserve prior attempts. Skipping or invalidating a required unit may block completion until the deliverable is amended.
