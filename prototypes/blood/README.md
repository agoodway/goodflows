# GoodFlows in Blood

The v0.21.0 installer selects Blood by default. Blood runs local jobs, saves the latest summary and can replay or retry
records from the Rust CLI. Remote reporting requires `[reporting]`. Only run
trusted configs. Jobs execute with your privileges and inherit your environment
except for `GOODFLOWS_*` variables and the configured reporting and cache tokens.

Install [Blood 0.0.26](https://github.com/anomalyco/blood/releases/tag/v0.0.26)
and Clang (tested with Clang 19 on Linux x86-64). From the repository root:

```sh
(cd prototypes/blood && blood pkg fetch && blood build --release --frozen -o goodflows)
prototypes/blood/goodflows run ci --config prototypes/blood/demo.toml --output stream
prototypes/blood/goodflows last --config prototypes/blood/demo.toml --json
python3 prototypes/blood/check_init.py
python3 prototypes/blood/check_migrate.py
python3 prototypes/blood/check_inspection.py
python3 prototypes/blood/check_config_show.py
python3 prototypes/blood/check_runner.py
python3 prototypes/blood/check_detach.py
python3 prototypes/blood/check_timings.py
python3 prototypes/blood/check_logs.py
python3 prototypes/blood/check_remote_history.py
python3 prototypes/blood/check_cr.py
python3 prototypes/blood/check_cr_sync.py
python3 prototypes/blood/check_cr_actions.py
python3 prototypes/blood/check_resolution.py
# Build the Rust reference first with cargo build.
python3 prototypes/blood/check_history.py target/debug/goodflows
python3 prototypes/blood/check_bundle.py target/debug/goodflows
python3 prototypes/blood/check_mcp.py target/debug/goodflows
python3 prototypes/blood/check_sprite.py target/debug/goodflows
python3 prototypes/blood/check_uploads.py target/debug/goodflows
python3 prototypes/blood/check_change_store.py target/debug/goodflows
python3 prototypes/blood/check_change_read.py
python3 prototypes/blood/check_change_board.py
python3 prototypes/blood/check_change_local.py
python3 prototypes/blood/check_change_archive.py
python3 prototypes/blood/check_features_policy.py
python3 prototypes/blood/check_reporting.py
python3 prototypes/blood/check_local_cache.py prototypes/blood/goodflows target/debug/goodflows
python3 prototypes/blood/check_remote_cache.py
python3 prototypes/blood/check_cache_workers.py
```

The [repo layer](demo.repo.toml) adds `ci` to the [base file](demo.toml).
Run `ci` twice. The second run skips `install`, checks the cached file and
calls `default` again. Remove `prototypes/blood/demo-deps` between runs to
see a restore from the local store instead of a hit in the working tree.

## Build release archives without Rust

From the repository root, choose the target for your host. The packager
requires Python 3, Blood 0.0.26 and Clang. It checks the generated bundle,
lints the package and builds against `package.lock`. It rejects fixture
binaries, wrong architectures and Linux builds that need glibc newer than
2.36. Linux needs `readelf` and macOS needs `lipo`.

```sh
python3 prototypes/blood/package_release.py x86_64-unknown-linux-gnu dist
python3 prototypes/blood/check_sprite.py --release-dir dist
```

The other targets are `aarch64-unknown-linux-gnu`, `aarch64-apple-darwin`
and `x86_64-apple-darwin`. Cross-compiling requires a matching linker and
sysroot. The first command writes `goodflows-blood-v<VERSION>-<target>.tar.gz`
and its `.sha256` file. It never publishes them. The second command runs
on Linux and tests the native archive with a local release server and fake
Sprite. Neither command needs Cargo or a Rust executable.

## Release checks in CI

[Blood release checks](../../.github/workflows/blood.yml) runs on pull
requests, pushes to `main`, manual dispatch and calls from Release. Each job
verifies the compiler checksum, packages one target, checks the archive
checksum and runs the extracted CLI. Both macOS builds use Apple Silicon
hosts. Rosetta runs the Intel executable. Both Linux jobs test downloads
and cache reuse with a local Sprite fixture.

The [Release workflow](../../.github/workflows/release.yml) requires these
checks before publishing Blood and Rust together. A manual Release run
produces the same `cli-release` artifact without publishing. See the
[installer and rollback instructions](../../docs/install.md).

## Rust compatibility audit

The v0.21.0 Linux parity check runs 834 Rust integration tests. The
release build runs 659 tests. The other 175 use a private build so the
fixtures can pause workers, shorten timeouts and shrink multipart transfers.

| Suites | Passed |
| --- | ---: |
| Runner, scheduling, steps, workflows and requirements | 141/141 |
| Config layers, inspection and last run | 45/45 |
| Local caches | 32/32 |
| Detached runs | 8/8 |
| Initialization | 18/18 |
| Secrets, private test build | 22/22 |
| Output | 34/34 |
| History and config show | 39/39 |
| Schema, agents and process handling | 86/86 |
| Change requests | 70/70 |
| Remote cache, private test build | 48/48 |
| Reporting | 108/108 |
| Stored changes | 78/78 |
| Sprite, private test build | 104/105 |

`remote_run_snapshots_prepares_executes_and_collects` expects a forwarded
value in plaintext in `job_output`. Blood prints `[redacted]`. The release
check in `check_sprite.py` compares a digest from the job with the original
value's digest and checks that the output and collected files omit the value.

To reproduce the Linux x86-64 parity job, build or extract the release
binary at `prototypes/blood/goodflows`. With Blood, Rust 1.88.0 and `jq`
installed, run these commands from the repository root:

```sh
prototypes/blood/sprite-test/run.sh all
python3 prototypes/blood/check_bundle.py target/debug/goodflows
python3 prototypes/blood/check_mcp.py target/debug/goodflows
python3 prototypes/blood/check_sprite.py target/debug/goodflows
```

`all` discovers `tests/*.rs` and builds a temporary CLI for `sprite`,
`remote_cache` and `secrets` only. It runs the redaction case separately
and requires the exact mismatch above. A return to plaintext fails CI.
Pass a single private suite name instead of `all` to see the unmodified
Rust test result, including the nonzero exit for `sprite`.

## Read formats and install project skills offline

`goodflows schema list` shows six file formats and their validators.
`goodflows schema show review-policy` accepts the name alone or a version
such as `review-policy/1`. For `qa-scenarios/2`, add `--source intent` or
`--source diff`. Both commands accept `--json`. `goodflows agents` prints
the bundled Rust reference guide as text. See the [Sprite limits](#run-on-a-sprite)
below before using that guide with Blood.

`goodflows skills install` writes eight skills into the current project.
It detects the harness from the environment and defaults to `.agents/skills`.
Claude Code uses `.claude/skills` and Grok uses `.grok/skills`. If detected
harnesses disagree, pass `--harness amp|claude|codex|cursor|gemini|grok|opencode|t3`.
Amp also installs `.amp/plugins/goodflows.ts`.

`goodflows skills update` replaces bundled files in each existing installation,
removes the retired `gf-change-explore` directory and refreshes an existing
Amp plugin. Both commands maintain a marked formats block in `AGENTS.md`
and, for Claude, `CLAUDE.md` unless it imports `@AGENTS.md`. They report
changed guidance files and written skills with `--json`. Blood refuses linked
skill directories and guidance files. Amp plugin directories may link within
the project. A plugin write failure leaves the installed skills in place.

Edit Blood's help, schema index and MCP catalog in `src/catalog.blood`.
After changing `VERSION`, `schema_rules.json`, `skills.txt`, the listed
skills, the shared agent guide, the formats block in `AGENTS.md` or the
Amp plugin, run `python3 prototypes/blood/refresh_bundle.py` from the
repository root. Use `--check` to detect stale `src/bundle.blood` without
writing it. `check_bundle.py` and `check_mcp.py` accept an optional Rust
binary for comparison.

## Connect an agent over MCP

Start the server in a trusted project. For clients that use `mcpServers`,
replace the example path with the absolute path to the Blood binary:

```json
{
  "mcpServers": {
    "goodflows": {
      "command": "/path/to/prototypes/blood/goodflows",
      "args": ["mcp", "--base-only"]
    }
  }
}
```

The server reads and writes newline-delimited JSON-RPC over stdio. Use MCP
`2025-06-18` or `2025-11-25`. Blood's MCP library negotiates older client
versions differently from Rust. Each tool runs the same Blood binary with
stdin closed to project commands. The server accepts up to 32 concurrent calls.

`--base-only` ignores repo and local overrides. Use `--reject-overrides` to
fail if either exists, or omit both flags to apply layers. The server enforces
its choice on `list`, `validate` and `run`. A call can replace the server's
`--config` path, so these flags do not restrict which files an agent can run.

Use `list` and `validate` to inspect the project without running jobs. `run`
returns the verdict and bounded failure excerpts, including failures in called
workflows. A failed check is a result with `passed: false`. A command that
could not run, such as a bad job selection, returns a tool error. `last`
replays the previous result.

For long checks, call `run` with `{"detach":true}`. Pass its `run_id` to
`status`, `wait` or `cancel`. `wait` defaults to 60 seconds and returns
progress if the run is still active. Closing the connection cancels foreground
commands. Detached runs continue until they finish or a client cancels them.

## Start a project

With the Blood binary on your `PATH`, run `goodflows init` in the project
root. It writes `goodflows.toml` without running any project commands.
If multiple markers exist, choose one with `--template`.

| Marker | Template | Checks |
| --- | --- | --- |
| `Cargo.toml` | `rust` | Format, Clippy, tests and docs |
| `mix.exs` | `elixir` | Format, compile and test with `MIX_ENV=test` |
| `go.mod` | `go` | Format, vet and test |
| `package.json` | `node` | Declared `format:check`, `lint`, `typecheck`, `check`, `test` and `build` scripts |
| None | `generic` | A placeholder that fails until you replace it |

Node uses the lockfile to select npm, pnpm, Yarn or Bun. Without a lockfile
it uses npm. Conflicting managers or missing check scripts stop generation.

To put jobs in a named workflow and keep the config in a subdirectory:

```sh
goodflows init --template rust --workflow ci --config checks/ci.toml
goodflows run ci --config checks/ci.toml --dry-run
```

The generated `workdir` points back to the project root. Blood prompts
before replacing an existing file. Without a terminal it exits 2 with
`config_exists` unless it receives a complete `y` or `yes` answer or you
pass `--force`. Use `--json` for a machine-readable result.

For a guided setup, run `goodflows init --interactive` in a terminal.
Choose a template, workflow name and parallelism. The generic template
also accepts a check command. `--template` and `--workflow` skip those
questions. Blood previews the TOML and waits for `yes` or `y` before
creating directories or writing the file, even with `--force`. Enter or
EOF at the final prompt cancels. With `--json`, prompts and the preview go
to stderr and stdout contains one result.

## Migrate a hidden config

Run `goodflows migrate --dry-run` in the directory containing
`.goodflows.toml` to see the filenames. `goodflows migrate` copies it to
`goodflows.toml` and copies any `.goodflows.repo.toml` and
`.goodflows.local.toml` to their matching visible names. Both commands
accept `--json` and validate the CI and local plans without running jobs.

Blood keeps the originals and copies each file byte for byte. It refuses
symlinks and existing destinations, including conflicting override files.
The filesystem must support hard links. After migration the visible config
takes precedence. Check that Git ignores `goodflows.local.toml` before
staging changes. The command doesn't change Git settings or move run records.

## Copy earlier Blood runs into Rust storage

Preview with `goodflows migrate --storage --dry-run --log-dir logs`. Remove
`--dry-run` to copy the last run for the selected config, finalized report
folders for its project and completed logs for workflows in that config.
Omit `--log-dir` to skip logs. Use `--config PATH` to select another config
and `--json` for a list of sources and destinations.

The command leaves originals and existing destinations alone. It never runs
jobs or uploads reports. If a write fails, earlier copies can remain. Rerun
the command to copy missing entries. Use the new report directory for retries:
the old copy won't see new acknowledgements. Old local history files remain
readable in place. Detached workers keep their own state.

## Enable Tab completion

Run the line for your shell to enable completions in the current session:

```sh
source <(goodflows completions bash)  # Bash
source <(goodflows completions zsh)   # Zsh
goodflows completions fish | source   # Fish
```

Keep the Blood binary on `PATH` as `goodflows` and put the command first.
Tab after `goodflows run ` suggests workflows. After `run ci --jobs ` or
`--require-passed ` it suggests jobs in `ci`, including after a comma.
`--env` suggests profiles. `status` and `wait` complete detached run IDs;
`cancel` omits finished runs. Put `--config PATH` before the value you're
completing to use another config.

Suggestions read local files without running jobs or fetching secrets.
Blood skips names with spaces or shell metacharacters and ignores config
layers over 1 MiB for completion. Static flags and paths still work without
a config. To exercise Tab in all three shells, install them and util-linux `script`, then run
`python3 prototypes/blood/check_completions.py` from the repository root.

## Inspect a workflow without running it

```sh
prototypes/blood/goodflows validate --config prototypes/blood/demo.toml
prototypes/blood/goodflows list --workflows --config prototypes/blood/demo.toml
prototypes/blood/goodflows list default --jobs=test --env=small --config prototypes/blood/demo.toml
prototypes/blood/goodflows run ci --dry-run --env=small --config prototypes/blood/demo.toml --json
```

With named workflows, `validate` checks every workflow and environment. Name
a workflow to check a selection with `--jobs`, or use `--env` to check one
profile. Invalid configs exit 2. Blood groups common job and dependency
errors in the JSON `problems` array. Some other errors stop at the first fault.

`list --workflows` summarizes the workflows and their effective settings.
`list` shows each selected job once, including dependencies that the planner
added. In the example above, `test` needs `detect` and has two partitions.
Blood's `run --dry-run` expands both partitions and shows which ones `join`
waits for. It includes each reachable child workflow definition once. The
plan follows declaration order, not a predicted start order.

All three commands accept `--json`. They can read local timing files and
show assignments. They never execute commands or conditions, fetch secrets,
access cache stores, send reports or save runs. A dry run cannot confirm
credentials, cache hits or condition outcomes. Inspection prints secret
names only, but commands and plain `env` values appear as written.

## Resolve config layers and calls

`goodflows config show` prints the merged TOML. Add `--sources` to see
which file supplied each setting, which layers Blood skipped and which
jobs must pass. `--json` includes the merged config and reporting status.
Blood shows whether the URL and token variables are set, without printing
their values. Literal values in the TOML are visible.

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
`[[workflows.ci.jobs]]`. Jobs start in the configured working directory once
all jobs in `depends_on` pass. Blood checks working directories before starting
any commands, including directories in unselected profiles. `timeout_secs` starts
when the job launches. Ctrl-C and SIGTERM stop running process groups and
cancel queued jobs. The CLI exits 130 and 143 respectively.

Bare `goodflows` runs the default workflow. Use `-c PATH` to select a config.
Set `parallelism` and `fail_fast` (default true) in `[settings]` or
`[workflows.ci.settings]`. Omitted or zero parallelism uses the available
CPU count. Override the settings with `-p N` (`--parallelism N`),
`--fail-fast` or `--no-fail-fast`. Fail-fast skips queued jobs but lets active jobs finish.
Without it, unrelated jobs continue. A failure or timeout returns 1. An
invalid graph returns 2 before any commands start.

Use `[[jobs.steps]]` with an `id` and `command` instead of a job command.
Steps run in order in separate processes. A failed step stops the job. Set `env`
on settings, jobs or steps. Commands use `sh -c` by default. Set `shell = false`
to run a program directly. Quotes group arguments, but `$HOME`, `*` and `|`
stay literal. Steps inherit the job's `shell` setting unless they override it.
Shell conditions always use `sh -c`. A nonzero exit skips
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

## Balance test files by past duration

`goodflows timings first.jsonl second.jsonl --json` analyzes local
`test-timings/1` reports without a config or server. Omit `--json` for a
list of the ten slowest test executions and average time per file. Blood
sums timed tests in each file, then averages those sums over the reports
that measured that file. It counts finished tests in incomplete reports
and skips byte-identical reports. Each input can contain up to 100,000
records and 32 MiB. Use reports from the same suite and checkout layout.

The `timings` strategy is a Blood extension. Give it the current file list
and optional report paths relative to the job's working directory:

```toml
[[jobs]]
name = "test"
command = '''python3 -c 'import json, os; os.execvp("pytest", ["pytest", "--", *json.loads(os.environ["GOODFLOWS_PARTITION_FILES"])])' '''

[jobs.partitions]
strategy = "timings"
count = 2
files = ["tests/test_api.py", "tests/test_cli.py", "tests/test_db.py"]
timings = ["first.jsonl", "second.jsonl"]
```

The command must read `GOODFLOWS_PARTITION_FILES`, a JSON array of at most
64 KiB. Blood assigns each listed file once, longest first, to the partition
with the lowest estimated total. File names must match the report exactly.
New files get the upper median of known durations. With no matching history,
each file gets one unit and Blood distributes them by name in round-robin
order. Omit `timings` for the first run. A missing or invalid input, duplicate
file or fewer files than partitions stops planning before any command runs.
Use `last --json` to inspect each result's `assignment.files` and
`assignment.estimated_us`. These estimates exclude runner startup time.

## Select jobs and enforce requirements

`run ci --jobs checks` runs `checks` and its dependency `prepare` in the demo.
Use comma-separated names to select several jobs. Each selected job runs all
its partitions. A workflow call still runs the child workflow in full.

Set `require_passed = ["prepare"]` under `[workflows.ci]` or add
`--require-passed prepare` to the command. A required job must run work and
pass every partition. A skipped partition or a job that skipped every step
can make the run exit 1 even when no command failed. A selected run lists
omitted configured requirements in `out_of_scope`. It rejects an explicit
CLI requirement outside the selection.

Use `--require-complete` for a full run with required jobs. Use
`--no-require-passed` for a diagnostic run that skips enforcement, including
in called workflows. With history enabled, `--require-reporting` makes an
otherwise successful run exit 1 if the server does not acknowledge delivery.

`run --failed` retries failures, timeouts and unmet jobs from the last
record, including blocked dependents and prerequisites. It keeps the previous
profile, config mode and reporting requirement. If the configured required
jobs changed, run the full workflow again. Jobs skipped solely by fail-fast
do not count as blocked dependents.

Failed local runs, `last` and `wait` show a `rerun_command` for the root
workflow. If you used `--require-complete`, `rerun_workflow_command` also
shows how to repeat the full check. The selective retry drops that flag and
keeps only CLI requirements in its selection. An explicit `--config` keeps
its original spelling in both commands. Blood follows config symlinks before
looking for overrides, resolving job directories or saving run records.

## Select a profile and supply credentials

Add `--env small` to the demo run to run two test partitions one at a time.
The profile applies to called workflows too. CLI flags override profile settings,
which override workflow settings and then root defaults. `env` merges by key.
Commands see the selected name in `GOODFLOWS_ENVIRONMENT`.

```toml
[settings.secrets]
DATABASE_URL = "op://dev/postgres/url"

[environments.ci.settings.secrets]
DATABASE_URL = "op://ci/postgres/url"

[[jobs]]
name = "integration"
secrets = ["DATABASE_URL"]
command = 'test -n "$DATABASE_URL"'
```

Blood runs `op read --no-newline` once per distinct reference in reachable jobs,
including conditional jobs. Reads run serially before scheduling. The first
read has 120 seconds for sign-in. Later reads have 30 seconds each. Blood
limits each output stream to 64 KiB and stops the provider on interruption.
A failed read stops the run with exit 1. The error names the secret and its
reference and includes up to 512 bytes from the first nonempty stderr line.
Blood masks known values before truncating the message. Unlike Rust, Blood
honors the `GOODFLOWS_TEST_SECRET_FIRST_READ_TIMEOUT_SECS` and
`GOODFLOWS_TEST_SECRET_READ_TIMEOUT_SECS` overrides in release builds.
Only requesting commands and steps get
the resolved value. Conditions and cache keys still see the ordinary environment.
On Linux, Blood disables core dumps and blocks unprivileged jobs from reading
the runner's environment through `/proc` when it holds run credentials.

Blood masks exact values of at least four bytes in live output, failure tails
and published outputs. It warns about shorter values. Keep secrets out of
config text, files and caches. Masking cannot protect transformed values or
files that jobs write, including the original timing reports.

## Run in the background

`run --detach` checks the config and job selection, starts a worker in a
separate session and prints its run ID. With `--json` or `--json=summary`,
it prints a `run_detached` event with `run_id`, `pid` and `run_dir`.

```sh
id=$(goodflows run ci --detach)
goodflows status "$id"
goodflows wait "$id" --timeout 90
```

Pass the same `--config PATH` to each command. `status` groups jobs by state
and distinguishes partitions and repeated calls to the same workflow.
`wait` replays that run's summaries and returns its exit code, even if another
run has replaced `last`. Without a timeout it waits indefinitely. A timeout
prints progress and returns 75. Stopping `wait` leaves the worker running.

`goodflows cancel "$id"` asks the worker to stop running process groups and
cancel queued jobs. The scheduler checks a request file and cancels cache
workers instead of signalling a stored PID. Secret lookup and final report delivery
can delay the response. After 30 seconds `cancel` returns 75 if the worker
is still busy. Otherwise it returns 0 and reports the result. A cancelled
run returns 143 from `wait`. Cancelling a finished run leaves it unchanged.

The worker stores each run under `.goodflows/runs/<run ID>/` beside the
config and saves the final result in `last.json`. Blood also looks for older
runs under `.goodflows/blood-runs/<config hash>/`. Use the CLI that started
the worker for live progress and cancellation. Starting a run keeps the nine
newest previous runs of that config and skips any older runs still locked.
If the worker dies without an exit code,
`status` reports `lost` and `wait` exits 1. Check `stderr.log` before removing
a lost run's directory. A hard kill can leave job processes behind.

## Compare local runs

Run the same workflow at least four times with `--history` to check for a
slowdown. `history NAME` reads local files without contacting a server
or changing `last`. Use the same config, workflow and `--env` on both commands.

```sh
goodflows run ci --history
goodflows history ci
goodflows history ci --regression-percent 20 --min-delta-ms 100 --fail-on-regression --json
```

Blood lists the ten most recent runs by file modification time and compares
the latest pass against up to 20 earlier passes. It matches the workflow graph,
called workflows, executed jobs and steps, partition assignments, execution
scope, parallelism, OS, architecture and logical CPU count. Use the same machine
when possible. Blood cannot tell whether other processes slowed it down.

The report shows current wall time, baseline median and p95, and the change
from the median. A workflow, job or partition must slow down by at least
both 20% and 100 ms by default. Queue time and time waiting on dependencies
help explain delays but never trigger the gate on their own. The JSON summary
and history records include wall time and user and system CPU milliseconds
for each command and shell condition. On Linux, Blood records total and
available host memory before scheduling and samples each command's process
group for peak resident bytes. Short commands can finish between samples.

`--fail-on-regression` returns 1 for a regression. Without it, findings are
advisory. Fewer than three comparable passes or a latest run that failed,
was cancelled or executed no jobs yields no regression. Missing history or
unreadable records return 2. Check the run's own exit code separately.

Set `history = true` in `[settings]` to record every run. `--no-history`
disables recording for one run. Both CLIs write `YYYYMMDDTHHMMSSZ-<uuid>.json`
files under `goodflows/history/<workflow>/` beside the config. They include
command text, so keep secrets out of commands. They exclude logs, output
objects and environment values. Add the directory to `.gitignore` if needed.

`history_dir` resolves from the config directory. `--history-dir DIR` resolves
from the current directory and enables recording on `run`. `history_runs`
and `history_bytes` default to 1,000 runs and 10 MiB per workflow across
profiles. Override them with `--history-runs` and `--history-bytes`. Blood
keeps the current record and prunes older records from either CLI by filename.
It reads `blood-<uuid>.json` files without pruning them. A write failure warns
without changing the run outcome.

Blood hashes the selected jobs and the full graph of each called workflow,
even when a condition skips the call. Local history and uploads use the same
`graph_sha256` as Rust. Regression checks also compare the steps that ran.
For calls and timing-based partitions, Blood keeps a separate `.json.shape`
digest beside the record so changes in child steps or file assignments reset
the baseline without changing the graph hash. Rust ignores these extra files.

To link a run to its work, use `goodflows run ci --history --ticket GF-42
--thread-url https://example.org/threads/42`. Both flags repeat. Blood takes
up to 32 unique tickets and 32 HTTPS thread URLs, starting with the flags,
then `GOODFLOWS_TICKETS` and `GOODFLOWS_THREAD_URLS`, the current Amp thread
and Git commit messages. Set `ticket_prefixes = ["GF"]` in `[settings]`
to find ticket numbers in commit subjects, the branch and `GITHUB_HEAD_REF`.
Called workflows and Sprite workers use the same links. The flags alone
do not enable recording.

## Send timings and history

Set `[reporting] project = "my-project"` or use `project_env` to name a
variable that holds the slug. An unset project variable skips reporting.
Set `GOODFLOWS_URL` and `GOODFLOWS_API_KEY` in the caller's environment.
Blood uses `/usr/bin/curl` directly, without redirects or proxies. Use curl
8.4 or later and an HTTPS origin. Only loopback accepts HTTP.

Jobs with `reports = ["test-timings"]` get a `GOODFLOWS_RUN_ID` and a
`GOODFLOWS_REPORT_DIR` for `test-timings/1` JSONL files. `history = true`
in `[reporting]` also sends each invocation's graph, commands and results.
With `GITHUB_ACTIONS=true`, uploads include valid GitHub event, run, attempt,
pull request and runner fields and a run URL when available. Local history
omits this CI metadata. Sprite workers see only the GitHub variables you
forward through `sprite.pass_env`. Workers leave public GitHub run metadata
visible and mask other forwarded values of at least four bytes in output.
History excludes output objects, logs
and the job environment. Blood checks
timing fields and IDs but leaves detailed record types and event pairing to
the server. Blood captures the Git commit and tracked changes before jobs
start. Uploads also include the branch when available. Local history omits
the branch. Sprite runs use the controller's snapshot metadata.

Each local history upload emits `run_uploaded`, `run_upload_pending` or
`run_upload_skipped`. A pending event with `terminal: true` means the server
rejected the record and `reports upload` won't retry it. `execute_ms` covers
the jobs. The root summary's `duration_ms` also includes reporting time.
Unrelated jobs can run while a child workflow uploads reports. The caller
waits for delivery to finish. Interrupting a timing upload cancels the run.
Interrupting the final history upload preserves the completed job results.

Blood makes up to three attempts per report for transient network errors,
HTTP 429 and 5xx, and HTTP 408 for workflow runs only. It waits one second
before the second attempt and two before the third, unless the server sends
`Retry-After` in seconds. If the delay would use up the remaining budget,
Blood leaves the report pending without waiting. Retry a pending upload with
`goodflows reports upload .goodflows/reports/<run-id>`. Outside a checkout,
Blood reads the reporting environment variable names from the manifest.
It rejects invalid snapshots individually and sends the valid ones.
Use `--budget 120` to allow two minutes for the timing reports and
run record together. The default is 30 seconds, with a range of 1 to 3600.
A custom `spool_dir` replaces `.goodflows/reports` in that path. Both CLIs
read the manifest and delivery markers. Blood also saves `blood-digests.json`
to check its frozen payloads. Only retry trusted directories.

The run summary's `delivery` describes workflow history. `acknowledged` means
the server confirmed the run ID. `pending` covers throttling, cancellation
and exhausted retry budgets. A refusal such as HTTP 422 means `rejected`.
A connection failure or invalid acknowledgement means `error`. With history
off, delivery is `disabled`.

The spool tracks what to retry separately. For example, after an old server
returns 422, the run shows `rejected` but the snapshot stays `pending` so
you can resend the same bytes after an upgrade. Blood verifies pending
snapshots before upload and skips acknowledged items and terminal refusals
such as HTTP 409. A rejected timing report does not undo an acknowledged run.

## Read stored runs and review policy results

Use the same `[reporting]` project, URL and key as for uploads. Reads work
with a project read key even when history uploads are off. Use the `run_id`
from `history list` for `show` and `logs`.

```sh
goodflows history list --workflow ci --branch main --outcome failed --limit 20
goodflows history show "$run_id" --json
goodflows history logs "$run_id" --job test
goodflows history stats --workflow ci --scope full --limit 100
goodflows policy calibration --from 2026-10-01T00:00:00Z --to 2026-11-01T00:00:00Z
```

`list` and `stats` read one page each. Repeat the same filters with
`--cursor TOKEN` to read the next page. Blood computes median and p95
duration across all outcomes on that page and counts failures by job.
The server supplies each run's eligibility and computes the calibration
report for merged change requests. Calibration shows defects by review
lane, policy version, rule and path pattern. It defaults to the last 90 days.

`history logs` shows stored commands, errors and exit codes for each matching
partition. Public keys see redacted commands and errors. The server keeps
no stdout or stderr. For a local workflow named `list`, `show`, `stats` or
`logs`, use `history --workflow NAME` to avoid a remote request.

## Work on a change

`change new ID --title TITLE` creates a server entry. If the directory is
missing, it also writes starter files under `goodflows/changes/ID/`. Fill in
the goals, spec deltas and QA scenarios before validating. To work offline,
start with an existing directory and run `change validate --local ID`.
This groups errors and warnings by change and counts each failed change once.
Without `--local`, validation
can fetch the default branch and publish a spec snapshot. `change specs push`
publishes that snapshot explicitly.

```sh
goodflows change list --state in_progress
goodflows change status add-login
goodflows change versions add-login
goodflows change show add-login --version 2 --file change.md
goodflows change moves add-login
```

`change push ID` stores a version, including files under `artifacts/`.
`change pull ID` uses the latest version unless you pass `--version N`.
Both share Rust's `.goodflows/changes/ID.json` sync record. A new branch can
inherit the record when its Git reflog shows it started after the sync, at
the recorded commit or a descendant. The starting commit must still be in
the branch's history, and local edits must preserve the synced changes.
`change status` checks this without rewriting the record. A detached HEAD
never inherits it. Without a usable record, push and pull look for matching
content among the newest 20 versions.

When both sides edited a file, Blood uses `git merge-file` for text and keeps
the local copy of conflicting binaries. A rejected push can merge server edits
into the checkout. It exits 1 without pushing again. Review the files, resolve
conflicts and push explicitly. `pull --force` discards local edits. The client
limits encoded requests to 1 MiB, JSON responses to 16 MiB and individual
artifacts to 50 MiB. Retry a push if its upload links expire.

`change set` edits fields such as priority and assignee. `change tags` supports
`list`, `create`, `edit` and `delete`. Deleting a change or tag requires `--yes`.
Use `change move ID STATE` to move a card. For approval, read the version first
and pass `--version N` or use a synced checkout.

After verification, `change verified ID --base main` records the files and
spec deltas you checked. It does not run tests. `change archive ID` checks
that record, stores the final version, applies the deltas and replaces the
change directory with a dated summary. `change archive --local ID` keeps
the whole directory in the archive and makes no server request.

## Sync features and manage review policy

`features validate` checks feature files offline. If it finds several
`verify-*/features` directories, pass `--dir PATH` once per directory to
include. `features sync` publishes the index after validation. Files without
path globs are skipped. Duplicate indexed IDs block the upload.

`policy get --effective` shows the active rules. Use `policy history` and
`policy get --version N` to inspect earlier rules. `policy set FILE` reads
the current version and skips an unchanged policy. Pass `--previous-version N`
to make the write conditional on the version you reviewed. If someone else
changed the policy, read it again before retrying.

## Manage change requests

`goodflows events -n 7 --after 42 --follow --json` follows change request 7
from cursor 42. Omit `-n` for all project events. Without `--follow`, Blood
reads one page and prints the next cursor. `--limit` accepts 1 through 200
and `--wait` accepts 0 through 30 seconds. If retention removed events,
follow mode reports the gap and resumes at the latest cursor. Refresh the
current state with `cr status` before relying on the feed again.

`goodflows cr path --json` prints the branch's claims and scenario paths.
`goodflows cr validate` checks the checkout's claims, scenario sets, archived
summaries and verification folders. Pass paths to check specific files. Both
commands work without a config or API key. Validation reports the first
blocking error per file and exits 1 if any file fails. The server checks
additional rules, including the contents of summary links.

Remote commands use the project's `[reporting]` settings. Use a private project key for
review packets and writes. The examples below change server state. Replace
`7` with the number from `open`, or omit `-n` when the current branch has
one draft or open request. `reopen` looks for a closed request instead.

```sh
goodflows cr list --state open
goodflows cr open --title 'fix: preserve the selected profile' --target main
goodflows cr claims cr.md -n 7
goodflows cr ready -n 7
goodflows cr wait -n 7 --until needs_review,blocked,mergeable --timeout 120
goodflows cr review -n 7
```

`open` reuses an existing draft or open request on the branch. It reads the
default `change-claims/2` file or `--claims FILE`. Without a file, pass
`--title`. Both `open` and `claims` check the file's head against HEAD,
report Git facts and replace a top-level `cr: null` with the assigned number
before sending the Markdown. Each encoded API request must fit in 1 MiB.
Blood includes a patch ID when Bash and Git support it. It retries without
newer fields when an older server explicitly refuses them.

Only `cr push` runs `git push`. Blood checks the request's source branch
first, passes arguments after `--` to Git and reports facts after success.
`open` and `push` sync the linked change's dependencies from HEAD, excluding
archived changes. Use `cr parent 6 -n 7` to stack #7 on #6 or `--clear`
instead of `6` to remove that parent.

```sh
goodflows cr validate qa.md .verify/web/20261119T143000Z-a1b2c3d
goodflows cr scenarios upload qa.md -n 7
goodflows cr scenarios diff --source diff -n 7
goodflows cr runs upload .verify/web/20261119T143000Z-a1b2c3d -n 7 --json
```

Scenario uploads hash the original file and each scenario section, including
line endings. Omit the file to use the branch's default diff set. Blood
refuses `+dirty` revisions. For a linked intent set it requests approval
from the change. Review the comparison before approving a file, a digest
or the current intent version. Diff comparisons use the accepted baseline
when available. Pass `--from` and `--to` to compare specific versions.

Run folders need `run.md` and `scenarios.md`. Blood checks result IDs and
the set digest, then rechecks each evidence file before sending its bytes
to the signed URL without the project token. Use trusted folders and review
the files before uploading. Blood sends the actual evidence without masking
its contents. A run may reference up to 200 distinct files of up to 50 MiB
each. Blood retries finalization up to five times on HTTP 503 only.

`wait` exits 75 on timeout. `review` shows what each item allows. Pass the
head you reviewed to avoid answering at a newer head. Omitting `--head`
uses the server's current head. Rejection and change requests need a note.

```sh
goodflows cr answer "$item" choose --option "$choice" --head "$head" -n 7
goodflows cr tasks -n 7 --state open
goodflows cr tasks done "$task" -n 7
goodflows cr scenarios list -n 7 --source intent --json
goodflows cr scenarios approve -n 7 --digest "$reviewed_digest"
goodflows cr verdict -n 7
```

Once the verdict is `mergeable`, `cr lease acquire -n 7` asks the server
for the target branch's merge slot at local HEAD. Like `claims`, it fetches
the target from `origin` with a stripped environment. If Git needs your
credentials, fetch manually and use `--no-fetch`. To pin the lease to a
specific target commit, pass `--base REV` instead.

Use `cr lease heartbeat ID` before expiry. Stop if the heartbeat fails.
Use `cr lease release ID` if you abandon the merge. Blood never merges.
For a local merge with conflict resolutions, use `cr lease resolution ID
--commit SHA` while the lease is active. Fetch missing objects first in a
partial clone. After merging and pushing separately, report the target's
merged commit with `goodflows cr merged -n 7 --commit SHA --lease ID`.
Check `cr status -n 7` before retrying an interrupted write.

`cr reapply --untouched` carries earlier answers forward only when the
review packet confirms the paths and content stayed the same. Both reapply
and resolution check the server's OpenAPI document before writing. Use
`cr defect -n 7 --severity high` to record a post-merge defect. For webhook
registration, pipe one URL on standard input to `cr webhooks add -n 7`.
Use `cr webhooks list -n 7` to find the ID for `cr webhooks delete ID`.

## Cache files and directories

Declare `[[jobs.caches]]` with a `name` and one or more `paths`. For example,
`paths = ["build/*.bin", "apps/**/deps", "~/.cargo/registry"]` saves matching
files and directories in the workdir and a directory under the runner's `HOME`.
Use literal names under `~/`. Blood rejects home globs, paths containing `..`,
and home paths containing `.ssh`, `.aws` or `.gnupg`. It won't follow symlinks.

After the job condition passes, Blood leaves existing content alone if every
path has a match. Otherwise, a restore replaces the live matches for each
pattern that has entries in the archive. For example, restoring `build/*.bin`
removes stale `.bin` files but leaves `build/notes.txt` alone.
Only exact hits set `caches.NAME.hit` to true in step conditions and outputs.
`key.values` expressions group entries. Changes to `key.files` or `key.unique`
can restore an older entry unless `fallback = false`.

`key.files` matches workdir-relative files. Within a path segment, use `*`
for any sequence, `?` for one character, and `[a-z]` or `[!0-9]` for a class.
`**` matches zero or more directories. For example, `apps/*/**/mix.lock`
matches both `apps/web/mix.lock` and `apps/web/vendor/mix.lock`. Blood hashes
each matched file once in 64 KiB chunks. It skips symlinked directories,
`.git` and `.goodflows`. Recursive `**` also skips `goodflows/history`.
Workdir destinations in `paths` use the same pattern syntax.

Blood saves after a pass, or also after a failure with `save = "always"`.
Jobs release their slots before saving. Blood waits until all commands in
the root and called workflows finish so snapshots include dependent jobs'
changes. The final summaries include the save results.

Up to four independent cache operations can run at once. Blood serializes
overlapping paths and caches that share a name in a workdir. A cache with a
glob or a home destination runs alone among cache operations. A restore holds
its job slot without using the command timeout. Other jobs can run and stream
output while it waits.

Set `[cache] write = false` for read-only use or `local = false` to disable
the store. A cache error warns without failing the job. Cache operations
check their own `timeout_secs` (default 300) and cancellation between chunks.
Avoid concurrent writes to cached paths. Keep credentials out of cached directories.

Blood and Rust share local archives under `$XDG_CACHE_HOME/goodflows/<project>`.
If `XDG_CACHE_HOME` is unset or relative, the base directory is `~/.cache` on
Linux or `~/Library/Caches` on macOS. Both CLIs use `.goodflows/cache-stamps/`
to recognize a restored tree, even when the next run changes compression.

Checkouts share a store when their Git remotes match. Blood prefers `origin`,
then the first remote. It treats `git@example.com:org/app.git` and
`https://example.com/org/app` as the same project. Without a remote, linked
worktrees share a store through their common Git directory. Outside Git,
the config directory identifies the project. Only share caches with checkouts
you trust, since any checkout can set its own remote URL.

The first writer wins for each key. After a save, Blood evicts the least
recently used archives across both formats until they fit in 5 GiB. It skips
archives in use and keeps the new entry even if it exceeds the budget.
Set `[cache] local_bytes` to a positive byte count to change the budget.
`[workflows.NAME.cache]` overrides it, then `[environments.NAME.cache]`.
Blood still reads archives and directory copies from the checkout's old
`goodflows-blood-v1` store. They stay outside the shared budget.

## Share caches across machines

Add this to the base config alongside the job cache declarations:

```toml
[reporting]
project = "my-project"

[cache]
remote = "goodflows"
token_env = "GOODFLOWS_CACHE_KEY"
scope = "env.CI_BRANCH"
```

Blood uses the reporting URL and falls back to the reporting token if the
cache token is empty. Without a scope value, Blood tries the current Git
branch. With neither, it reads without a scope and skips uploads. Blood
checks local and remote exact matches before local and remote fallbacks.
Blood keeps verified downloads locally for later runs. Set `local = false`
for remote only or `write = false` to skip publishing job outputs to both stores.

Blood writes zstd v2 archives by default. For older servers set
`GOODFLOWS_CACHE_COMPRESSION=gzip` in the caller's environment. Both stores'
lookups try zstd before gzip v1 regardless of the write setting. Each format
has its own keys. If the server rejects zstd, Blood warns and skips further
remote saves for that run.

For compressed archives of at least 64 MiB, Blood requests 16 MiB parts,
with up to eight transfers per archive at once and three attempts per part. It checks
signed lengths and MD5s before uploading and checks each download range.
If the server rejects `parts`, Blood retries the reservation once for a
single upload. A store that ignores the first range can send the whole file.

Blood checks the size, SHA-256 digest and archive contents before restoring
directories. It streams files in 1 MiB chunks and limits compressed archives
to 5,000,000,000 bytes. Leave disk space for the expanded tree and up to eight
upload parts per active archive. Tar names must fit in 100
bytes, including `workdir/`, and each file must be smaller than 8 GiB. Blood
requires explicit directories and rejects links.

## Watch and replay a run

For local and Sprite runs, `--output stream` labels live stdout and stderr
by job, partition and step.
Terminals stream by default unless Blood detects a coding agent. Agent runs
and redirected text default to `--output failures`. Both modes print the run
settings and each job's status, elapsed time, exit code and error when available.
The report groups partitions by job and shows the longest partition time.
`--json` and `--json=all` emit one event per line and end with a summary in
config order. `--json=summary` omits job and step events, including output,
but keeps run starts, cache events, errors and summaries.
If a slow reader backs up the queue to 1 MiB, Blood drops live output chunks
and sets `output_dropped` in the summary. Failed and timed-out commands retain
up to 4 KiB per stream plus the first and last 4 KiB of combined output.
Avoid printing secrets or putting them in output values.

`run --log-dir logs --log-runs 5` saves separate stdout and stderr files
for each started command job and partition. Steps append to the same files.
Blood masks secrets before writing raw bytes, independently of the live
output queue. Each invocation has its own `log_dir`. The JSON results list
`stdout_log` and `stderr_log`, and `last` shows the same paths. Relative
log roots start at the caller's current directory. Ignore them in Git.
On Linux, foreground runs preserve non-UTF-8 bytes in `--log-dir` and
`--history-dir`. Detached runs require UTF-8 paths. Only `config show`
accepts a non-UTF-8 `--config` path.

Read a completed run with `goodflows logs "$run_id" --log-dir logs --workflow ci
--job test --stream stderr --tail 50`. Use the summary's `run_id`, the UUID
after the timestamp in `log_dir`. Omit `--workflow` for the default workflow. Without filters, Blood
reads both streams for all jobs, up to 8 MiB total. `--tail` takes the last
N lines per stream and partition. When filenames lose information, Blood
saves the original job names in `.goodflows.lock`. Older logs with shortened or sanitized
filenames may require omitting `--job` because the exact name is unknown.

Both CLIs keep ten runs per workflow by default, including the current run.
Set `log_runs` in settings or override it with `--log-runs`. Top-level
`[[jobs]]` use the log root directly. Named and called workflows use an
encoded subdirectory. At startup, Blood skips directories locked by either
CLI, so overlapping runs can temporarily exceed the limit. It leaves older
Blood directories with hashed workflow names alone.

When saving local state, Blood creates `.goodflows/.gitignore` with `*` if
it is missing. It leaves existing rules alone.
Blood atomically replaces `.goodflows/last/<config filename>.json`
beside the config. `last` returns the saved summary and exit code, even
after cancellation. Both `last` and `run --failed` read `.goodflows/blood-last/`
only when the shared record is absent. An invalid shared record stops the command.
With neither record the CLI reports `no_last_run` and exits 2.

## Run on a Sprite

On matching Linux hosts, Blood copies its own executable to the Sprite.
`sprite-env` runs a supervisor that admits one run at a time. A separate worker
renews the wake hold, runs setup or resume, then starts the workflow with
`/usr/bin/setpriv`. If the controller disconnects, the worker keeps running.
Use `status`, `logs` and `collect` to recover the result.

`check_sprite.py` runs the service locally with a fake `sprite` command and
a local Tasks API socket. It uses the Rust debug binary to check protocol 2
compatibility. It needs no account and creates no cloud resources.

For a live run, authenticate the `sprite` CLI and select the organization
with `SPRITE_ORG`. For a different CPU architecture, Blood downloads the
exact bundled GoodFlows version for Linux x86-64 or ARM64 from GitHub.
On a cache miss it requests the Blood archive first. Only an HTTP 404 for
that archive allows the original `goodflows-v<version>-<target>.tar.gz`
runner, which uses Rust on existing releases. A missing or invalid checksum
stops the run. Blood also tries this fallback if its own runner fails to
respond twice but the Sprite still answers a plain command. A reply with the wrong version, protocol or
architecture stops the run before setup.

Blood checks the archive against its published SHA-256 before extracting
`goodflows`. It caches the executable under the config's Git root in
`.goodflows/sprites/runners/blood-v<version>-<arch>/`. It can also reuse
the original `v<version>-<arch>/` cache. It checks the digest on
reuse and skips the cache if it isn't private or Git tracks files there.
For offline use, set `GOODFLOWS_SPRITE_RUNNER` to a trusted regular file
matching the bundled version and the Sprite's architecture. This override
disables automatic downloads.

Configure `[settings] sprite_prefix` and `[sprite]` `setup` and
`resume` as in the [Sprite guide](../../docs/sprites.md). `run` can create
a billable Sprite. Reuse the same identity to resume it.

```sh
goodflows run ci --sprite ticket-42 --json
goodflows sprite status ticket-42
goodflows sprite logs ticket-42 --run "$RUN_ID"
goodflows sprite collect ticket-42 --run "$RUN_ID" --output artifacts
goodflows sprite cancel ticket-42 --run "$RUN_ID"
```

Use the run ID from `sprite_run` or `status`. Blood saves a receipt under
`.goodflows/sprites/<scope>/<run-id>/` and verifies the downloaded bundle
before publishing `result/`. Exit 3 means the outcome is unresolved. Check
status before resubmitting. `goodflows sprite destroy ticket-42` asks for
confirmation and permanently deletes the Sprite, including uncollected
results. For noninteractive use, `--yes` supplies confirmation.

Review the working tree first. Blood sends tracked and nonignored untracked
files, including local edits. It skips the local config overlay and excludes
paths such as `.env`, `.git` and `.goodflows`. Use `sprite.pass_env` only
for values you trust the remote jobs to read. Snapshots require UTF-8 paths,
exclude submodules by rejecting the run, and allow up to 100,000 files and
128 MiB of source data. `--detach`, `--failed` and `--dry-run` conflict
with `--sprite`.

### Cache jobs across Sprite runs

Each run gets a fresh source tree. Blood and Rust workers share job caches under
`$GOODFLOWS_SPRITE_STATE_DIR/caches/` with the same `local_bytes` budget.
Set `local = false` to skip the local store or `write = false` to restore
without saving.

With `[cache] remote = "goodflows"`, the controller requests a cache key
that expires within 24 hours. It evaluates `scope` locally and falls back to
the snapshot branch. Without a scope or with writes disabled it requests
read-only access. Only the cache client receives the key. If the server
refuses the request, the run continues with the local store if enabled.

The controller revokes the key when the worker finishes. After a disconnect,
run `sprite collect`, `sprite cancel` or `sprite status` from the original
checkout with the same reporting credentials. A complete collection,
acknowledged cancellation or idle status retries revocation.

### Publish from the controller

The reporting key stays on the controller. After collection, Blood checks
each invocation against the selected workflow and the snapshot, then sends
timing reports and opted-in history for called workflows before the root.
`--require-reporting` needs `[reporting] history = true`, a project, URL and
key before provisioning. If execution passes but any run record lacks an
acknowledgement, the command exits 1. Without the flag, delivery failures
leave the exit code alone.

`sprite collect` never publishes. For an attached run, retry the controller's local
copy with `goodflows reports upload .goodflows/reports/<run-id>`.
Use the `run_dir` from `reporting_finished` for a custom spool directory.

After a disconnect, collect the completed bundle and retry each invocation
you want to publish. For example, to upload the root run after collecting
to `artifacts`:

```sh
goodflows reports upload "artifacts/result/results/reports/$RUN_ID"
```

With the original config and layer mode, Blood checks the bundle hashes,
the selected workflow and the reporting settings before copying Blood or
Rust reports into its local retry directory. It skips reports the server
already acknowledged there. Outside a checkout, retry only a trusted bundle.
Blood writes acknowledgements alongside the collected snapshots in that case.
Use the child run ID for a called workflow.

## Compare with Rust

Blood implements all 21 top-level commands in Rust's `--help`, excluding
generated help. `check_bundle.py` compares usage lines and command-specific
long option names for 99 command paths against the matching Rust build. It checks global
option names once at the root. Try
`goodflows help cr scenarios upload` or `goodflows cr scenarios upload --help`.
Matching help does not guarantee identical behavior. Blood accepts attached
values such as `-p2` and `-cbuild.toml`. In `goodflows -cbase.toml run -cci.toml`,
the subcommand's `ci.toml` wins. Giving `--config` twice at the same level is
an error. A subcommand's `--jobs` or `--require-passed` list replaces the
whole outer list. Keep repeated `--ticket` or `--thread-url` values on one
side of the subcommand.

`validate`, `list` and `run` report configuration problems before executing
jobs. Look for `problems` in JSON or a list on stderr. A misspelled job,
workflow or environment can produce up to three suggestions. A workflow
call cycle names the jobs that form the loop. For errors in a merged config,
the hint lists the files that contributed overrides.

Offline validation groups diagnostics for changes, claims, scenarios,
archive summaries, verification runs and feature files. Blood checks ticket and
thread links and limits alias expansion in feature files. Change requests reject
YAML anchors and aliases. Malformed YAML, duplicate keys and file errors can
produce different diagnostics from Rust. Blood also has commands Rust lacks, including
`migrate`, `completions`, `timings` and `logs`, plus `run --dry-run`.

Use `demo.toml` rather than this repo's CI config. The reporting and remote
cache checks use loopback servers and synthetic credentials. After building
the Rust CLI, pass `target/debug/goodflows` to `check_runner.py` or
`check_detach.py` to run the same cases against Rust, to `check_init.py`
to compare the generated job plans, to
`check_inspection.py` to compare `validate` and `list` JSON,
`check_config_show.py` to compare merged TOML and sources,
`check_remote_history.py` to compare history and event feeds, or to
`check_remote_cache.py` to exchange archives
in both directions.

Compare `--json` with Rust by parsing each line as a JSON object. The order
of keys can differ. `check_output.py` compares live text, replays Rust
records in both text and JSON and checks retries against Rust records.
Blood prints nested summaries after cache saves,
so they can appear later than in Rust. Sprite rerun commands keep the selected
Sprite and enforcement options. Use Rust for production and enforcement decisions.
