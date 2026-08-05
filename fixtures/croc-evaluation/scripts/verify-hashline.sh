#!/bin/sh
# Run CROC-005's native edit trace twice and require stable machine output.
set -eu

fixture_root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
repo_root=$(CDPATH= cd -- "$fixture_root/../.." && pwd)
trace="$fixture_root/hashline/trace-v1.json"
role_verifier="$fixture_root/scripts/verify-role-toolsets.sh"

die() {
    printf '%s\n' "hashline verification: $*" >&2
    exit 1
}

command -v cargo >/dev/null 2>&1 || die "cargo is required"
command -v cmp >/dev/null 2>&1 || die "cmp is required"
command -v grep >/dev/null 2>&1 || die "grep is required"
command -v jq >/dev/null 2>&1 || die "jq is required"
command -v mktemp >/dev/null 2>&1 || die "mktemp is required"
test -f "$trace" || die "trace contract is missing"
test -f "$role_verifier" || die "role verifier is missing"

jq -e '
    type == "object"
    and .schema_version == 1
    and .kind == "croc_native_edit_comparison"
    and .runtime_enforced == false
    and .corpus == "seed/trace.txt"
    and .hashline == {"scheme":"chunk", "hash_len":3, "chunk_size":8}
    and .provider_usage_tokens == {"state":"not_reported", "value":null}
    and .latency == {"state":"not_compared", "value":null}
    and .pairwise_cases == ["fresh_unique", "same_chunk_intervening_mutation", "insert_above_bounded_recovery", "duplicate_nearby_candidates"]
    and .algorithm_specific_cases == ["standard_invalid_edit_input", "hashline_malformed_anchor", "standard_missing_exact_target", "hashline_out_of_range_anchor"]
' "$trace" >/dev/null 2>&1 || die "trace contract violates v1 policy"
test -f "$fixture_root/hashline/seed/trace.txt" || die "trace corpus is missing"

sh "$role_verifier" >/dev/null

tmp=$(mktemp -d "${TMPDIR:-/tmp}/croc-hashline-verify.XXXXXX")
trap 'rm -rf "$tmp"' EXIT HUP INT TERM

schema_output="$tmp/registered-schema.log"
(
    cd "$repo_root"
    cargo test -p xai-grok-tools --lib croc_005_role_catalog_evidence_is_honest -- --nocapture
) >"$schema_output" 2>&1 || die "registered upstream schema catalog verification failed"
grep -F 'running 1 test' "$schema_output" >/dev/null || die "registered schema verification selected an unexpected test count"
grep -F 'test result: ok. 1 passed; 0 failed;' "$schema_output" >/dev/null || die "registered schema verification did not prove exactly one passing test"

run_trace() {
    output=$1
    (
        cd "$repo_root"
        cargo test -p xai-grok-tools --lib croc_005_native_edit_trace_is_deterministic -- --nocapture
    ) >"$output" 2>&1 || die "native edit trace failed"
    grep '^croc-005-native-edit-trace:' "$output" >"$output.record" || die "native edit trace did not emit evidence"
    test "$(wc -l <"$output.record" | tr -d ' ')" = 1 || die "native edit trace emitted an unexpected number of evidence records"
}

run_trace "$tmp/first.log"
run_trace "$tmp/second.log"
cmp "$tmp/first.log.record" "$tmp/second.log.record" || die "native edit evidence was not deterministic"

record=$(sed 's/^croc-005-native-edit-trace://' "$tmp/first.log.record")
printf '%s\n' "$record" | jq -e '
    type == "array"
    and length == 12
    and ([.[] | [.mode, .case_id]] | length == (unique | length))
    and ([.[] | .mode] | sort == ["hashline", "hashline", "hashline", "hashline", "hashline", "hashline", "standard", "standard", "standard", "standard", "standard", "standard"])
    and ([.[] | select(.comparison == "pairwise" and .mode == "standard") | .case_id] | sort == ["duplicate_nearby_candidates", "fresh_unique", "insert_above_bounded_recovery", "same_chunk_intervening_mutation"])
    and ([.[] | select(.comparison == "pairwise" and .mode == "hashline") | .case_id] | sort == ["duplicate_nearby_candidates", "fresh_unique", "insert_above_bounded_recovery", "same_chunk_intervening_mutation"])
    and ([.[] | select(.comparison == "algorithm_specific_not_comparable") | .case_id] | sort == ["hashline_malformed_anchor", "hashline_out_of_range_anchor", "standard_invalid_edit_input", "standard_missing_exact_target"])
    and all(.[];
        (.source_digest_before | test("^sha256-v1:[0-9a-f]{64}$"))
        and (.source_digest_at_edit | test("^sha256-v1:[0-9a-f]{64}$"))
        and (.source_digest_after | test("^sha256-v1:[0-9a-f]{64}$"))
        and (.operation_digest | test("^sha256-v1:[0-9a-f]{64}$"))
        and (.observed_operations | type == "array" and length > 0)
        and (.observed_tool_calls == (.observed_operations | length))
        and (.observed_reads == ([.observed_operations[] | select(.kind == "read")] | length))
        and (.observed_edit_attempts == ([.observed_operations[] | select(.kind == "edit")] | length))
        and (.retry_attempts == (.observed_edit_attempts - 1))
        and all(.observed_operations[]; (.tool_id | type == "string") and (.kind == "read" or .kind == "edit") and (.request_bytes | type == "number" and . > 0) and (.response_bytes | type == "number" and . > 0) and (.schema_bytes | type == "number" and . > 0))
    )
    and ([.[] | select(.comparison == "pairwise") | {case_id, source_digest_at_edit}]
         | group_by(.case_id)
         | all(length == 2 and (.[0].source_digest_at_edit == .[1].source_digest_at_edit)))
    and all(.[] | select(.outcome == "expected_failure");
        .source_digest_at_edit == .source_digest_after)
' >/dev/null 2>&1 || die "native edit evidence has an invalid schema"

printf '%s\n' 'hashline verification: passed deterministic native edit and role-policy traces'
