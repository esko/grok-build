#!/bin/sh
# Exercise CROC-005 role-policy validation, including deterministic negatives.
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/../../.." && pwd)
manifest="$root/docs/implementation/toolsets/role-profile-v1.json"
validator="$root/fixtures/croc-evaluation/scripts/validate-role-toolsets.sh"

die() {
    printf '%s\n' "role-toolsets verification: $*" >&2
    exit 1
}

command -v jq >/dev/null 2>&1 || die "jq is required"
command -v mktemp >/dev/null 2>&1 || die "mktemp is required"
test -f "$manifest" || die "role manifest is missing"
test -f "$validator" || die "role validator is missing"

tmp=$(mktemp -d "${TMPDIR:-/tmp}/croc-role-toolsets.XXXXXX")
trap 'rm -rf "$tmp"' EXIT HUP INT TERM

sh "$validator" "$manifest" >/dev/null

expect_invalid() {
    name=$1
    filter=$2
    candidate="$tmp/$name.json"
    jq "$filter" "$manifest" >"$candidate"
    if sh "$validator" "$candidate" >/dev/null 2>&1; then
        die "negative case unexpectedly passed: $name"
    fi
}

expect_invalid overlapping_allow_deny '.roles[0].denied_tool_ids += ["GrokBuild:read_file"]'
expect_invalid stale_prompt_digest '.roles[1].prompt_prefix_digest = "sha256-v1:0000000000000000000000000000000000000000000000000000000000000000"'
expect_invalid ignored_numeric_budget '.roles[2].output_budget = {"state":"configured_not_enforced","max_output_tokens":null}'
expect_invalid unknown_budget_state '.roles[3].output_budget.state = "bounded"'
expect_invalid duplicate_schema_tool_id '.roles[1].tool_schema_digest.included_tool_ids += ["GrokBuild:read_file"]'
expect_invalid omitted_ordered_tool '.roles[0].ordered_tool_ids -= ["GrokBuild:task"]'
expect_invalid denied_ordered_tool '.roles[1].ordered_tool_ids += ["GrokBuildHashline:hashline_edit"]'
expect_invalid unallowed_ordered_tool '.roles[1].ordered_tool_ids += ["GrokBuild:task"]'
expect_invalid readonly_hashline_override '.roles[1].allowed_tool_ids += ["GrokBuildHashline:hashline_edit"] | .roles[1].ordered_tool_ids += ["GrokBuildHashline:hashline_edit"] | .roles[1].denied_tool_ids -= ["GrokBuildHashline:hashline_edit"]'
expect_invalid coordinator_bash_escalation '.roles[0].allowed_tool_ids += ["GrokBuild:run_terminal_cmd"] | .roles[0].ordered_tool_ids += ["GrokBuild:run_terminal_cmd"] | .roles[0].denied_tool_ids -= ["GrokBuild:run_terminal_cmd"]'
expect_invalid implementer_scope_escape '.roles[3].mutation_scope.repository = "unrestricted"'
expect_invalid repair_scope_escape '.roles[5].mutation_scope.shell = "assigned_workspace_only"'

printf '%s\n' 'role-toolsets verification: passed v1 positive and negative policy cases'
