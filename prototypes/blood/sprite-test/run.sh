#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../../.."
suites=(sprite)
case ${1:-} in
    all)
        if (($# != 1)); then echo 'all runs without test filters' >&2; exit 2; fi
        suites=(tests/*.rs)
        shift ;;
    sprite|remote_cache|secrets) suites=("$1"); shift ;;
esac
out=$(mktemp -d "${TMPDIR:-/tmp}/blood-sprite.XXXXXXXX")
trap 'rm -rf "$out"' EXIT
bash prototypes/blood/sprite-test/build.sh "$out"

# Use Cargo's selected dependencies, but point env!("CARGO_BIN_EXE_goodflows")
# at Blood without replacing Cargo's own binary.
cargo build --locked --message-format=json > "$out/artifacts"
cargo metadata --locked --format-version=1 --filter-platform "$(rustc -vV | sed -n 's/^host: //p')" > "$out/meta"
args=()
for lib in serde_json sha2 flate2 tar libc tempfile toml base64 md5 serde_yaml_ng zstd; do
    pkg=$(jq -er --arg lib "$lib" '.resolve | .root as $root | .nodes[] | select(.id == $root) | .deps[] | select(.name == $lib).pkg' "$out/meta")
    # A build dependency can have a second artifact without the CLI's features.
    path=$(jq -esr --arg pkg "$pkg" 'map(select(.package_id == $pkg and .target.kind == ["lib"])) | max_by(.features | length) | .filenames[] | select(endswith(".rlib"))' "$out/artifacts")
    args+=(--extern "$lib=$path")
done
export CARGO_MANIFEST_DIR=$PWD
CARGO_PKG_VERSION=$(jq -er '.resolve.root as $root | .packages[] | select(.id == $root).version' "$out/meta")
export CARGO_PKG_VERSION
for file in "${suites[@]}"; do
    suite=$(basename "$file" .rs)
    case $suite in
        sprite|remote_cache|secrets) export CARGO_BIN_EXE_goodflows="$out/goodflows" ;;
        *) export CARGO_BIN_EXE_goodflows="$PWD/prototypes/blood/goodflows" ;;
    esac
    echo "Testing $suite against $CARGO_BIN_EXE_goodflows"
    rustc --edition=2021 --test "tests/$suite.rs" -L "dependency=$(dirname "$path")" "${args[@]}" -o "$out/suite"
    if [[ $suite == sprite && ${#suites[@]} -gt 1 ]]; then
        # Run the known divergence separately. A different panic, another
        # failure or even a return to printing credentials must fail CI.
        case_name=remote_run_snapshots_prepares_executes_and_collects
        "$out/suite" --test-threads=4 --exact --skip "$case_name"
        status=0
        "$out/suite" --exact "$case_name" > "$out/redaction" 2>&1 || status=$?
        if [[ $status != 101 ]] || ! grep -Fxq '  left: "[redacted]||configured"' "$out/redaction" ||
           ! grep -Fxq ' right: "sentinel-secret-7f3a9c \"quoted\" $(x) ;\nline2||configured"' "$out/redaction"; then
            cat "$out/redaction"
            exit 1
        fi
        echo "Expected difference: $case_name redacts the forwarded credential"
    else
        "$out/suite" --test-threads=4 "$@"
    fi
done
