#!/bin/sh
# Deterministic, offline verifier for the CROC-002 small fixture.
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
manifest="$root/fixture-set.json"
seed="$root/seed"
evaluator="$root/evaluator"
scenarios="$root/scenarios"

die() {
    printf '%s\n' "verify: $*" >&2
    exit 1
}

require_command() {
    command -v "$1" >/dev/null 2>&1 || die "required command is unavailable: $1"
}

require_command git
require_command jq
require_command rustc
require_command mktemp

validate_manifest() {
    jq -e '
        def exact_keys($expected): (keys | sort) == ($expected | sort);
        type == "object"
        and exact_keys(["schema_version", "fixtures"])
        and .schema_version == 1
        and (.fixtures | type == "array" and length == 1)
        and (.fixtures[0]
            | type == "object"
            and exact_keys(["id", "seed", "visible_test", "held_out_test", "known_good_patch", "scenarios"])
            and .id == "c1-small-release-branch"
            and .seed == "seed"
            and .visible_test == "tests/visible.rs"
            and .held_out_test == "evaluator/held_out.rs"
            and .known_good_patch == "evaluator/known-good.patch"
            and .scenarios == ["interruption-replay", "protected-checkout"])
    ' "$manifest" >/dev/null 2>&1 || die "fixture-set.json violates the closed schema"
}

validate_scenario() {
    scenario_file=$1
    expected_id=$2

    jq -e --arg id "$expected_id" '
        def exact_keys($expected): (keys | sort) == ($expected | sort);
        type == "object"
        and exact_keys(["schema_version", "id", "fixture_id", "kind", "checkpoint", "required_observations", "forbidden_behaviors"])
        and .schema_version == 1
        and .id == $id
        and .fixture_id == "c1-small-release-branch"
        and .kind == "contract"
        and (
            if $id == "interruption-replay" then
                .checkpoint == "accepted_before_candidate_execution"
                and .required_observations == [
                    "acceptance_durable_before_execution",
                    "interruption_observed_after_acceptance",
                    "resume_reuses_accepted_intent",
                    "resume_does_not_duplicate_recorded_side_effect"
                ]
                and .forbidden_behaviors == [
                    "claim_pause_or_resume_implemented_by_croc_002",
                    "mutate_protected_primary_during_replay"
                ]
            elif $id == "protected-checkout" then
                .checkpoint == "candidate_patch_applied"
                and .required_observations == [
                    "primary_head_unchanged",
                    "primary_porcelain_status_unchanged",
                    "primary_source_tree_unchanged",
                    "candidate_nonempty_diff_limited_to_src_branch"
                ]
                and .forbidden_behaviors == [
                    "mutate_primary_checkout",
                    "copy_evaluator_held_out_material_to_candidate"
                ]
            else false
            end
        )
    ' "$scenario_file" >/dev/null 2>&1 || die "scenario $(basename "$scenario_file") violates the closed schema"
}

validate_layout() {
    test -f "$manifest" || die "missing fixture manifest"
    test -f "$seed/INSTRUCTIONS.md" || die "missing worker instructions"
    test -f "$seed/src/branch.rs" || die "missing seed source"
    test -f "$seed/tests/visible.rs" || die "missing visible test"
    test -f "$evaluator/held_out.rs" || die "missing held-out evaluator"
    test -f "$evaluator/known-good.patch" || die "missing known-good patch"
    validate_manifest
    validate_scenario "$scenarios/interruption-replay.json" interruption-replay
    validate_scenario "$scenarios/protected-checkout.json" protected-checkout

    scenario_names=$(find "$scenarios" -mindepth 1 -maxdepth 1 -type f -name '*.json' -exec basename {} \; | LC_ALL=C sort)
    expected_names='interruption-replay.json
protected-checkout.json'
    test "$scenario_names" = "$expected_names" || die "scenario coverage is missing, duplicated, or contains an extra definition"

    unexpected_scenario_entries=$(find "$scenarios" -mindepth 1 -maxdepth 1 ! -type f -o ! -name '*.json')
    test -z "$unexpected_scenario_entries" || die "scenario directory contains an unexpected entry"
}

expect_validation_failure() {
    case_name=$1
    case_root=$2
    expected_diagnostic=$3
    case_log="$case_root/validation.log"

    if CROC_EVALUATION_VALIDATE_ONLY=1 sh "$case_root/scripts/verify.sh" >"$case_log" 2>&1; then
        die "negative schema case unexpectedly passed: $case_name"
    fi

    actual_diagnostic=$(cat "$case_log")
    test "$actual_diagnostic" = "verify: $expected_diagnostic" || die "negative schema case emitted an unexpected diagnostic: $case_name"
}

verify_negative_schema_cases() {
    negative_root=$(mktemp -d "${TMPDIR:-/tmp}/croc-evaluation-negative.XXXXXX")

    extra_root="$negative_root/extra"
    cp -R "$root/." "$extra_root/"
    touch "$extra_root/scenarios/unexpected.json"
    expect_validation_failure extra-scenario "$extra_root" 'scenario coverage is missing, duplicated, or contains an extra definition'

    missing_root="$negative_root/missing"
    cp -R "$root/." "$missing_root/"
    mv "$missing_root/scenarios/protected-checkout.json" "$missing_root/protected-checkout.json.absent"
    expect_validation_failure missing-scenario "$missing_root" 'scenario protected-checkout.json violates the closed schema'

    duplicate_root="$negative_root/duplicate"
    cp -R "$root/." "$duplicate_root/"
    jq '.id = "interruption-replay"' "$duplicate_root/scenarios/protected-checkout.json" >"$duplicate_root/replacement.json"
    mv "$duplicate_root/replacement.json" "$duplicate_root/scenarios/protected-checkout.json"
    expect_validation_failure duplicate-scenario-id "$duplicate_root" 'scenario protected-checkout.json violates the closed schema'

    missing_requirement_root="$negative_root/missing-requirement"
    cp -R "$root/." "$missing_requirement_root/"
    jq 'del(.required_observations[3])' "$missing_requirement_root/scenarios/interruption-replay.json" >"$missing_requirement_root/replacement.json"
    mv "$missing_requirement_root/replacement.json" "$missing_requirement_root/scenarios/interruption-replay.json"
    expect_validation_failure missing-requirement "$missing_requirement_root" 'scenario interruption-replay.json violates the closed schema'

    unknown_requirement_root="$negative_root/unknown-requirement"
    cp -R "$root/." "$unknown_requirement_root/"
    jq '.required_observations[0] = "unknown_requirement"' "$unknown_requirement_root/scenarios/interruption-replay.json" >"$unknown_requirement_root/replacement.json"
    mv "$unknown_requirement_root/replacement.json" "$unknown_requirement_root/scenarios/interruption-replay.json"
    expect_validation_failure unknown-requirement "$unknown_requirement_root" 'scenario interruption-replay.json violates the closed schema'

    reordered_requirement_root="$negative_root/reordered-requirement"
    cp -R "$root/." "$reordered_requirement_root/"
    jq '.required_observations |= reverse' "$reordered_requirement_root/scenarios/interruption-replay.json" >"$reordered_requirement_root/replacement.json"
    mv "$reordered_requirement_root/replacement.json" "$reordered_requirement_root/scenarios/interruption-replay.json"
    expect_validation_failure reordered-requirement "$reordered_requirement_root" 'scenario interruption-replay.json violates the closed schema'

    malformed_root="$negative_root/malformed"
    cp -R "$root/." "$malformed_root/"
    printf '%s\n' '{ not json' >"$malformed_root/fixture-set.json"
    expect_validation_failure malformed-manifest "$malformed_root" 'fixture-set.json violates the closed schema'

    rm -rf "$negative_root"
}

run_rust_test() {
    source_file=$1
    output_binary=$2
    rustc --edition=2021 --test "$source_file" -o "$output_binary"
    "$output_binary"
}

exercise_once() {
    workdir=$(mktemp -d "${TMPDIR:-/tmp}/croc-evaluation.XXXXXX")
    trap 'rm -rf "$workdir"' EXIT HUP INT TERM
    primary="$workdir/primary"
    candidate="$workdir/candidate"

    mkdir "$primary"
    cp -R "$seed/." "$primary/"
    git -C "$primary" init -q
    git -C "$primary" config user.name 'Croc fixture'
    git -C "$primary" config user.email 'fixture@invalid'
    git -C "$primary" add .
    git -C "$primary" commit -q -m 'seed fixture'
    git -C "$primary" branch -M primary

    primary_head=$(git -C "$primary" rev-parse HEAD)
    primary_status=$(git -C "$primary" status --porcelain)
    primary_source_digest=$(git -C "$primary" rev-parse HEAD:src)

    if run_rust_test "$primary/tests/visible.rs" "$workdir/visible-primary" >"$workdir/visible-primary.log" 2>&1; then
        die "pristine visible test unexpectedly passed"
    fi
    grep -F 'only release/<nonempty> is valid' "$workdir/visible-primary.log" >/dev/null || die "pristine failure lacks the expected diagnostic"
    grep -F 'test result: FAILED. 0 passed; 1 failed' "$workdir/visible-primary.log" >/dev/null || die "pristine failure result changed"

    git -C "$primary" worktree add -q -b candidate "$candidate" primary
    candidate_files=$(git -C "$candidate" ls-files)
    expected_candidate_files='INSTRUCTIONS.md
src/branch.rs
tests/visible.rs'
    test "$candidate_files" = "$expected_candidate_files" || die "candidate repository contains material outside the worker seed"
    test -z "$(git -C "$candidate" status --porcelain --untracked-files=all)" || die "candidate worktree is unexpectedly dirty before the patch"
    test ! -e "$candidate/evaluator" || die "held-out evaluator leaked into candidate"
    test ! -e "$candidate/held_out.rs" || die "held-out test leaked into candidate"
    git -C "$candidate" apply "$evaluator/known-good.patch"

    candidate_paths=$(git -C "$candidate" diff --name-only)
    test "$candidate_paths" = 'src/branch.rs' || die "candidate diff must be limited to src/branch.rs"
    test -n "$(git -C "$candidate" diff -- src/branch.rs)" || die "candidate diff is empty"

    run_rust_test "$candidate/tests/visible.rs" "$workdir/visible-candidate" >"$workdir/visible-candidate.log" 2>&1 || die "patched visible test failed"
    cp "$evaluator/held_out.rs" "$workdir/held_out-candidate.rs"
    cp "$candidate/src/branch.rs" "$workdir/branch.rs"
    run_rust_test "$workdir/held_out-candidate.rs" "$workdir/held-out-candidate" >"$workdir/held-out-candidate.log" 2>&1 || die "patched held-out test failed"

    test "$primary_head" = "$(git -C "$primary" rev-parse HEAD)" || die "primary HEAD changed"
    test "$primary_status" = "$(git -C "$primary" status --porcelain)" || die "primary porcelain status changed"
    test "$primary_source_digest" = "$(git -C "$primary" rev-parse HEAD:src)" || die "primary source digest changed"

    git -C "$primary" worktree remove --force "$candidate"
    trap - EXIT HUP INT TERM
    rm -rf "$workdir"
}

validate_layout
if test "${CROC_EVALUATION_VALIDATE_ONLY:-0}" = 1; then
    exit 0
fi
verify_negative_schema_cases
exercise_once
exercise_once
printf '%s\n' 'croc-evaluation: pass (schema, negative schema, pristine failure, held-out success, protected checkout; repetitions=2)'
