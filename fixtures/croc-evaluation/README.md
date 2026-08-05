# Croc C1 evaluation fixture

This directory contains the first small, fully offline Croc evaluation fixture. It is deliberately
not a Croc runtime or an end-to-end job fixture. It gives later C1 work a deterministic repair
target, evaluator-owned checks, and explicit interruption/replay and checkout-protection
contracts.

`seed/` is the only material placed in the materialized primary repository and candidate
worktree. `evaluator/` remains outside that repository and contains the held-out test and the
known-good patch. This establishes a harness boundary; it is not a secrecy claim for someone who
already has access to this Croc checkout.

Run the verifier from any directory:

```sh
env -i PATH="$PATH" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" \
  sh fixtures/croc-evaluation/scripts/verify.sh
```

It validates the closed manifest and exact machine-ID scenario contracts, then runs temporary
negative copies for an extra scenario, missing scenario, duplicate scenario ID, missing/unknown/
reordered requirement, and malformed manifest. It asserts that every case emits its stable failure
diagnostic. It then materializes a temporary Git primary checkout and sibling candidate worktree,
demonstrates the expected initial visible-test failure, applies the evaluator-owned patch only in
the candidate, runs visible and held-out checks, and proves the primary checkout remains unchanged.
The verifier performs two independent materializations per invocation so temporary state cannot
influence its result.

The scenario JSON files are contracts for later runtime tests. They intentionally do not claim
that CROC-002 implements pause, resume, delivery, or durable events.
