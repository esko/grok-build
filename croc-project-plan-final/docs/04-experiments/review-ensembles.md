# Experiment: Review Ensembles

## Question

When do multiple narrow reviewers outperform one strong general reviewer?

## Lenses

Correctness, concurrency, security, resource lifecycle, API compatibility, performance, tests, UX, accessibility, and intent preservation.

## Conditions

Test same-model diversified contexts, different model families, code-only review, diff-plus-intent review, and review with selected implementation rationale. Reviewers remain read-only.

## Selection

Findings require evidence and are deduplicated before a lead judgment. Agreement increases confidence but does not replace evidence. A majority cannot make an invalid claim true.

## Stop rule

Add lenses only while they produce new accepted findings at reasonable cost. Small low-risk changes should not pay for an ensemble by default.
