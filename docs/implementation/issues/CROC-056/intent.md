# CROC-056 Intent — Security and Redaction Hardening

## Objective

Add a security hardening layer to the Croc job lifecycle: built-in secret
detection and redaction, an artifact credential audit, and a STRIDE threat
model for capabilities and operations. The issue audits credentials,
artifacts, capabilities, and destructive UI actions (per the backlog item,
Core C3). This slice delivers the deterministic detection/audit/threat-model
primitives; enforcement wiring (blocking a job because an artifact leaked a
credential) is a later slice.

## Acceptance Criteria

- `SecretPattern` covers AWS access/secret keys, GitHub tokens, JWTs, API
  keys, and PEM private-key blocks; patterns are compiled once and never
  fail at runtime.
- `redact_secrets(text) -> (String, usize)` replaces every match with
  `[REDACTED]` and returns how many matches were found; clean text is
  returned unchanged with count 0.
- `CredentialAudit { findings: Vec<CredentialLeak> }` and
  `audit_artifacts(&ArtifactStore) -> CredentialAudit` scan every artifact
  the store lists; each leak records the artifact file name, the pattern
  that matched, and the match count. Artifacts that cannot be read are
  recorded in `unreadable`, never silently skipped.
- `ThreatModel` covers all six STRIDE categories (Spoofing, Tampering,
  Repudiation, InfoDisclosure, DoS, Elevation); `threat_model_check(operation,
  capability) -> Vec<ThreatModelRisk>` is pure, deterministic, and returns
  risks in STRIDE order.
- Deterministic fixtures: AWS key redaction, token redaction, clean text
  unchanged, artifact audit finds leaks, threat model covers STRIDE —
  exercised via unit tests.

## Constraints

- No provider calls, no new dependencies (`regex`, `serde`, `thiserror` are
  already shell dependencies).
- Pure functions only; do not modify `service.rs`, the job store
  (`xai-grok-config` CROC-021), or any artifact schema.
- Match existing conventions: serde `rename_all = "snake_case"`,
  `deny_unknown_fields` at struct boundaries, typed errors where errors
  exist, deterministic ordering everywhere.
- The existing `project_policy::redact_secrets(input, rules)` (CROC-070,
  policy-rule-driven) must keep working unchanged; the new
  `security::redact_secrets(text)` (builtin-pattern-driven) is a distinct
  function reached via the `security` module path, so the two do not
  conflict at call sites.

## Explicit Exclusions

- No enforcement wiring: this slice does not block jobs, gates, or commands
  on audit results.
- No changes to `project_policy.rs`, `artifacts.rs`, or `findings.rs`
  behavior (scouted; they are read-only inputs to this issue).
- No destructive-action interception in CLI/tool surface; the threat model
  is the primitive that later interception can consult.
- No telemetry changes, no new persisted artifacts.

## Decisions

| ID | Text | Source | Rationale |
|---|---|---|---|
| DEC-1 | Builtin patterns are labeled where possible (e.g. `aws_secret_access_key` + value) rather than bare-value heuristics | coordinator | Bare 40-char base64 or bare `sk-` strings false-positive on prose; labels keep fixtures deterministic and audits actionable |
| DEC-2 | Patterns are ordered most-specific first (private key block, GitHub token, JWT, AWS secret, AWS access, labeled API key, bare `sk-`) | coordinator | Later generic patterns (labeled `api_key`) would otherwise consume a GitHub token and mislabel it in the audit |
| DEC-3 | `redact_secrets` redacts the entire PEM block, not just the header line | coordinator | The private key body is the secret; header-only redaction would leak it |
| DEC-4 | `audit_artifacts` records unreadable artifacts in `CredentialAudit::unreadable` instead of failing the whole audit | coordinator | Matches AGENTS.md "fail toward human review, not silent acceptance": the audit must surface what it could not scan |
| DEC-5 | `threat_model_check` takes `&str` operation and capability descriptors and matches deterministic case-insensitive keywords per STRIDE category | coordinator | Pure and testable; a later interception layer passes the actual operation/capability names |
| DEC-6 | New `redact_secrets` is a builtin-pattern function in `security.rs`, distinct from `project_policy::redact_secrets` (policy-rule function) | coordinator | Same name, different contract; both are glob-re-exported, callers must use the module path — ambiguity only arises at an unqualified call site, which none exist for |
| DEC-7 | Compiled patterns live in a `OnceLock<Vec<SecretPattern>>` | coordinator | `regex::Regex` is not `const`; compile once at first use, patterns are static so `.expect` is safe |

## Open Product Questions

- Whether a future slice should block a job whose artifacts fail the
  credential audit (fail-closed) or only warn; the audit currently returns
  findings and leaves enforcement to the caller.

## Risk

- **Level:** Low — additive pure module plus tests; no writes to existing
  state, no provider calls.
- **Rationale:** New file and new test file only; the only shared name
  (`redact_secrets`) is reached through distinct module paths and no
  unqualified call site exists.
- **Blast radius:** `xai-grok-shell` (`job_lifecycle/security.rs`, tests,
  module wiring).

## Verification

- `cargo test -p xai-grok-shell --lib job_lifecycle -j1` — includes the new
  `security_tests` plus the full existing job_lifecycle suite (must stay
  green).
- `cargo build -p xai-grok-shell`.
- `rustfmt --check` and `git diff --check` clean.

## Execution Hints

- Scouted inputs: `project_policy.rs` (policy-rule redaction, CROC-070),
  `artifacts.rs` (`ArtifactStore::list`/`read` surface), `findings.rs`
  (typed-finding conventions). All are read-only for this issue.
- `ArtifactKind` file names (`finding.json`, `diff.patch`) are the stable
  artifact addresses for audit fixture expectations.
