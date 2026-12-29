#!/usr/bin/env bash
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
tag=v$(cat "$root/prototypes/blood/VERSION")
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || exit 1
cd "${1:?pass the release directory}"

# Check each sidecar against its own file, even when another archive is valid.
archives=()
for prefix in goodflows goodflows-blood; do
  for target in {x86_64,aarch64}-{unknown-linux-gnu,apple-darwin}; do
    file=$prefix-$tag-$target.tar.gz
    sha256sum "$file" | cmp - "$file.sha256"
    archives+=("$file")
  done
done
files=(*.tar.gz *.sha256)
if (( ${#files[@]} != 2 * ${#archives[@]} )); then
  echo 'unexpected release assets' >&2
  exit 1
fi
sed "s/^default_tag=latest$/default_tag=$tag/" "$root/scripts/install.sh" > install.sh
sha256sum "${archives[@]}" install.sh > SHA256SUMS
