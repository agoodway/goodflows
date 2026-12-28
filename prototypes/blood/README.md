# GoodFlows in Blood

This prototype runs local shell jobs, saves the latest summary and can replay
records from the Rust CLI. It does not contact GoodFlows. Only run trusted configs:
jobs execute with your privileges and inherit your environment except for
`GOODFLOWS_*` variables.

Install [Blood 0.0.26](https://github.com/anomalyco/blood/releases/tag/v0.0.26)
and Clang (tested with Clang 19 on Linux x86-64). From the repository root:

```sh
(cd prototypes/blood && blood build --release -o goodflows)
prototypes/blood/goodflows run ci --config prototypes/blood/demo.toml --output stream
prototypes/blood/goodflows last --config prototypes/blood/demo.toml --json
python3 prototypes/blood/check_runner.py
```

The [repo layer](demo.repo.toml) adds `ci` to the [base file](demo.toml).
Run `ci` twice. The second run skips `install`, checks the cached file and
calls `default` again. Remove `prototypes/blood/demo-deps` between runs to
see a restore from the local store instead of a hit in the working tree.

## Resolve config layers and calls

For `ci.toml`, Blood reads `ci.repo.toml` next, then `ci.local.toml` outside
CI. Tables merge by key. Jobs merge by name and keep their order. Lists
such as `steps` and `caches` replace the entire list. Changing the job's
action replaces its previous `command`, `steps` or `workflow`. Use
`--base-only` to ignore both siblings or `--reject-overrides` to exit 2
before running if either would apply. Summaries record the layer decisions.

A job with `workflow = "suite"` calls `suite` once its dependencies and
condition pass. Each call gets its own run ID and settings. `settings.workdir`
resolves relative to the config directory. Child jobs count against both
their own parallelism limit and their ancestors' limits. A waiting call
uses no slot. Blood checks all call targets and cycles before running,
including calls behind false conditions. `last` replays child summaries
before their callers.

## Run local jobs

`run` selects `[[jobs]]` or `[[workflows.default.jobs]]`. Use `run ci` for
`[[workflows.ci.jobs]]`. Each job runs its `command` through `sh -c` in the
configured working directory once all jobs in `depends_on` pass. `timeout_secs` starts
when the job launches. Ctrl-C and SIGTERM stop running process groups and
cancel queued jobs. The CLI exits 130 and 143 respectively.

Set `parallelism` (default 4) and `fail_fast` (default true) in `[settings]`
or `[workflows.ci.settings]`. Override them with `--parallelism N` and
`--no-fail-fast`. Fail-fast skips queued jobs but lets active jobs finish.
Without it, unrelated jobs continue. A failure or timeout returns 1. An
invalid graph returns 2 before any commands start.

Use `[[jobs.steps]]` with an `id` and `command` instead of a job command.
Steps run in order in separate shells. A failed step stops the job. Set `env`
on settings, jobs or steps. A shell `condition` that exits nonzero skips
the job or step. Expression conditions must return a boolean.

Commands can write a JSON object of scalar values to `$GOODFLOWS_OUTPUT`
(64 KiB maximum). The [demo](demo.toml) maps `steps.scan.outputs.changed`
to a job output and reads it as `needs.detect.outputs.changed`. Conditions
can also read `env`, compare values and use `!`, `&&`, `||` and `??`.

Set `partitions` to 1 through 64 or `{ count = 3, strategy = "index" }`.
Each instance gets a one-based `GOODFLOWS_PARTITION` and a shared
`GOODFLOWS_PARTITION_COUNT`. It holds one slot and one timeout across its
conditions and steps. Step outputs stay within the instance. Dependents
wait for every partition to pass.

## Cache local directories

Declare `[[jobs.caches]]` with a `name` and literal workdir-relative directory
`paths`. Blood restores missing directories after the job condition passes.
Only exact hits set `caches.NAME.hit` to true in step conditions and outputs.
`key.values` expressions group entries. Changes to `key.files` or `key.unique`
can restore an older entry unless `fallback = false`. File patterns support
one `*` in the filename and an optional `**/` before it.

Blood saves after a pass, or also after a failure with `save = "always"`.
Set `[cache] write = false` for read-only use or `local = false` to disable
the store. A cache error warns without failing the job. Cache operations
check their own `timeout_secs` (default 300) and cancellation between files.
Copies run synchronously, so large files can delay other jobs and signals.
Avoid concurrent writes to cached paths. Blood refuses symlinks during copies.

The store keeps uncompressed copies per working directory under
`$XDG_CACHE_HOME/goodflows-blood-v1` (default `~/.cache/goodflows-blood-v1`).
It has no eviction or cross-checkout sharing. Keep credentials out of cached
directories. Blood does not read Rust cache archives or contact a remote cache.

## Watch and replay a run

`--output stream` labels live stdout and stderr by job, partition and step.
Terminals stream by default. Redirected text defaults to `--output failures`.
`--json` emits one event per line and ends with a summary in config order.
If a slow reader backs up the queue to 1 MiB, Blood drops live output chunks
and sets `output_dropped` in the summary. Failed jobs retain the last 8 KiB
of each stream. Avoid printing secrets or putting them in output values.

Blood atomically replaces `.goodflows/blood-last/<config filename>.json`
beside the config. `last` returns the saved summary and exit code, even
after cancellation. It reads Rust's `.goodflows/last/` only when there is
no Blood record. With neither record it reports `no_last_run` and exits 2.

## Compare with Rust

Use `demo.toml` rather than this repo's CI config. The prototype lacks
environment profiles, remote reporting and production enforcement options.
To run the same checks against Rust, pass `target/debug/goodflows` to
`check_runner.py` after building the Rust CLI.

Compare `--json` with Rust by parsing each line as a JSON object. The order
of keys can differ. The prototype restores invocation IDs and ordinary rerun
hints, but omits derived log paths, requirement-only retries and the second
full-workflow hint for `--require-complete`. Text mode lists partitions
separately and omits some requirement, log and timing details. Config paths
do not resolve symlinks. Use Rust for production and enforcement decisions.
