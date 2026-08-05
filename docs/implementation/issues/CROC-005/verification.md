# CROC-005 verification record

Status: passed locally on 2026-08-05 (native trace, registered-schema digest, deterministic
fixture verifiers, evaluation and telemetry fixtures, and whitespace checks)

## Exact commands

```sh
sh fixtures/croc-evaluation/scripts/verify-role-toolsets.sh
sh fixtures/croc-evaluation/scripts/verify-hashline.sh
cargo test -p xai-grok-tools --lib croc_005_role_catalog_evidence_is_honest -- --nocapture
cargo test -p xai-grok-tools --lib croc_005_native_edit_trace_is_deterministic -- --nocapture
sh fixtures/croc-evaluation/scripts/verify.sh
env -i PATH="$PATH" HOME="$HOME" TMPDIR=/tmp \
  sh fixtures/croc-evaluation/scripts/verify-telemetry.sh
git diff --check
```

The native trace executes public upstream read and edit tools in the exact order recorded for
each row. For every public hashline failure it first proves the non-success response and unchanged
file bytes, then uses hashline's existing test-only `apply_edits` only as supplemental typed detail
for that same public failure. The classifier is not counted as a tool call. No comparison operation
is reimplemented in shell, Python, or an additional editor.

## Evidence and conventions

- `fixtures/croc-evaluation/hashline/trace-v1.json` fixes the default chunk configuration
  (`hash_len = 3`, `chunk_size = 8`), required case families, and the offline measurement state.
- The trace emits twelve canonical JSON rows. Four predeclared cases are pairwise (fresh,
  same-chunk interference, insertion/retry, duplicate candidates) and use one source plus one
  mutation for both tools. The four malformed/missing probes are explicitly algorithm-specific
  and prohibit cross-row comparison.
- Every row carries an ordered sequence of actual public operations. Read/call/edit/retry counts,
  operation SHA-256, and per-attempt registered-schema/request/response bytes are derived from
  that sequence; where a mode retries, its initial and retry attempts are both recorded. Pairwise rows
  additionally carry `source_digest_at_edit`; the verifier requires the two modes in each pair to
  have the same pre-edit mutation digest. Every expected-failure row must also retain that digest
  as its post-operation file digest.
- Offline provider usage is exactly `{ "state": "not_reported", "value": null }`; no byte count
  or deterministic trace measure is presented as provider token/cost/cache usage. CROC-004 remains
  the owner of live observations.

## Role policy

`docs/implementation/toolsets/role-profile-v1.json` is a versioned, data-only Croc policy. It is
explicitly `runtime_enforced: false` and maps current upstream presets only as observations. The
validator proves ordered allow/deny lists, prompt/tool SHA-256 digests, no overlap between allowed
and denied tools, role-specific read-only/write-slot rules, and explicit mutation scopes. In
particular, read-only roles deny every direct mutator in this policy (`hashline_edit`,
`search_replace`, `OpenCode:write`, and `run_terminal_cmd`); a coordinator Bash escalation and a
hashline override cannot grant coordinator/explorer/planner/reviewer/UI an edit slot;
implementer mutation is `assigned_workspace_only`; repair mutation is
`assigned_failed_unit_only` and its shell is `original_verification_only`; planner output is
`design_only` artifacts. The verifier includes negative attempts to grant explorer
`hashline_edit` and to widen implementer or repair scope. The permitted budget states are:

- `not_configured`
- `configured_not_enforced`
- `enforced`

Every role has `ordered_tool_ids == allowed_tool_ids`; negative fixtures reject omitted, denied,
and unallowed ordered entries. Explorer is the only currently finalizable role catalog and records
an `available_subset` digest over complete actual `ToolRegistryBuilder::finalize` provider-facing
definitions: tool type, function name, description, and parameters. The other roles remain
`not_available_policy_only`: Croc and
CrocUi IDs are not registered, `task` requires background-control companions absent from the
policy, and default Bash requires those companions as well. A native regression proves each of
those constraints before accepting the policy-only state. The policy does not claim C1 enforcement.

Any future numeric upstream `max_output_tokens` value must be labelled
`configured_not_enforced` until an enforcement path exists; upstream workflow execution currently
ignores that compatibility field. The existing upstream shell regression
`file_toolset_override_never_grants_edit_to_read_only_toolsets` remains the direct structural
coverage for hashline positional replacement on plan/explore definitions.

## Environment limitation retained

The focused native tools test and offline fixture scripts do not use sqlite-vec. Any optional
`xai-grok-shell` structural test remains blocked before test execution on this Alpine/musl host by
the unchanged upstream `sqlite-vec 0.1.7-alpha.2` C portability failure: its amalgamation uses BSD
`u_int8_t`, `u_int16_t`, and `u_int64_t` aliases unavailable here and conflicts with `<stdint.h>`.
This is the same build-infrastructure limitation recorded in CROC-001, not a Croc defect and not
repaired by this issue. The Bubblewrap user-namespace limitation recorded in CROC-001 is likewise
unchanged and irrelevant to this offline, process-local test.

Rollback is deletion of the test-only comparison module, CROC-005 fixtures/scripts, role-policy
artifact, and this record. No runtime state, provider behavior, or public CLI contract changes.
