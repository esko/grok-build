#!/bin/sh
# End-to-end deterministic verifier for the CROC-003 telemetry fixture.
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
fixture_verifier="$root/scripts/verify.sh"
emitter="$root/scripts/emit-telemetry.sh"
validator="$root/scripts/validate-telemetry.sh"

die() {
    printf '%s\n' "telemetry verification: $*" >&2
    exit 1
}

require_command() {
    command -v "$1" >/dev/null 2>&1 || die "required command is unavailable: $1"
}

expect_invalid() {
    case_name=$1
    bundle=$2
    expected=$3
    output="$bundle/validation.log"

    if sh "$validator" "$bundle" >"$output" 2>&1; then
        die "negative case unexpectedly passed: $case_name"
    fi
    actual=$(cat "$output")
    test "$actual" = "validate: $expected" || die "negative case emitted an unexpected diagnostic: $case_name"
}

test "$#" -eq 0 || die "usage: verify-telemetry.sh"
require_command cmp
require_command jq
require_command mktemp
test -f "$fixture_verifier" || die "missing CROC-002 verifier"
test -f "$emitter" || die "missing telemetry emitter"
test -f "$validator" || die "missing telemetry validator"

verification_root=$(mktemp -d "${TMPDIR:-/tmp}/croc-telemetry-verify.XXXXXX")
trap 'rm -rf "$verification_root"' EXIT HUP INT TERM

sh "$fixture_verifier" >"$verification_root/croc-002.log" 2>&1 || die "unchanged CROC-002 verifier failed"
mkdir "$verification_root/first" "$verification_root/second"
sh "$emitter" "$verification_root/first" >"$verification_root/first-emit.log"
sh "$emitter" "$verification_root/second" >"$verification_root/second-emit.log"
cmp "$verification_root/first/envelope.json" "$verification_root/second/envelope.json"
cmp "$verification_root/first/artifacts/croc-002-verification.txt" "$verification_root/second/artifacts/croc-002-verification.txt"
sh "$validator" "$verification_root/first" >"$verification_root/first-validate.log"
sh "$validator" "$verification_root/second" >"$verification_root/second-validate.log"

cp -R "$verification_root/first" "$verification_root/unknown-field"
jq '.future_reader_field = {"schema_version": 2, "note": "ignored"}' "$verification_root/unknown-field/envelope.json" >"$verification_root/unknown-field/replacement.json"
mv "$verification_root/unknown-field/replacement.json" "$verification_root/unknown-field/envelope.json"
sh "$validator" "$verification_root/unknown-field" >"$verification_root/unknown-field.log" || die "unknown field was not accepted"

cp -R "$verification_root/first" "$verification_root/version"
jq '.schema_version = 2' "$verification_root/version/envelope.json" >"$verification_root/version/replacement.json"
mv "$verification_root/version/replacement.json" "$verification_root/version/envelope.json"
expect_invalid malformed-version "$verification_root/version" 'envelope violates v1 contract'

cp -R "$verification_root/first" "$verification_root/outcome"
jq '.outcome.status = "unknown_outcome"' "$verification_root/outcome/envelope.json" >"$verification_root/outcome/replacement.json"
mv "$verification_root/outcome/replacement.json" "$verification_root/outcome/envelope.json"
expect_invalid unknown-outcome "$verification_root/outcome" 'envelope violates v1 contract'

cp -R "$verification_root/first" "$verification_root/metric"
jq '.metrics.tokens.prompt = {"state": "not_reported", "value": 0}' "$verification_root/metric/envelope.json" >"$verification_root/metric/replacement.json"
mv "$verification_root/metric/replacement.json" "$verification_root/metric/envelope.json"
expect_invalid metric-state-value-mismatch "$verification_root/metric" 'envelope violates v1 contract'

cp -R "$verification_root/first" "$verification_root/synthetic-null"
jq '.metrics.latency_ms = {"state": "synthetic", "value": null}' "$verification_root/synthetic-null/envelope.json" >"$verification_root/synthetic-null/replacement.json"
mv "$verification_root/synthetic-null/replacement.json" "$verification_root/synthetic-null/envelope.json"
expect_invalid synthetic-metric-null "$verification_root/synthetic-null" 'envelope violates v1 contract'

cp -R "$verification_root/first" "$verification_root/reported-null"
jq '.metrics.latency_ms = {"state": "reported", "value": null}' "$verification_root/reported-null/envelope.json" >"$verification_root/reported-null/replacement.json"
mv "$verification_root/reported-null/replacement.json" "$verification_root/reported-null/envelope.json"
expect_invalid reported-metric-null "$verification_root/reported-null" 'envelope violates v1 contract'

cp -R "$verification_root/first" "$verification_root/metric-enum"
jq '.metrics.latency_ms.state = "estimated"' "$verification_root/metric-enum/envelope.json" >"$verification_root/metric-enum/replacement.json"
mv "$verification_root/metric-enum/replacement.json" "$verification_root/metric-enum/envelope.json"
expect_invalid unknown-metric-state "$verification_root/metric-enum" 'envelope violates v1 contract'

cp -R "$verification_root/first" "$verification_root/cost"
jq '.metrics.cost_usd_ticks.value = -1' "$verification_root/cost/envelope.json" >"$verification_root/cost/replacement.json"
mv "$verification_root/cost/replacement.json" "$verification_root/cost/envelope.json"
expect_invalid negative-cost-ticks "$verification_root/cost" 'envelope violates v1 contract'

cp -R "$verification_root/first" "$verification_root/retry"
jq '.metrics.retry.retries.value = 1' "$verification_root/retry/envelope.json" >"$verification_root/retry/replacement.json"
mv "$verification_root/retry/replacement.json" "$verification_root/retry/envelope.json"
expect_invalid invalid-retry-arithmetic "$verification_root/retry" 'envelope violates v1 contract'

cp -R "$verification_root/first" "$verification_root/token-total"
jq '.metrics.tokens.total.value = 159' "$verification_root/token-total/envelope.json" >"$verification_root/token-total/replacement.json"
mv "$verification_root/token-total/replacement.json" "$verification_root/token-total/envelope.json"
expect_invalid inconsistent-token-total "$verification_root/token-total" 'envelope violates v1 contract'

cp -R "$verification_root/first" "$verification_root/cache-overflow"
jq '.metrics.tokens.cached_prompt = {"state": "synthetic", "value": 121}' "$verification_root/cache-overflow/envelope.json" >"$verification_root/cache-overflow/replacement.json"
mv "$verification_root/cache-overflow/replacement.json" "$verification_root/cache-overflow/envelope.json"
expect_invalid cached-prompt-overflow "$verification_root/cache-overflow" 'envelope violates v1 contract'

cp -R "$verification_root/first" "$verification_root/unknown-tool-failure-class"
jq '.metrics.tool_failures = [{"class": "unknown_class", "tool_id": "fixture-verifier", "model_id": null, "attempt_number": 1}]' "$verification_root/unknown-tool-failure-class/envelope.json" >"$verification_root/unknown-tool-failure-class/replacement.json"
mv "$verification_root/unknown-tool-failure-class/replacement.json" "$verification_root/unknown-tool-failure-class/envelope.json"
expect_invalid unknown-tool-failure-class "$verification_root/unknown-tool-failure-class" 'envelope violates v1 contract'

cp -R "$verification_root/first" "$verification_root/unclassified-tool-failure"
jq '.metrics.tool_failures = [{"class": "tool_unclassified", "tool_id": "fixture-verifier", "model_id": null, "attempt_number": 1}]' "$verification_root/unclassified-tool-failure/envelope.json" >"$verification_root/unclassified-tool-failure/replacement.json"
mv "$verification_root/unclassified-tool-failure/replacement.json" "$verification_root/unclassified-tool-failure/envelope.json"
sh "$validator" "$verification_root/unclassified-tool-failure" >"$verification_root/unclassified-tool-failure/validation.log" || die "valid unclassified tool failure was rejected"
jq -e '.metrics.tool_failures == [{"class": "tool_unclassified", "tool_id": "fixture-verifier", "model_id": null, "attempt_number": 1}]' "$verification_root/unclassified-tool-failure/envelope.json" >/dev/null || die "unclassified tool failure was not preserved"

cp -R "$verification_root/first" "$verification_root/malformed-tool-failure-identity"
jq '.metrics.tool_failures = [{"class": "tool_timeout", "tool_id": 7, "model_id": null, "attempt_number": 1}]' "$verification_root/malformed-tool-failure-identity/envelope.json" >"$verification_root/malformed-tool-failure-identity/replacement.json"
mv "$verification_root/malformed-tool-failure-identity/replacement.json" "$verification_root/malformed-tool-failure-identity/envelope.json"
expect_invalid malformed-tool-failure-identity "$verification_root/malformed-tool-failure-identity" 'envelope violates v1 contract'

cp -R "$verification_root/first" "$verification_root/tool-failure-attempt"
jq '.metrics.tool_failures = [{"class": "tool_timeout", "tool_id": "fixture-verifier", "model_id": null, "attempt_number": 2}]' "$verification_root/tool-failure-attempt/envelope.json" >"$verification_root/tool-failure-attempt/replacement.json"
mv "$verification_root/tool-failure-attempt/replacement.json" "$verification_root/tool-failure-attempt/envelope.json"
expect_invalid tool-failure-attempt-outside-retry-bound "$verification_root/tool-failure-attempt" 'envelope violates v1 contract'

cp -R "$verification_root/first" "$verification_root/unsafe-path"
jq '.artifacts[0].path = "../outside.txt"' "$verification_root/unsafe-path/envelope.json" >"$verification_root/unsafe-path/replacement.json"
mv "$verification_root/unsafe-path/replacement.json" "$verification_root/unsafe-path/envelope.json"
expect_invalid unsafe-artifact-path "$verification_root/unsafe-path" 'artifact path is unsafe'

cp -R "$verification_root/first" "$verification_root/absolute-path"
jq '.artifacts[0].path = "/tmp/outside.txt"' "$verification_root/absolute-path/envelope.json" >"$verification_root/absolute-path/replacement.json"
mv "$verification_root/absolute-path/replacement.json" "$verification_root/absolute-path/envelope.json"
expect_invalid absolute-artifact-path "$verification_root/absolute-path" 'artifact path is unsafe'

cp -R "$verification_root/first" "$verification_root/duplicate-artifact"
jq '.artifacts += [.artifacts[0]]' "$verification_root/duplicate-artifact/envelope.json" >"$verification_root/duplicate-artifact/replacement.json"
mv "$verification_root/duplicate-artifact/replacement.json" "$verification_root/duplicate-artifact/envelope.json"
expect_invalid duplicate-artifact "$verification_root/duplicate-artifact" 'envelope violates v1 contract'

cp -R "$verification_root/first" "$verification_root/digest"
jq '.artifacts[0].sha256 = "0000000000000000000000000000000000000000000000000000000000000000"' "$verification_root/digest/envelope.json" >"$verification_root/digest/replacement.json"
mv "$verification_root/digest/replacement.json" "$verification_root/digest/envelope.json"
expect_invalid digest-mismatch "$verification_root/digest" 'artifact digest mismatch'

cp -R "$verification_root/first" "$verification_root/delivery"
jq '.delivery = {"mode": "commit", "status": "delivered", "commit": "abc"}' "$verification_root/delivery/envelope.json" >"$verification_root/delivery/replacement.json"
mv "$verification_root/delivery/replacement.json" "$verification_root/delivery/envelope.json"
expect_invalid invalid-delivery "$verification_root/delivery" 'envelope violates v1 contract'

printf '%s\n' 'croc-telemetry: verification pass (deterministic emission, forward read, negative contract cases)'
