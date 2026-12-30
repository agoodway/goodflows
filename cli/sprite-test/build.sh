#!/usr/bin/env bash
set -eu
source_dir=$(realpath "$(dirname "$0")/..")
out=$(realpath -m "${1:?pass a scratch directory}")
mkdir -p "$out"
project=$(mktemp -d "$out/build.XXXXXXXX")
trap 'rm -rf "$project"' EXIT
cp -R "$source_dir"/{src,package.blood,package.lock} "$project/"
cp "$source_dir/sprite-test/hooks.blood.in" "$project/src/contract_hooks.blood"
# The fixture reads environment variables and pause files. Grant those
# effects only to the private copy, keeping release signatures minimal.
for file in "$project"/src/{secret_provider,sprite_*}.blood; do
    sed -E '
        /^priv fn (resolve_secrets|read_secrets|agent_reconcile|agent_submit|agent_logs|export_live|sprite_follow|runner_fetch|supervisor_serve)\(/s/needs \{ /needs { std.sys.Env, /
        /^priv fn (sprite_destroy|supervisor_request)\(/s/needs \{ /needs { std.sys.Env, std.sys.Fs, /
        /^priv fn worker_spawn\(/s/needs \{ /needs { std.sys.Env, std.sys.Clock, /
        /^priv fn (snapshot_files|sprite_snapshot)\(/s/needs \{ /needs { std.sys.Clock, /
    ' "$file" > "$file.tmp"
    mv "$file.tmp" "$file"
done
(cd "$project" && blood build --dev --all-errors -o "$out/goodflows")
