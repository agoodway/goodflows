# `goodflows last` in Blood

This experiment reads a local run saved by the Rust CLI. It never runs jobs,
writes state, or contacts a server. The release build is independent of Rust.

Install [Blood 0.0.26](https://github.com/anomalyco/blood/releases/tag/v0.0.26)
and Clang (tested with Clang 19 on Linux x86-64). From the repository root:

```sh
(cd prototypes/blood && blood build --release -o goodflows)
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
