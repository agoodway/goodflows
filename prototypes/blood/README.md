# GoodFlows in Blood

This prototype runs local shell jobs and can replay records from the Rust CLI.
It does not write run records or contact GoodFlows. Only run trusted configs:
jobs execute with your privileges and inherit your environment except for
`GOODFLOWS_*` variables.

Install [Blood 0.0.26](https://github.com/anomalyco/blood/releases/tag/v0.0.26)
and Clang (tested with Clang 19 on Linux x86-64). From the repository root:

```sh
(cd prototypes/blood && blood build --release -o goodflows)
prototypes/blood/goodflows run --config prototypes/blood/demo.toml --json
python3 prototypes/blood/check_runner.py
```

## Run local jobs

`run` selects `[[jobs]]` or `[[workflows.default.jobs]]`. Use `run ci` for
`[[workflows.ci.jobs]]`. Each job runs its `command` through `sh -c` in the
config directory once all jobs in `depends_on` pass. `timeout_secs` starts
when the job launches. Ctrl-C and SIGTERM stop running process groups and
cancel queued jobs. The CLI exits 130 and 143 respectively.

Set `parallelism` (default 4) and `fail_fast` (default true) in `[settings]`
or `[workflows.ci.settings]`. Override them with `--parallelism N` and
`--no-fail-fast`. Fail-fast skips queued jobs but lets active jobs finish.
Without it, unrelated jobs continue. A failure or timeout returns 1. An
invalid graph returns 2 before any commands start.

`--json` emits one final summary in config order. Failed jobs include up to
8 KiB per output stream. There are no live events, config layers or remote
features. The runner rejects unsupported options such as `condition`, `steps`
and `[reporting]`, so use `demo.toml` rather than this repo's CI config.
To run the same checks against Rust, pass `target/debug/goodflows` to
`check_runner.py` after building the Rust CLI.

## Replay a Rust run

```sh
prototypes/blood/goodflows last
prototypes/blood/goodflows last --json --config goodflows.toml
```

Use a project where `goodflows run` has already saved a record. Both forms
return the original exit code, so a failed run still exits nonzero. Without
a record, the prototype reports `no_last_run` and exits 2.

Compare `--json` with Rust by parsing each line as a JSON object. The order
of keys can differ. The prototype restores invocation IDs and ordinary rerun
hints, but omits derived log paths, requirement-only retries and the second
full-workflow hint for `--require-complete`. Text mode lists partitions
separately and omits some requirement, log and timing details. Config paths
do not resolve symlinks. Use Rust for production and enforcement decisions.
