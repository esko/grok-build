# Evaluator Specification

`EvaluatorDefinition` contains ID/version, kind, input artifact types, runner, resources, timeout/retry, deterministic flag, output schema, trust, calibration cases, and retention.

`EvaluatorResult` contains evaluator reference, candidate digest, validity, metrics, evidence, environment fingerprint, raw samples, duration, and evaluator-failure class. Execution failure cannot be serialized as candidate failure.

Commands:

```text
croc evaluator list
croc evaluator show <id>
croc evaluator calibrate <id> [--project ID]
croc evaluator run <id> --candidate PATH
croc evaluator compare <id> <artifact>...
```

A selection record fixes the protocol before results, lists eligible and invalid candidates, tie behavior, stopping rule, and final choice.
