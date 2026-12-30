#!/usr/bin/env bash
# Fetch dependencies for the workflows in goodflows.toml, the Sprite example,
# and reporters/fixtures/goodflows.toml. Idempotent: a second run refreshes
# the same lockfiles and does not change versions.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

scripts/install-blood.sh "${CARGO_HOME:-$HOME/.cargo}/bin"
scripts/build.sh
cargo fetch --locked --manifest-path tests/contracts/Cargo.toml
cargo build --locked --manifest-path reporters/nextest/Cargo.toml

# The nextest reporter fixture runs cargo-nextest.
if ! cargo nextest --version >/dev/null 2>&1; then
  curl --compressed -LsSf https://get.nexte.st/latest/linux | tar zxf - -C "${CARGO_HOME:-$HOME/.cargo}/bin"
fi

# Hex and rebar live in the agent's home. The reporter itself has no Hex
# packages; the fixture depends on it with `only: :test`.
mix local.hex --force
mix local.rebar --force

(
  cd reporters/exunit
  MIX_ENV=test mix deps.get
  MIX_ENV=test mix deps.compile
)

(
  cd reporters/fixtures/exunit
  MIX_ENV=test mix deps.get
  MIX_ENV=test mix deps.compile
)

(
  cd reporters/fixtures/jest
  npm ci --no-audit --no-fund
)
