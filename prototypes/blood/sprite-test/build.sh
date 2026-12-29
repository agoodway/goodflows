#!/usr/bin/env bash
set -eu
source_dir=$(realpath "$(dirname "$0")/..")
out=$(realpath -m "${1:?pass a scratch directory}")
mkdir -p "$out"
project=$(mktemp -d "$out/build.XXXXXXXX")
trap 'rm -rf "$project"' EXIT
cp -R "$source_dir"/{src,package.blood,package.lock} "$project/"
cp "$source_dir/sprite-test/hooks.blood.in" "$project/src/sprite_hooks.blood"
(cd "$project" && blood build --dev --all-errors -o "$out/goodflows")
