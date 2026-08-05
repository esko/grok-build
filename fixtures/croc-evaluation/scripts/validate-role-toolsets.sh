#!/bin/sh
# Validate the data-only CROC-005 role policy.  It is intentionally separate
# from runtime presets: C1 owns enforcement and routing.
set -eu

die() {
    printf '%s\n' "role-toolsets: $*" >&2
    exit 1
}

test "$#" -eq 1 || die "usage: validate-role-toolsets.sh ROLE_PROFILE_JSON"
command -v jq >/dev/null 2>&1 || die "jq is required"
command -v sha256sum >/dev/null 2>&1 || die "sha256sum is required"
test -f "$1" || die "role profile is missing"

jq -e '
    def exact_keys($keys): (keys | sort) == ($keys | sort);
    def unique_strings: type == "array" and all(.[]; type == "string" and length > 0) and (length == (unique | length));
    def budget:
      type == "object"
      and exact_keys(["state", "max_output_tokens"])
      and (.state == "not_configured" or .state == "configured_not_enforced" or .state == "enforced")
      and (if .state == "not_configured" then .max_output_tokens == null
           else (.max_output_tokens | type == "number" and floor == . and . > 0)
           end);
    def scope:
      type == "object"
      and exact_keys(["repository", "artifacts", "shell"])
      and (.repository | type == "string")
      and (.artifacts | type == "string")
      and (.shell | type == "string");
    def schema_digest:
      type == "object"
      and exact_keys(["state", "digest", "included_tool_ids"])
      and (.state == "not_available_policy_only" or .state == "available_subset")
      and (.included_tool_ids | unique_strings)
      and (if .state == "not_available_policy_only" then
             .digest == null and (.included_tool_ids == [])
           else (.digest | type == "string" and test("^sha256-v1:[0-9a-f]{64}$"))
           end);
    def role($id): .roles[] | select(.id == $id);
    def readonly($id):
      role($id) as $role
      | ["GrokBuildHashline:hashline_edit", "GrokBuild:search_replace", "OpenCode:write", "GrokBuild:run_terminal_cmd"] as $mutators
      | all($mutators[];
          . as $mutator
          | ($role.allowed_tool_ids | index($mutator) | not)
          and ($role.ordered_tool_ids | index($mutator) | not)
          and ($role.denied_tool_ids | index($mutator)));
    type == "object"
    and exact_keys(["schema_version", "kind", "runtime_enforced", "measurement", "roles"])
    and .schema_version == 1
    and .kind == "croc_role_tool_policy"
    and .runtime_enforced == false
    and (.measurement | type == "object"
        and .prompt_prefix_digest_algorithm == "sha256-v1"
        and .tool_order_digest_algorithm == "sha256-v1"
        and .output_budget_states == ["not_configured", "configured_not_enforced", "enforced"])
    and (.roles | type == "array" and length == 7)
    and ([.roles[].id] | sort == ["coordinator", "explorer", "implementer", "planner", "repair", "reviewer", "ui_navigator_verifier"])
    and all(.roles[];
        type == "object"
        and exact_keys(["id", "upstream_mapping", "prompt_prefix", "prompt_prefix_digest", "ordered_tool_ids", "ordered_tool_digest", "tool_schema_digest", "allowed_tool_ids", "denied_tool_ids", "output_budget", "mutation_scope"])
        and (.id | type == "string" and length > 0)
        and (.upstream_mapping | type == "string" and length > 0)
        and (.prompt_prefix | type == "string" and length > 0)
        and (.prompt_prefix_digest | type == "string" and test("^sha256-v1:[0-9a-f]{64}$"))
        and (.ordered_tool_digest | type == "string" and test("^sha256-v1:[0-9a-f]{64}$"))
        and (.tool_schema_digest | schema_digest)
        and (.ordered_tool_ids | unique_strings)
        and (.allowed_tool_ids | unique_strings)
        and (.denied_tool_ids | unique_strings)
        and (.ordered_tool_ids == .allowed_tool_ids)
        and (([.allowed_tool_ids[], .denied_tool_ids[]] | length) == ([.allowed_tool_ids[], .denied_tool_ids[]] | unique | length))
        and (.output_budget | budget)
        and (.mutation_scope | scope)
    )
    and readonly("coordinator")
    and readonly("explorer")
    and readonly("planner")
    and readonly("reviewer")
    and readonly("ui_navigator_verifier")
    and (role("explorer").tool_schema_digest.state == "available_subset")
    and all(.roles[] | select(.id != "explorer"); .tool_schema_digest == {"state":"not_available_policy_only", "digest":null, "included_tool_ids":[]})
    and (role("coordinator").mutation_scope == {"repository":"none", "artifacts":"none", "shell":"none"})
    and (role("explorer").mutation_scope == {"repository":"none", "artifacts":"none", "shell":"none"})
    and (role("planner").mutation_scope == {"repository":"none", "artifacts":"design_only", "shell":"none"})
    and (role("planner").allowed_tool_ids | index("Croc:artifact_write"))
    and (role("implementer") | (.allowed_tool_ids | index("GrokBuildHashline:hashline_edit")) and (.denied_tool_ids | index("GrokBuild:search_replace")) and (.mutation_scope == {"repository":"assigned_workspace_only", "artifacts":"assigned_workspace_only", "shell":"assigned_workspace_only"}))
    and (role("repair") | (.allowed_tool_ids | index("GrokBuildHashline:hashline_edit")) and (.denied_tool_ids | index("GrokBuild:search_replace")) and (.mutation_scope == {"repository":"assigned_failed_unit_only", "artifacts":"assigned_failed_unit_only", "shell":"original_verification_only"}))
    and (role("reviewer").mutation_scope == {"repository":"none", "artifacts":"finding_only", "shell":"read_only"})
    and (role("ui_navigator_verifier").mutation_scope == {"repository":"none", "artifacts":"ui_evidence_only", "shell":"none"})
' "$1" >/dev/null 2>&1 || die "role profile violates v1 structural policy"

for id in $(jq -r '.roles[].id' "$1"); do
    prompt=$(jq -r --arg id "$id" '.roles[] | select(.id == $id) | .prompt_prefix' "$1")
    prompt_digest=$(jq -r --arg id "$id" '.roles[] | select(.id == $id) | .prompt_prefix_digest' "$1")
    ordered=$(jq -r --arg id "$id" '.roles[] | select(.id == $id) | .ordered_tool_ids | join("\n")' "$1")
    ordered_digest=$(jq -r --arg id "$id" '.roles[] | select(.id == $id) | .ordered_tool_digest' "$1")
    state=$(jq -r --arg id "$id" '.roles[] | select(.id == $id) | .output_budget.state' "$1")
    max=$(jq -r --arg id "$id" '.roles[] | select(.id == $id) | .output_budget.max_output_tokens // "null"' "$1")
    actual_prompt="sha256-v1:$(printf '%s' "$prompt" | sha256sum | cut -d ' ' -f 1)"
    test "$actual_prompt" = "$prompt_digest" || die "$id has a stale prompt-prefix digest"
    actual_ordered="sha256-v1:$(printf '%s' "$ordered" | sha256sum | cut -d ' ' -f 1)"
    test "$actual_ordered" = "$ordered_digest" || die "$id has a stale ordered-tool digest"
    case "$state:$max" in
        not_configured:null|configured_not_enforced:[1-9]*|enforced:[1-9]*) ;;
        *) die "$id has an invalid output-budget state" ;;
    esac
done

printf '%s\n' 'role-toolsets: valid v1 policy'
