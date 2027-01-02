#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
suites=(sprite)
case ${1:-} in
    all)
        if (($# != 1)); then echo 'all runs without test filters' >&2; exit 2; fi
        suites=(tests/*.rs)
        shift ;;
    sprite|remote_cache|secret_provider|gf_review|verification_sessions) suites=("$1"); shift ;;
esac
out=$(mktemp -d "${TMPDIR:-/tmp}/blood-sprite.XXXXXXXX")
trap 'rm -rf "$out"' EXIT
bash cli/sprite-test/build.sh "$out"

manifest=tests/contracts/Cargo.toml
cargo build --manifest-path "$manifest" --locked --message-format=json > "$out/artifacts"
cargo metadata --manifest-path "$manifest" --locked --format-version=1 --filter-platform "$(rustc -vV | sed -n 's/^host: //p')" > "$out/meta"
args=()
for lib in serde_json sha2 flate2 tar libc tempfile toml base64 md5 serde_yaml_ng zstd; do
    pkg=$(jq -er --arg lib "$lib" '.resolve | .root as $root | .nodes[] | select(.id == $root) | .deps[] | select(.name == $lib).pkg' "$out/meta")
    # A build dependency can have a second artifact without the CLI's features.
    path=$(jq -esr --arg pkg "$pkg" 'map(select(.package_id == $pkg and .target.kind == ["lib"])) | max_by(.features | length) | .filenames[] | select(endswith(".rlib"))' "$out/artifacts")
    args+=(--extern "$lib=$path")
done
export CARGO_MANIFEST_DIR=$PWD
CARGO_PKG_VERSION=$(cat cli/VERSION)
export CARGO_PKG_VERSION
for file in "${suites[@]}"; do
    suite=$(basename "$file" .rs)
    case $suite in
        sprite|remote_cache|secret_provider) export CARGO_BIN_EXE_goodflows="$out/goodflows" ;;
        *) export CARGO_BIN_EXE_goodflows="$PWD/cli/goodflows" ;;
    esac
    echo "Testing $suite against $CARGO_BIN_EXE_goodflows"
    rustc --edition=2021 --test "tests/$suite.rs" -L "dependency=$(dirname "$path")" "${args[@]}" -o "$out/suite"
    "$out/suite" --test-threads=4 "$@"
done
