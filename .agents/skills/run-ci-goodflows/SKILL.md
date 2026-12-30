---
name: run-ci-goodflows
description: "Use when running GoodFlows checks or reading a goodflows failure in the goodflows CLI repository."
---

# Run CI for goodflows

## What GoodFlows runs

The config is `goodflows.toml` at the repository root. It has one workflow, the default (top-level `[[jobs]]`), with `parallelism = 4` and `fail_fast = true`:

1. `lint` checks the embedded bundle and lints the Blood CLI.
2. `test` runs the Rust contract suites against Blood after `lint`.
3. `plugin` tests the Amp plugin after `lint`.

`[reporting]` names the project `goodflows` with `history = true`, so runs upload when `GOODFLOWS_URL` and `GOODFLOWS_API_KEY` are set.

## Scenarios

Nobody chose scenarios for this repository, so the map is the config.

- **Default: every check, before a commit or a change request.** Follow [development setup](../../../docs/development.md), then build and run this checkout's CLI:

  ```bash
  bash scripts/build.sh
  ./cli/goodflows
  ```

- **Some checks only:** `./cli/goodflows --jobs test` runs `lint` and `test`.

## Run it locally

From the repository root, after `bash scripts/build.sh`:

| Job | Command in the config | Invocation that runs it |
|---|---|---|
| lint | `python3 cli/refresh_bundle.py --check && cd cli && blood lint --frozen` | `./cli/goodflows` |
| test | `cli/sprite-test/run.sh all` | `./cli/goodflows` |
| plugin | `node --test tests/amp-plugin.test.mjs` | `./cli/goodflows` |

## Read a failure

`./cli/goodflows last` prints the last run's report again, and `./cli/goodflows run --failed` reruns the jobs that did not pass. For exit codes, error codes, the `Failures` section, `last`, `run --failed`, detached runs, and the JSON fields, run `./cli/goodflows agents`, which prints the guide for the installed goodflows.

## Green

`./cli/goodflows` passed for the default workflow, as `./cli/goodflows agents` describes.

## Keeping this skill accurate

When `goodflows.toml` changes, the job names and the scenario map, with its default scenario and build line, have to match the config. When the GoodFlows config changes, run `maintain-ci-skill` to keep this skill accurate. Install it with `goodflows skills install`.
