#!/usr/bin/env bash
# GoodFlows Sprite resume hook (examples/sprites/goodflows.toml). Runs on every
# later prepared run against a fresh source tree. It verifies the persistent
# toolchains and attaches the persistent Cargo caches; it never
# reinstalls the environment implicitly. To rebuild it, destroy the Sprite.
set -euo pipefail
state="${GOODFLOWS_SPRITE_STATE_DIR:?run this as a GoodFlows Sprite hook}"
if [[ ! -f $state/toolchain-env.sh || ! -x $state/blood/blood || ! -d $state/blood/std-store ]]; then
  echo "Missing Blood environment in $state; destroy and recreate this Sprite to rerun setup" >&2
  exit 1
fi
. "$state/toolchain-env.sh"
blood --version
jq --version
rustc --version
cargo --version
# Dependencies only; offline when Cargo.lock is unchanged.
cargo fetch --locked --manifest-path tests/contracts/Cargo.toml
