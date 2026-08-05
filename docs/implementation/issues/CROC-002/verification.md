# CROC-002 verification record

Status: passed locally on 2026-08-05

## Exact offline command

Run from the repository root after checking out the CROC-002 commit:

```sh
env -i PATH="$PATH" HOME="$HOME" TMPDIR="${TMPDIR:-/tmp}" \
  sh fixtures/croc-evaluation/scripts/verify.sh
```

The verifier requires only POSIX `sh`, Git, `jq`, `rustc`, `mktemp`, and standard core
utilities. It makes no network call and adds no Cargo package or dependency.

## Assertions

- `fixture-set.json` and the two scenario files satisfy closed version-1 schemas. Each scenario's
  checkpoint plus ordered required/forbidden machine-ID arrays are exact; missing, unknown,
  duplicate, reordered, and malformed definitions are rejected.
- The single verifier command creates temporary fixture copies for an extra scenario, missing
  scenario, duplicate scenario ID, missing/unknown/reordered requirement, and malformed manifest.
  It asserts that every copy fails with its exact stable diagnostic.
- A fresh local Git primary repository is materialized from `seed/`, then a sibling candidate
  worktree is created with `git worktree add`.
- The pristine visible test fails with `only release/<nonempty> is valid`; the evaluator patch makes
  visible and held-out tests pass.
- The evaluator directory is not present in the candidate repository.
- The candidate has a non-empty diff limited to `src/branch.rs`; the primary HEAD, porcelain
  status, and `HEAD:src` tree digest are unchanged.
- Each invocation performs two independent temporary materializations. Run the command twice and
  compare its single stable success line to demonstrate repeated-run stability.

## Fixture integrity

The verifier treats the following layout as a closed contract:

- `fixture-set.json`: one `c1-small-release-branch` definition.
- `scenarios/interruption-replay.json` and `scenarios/protected-checkout.json`: the only scenario
  files, with fixed machine-ID semantics and ordered arrays.
- `seed/`: worker-visible instructions, source, and visible test only.
- `evaluator/`: evaluator-owned held-out test and known-good patch only.

Verified fixture digests:

- `fixture-set.json`: `299fa928fdf357bd730d574d8b0c64cb126601dee1c82c88858360eff7183102`
- ordered SHA-256 listing of every fixture file:
  `9aefe72bd0fa01af86f55e059622d3993580d83c726067cb71f8cccd7a5a643e`

Recalculate the latter after each accepted fixture change with:

```sh
find fixtures/croc-evaluation -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum | sha256sum
```

## Recorded result

The exact command passed twice under `env -i`; `cmp` confirmed the two outputs were identical.
The verifier printed:

```text
croc-evaluation: pass (schema, negative schema, pristine failure, held-out success, protected checkout; repetitions=2)
```

The command itself executes negative temporary copies with an extra scenario, missing scenario,
duplicate scenario ID, missing/unknown/reordered requirement, and malformed manifest; each failed
with its expected closed-schema diagnostic: respectively `scenario coverage is missing, duplicated,
or contains an extra definition`, `scenario protected-checkout.json violates the closed schema`
(for the missing and duplicate-ID cases), `scenario interruption-replay.json violates the closed
schema` (for the three requirement cases), and `fixture-set.json violates the closed schema`.

## Limitations and telemetry

The interruption/replay JSON is a future runtime acceptance contract. CROC-002 does not implement
durable acceptance, interruption, resume, event persistence, provider execution, or delivery.
CROC-003 owns emitted outcome, latency, cost, tool-error, retry, and delivery telemetry. This
fixture currently supplies deterministic pass/fail and primary-protection evidence only.

## Rollback

Delete `fixtures/croc-evaluation/` and this issue record. No product runtime, public command, or
upstream-compatible behavior changes.
