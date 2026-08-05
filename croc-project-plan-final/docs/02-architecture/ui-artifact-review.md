# UI Artifact Review Surface

Parallel UI exploration needs visual comparison, responsive states, interaction traces, accessibility evidence, and point annotations. Terminal text alone is insufficient.

## Decision

Provide an optional localhost-only artifact gallery served by the Grok process or supervisor. The TUI remains the command/status surface; the gallery is narrowly limited to published evidence and structured choices.

## Capabilities

- candidate grid with stable labels and provenance;
- desktop, tablet, and mobile screenshots;
- before/after and overlay comparison;
- recordings or step traces;
- accessibility and console/network evidence;
- point/text annotations;
- pairwise preference and rubric scoring;
- select a base, reject all, request another variation, or name traits to synthesize;
- persist human review as an evaluator artifact.

Candidate identity can be blinded. Visual approval never bypasses task completion, accessibility, or deterministic checks. Synthesis produces one coherent candidate rather than mechanically merging branches, then reruns the same viewport and behavior matrix.

The gallery binds to loopback, uses a capability token, exposes only explicitly published artifacts, and cannot browse arbitrary files. Remote sharing and a full web IDE are out of the first release.
