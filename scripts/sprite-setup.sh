#!/usr/bin/env bash
# GoodFlows Sprite setup hook (examples/sprites/goodflows.toml). Runs until it
# succeeds once. Jobs source the saved environment because a hook's own
# exports never reach later commands.
set -euo pipefail
state="${GOODFLOWS_SPRITE_STATE_DIR:?run this as a GoodFlows Sprite hook}"
toolchain=1.88.0
export CARGO_HOME="$state/cargo"
export RUSTUP_HOME="$state/rustup"
export PATH="$CARGO_HOME/bin:$PATH"
mkdir -p "$state"

for cmd in clang curl git jq make python3 shasum zsh fish; do
  if ! command -v "$cmd" >/dev/null; then
    sudo apt-get update
    sudo env DEBIAN_FRONTEND=noninteractive apt-get install -y \
      build-essential ca-certificates clang curl git jq python3 libdigest-sha-perl zsh fish
    break
  fi
done
scripts/install-blood.sh "$state/blood"

# A `rustup` found on PATH may be a platform wrapper rather than an
# installation; only the binary in our own CARGO_HOME counts.
if ! "$CARGO_HOME/bin/rustup" --version >/dev/null 2>&1; then
  installer="$(mktemp)"
  trap 'rm -f "$installer"' EXIT
  curl --compressed --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs -o "$installer"
  sh "$installer" -y --no-modify-path --profile minimal --default-toolchain none
  rm -f "$installer"
  trap - EXIT
fi
if ! "$CARGO_HOME/bin/rustup" run "$toolchain" rustc --version >/dev/null 2>&1; then
  "$CARGO_HOME/bin/rustup" toolchain install "$toolchain" --profile minimal --no-self-update
fi

cat > "$state/toolchain-env.sh.tmp" <<ENV
export CARGO_HOME="$CARGO_HOME"
export RUSTUP_HOME="$RUSTUP_HOME"
export RUSTUP_TOOLCHAIN="$toolchain"
export CARGO_TARGET_DIR="$state/target"
export PATH="$state/blood:$CARGO_HOME/bin:\$PATH"
ENV
mv "$state/toolchain-env.sh.tmp" "$state/toolchain-env.sh"

bash scripts/sprite-resume.sh
