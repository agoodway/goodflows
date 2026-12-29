#!/usr/bin/env bash
# Usage: bash install.sh [--blood|--rust] [vMAJOR.MINOR.PATCH]
set -euo pipefail
default_tag=latest
release=https://github.com/agoodway/goodflows/releases
dest=${GOODFLOWS_INSTALL_DIR:-"$HOME/.local/bin"}
variant=auto
case ${1:-} in
  --rust|--blood) variant=${1#--}; shift ;;
esac
if [[ $variant == rust ]]; then default_tag=v0.20.0; fi
tag=${1-$default_tag}
download=(curl -qfsSL --proto '=https' --proto-redir '=https' --retry 3)
if [[ $tag == latest ]]; then
  url=$("${download[@]}" -o /dev/null -w '%{url_effective}' "$release/latest")
  tag=${url#"$release/tag/"}
fi
if (( $# > 1 )) || [[ ! $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo 'usage: bash install.sh [--blood|--rust] [vMAJOR.MINOR.PATCH]' >&2
  exit 2
fi
# Never infer the variant from a download failure.
if [[ $tag =~ ^v0\.([0-9]|1[0-9])\. || $tag == v0.20.0 ]]; then
  if [[ $variant == auto ]]; then variant=rust; fi
elif [[ $variant == rust ]]; then
  echo "No Rust build for $tag. Use --rust v0.20.0 to roll back." >&2
  exit 2
else
  variant=blood
fi
case $(uname -s)-$(uname -m) in
  Linux-x86_64) target=x86_64-unknown-linux-gnu ;;
  Linux-aarch64|Linux-arm64) target=aarch64-unknown-linux-gnu ;;
  Darwin-x86_64) target=x86_64-apple-darwin ;;
  Darwin-arm64) target=aarch64-apple-darwin ;;
  *) echo 'goodflows requires Linux or macOS on x86-64 or ARM64' >&2; exit 1 ;;
esac
prefix=goodflows
if [[ $variant == blood ]]; then prefix=goodflows-blood; fi
archive=$prefix-$tag-$target.tar.gz
mkdir -p "$dest"
dest=$(cd "$dest" && pwd)
if [[ -d $dest/goodflows ]]; then echo "$dest/goodflows is a directory" >&2; exit 1; fi
stage=$(mktemp -d "$dest/.goodflows.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
cd "$stage"
echo "Installing $archive"
for file in "$archive" "$archive.sha256"; do
  "${download[@]}" -o "$file" "$release/download/$tag/$file"
done
if command -v sha256sum >/dev/null; then
  sha256sum "$archive" | cmp - "$archive.sha256"
else
  shasum -a 256 "$archive" | cmp - "$archive.sha256"
fi
tar -xOzf "$archive" goodflows > goodflows
chmod 755 goodflows
if ! version=$(./goodflows --version) || [[ $version != "goodflows ${tag#v}" ]]; then
  echo "unexpected goodflows version for $tag" >&2
  exit 1
fi
mv -f goodflows "$dest/goodflows"
echo "Installed goodflows $tag ($variant) at $dest/goodflows"
