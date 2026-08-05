# Findings and Gate Outcomes

## Finding

```rust
enum FindingAction { AutoFix, AskUser, NoOp }
enum Severity { Info, Low, Medium, High, Critical }

struct Finding {
    id: String,
    severity: Severity,
    action: FindingAction,
    category: String,
    description: String,
    evidence: Vec<ArtifactRef>,
    project: Option<ProjectId>,
    file: Option<PathBuf>,
    line: Option<u32>,
    violated_criterion: Option<String>,
    repair_scope: Option<Scope>,
}
```

## Outcome

```rust
enum GateOutcome {
    Passed,
    Retry { findings: Vec<Finding> },
    AwaitingUser { findings: Vec<Finding> },
    Failed { reason: String },
}
```

## Normalization

Deterministic failures become findings with command and output artifact evidence. Model reviewers must return the schema directly. Invalid schemas fail the gate and may receive one format-repair attempt without changing substantive findings.

## Deduplication

Findings are deduplicated by violated invariant, location, evidence, and causal path—not merely similar wording. Independent agreement is recorded as support count and model/context diversity.
