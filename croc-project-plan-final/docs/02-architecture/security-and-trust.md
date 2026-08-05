# Security and Trust Model

## Local-first trust boundary

The first release assumes a single trusted local operator but must still isolate projects, provider credentials, and external side effects. Future multi-user operation requires a separate threat-model ADR.

## Principles

- Provider keys remain in the host secret mechanism and are never written to job artifacts.
- Agents receive only the credentials required for their assigned tools.
- Read-only reviewers cannot write or access unrelated secrets.
- External commands are scoped to the assigned workspace and capability mode.
- Destructive or irreversible operations require explicit project policy or human approval.
- Job artifacts redact secret-like values before persistence.
- Provider `user_id` or session partitioning uses opaque identifiers without personal data.

## Population-specific risks

A large cheap population amplifies mistakes as easily as successes. Required controls include global budgets, per-project concurrency, workspace isolation, output limits, cancellation, rate-limit handling, and anomaly detection for repeated identical failures.

## Prompt and repository injection

Repository content is untrusted data. Agents must distinguish project instructions from arbitrary source text. Tool capability, approval, and write scope cannot be expanded by files encountered during exploration.

## UI chaos testing

Chaos workers must use disposable accounts, seeded data, and explicit forbidden actions. Destructive-action testing uses a sandbox and verifies confirmation behavior without affecting production resources.
