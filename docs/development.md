# Developing goodflows

## Build the CLI

The only CLI implementation is [Blood](../cli/src/). With Clang, Python 3, curl, shasum and tar available, run these commands from the repository root:

```bash
bash scripts/install-blood.sh "$HOME/.local/share/blood"
export PATH="$HOME/.local/share/blood:$PATH"
bash scripts/build.sh
./cli/goodflows --version
```

The installer verifies the pinned compiler and installs its standard library alongside it. The build checks the embedded resources, fetches dependencies and compiles `cli/goodflows` with the lockfile frozen. After changing resources such as the [bundled skills](../skills/) or the Amp plugin, run `python3 cli/refresh_bundle.py` and include the regenerated `cli/src/bundle.blood` with your changes. Rebuild before testing.

## Checks

Run `./cli/goodflows` from the repository root before opening a change request. The [default workflow](../goodflows.toml) checks the bundle and runs Blood lint, then runs the contract tests and the Amp plugin tests in parallel. It uploads run history when `GOODFLOWS_URL` and `GOODFLOWS_API_KEY` are set.

- `./cli/goodflows --jobs test` runs lint and `cli/sprite-test/run.sh all`. The runner needs `jq`, Rust 1.88 or newer and Cargo. It uses [tests/contracts/Cargo.toml](../tests/contracts/Cargo.toml) for test dependencies and runs the suites in `tests/*.rs` against Blood. On Linux, the completion tests also need Zsh, Fish and util-linux `script`. The [nextest reporter](../reporters/nextest/README.md) is a separate Rust project.
- `./cli/goodflows --jobs plugin` runs lint and the plugin tests. Use Node.js 22.18 or newer.

When the README and `docs/` say nothing about a behavior, the code defines it and the tests in [`tests/`](../tests/) pin it.

## Cursor cloud agents

[`.cursor/environment.json`](../.cursor/environment.json) defines the cloud agent environment for this repository. [`.cursor/install.sh`](../.cursor/install.sh) installs Blood after checkout using the version and checksums in [`scripts/install-blood.sh`](../scripts/install-blood.sh).

For toolchains installed in the image, edit the versions and checksums in [`.cursor/Dockerfile`](../.cursor/Dockerfile). Keep them in line with these files:

- `tests/contracts/Cargo.toml` and `reporters/nextest/Cargo.toml` (`rust-version`)
- `scripts/sprite-setup.sh`
- `reporters/exunit/mix.exs`
- `.github/workflows/ci.yml`
- `.github/workflows/reporters.yml`

The next environment build uses the updated file. Nothing in this repository needs a process that stays running, so the environment sets no `start` command.

## Releases

[releasing.md](releasing.md) has the release steps for the CLI and for each reporter.
