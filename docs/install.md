# Installing goodflows

The README's [Install](../README.md#install) section has the short version. This page covers the release archives in detail and how to build from source.

## Install, upgrade or roll back

The [installer](../scripts/install.sh) in the repository resolves the latest GitHub release once. The `install.sh` attached to a release defaults to that release's tag. You can also pass a tag explicitly. Run the script again to upgrade or switch implementations:

```bash
bash install.sh                 # use the installer's default version
bash install.sh v0.21.0         # first release that defaults to Blood
bash install.sh --rust          # choose the Rust build instead
bash install.sh v0.20.0         # pin a known Rust release
```

`--blood` requires a Blood archive even on an older tag. A failed download, invalid checksum or wrong CLI version stops the install without replacing the previous binary. The installer needs Bash, curl, tar, cmp and either sha256sum or shasum. It writes to `~/.local/bin` unless you set `GOODFLOWS_INSTALL_DIR` to a different writable directory.

If you used Cargo, keep its copy until you've tried the new one. Put `~/.local/bin` first on `PATH` and check `command -v goodflows`. The installer leaves your config, history, caches and Cargo installation alone.

## Rust from source with Cargo

With Rust 1.88 or newer:

```bash
cargo install --git https://github.com/agoodway/goodflows.git --locked
```

## Release archives

[GitHub Releases](https://github.com/agoodway/goodflows/releases) has archives for Linux and macOS. For Blood, download `goodflows-blood-v<VERSION>-<target>.tar.gz`. For Rust, use `goodflows-v<VERSION>-<target>.tar.gz`. Both builds use these targets:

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

The [Blood packager](../prototypes/blood/package_release.py) and [Rust packager](../scripts/package-release.sh) reject binaries that require glibc newer than 2.36, the version in Debian 12.

The v0.6.0 Linux archives need glibc 2.34. On both `x86_64-unknown-linux-gnu` and `aarch64-unknown-linux-gnu`, the highest versioned glibc symbol is GLIBC_2.34. A later release can need any glibc up to 2.36.

There is no musl archive. For musl, or for a glibc older than the archive needs, build from source on that system:

```bash
cargo build --release --locked
install -m 755 target/release/goodflows ~/.local/bin/goodflows
```
