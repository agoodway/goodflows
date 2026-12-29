# Installing goodflows

The README's [Install](../README.md#install) section has the short version. This page covers the release archives in detail and how to build from source.

## Install, upgrade or roll back

The [installer](../scripts/install.sh) in the repository resolves the latest GitHub release once. The `install.sh` attached to a release defaults to that release's tag. You can also pass a tag explicitly. Run the script again to upgrade or switch implementations:

```bash
bash install.sh                 # use the installer's default version
bash install.sh v0.21.0         # install Blood
bash install.sh v0.20.0         # roll back to the last Rust release
bash install.sh --rust          # shorthand for v0.20.0
```

`--blood` requires a Blood archive even on an older tag. `--rust v0.21.0` fails because that release has no Rust build. A failed download, invalid checksum or wrong CLI version stops the install without replacing the previous binary. The installer needs Bash, curl, tar, cmp and either sha256sum or shasum. It writes to `~/.local/bin` unless you set `GOODFLOWS_INSTALL_DIR` to a different writable directory.

If you used Cargo, keep its copy until you've tried the new one. Put `~/.local/bin` first on `PATH` and check `command -v goodflows`. The installer leaves your config, history, caches and Cargo installation alone.

## Build from source

Install [Blood 0.0.26](https://github.com/anomalyco/blood/releases/tag/v0.0.26), Python 3 and Clang. See [development setup](development.md) for the pinned compiler installer. From the repository root:

```bash
bash scripts/build.sh
mkdir -p ~/.local/bin
install -m 755 cli/goodflows ~/.local/bin/goodflows
```

## Release archives

[GitHub Releases](https://github.com/agoodway/goodflows/releases) has `goodflows-blood-v<VERSION>-<target>.tar.gz` archives starting with v0.21.0. Older Rust releases use `goodflows-v<VERSION>-<target>.tar.gz`. Choose the target for your machine:

- `x86_64-unknown-linux-gnu`
- `aarch64-unknown-linux-gnu`
- `x86_64-apple-darwin`
- `aarch64-apple-darwin`

Each archive has a `.sha256` file next to it. `SHA256SUMS` covers the archives and, when present, `install.sh`. An archive holds `goodflows`, `README.md`, and `LICENSE` at the top level.

Run these in the directory that holds the archive and its `.sha256` file:

```bash
sha256sum -c goodflows-blood-v0.21.0-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf goodflows-blood-v0.21.0-x86_64-unknown-linux-gnu.tar.gz goodflows
mkdir -p ~/.local/bin
install -m 755 goodflows ~/.local/bin/goodflows
```

On macOS, `shasum -a 256 -c` checks the same `.sha256` file.

## glibc on Linux

The [packager](../cli/package_release.py) rejects binaries that require glibc newer than 2.36, the version in Debian 12. There is no musl archive.
