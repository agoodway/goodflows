#!/usr/bin/env bash
set -euo pipefail

if [[ $# != 1 || -z $1 ]]; then
  echo "Usage: $0 DIR" >&2
  exit 2
fi
dir=$1
version=0.0.26
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) host=linux-x86_64; sha=48d8559540831112ae35d5699db990eec5176566eee8e3ac29505fd34e62c1e6 ;;
  Linux-aarch64|Linux-arm64) host=linux-arm64; sha=5dfb7513c951b806aa32caf6c2bfedefd07e509571634624f5f27062ad219870 ;;
  Darwin-arm64) host=macos-arm64; sha=d057a989731a975d68da322a5cee546b72dff5a0553ae9a7df0bf3cdbe2bf028 ;;
  *) echo "Unsupported Blood host: $(uname -sm)" >&2; exit 1 ;;
esac

if [[ -x $dir/blood && -d $dir/std-store/k2-std && -f $dir/.blood-sha256 && $(<"$dir/.blood-sha256") == "$sha" ]]; then
  exit 0
fi

mkdir -p "$dir"
tmp=$(mktemp -d "$dir/.blood.XXXXXXXX")
trap 'rm -rf "$tmp"' EXIT
curl --compressed -fsSL --retry 5 -o "$tmp/compiler.tar.gz" \
  "https://github.com/anomalyco/blood/releases/download/v$version/blood-$version-$host.tar.gz"
(
  cd "$tmp"
  echo "$sha  compiler.tar.gz" | shasum -a 256 -c -
)
tar xzf "$tmp/compiler.tar.gz" -C "$dir" blood std-store
echo "$sha" > "$dir/.blood-sha256"
