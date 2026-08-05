# WorkPacket Specification

## Purpose

`WorkPacket` is the stable contract between the coordinator and execution runtime. It is created after lightweight grounding and updated only through versioned amendments.

## Schema

```json
{
  "schema_version": 1,
  "job_id": "01J...",
  "objective": "Observable outcome",
  "acceptance_criteria": ["..."],
  "constraints": ["..."],
  "explicit_exclusions": ["..."],
  "decisions": [{"id":"DEC-1","text":"...","source":"user"}],
  "open_product_questions": [],
  "projects": [{"id":"api","revision":"abc123","scope":["..."]}],
  "risk": {"level":"medium","rationale":"...","blast_radius":["..."]},
  "verification": [{"kind":"command","value":"cargo test --workspace"}],
  "execution_hints": {
    "partitionability":"high",
    "sequential_dependency":"low",
    "evaluator_strength":"strong",
    "suggested_roles":["explorer","worker","reviewer"]
  },
  "budgets": {"max_cost_usd":5,"max_agents":128,"max_wall_seconds":7200}
}
```

## Rules

- The objective describes behavior, not a diff.
- Exclusions are first-class and survive review.
- Risk is grounded in affected trust boundaries and reversibility.
- Execution hints are advisory; the population controller records its actual choice.
- A worker receives a derived `UnitBrief`, not the entire packet when unnecessary.
- Amendments append decisions and invalidate affected units explicitly.
