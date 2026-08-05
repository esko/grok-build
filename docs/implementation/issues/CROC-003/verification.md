# CROC-003 verification record

Status: passed locally on 2026-08-05

## Exact commands

```sh
sh fixtures/croc-evaluation/scripts/verify.sh
env -i PATH="$PATH" HOME="$HOME" TMPDIR=/tmp \
  sh fixtures/croc-evaluation/scripts/verify-telemetry.sh
```

The first command is the unchanged CROC-002 verifier. The second creates two fresh caller-provided
bundles, compares both envelopes and their verification artifacts byte-for-byte, validates them,
accepts a forward unknown field, and executes negative envelope cases.

The command sequence passed; telemetry verification was exercised twice under `env -i`. It reported:

```text
croc-telemetry: verification pass (deterministic emission, forward read, negative contract cases)
```

## Expected evidence

- `envelope.json` is version 1, deterministic, explicitly synthetic, and uses integer USD ticks.
- `artifacts/croc-002-verification.txt` is a relative, regular, content-addressed artifact.
- Metric values distinguish `synthetic`, `reported`, and `not_reported`; this fixture emits only
  synthetic/not-reported values and intentionally rejects `reported` in this profile.
- Tool failures are typed records with bounded failure classes, tool/model identity rules, and
  attempt correlation; the fixture records an empty synthetic failure set. A deterministic case
  proves `tool_unclassified` is accepted and preserved, while arbitrary classes are rejected.
- Present prompt/completion/total tokens satisfy normalized arithmetic, and present cached prompt
  tokens cannot exceed prompt tokens.
- Negative cases cover version and outcome enums, metric state/value mismatch and enum, negative
  cost ticks, retry/token arithmetic, malformed/out-of-bound typed tool failures, unsafe/absolute/
  duplicate/digest-mismatched artifacts, and invalid delivery.
- Unknown extra fields are accepted without weakening consequential enum validation.

## Recorded digests

- Fixed synthetic observation: `1a91c8209714d8e1196f99622c12121e59968ec18e0d5e5fc07b7b1cf2cc84e8`
- Ordered fixture-telemetry source listing: `f54c20a3b26faa8e0c3dc378d8ed98631cc5c217f26310ca147e3eaf3952aac2`
- Ordered telemetry-script listing: `b0f0a2d87dbd3ce65483fe4e76437d49ba56ce5090ba7a21309763f5c6cf9d68`
- Emitted `envelope.json`: `705748386741d1ba340539eaae4b691d090933ffef80cfe60abc3f4e25743df8`
- Referenced verification artifact: `2be253475b72ba65db8762fc0e0ea1c94dfd682847788e5c6e22b69f92785274`

Recalculate the source-listing digest with:

```sh
find fixtures/croc-evaluation/telemetry -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum | sha256sum
```

Recalculate the telemetry-script listing with:

```sh
find fixtures/croc-evaluation/scripts -maxdepth 1 -type f \
  \( -name 'emit-telemetry.sh' -o -name 'validate-telemetry.sh' -o -name 'verify-telemetry.sh' \) \
  -print0 | LC_ALL=C sort -z | xargs -0 sha256sum | sha256sum
```

## Limitations and rollback

This is a fixture contract only. It has no live model/provider measurement, persistent job event,
external exporter, dashboard, delivery operation, or cost inference. CROC-004 owns live baseline
measurements and CROC-021 owns durable events. Roll back by deleting the CROC-003 fixture telemetry
files, telemetry documentation, and this record; CROC-002 remains unchanged.
