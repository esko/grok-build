#!/bin/sh
# Validate a CROC-003 fixture telemetry bundle. Unknown JSON fields are intentionally ignored.
set -eu

die() {
    printf '%s\n' "validate: $*" >&2
    exit 1
}

require_command() {
    command -v "$1" >/dev/null 2>&1 || die "required command is unavailable: $1"
}

test "$#" -eq 1 || die "usage: validate-telemetry.sh BUNDLE_DIRECTORY"
require_command jq
require_command sha256sum

test -d "$1" || die "bundle directory does not exist"
bundle=$(CDPATH= cd -- "$1" && pwd -P)
envelope="$bundle/envelope.json"
test -f "$envelope" || die "envelope.json is missing"

jq -e '
    def integer: type == "number" and floor == .;
    def metric:
        type == "object"
        and has("state")
        and has("value")
        and (
            if .state == "not_reported" then .value == null
            elif .state == "reported" or .state == "synthetic" then
                (.value | integer and . >= 0)
            else false
            end
        );
    def fixture_metric: metric and .state != "reported";
    def normalized_tokens:
        type == "object"
        and (.prompt | fixture_metric)
        and (.completion | fixture_metric)
        and (.total | fixture_metric)
        and (.reasoning | fixture_metric)
        and (.cached_prompt | fixture_metric)
        and (
            .prompt as $prompt
            | .completion as $completion
            | .total as $total
            | .reasoning as $reasoning
            | .cached_prompt as $cached_prompt
            | if $prompt.state == "not_reported" then
                $completion.state == "not_reported"
                and $total.state == "not_reported"
                and $reasoning.state == "not_reported"
                and $cached_prompt.state == "not_reported"
              else
                $completion.state == $prompt.state
                and $total.state == $prompt.state
                and $total.value == ($prompt.value + $completion.value)
                and (if $reasoning.state == "not_reported" then true else $reasoning.state == $prompt.state end)
                and (if $cached_prompt.state == "not_reported" then true else
                    $cached_prompt.state == $prompt.state and $cached_prompt.value <= $prompt.value
                    end)
              end
        );
    def tool_failures($attempts):
        type == "array"
        and all(.[];
            type == "object"
            and (.class == "tool_exit_nonzero"
                or .class == "tool_timeout"
                or .class == "tool_protocol_error"
                or .class == "tool_unavailable"
                or .class == "tool_cancelled"
                or .class == "tool_unclassified")
            and (.tool_id | type == "string" and length > 0)
            and has("model_id")
            and (.model_id == null or (.model_id | type == "string" and length > 0))
            and (.attempt_number | integer and . >= 1)
            and (if $attempts.state == "not_reported" then false else .attempt_number <= $attempts.value end)
        )
        and (if $attempts.state == "not_reported" then length == 0 else true end);
    type == "object"
    and .schema_version == 1
    and (.subject | type == "object" and .kind == "fixture" and .id == "c1-small-release-branch")
    and (.run | type == "object" and .id == "c1-small-release-branch.synthetic.v1" and .kind == "offline_fixture")
    and (.provenance
        | type == "object"
        and .measurement == "synthetic"
        and .source == "croc-evaluation-c003-fixed-observation-v1"
        and .live_baseline == false)
    and (.outcome | type == "object" and .status == "passed" and .deterministic == true)
    and (.metrics
        | type == "object"
        and (.latency_ms | fixture_metric)
        and (.tokens | normalized_tokens)
        and (.cost_usd_ticks | fixture_metric)
        and (.retry
            | type == "object"
            and (.attempts | fixture_metric)
            and (.retries | fixture_metric)
            and (.attempts.state == .retries.state)
            and (if .attempts.state == "not_reported" then true else .attempts.value == (.retries.value + 1) end))
        and (.retry.attempts as $attempts | (.tool_failures | tool_failures($attempts))))
    and (.delivery | type == "object" and .mode == "none" and .status == "not_attempted" and .commit == null)
    and (.artifacts
        | type == "array"
        and length > 0
        and ([.[].id] | length == (unique | length))
        and ([.[].path] | length == (unique | length))
        and all(.[];
            type == "object"
            and (.id | type == "string" and length > 0)
            and (.kind | type == "string" and length > 0)
            and (.path | type == "string" and length > 0)
            and (.media_type | type == "string" and length > 0)
            and (.sha256 | type == "string" and test("^[0-9a-f]{64}$"))))
' "$envelope" >/dev/null 2>&1 || die "envelope violates v1 contract"

tab=$(printf '\t')
jq -r '.artifacts[] | [.path, .sha256] | @tsv' "$envelope" |
while IFS="$tab" read -r artifact_relative_path expected_sha256; do
    case "$artifact_relative_path" in
        ''|/*|*'\'*|*'//'*) die "artifact path is unsafe" ;;
    esac
    case "/$artifact_relative_path/" in
        *'/../'*|*'/./'*) die "artifact path is unsafe" ;;
    esac

    artifact_parent=$(CDPATH= cd -- "$bundle/$(dirname "$artifact_relative_path")" 2>/dev/null && pwd -P) || die "artifact parent is missing"
    case "$artifact_parent" in
        "$bundle"|"$bundle"/*) ;;
        *) die "artifact path escapes bundle" ;;
    esac
    artifact_file="$artifact_parent/$(basename "$artifact_relative_path")"
    test -f "$artifact_file" && test ! -L "$artifact_file" || die "artifact is not a regular file"
    actual_sha256=$(sha256sum "$artifact_file" | cut -d ' ' -f 1)
    test "$actual_sha256" = "$expected_sha256" || die "artifact digest mismatch"
done

printf '%s\n' 'croc-telemetry: valid v1 fixture bundle'
