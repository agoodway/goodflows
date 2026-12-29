#!/usr/bin/env bash
# Prints the CLI and every reporter package version, failing when
# any is missing. Given a release tag (`$1`), also fails unless the tag names
# the version of what it releases. The CLI and each reporter are versioned on
# their own:
#
#   v<version>                  the CLI, cli/VERSION
#   exunit-reporter-v<version>  the ExUnit reporter, reporters/exunit/mix.exs
#   jest-reporter-v<version>    the Jest reporter, reporters/jest/package.json
#   nextest-reporter-v<version> the nextest reporter, reporters/nextest/Cargo.toml
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
tag="${1:-}"

cli=$(cat "$root/cli/VERSION")
exunit="$(sed -n 's/^  @version "\(.*\)"$/\1/p' "$root/reporters/exunit/mix.exs" | head -n 1)"
jest="$(node -p 'require(process.argv[1]).version' "$root/reporters/jest/package.json")"
nextest="$(sed -n 's/^version = "\(.*\)"$/\1/p' "$root/reporters/nextest/Cargo.toml" | head -n 1)"

echo "cli/VERSION: ${cli:-<missing>}"
echo "reporters/exunit/mix.exs: ${exunit:-<missing>}"
echo "reporters/jest/package.json: ${jest:-<missing>}"
echo "reporters/nextest/Cargo.toml: ${nextest:-<missing>}"
status=0
if [[ ! $cli =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "error: cli/VERSION must contain MAJOR.MINOR.PATCH" >&2
  status=1
fi
if [ -z "$exunit" ] || [ -z "$jest" ] || [ -z "$nextest" ]; then
  echo "error: every version must be set: reporters/exunit/mix.exs (@version), reporters/jest/package.json (version) and reporters/nextest/Cargo.toml (version)" >&2
  status=1
fi
if [ -n "$tag" ]; then
  echo "tag: $tag"
  case "$tag" in
    exunit-reporter-v*) want="$exunit" file="reporters/exunit/mix.exs" prefix="exunit-reporter-v" ;;
    jest-reporter-v*) want="$jest" file="reporters/jest/package.json" prefix="jest-reporter-v" ;;
    nextest-reporter-v*) want="$nextest" file="reporters/nextest/Cargo.toml" prefix="nextest-reporter-v" ;;
    v*) want="$cli" file="cli/VERSION" prefix="v" ;;
    *)
      echo "error: tag $tag is not a release tag (v<version>, exunit-reporter-v<version>, jest-reporter-v<version> or nextest-reporter-v<version>)" >&2
      exit 1
      ;;
  esac
  if [ "$tag" != "$prefix$want" ]; then
    echo "error: tag $tag does not match $file version $prefix$want" >&2
    status=1
  fi
fi
exit "$status"
