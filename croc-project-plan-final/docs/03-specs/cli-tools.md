# CLI and Native Tool Specification

User reference must be generated from command definitions so examples cannot drift.

```text
croc setup
croc doctor [providers|projects|jobs|resources]
croc migrate inspect [--format text|json]
croc migrate apply [--backup PATH]
croc update check|apply
croc storage report|prune ...

croc supervisor start|status|stop|attach ...
croc projects add|remove|list|show|validate|policy ...
croc job start|list|show|steer|pause|resume|detach|cancel|approve|artifacts|export|delete ...
croc job units list|show|retry|skip|priority|invalidate|integrate ...
croc job integrate <job>
croc job deliver <job> --target none|commit|pr|merge
croc evaluator list|show|calibrate|run|compare ...
croc events follow ... --format jsonl
croc auth login|logout|status ...
croc models list|test ...
```

Common job options include project, adaptive/program mode, role profile override, agent/concurrency/cost/duration limits, capabilities, forbidden capabilities, sandbox, delivery, approval level, idempotency key, and output format.

Coordinator-native tools mirror the durable domain: project inspection/policy, job lifecycle/steering/approval/artifacts/units/delivery, workflow primitives, read-only repository access, planning, and user decisions. Mutating tools return event sequence and state.
