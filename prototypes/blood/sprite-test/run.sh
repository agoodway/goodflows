#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../../.."
suite=sprite
case ${1:-} in
    sprite|remote_cache|secrets) suite=$1; shift ;;
esac
out=$(mktemp -d "${TMPDIR:-/tmp}/blood-sprite.XXXXXXXX")
trap 'rm -rf "$out"' EXIT
bash prototypes/blood/sprite-test/build.sh "$out"

# Use Cargo's selected dependencies, but point env!("CARGO_BIN_EXE_goodflows")
# at the private executable without replacing Cargo's own binary.
cargo test --locked --test "$suite" --no-run --message-format=json > "$out/artifacts"
cargo metadata --locked --format-version=1 --filter-platform "$(rustc -vV | sed -n 's/^host: //p')" > "$out/meta"
args=()
for lib in serde_json sha2 flate2 tar libc tempfile toml base64 md5; do
    pkg=$(jq -er --arg lib "$lib" '.resolve | .root as $root | .nodes[] | select(.id == $root) | .deps[] | select(.name == $lib).pkg' "$out/meta")
    # A build dependency can have a second artifact without the CLI's features.
    path=$(jq -esr --arg pkg "$pkg" 'map(select(.package_id == $pkg and .target.kind == ["lib"])) | max_by(.features | length) | .filenames[] | select(endswith(".rlib"))' "$out/artifacts")
    args+=(--extern "$lib=$path")
done
export CARGO_MANIFEST_DIR=$PWD CARGO_BIN_EXE_goodflows="$out/goodflows"
CARGO_PKG_VERSION=$(jq -er '.resolve.root as $root | .packages[] | select(.id == $root).version' "$out/meta")
export CARGO_PKG_VERSION
rustc --edition=2021 --test "tests/$suite.rs" -L "dependency=$(dirname "$path")" "${args[@]}" -o "$out/suite"
"$out/suite" --test-threads=4 "$@"
