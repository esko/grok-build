# UI Artifact Gallery Specification

The local gallery serves only job-published artifacts and supports candidate listing, viewport groups, images/videos/traces, annotations, pairwise preference, rubric scores, and final selection.

A `ReviewDecision` stores job, candidate IDs, reviewer identity, rubric version, annotations, preference, selected base, requested changes, and timestamp. The server binds to loopback by default, uses a capability token, and cannot access nonpublished paths.
