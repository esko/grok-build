#!/bin/sh
# Emit the deterministic CROC-003 telemetry envelope into a caller-provided bundle.
set -eu

root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
observation="$root/telemetry/fixture-observation-v1.json"
fixture_verifier="$root/scripts/verify.sh"
validator="$root/scripts/validate-telemetry.sh"

die() {
    printf '%s\n' "emit: $*" >&2
    exit 1
}

require_command() {
    command -v "$1" >/dev/null 2>&1 || die "required command is unavailable: $1"
}

test "$#" -eq 1 || die "usage: emit-telemetry.sh OUTPUT_DIRECTORY"
require_command jq
require_command mktemp
require_command sha256sum

test -f "$observation" || die "missing fixed fixture observation"
test -f "$fixture_verifier" || die "missing CROC-002 verifier"
test -f "$validator" || die "missing telemetry validator"
test -d "$1" || die "output directory must already exist"

bundle=$(CDPATH= cd -- "$1" && pwd -P)
test -z "$(find "$bundle" -mindepth 1 -maxdepth 1 -print -quit)" || die "output directory must be empty"

artifact_dir="$bundle/artifacts"
artifact_path="$artifact_dir/croc-002-verification.txt"
artifact_tmp=$(mktemp "$bundle/.croc-telemetry-artifact.XXXXXX")
envelope_tmp=$(mktemp "$bundle/.croc-telemetry-envelope.XXXXXX")

if ! sh "$fixture_verifier" >"$artifact_tmp" 2>&1; then
    die "CROC-002 verifier failed"
fi

mkdir "$artifact_dir"
mv "$artifact_tmp" "$artifact_path"
artifact_sha256=$(sha256sum "$artifact_path" | cut -d ' ' -f 1)

jq --arg artifact_sha256 "$artifact_sha256" '
    . + {
        artifacts: [
            {
                id: "croc-002-verification",
                kind: "verification_output",
                path: "artifacts/croc-002-verification.txt",
                media_type: "text/plain; charset=utf-8",
                sha256: $artifact_sha256
            }
        ]
    }
' "$observation" >"$envelope_tmp" || die "could not render envelope"
mv "$envelope_tmp" "$bundle/envelope.json"

sh "$validator" "$bundle" >/dev/null || die "emitted envelope did not validate"
printf '%s\n' 'croc-telemetry: emitted v1 synthetic fixture bundle'
