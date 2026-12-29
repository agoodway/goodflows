# Releasing goodflows

The release workflow builds the CLI with Blood 0.0.26 and the dependencies in
`cli/package.lock` for Linux and macOS on x86-64 and ARM64. Blood builds both
macOS targets on Apple Silicon and runs the Intel binary under Rosetta.
The Linux packager rejects binaries that need a newer glibc than Debian 12 (2.36).

The CLI and each reporter have their own versions and their own releases, each
from its own tag:

| Tag                           | Releases             | Version in                              |
| ----------------------------- | -------------------- | --------------------------------------- |
| `v<version>`                  | the CLI              | `cli/VERSION`                           |
| `exunit-reporter-v<version>`  | the ExUnit reporter  | `reporters/exunit/mix.exs` (`@version`) |
| `jest-reporter-v<version>`    | the Jest reporter    | `reporters/jest/package.json`           |
| `nextest-reporter-v<version>` | the nextest reporter | `reporters/nextest/Cargo.toml`          |

A CLI release never touches the reporter mirrors, so a reporter only gets a new
version when it changes. The reporters write `test-timings/1`, which every
goodflows release from v0.6.0 accepts. A change to that contract ships as a new
format, not as a reporter release that needs a matching CLI.

## CLI releases

Dispatch **Release** manually to inspect the `cli-release` artifact without
publishing. It contains four `goodflows-blood-v<version>-<target>.tar.gz` archives,
their individual SHA-256 checksums, the version-pinned `install.sh` and `SHA256SUMS`.
Keep the historical v0.20.0 assets available for `bash install.sh --rust`.

When `docs/releases/v<version>.md` exists, the workflow includes it as
`notes.md` in the preview and puts its contents before GitHub's generated notes.

On a tag push the jobs run in this order, and each stops the release if it fails:

1. `verify-versions` checks that the tag matches `cli/VERSION` and tests installation and rollback.
2. `blood` runs the [build and test matrix](../.github/workflows/blood.yml) and `reporters` checks the bundled reporters.
3. `prepare` verifies every expected archive against its sidecar and creates the release artifact.
4. Only a tag push runs `publish`, which verifies the manifest and creates one GitHub release.

To cut a CLI release:

1. Bump `cli/VERSION`. Run `python3 cli/refresh_bundle.py` and `scripts/verify-versions.sh v<version>`. Include the refreshed bundle in the release commit.
2. Review CI on `main`.
3. Push the tag from `main` with `git tag v<version> origin/main`, then
   `git push origin v<version>`.

To test packaging locally on x86-64 Linux, install the [build tools](install.md#build-from-source) and run:

```bash
python3 cli/package_release.py x86_64-unknown-linux-gnu dist
```

## Reporter releases

The Reporter release workflow publishes one reporter to its read-only mirror
(`agoodway/goodflows-exunit-reporter`, `agoodway/goodflows-jest-reporter` or
`agoodway/goodflows-nextest-reporter`). It
pushes the mirror's `main` and a plain `v<version>` tag, so users pin, for
example, `tag: "v0.6.1"`. If you dispatch it manually and choose a reporter, it
runs `mirror-dry-run`, which prints the split and pushes nothing.

On a tag push the jobs run in this order, and each stops the release if it fails:

1. `verify-versions` checks that the tag names that reporter's package version.
2. `mirror-check` runs in the `reporter-mirrors` environment. It checks that the
   reporter's deploy key is set, that the tag names a commit on `main`, and that
   the mirror's `main` is an ancestor of the new split
   (`scripts/mirror-reporters.sh <tag> --verify`). It pushes nothing. Alongside
   it, `reporters` runs the same reporter drift guard as CI.
3. `mirror-reporter` repeats the checks and pushes the mirror's `main` and tag.
   If it fails, fix the cause and use **Re-run failed jobs**.

Tag reporter releases on `main` only. A tag on any other branch fails
`mirror-check`, because the mirror's `main` could not fast-forward to it later.
A fix for an older reporter release ships as its next patch version from `main`.

To cut a reporter release:

1. Bump the reporter's version, which is `@version` in `reporters/exunit/mix.exs`,
   `version` in `reporters/jest/package.json`, or `version` in
   `reporters/nextest/Cargo.toml` (then run `cargo update -p
   goodflows-nextest-reporter` in `reporters/nextest`). Check locally with
   `scripts/verify-versions.sh exunit-reporter-v<version>` (or
   `jest-reporter-v<version>`, `nextest-reporter-v<version>`).
2. Review CI on `main`, including the `reporters` and `release-scripts` jobs.
3. Make sure the `reporter-mirrors` environment, the mirror's deploy key and the
   tag ruleset cover reporter tags.
4. Push the tag from `main`. For example, run
   `git tag jest-reporter-v<version> origin/main`, then
   `git push origin jest-reporter-v<version>`.

### Setting up a new mirror

A reporter's first release needs its mirror set up once. For the nextest
reporter:

1. Create the empty public repository `agoodway/goodflows-nextest-reporter`,
   with no README, license or other initial commit, so its `main` starts at the
   first split.
2. Generate a key pair with
   `ssh-keygen -t ed25519 -N '' -C goodflows-nextest-reporter-mirror -f mirror_key`.
   Add `mirror_key.pub` to the mirror as a deploy key with write access.
3. Add the private half, `mirror_key`, as the secret
   `NEXTEST_REPORTER_DEPLOY_KEY` of the `reporter-mirrors` environment in
   `agoodway/goodflows`, then delete both files.
4. Check that the environment's deployment policy and the tag ruleset allow
   `nextest-reporter-v*` tags.
5. Dispatch Reporter release with `nextest` to dry-run the split.

CI runs `scripts/test-release-scripts.sh`, which checks versions, release assembly,
installation and rollback locally and tests mirrors against local bare repositories.
