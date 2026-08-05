# Definition of Done

A feature is done when:

- behavior matches the accepted intent and exclusions;
- deterministic verification and required model gates pass;
- persisted schemas and events are versioned;
- cancellation, retry, budget, and recovery behavior are tested where relevant;
- provider-specific protocol fixtures are updated;
- telemetry can show whether the feature is helping;
- documentation and examples are current;
- security and secret handling are reviewed;
- the feature has a disable or rollback path;
- no parallel runtime or dependency was added without an ADR;
- the ship report states unresolved uncertainty honestly.
