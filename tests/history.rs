mod common;
use common::*;
use serde_json::Value;
use std::path::{Path, PathBuf};

fn summary_of(output: &std::process::Output) -> Value {
    let summary: Value = serde_json::from_str(stdout(output).lines().last().unwrap()).unwrap();
    assert_eq!(summary["type"], "summary", "{}", stdout(output));
    summary
}

/// History files in a workflow directory, oldest first.
fn history_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_suffix(".json"))
                .is_some_and(is_stem)
        })
        .collect();
    files.sort();
    files
}

fn record(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).unwrap();
    // One compact line with a single trailing LF.
    assert!(
        text.ends_with('\n') && !text[..text.len() - 1].contains('\n'),
        "{text}"
    );
    assert!(!text.contains("\r"));
    serde_json::from_str(&text).unwrap()
}

const CI: &str = "[[workflows.ci.jobs]]\nname='build'\ncommand='true'\n[[workflows.ci.jobs]]\nname='test'\ndepends_on=['build']\npartitions=2\ncommand='true'\n";

#[test]
fn default_history_file_records_the_run() {
    let p = Project::new(CI);
    let output = p.run(&["run", "ci", "--json", "--history", "--log-dir", "logs"]);
    success(&output);
    let summary = summary_of(&output);
    let files = history_files(&p.dir.join("goodflows/history/ci"));
    assert_eq!(files.len(), 1);
    let path = &files[0];
    assert_eq!(summary["history_file"], path.to_str().unwrap());
    let record = record(path);
    let stem = path.file_stem().unwrap().to_str().unwrap();
    // The key set is the allowlist; `source` appears only inside a git
    // checkout, and `environment` and `requested_jobs` only when given.
    let mut keys: Vec<_> = record
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| *k != "source")
        .cloned()
        .collect();
    keys.sort();
    let mut expected = vec![
        "schema_version",
        "workflow",
        "run_id",
        "started_at",
        "outcome",
        "duration_ms",
        "parallelism",
        "graph_sha256",
        "max_in_flight",
        "host",
        "execution",
        "results",
    ];
    expected.sort();
    assert_eq!(keys, expected);
    assert_eq!(record["schema_version"], 1);
    assert_eq!(record["workflow"], "ci");
    assert_eq!(record["outcome"], "passed");
    // Every new record carries its scope; a root is its own root. No
    // requirement floor means no `requirements`.
    assert_eq!(record["execution"]["scope"], "full");
    assert_eq!(record["execution"]["root_run_id"], record["run_id"]);
    assert_eq!(record["execution"]["config_mode"], "layered");
    assert_eq!(record["execution"]["config_layers"]["base"], "applied");
    for field in [
        "run_id",
        "started_at",
        "outcome",
        "parallelism",
        "graph_sha256",
        "max_in_flight",
        "host",
    ] {
        assert_eq!(record[field], summary[field], "{field}");
    }
    // History duration covers the jobs only; the summary's also covers
    // reporting after them.
    assert_eq!(record["duration_ms"], summary["execute_ms"]);
    assert!(summary["duration_ms"].as_u64() >= summary["execute_ms"].as_u64());
    assert_eq!(record["host"]["os"], std::env::consts::OS);
    assert_eq!(record["host"]["arch"], std::env::consts::ARCH);
    assert!(record.get("history_file").is_none());
    // The stem is the start second and the run id; logs use the same stem.
    let started = record["started_at"].as_str().unwrap();
    let compact: String = started
        .chars()
        .filter(|c| !matches!(c, '-' | ':'))
        .collect();
    assert_eq!(
        stem,
        format!("{compact}-{}", record["run_id"].as_str().unwrap())
    );
    assert_eq!(summary["log_dir"], format!("logs/ci/{stem}"));
    assert!(record["host"]["logical_cpus"].as_u64().unwrap() >= 1);
    let results = record["results"].as_array().unwrap();
    assert_eq!(results.len(), 3);
    assert_eq!(
        results[1]["partition"],
        serde_json::json!({"index": 1, "count": 2})
    );
    assert!(results[0].get("partition").is_none());
    for result in results {
        let mut keys: Vec<_> = result.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        let mut expected: Vec<&str> = [
            "name",
            "partition",
            "status",
            "started",
            "executed",
            "exit_code",
            "command",
            "error",
            "blocked_ms",
            "queued_ms",
            "duration_ms",
            "commands",
        ]
        .into_iter()
        .filter(|k| *k != "partition" || result.get("partition").is_some())
        .collect();
        expected.sort();
        assert_eq!(keys, expected, "{result}");
        assert_eq!(result["commands"][0]["kind"], "command");
        assert_eq!(result["executed"], true);
    }
    // Text mode shows the history file after the log directory.
    let output = p.run(&["run", "ci", "--history", "--log-dir", "logs"]);
    success(&output);
    let text = stdout(&output);
    let files = history_files(&p.dir.join("goodflows/history/ci"));
    let newest = files.iter().rev().find(|f| f != &path).unwrap();
    let logs = text.find("\nLogs: logs/ci/").expect("logs line");
    let history = text
        .find(&format!("\nHistory: {}\n", newest.display()))
        .expect("history line");
    assert!(logs < history, "{text}");
    // Without --log-dir the history line is the only path; without history, none.
    let text = stdout(&p.run(&["run", "ci", "--history"]));
    assert!(text.contains("\n\nHistory: "), "{text}");
    assert!(!text.contains("Logs:"), "{text}");
    let output = p.run(&["run", "ci", "--json"]);
    let later = summary_of(&output);
    assert!(later.get("history_file").is_none());
    // The same selection hashes the same on every run; another selection differs.
    assert_eq!(later["graph_sha256"], record["graph_sha256"]);
    let only_build = summary_of(&p.run(&["run", "ci", "--json", "--jobs", "build"]));
    assert_ne!(only_build["graph_sha256"], record["graph_sha256"]);
    assert!(!stdout(&p.run(&["run", "ci"])).contains("History:"));
}

#[test]
fn history_is_enabled_and_disabled_by_settings_and_flags() {
    let p = Project::new(
        "[settings]\nhistory = true\n[[jobs]]\nname='a'\ncommand='true'\n\
         [environments.quiet.settings]\nhistory = false\n",
    );
    let dir = p.dir.join("goodflows/history/default");
    success(&p.run(&["--json"]));
    // Legacy top-level jobs record under `default`.
    assert_eq!(history_files(&dir).len(), 1);
    success(&p.run(&["--env", "quiet"]));
    success(&p.run(&["--no-history"]));
    assert_eq!(history_files(&dir).len(), 1);
    success(&p.run(&["--env", "quiet", "--history"]));
    assert_eq!(history_files(&dir).len(), 2);
}

#[test]
fn history_directories_resolve_from_config_and_invocation() {
    let p = Project::new(
        "[settings]\nhistory_dir = 'shared'\n[[jobs]]\nname='a'\ncommand='true'\n\
         [environments.ci.settings]\nhistory_dir = 'profile'\n",
    );
    let sub = p.dir.join("sub");
    std::fs::create_dir(&sub).unwrap();
    let run = |args: &[&str]| {
        let output = p
            .command()
            .current_dir(&sub)
            .args(["--config", "../goodflows.toml", "--json"])
            .args(args)
            .output()
            .unwrap();
        success(&output);
        summary_of(&output)
    };
    // Config directories resolve from the config file, not the invocation.
    run(&["--history", "--env", "ci"]);
    assert_eq!(history_files(&p.dir.join("profile/default")).len(), 1);
    run(&["--history"]);
    assert_eq!(history_files(&p.dir.join("shared/default")).len(), 1);
    // --history-dir enables history and resolves from the invocation directory.
    let summary = run(&["--history-dir", "runs"]);
    let files = history_files(&sub.join("runs/default"));
    assert_eq!(files.len(), 1);
    assert_eq!(summary["history_file"], files[0].to_str().unwrap());
    assert!(!sub.join("goodflows/history").exists());
}

#[test]
fn retention_caps_keep_the_newest_files_per_workflow() {
    let p = Project::new(&format!(
        "{CI}[[workflows.other.jobs]]\nname='a'\ncommand='true'\n"
    ));
    let ci = p.dir.join("goodflows/history/ci");
    let other = p.dir.join("goodflows/history/other");
    success(&p.run(&["run", "other", "--history"]));
    let other_before = std::fs::read(&history_files(&other)[0]).unwrap();
    success(&p.run(&["run", "ci", "--history"]));
    let first = history_files(&ci)[0].clone();
    let first_bytes = std::fs::read(&first).unwrap();
    std::fs::write(ci.join("notes.txt"), "keep").unwrap();
    // A second run leaves the first file's bytes untouched.
    success(&p.run(&["run", "ci", "--history"]));
    assert_eq!(history_files(&ci).len(), 2);
    assert_eq!(std::fs::read(&first).unwrap(), first_bytes);
    // A count cap of 2 keeps two files, always including the new one. (Runs
    // in the same second order by their random run id.)
    let run = |args: &[&str]| {
        let output = p.run(&[&["run", "ci", "--json", "--history"], args].concat());
        success(&output);
        PathBuf::from(summary_of(&output)["history_file"].as_str().unwrap())
    };
    let newest = run(&["--history-runs", "2"]);
    let files = history_files(&ci);
    assert_eq!(files.len(), 2);
    assert!(files.contains(&newest));
    let files = &[newest];
    // A byte cap smaller than two records keeps only the newest.
    let size = std::fs::metadata(&files[0]).unwrap().len();
    let cap = (size + size / 2).to_string();
    success(&p.run(&["run", "ci", "--history", "--history-bytes", &cap]));
    assert_eq!(history_files(&ci).len(), 1);
    // A 1-byte cap keeps the oversized newest file and deletes every older one.
    success(&p.run(&["run", "ci", "--history"]));
    assert_eq!(history_files(&ci).len(), 2);
    let output = p.run(&["run", "ci", "--json", "--history", "--history-bytes", "1"]);
    success(&output);
    let files = history_files(&ci);
    assert_eq!(files.len(), 1);
    assert_eq!(
        summary_of(&output)["history_file"],
        files[0].to_str().unwrap()
    );
    assert_eq!(
        std::fs::read_to_string(ci.join("notes.txt")).unwrap(),
        "keep"
    );
    // The other workflow is untouched.
    let others = history_files(&other);
    assert_eq!(others.len(), 1);
    assert_eq!(std::fs::read(&others[0]).unwrap(), other_before);
    for flag in ["--history-runs", "--history-bytes"] {
        assert_eq!(p.run(&["run", "ci", flag, "0"]).status.code(), Some(2));
    }
}

#[test]
fn history_omits_output_secrets_and_paths() {
    let p = Project::new(
        "[settings]\nfail_fast = false\n\
         [settings.env]\nS1 = 'stdout-secret-1'\nS2 = 'stderr-secret-2'\nS3 = 'env-secret-3'\nS4 = 'output-secret-4'\n\
         [[jobs]]\nname='print'\ncommand='echo \"$S1\"'\n\
         [[jobs]]\nname='publish'\ncommand='printf \"{\\\"k\\\":\\\"%s\\\"}\" \"$S4\" > \"$GOODFLOWS_OUTPUT\"'\n\
         [[jobs]]\nname='fail'\ncommand='echo \"$S2\" >&2; exit 3'\n",
    );
    let output = p.run(&["--json", "--history", "--log-dir", "logs"]);
    assert_eq!(output.status.code(), Some(1));
    let summary = summary_of(&output);
    // The secrets reached the summary, so their absence below is meaningful.
    let summary_text = summary.to_string();
    for secret in ["stdout-secret-1", "stderr-secret-2", "output-secret-4"] {
        assert!(stdout(&output).contains(secret), "{secret}");
    }
    assert!(summary_text.contains("stderr-secret-2"));
    let path = summary["history_file"].as_str().unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    for absent in [
        "stdout-secret-1",
        "stderr-secret-2",
        "env-secret-3",
        "output-secret-4",
        ".log",
        "stdout_tail",
        "outputs",
        p.dir.to_str().unwrap(),
    ] {
        assert!(!text.contains(absent), "{absent}: {text}");
    }
    let record = record(Path::new(path));
    assert_eq!(record["outcome"], "failed");
    assert_eq!(record["results"][2]["exit_code"], 3);
    assert_eq!(record["results"][2]["error"], "exited with 3");
}

#[test]
fn long_commands_and_timeouts_are_recorded() {
    let long = format!("true {}é; exit 3", "x".repeat(1100));
    let p = Project::new(&format!(
        "[settings]\nfail_fast = false\n[[jobs]]\nname='long'\ncommand='{long}'\n\
         [[jobs]]\nname='slow'\ntimeout_secs=1\ncommand='sleep 5'\n"
    ));
    let output = p.run(&["--json", "--history"]);
    assert_eq!(output.status.code(), Some(1));
    let summary = summary_of(&output);
    // The summary keeps the full command.
    assert_eq!(summary["results"][0]["command"], long);
    let record = record(Path::new(summary["history_file"].as_str().unwrap()));
    assert_eq!(record["outcome"], "failed");
    let entry = &record["results"][0];
    assert_eq!(entry["exit_code"], 3);
    let command = entry["command"].as_str().unwrap();
    assert!(
        command.len() <= 1024 && long.starts_with(command),
        "{}",
        command.len()
    );
    assert_eq!(record["results"][1]["status"], "timed_out");
}

#[test]
fn failed_log_open_is_redacted_in_history() {
    // SAFETY: geteuid has no preconditions.
    if unsafe { libc::geteuid() } == 0 {
        return; // Permissions do not stop root.
    }
    let p = Project::new(
        "[settings]\nfail_fast = false\n[[jobs]]\nname='lock'\ncommand='chmod 500 logs/*/'\n\
         [[jobs]]\nname='b'\ndepends_on=['lock']\ncommand='true'\n",
    );
    let output = p.run(&["--json", "--history", "--log-dir", "logs"]);
    let run = run_dir(&p.dir.join("logs"));
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&run, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(output.status.code(), Some(1));
    let summary = summary_of(&output);
    let raw = summary["results"][1]["error"].as_str().unwrap();
    assert!(
        raw.contains(run.file_name().unwrap().to_str().unwrap()),
        "{raw}"
    );
    let record = record(Path::new(summary["history_file"].as_str().unwrap()));
    let error = record["results"][1]["error"].as_str().unwrap();
    // The whole log path, basename included, is redacted.
    assert!(error.contains("<log>"), "{error}");
    assert!(!error.contains("<log>/"), "{error}");
    assert!(!error.contains(".stdout.log"), "{error}");
    assert!(!error.contains("002-b"), "{error}");
    assert!(!error.contains("logs/"), "{error}");
    let raw = std::fs::read_to_string(summary["history_file"].as_str().unwrap()).unwrap();
    assert!(!raw.contains(".log"), "{raw}");
}

#[test]
fn history_write_failures_keep_the_exit_code() {
    let p = Project::new("[[jobs]]\nname='a'\ncommand='true'\n");
    std::fs::write(p.dir.join("blocked"), "").unwrap();
    let output = p.run(&["--json", "--history-dir", "blocked/runs"]);
    success(&output);
    assert!(summary_of(&output).get("history_file").is_none());
    assert!(
        stderr(&output).contains("run history"),
        "{}",
        stderr(&output)
    );
    // A symlinked history or workflow directory is refused.
    let real = p.dir.join("real");
    std::fs::create_dir(&real).unwrap();
    std::os::unix::fs::symlink(&real, p.dir.join("linked")).unwrap();
    let output = p.run(&["--json", "--history-dir", "linked"]);
    success(&output);
    assert!(summary_of(&output).get("history_file").is_none());
    assert!(stderr(&output).contains("symlink"), "{}", stderr(&output));
    std::fs::create_dir(p.dir.join("wf")).unwrap();
    std::os::unix::fs::symlink(&real, p.dir.join("wf/default")).unwrap();
    let output = p.run(&["--json", "--history-dir", "wf"]);
    success(&output);
    assert!(summary_of(&output).get("history_file").is_none());
    assert!(std::fs::read_dir(&real).unwrap().next().is_none());
    // A failing job keeps exit code 1 when history cannot be written.
    let p = Project::new("[[jobs]]\nname='a'\ncommand='exit 1'\n");
    std::fs::write(p.dir.join("blocked"), "").unwrap();
    let output = p.run(&["--history-dir", "blocked/runs"]);
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn a_run_that_errors_before_the_summary_writes_no_history() {
    let p = Project::new("[[jobs]]\nname='a'\ncommand='touch ran'\n");
    std::fs::write(p.dir.join("logs"), "not a directory").unwrap();
    let output = p.run(&["--json", "--history", "--log-dir", "logs"]);
    assert_eq!(output.status.code(), Some(1));
    let events = events(&output);
    assert!(events.iter().all(|e| e["type"] != "summary"));
    assert_eq!(events.last().unwrap()["type"], "error");
    assert!(!p.dir.join("ran").exists());
    assert!(!p.dir.join("goodflows/history").exists());
}

#[test]
fn a_cancelled_run_writes_a_cancelled_record() {
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    let p = Project::new("[[jobs]]\nname='a'\ncommand='touch started; sleep 5'\n");
    let child = p
        .command()
        .args(["--json", "--history"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while !p.dir.join("started").exists() {
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "job did not start"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    // SAFETY: the child PID identifies the CLI spawned above.
    assert_eq!(unsafe { libc::kill(child.id() as i32, libc::SIGINT) }, 0);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(130));
    let summary = summary_of(&output);
    assert_eq!(summary["outcome"], "cancelled");
    let record = record(Path::new(summary["history_file"].as_str().unwrap()));
    assert_eq!(record["outcome"], "cancelled");
    let cancelled = &record["results"][0];
    assert_eq!(cancelled["status"], "cancelled");
    assert_eq!(cancelled["started"], true);
    // The cancelled command was spawned, so it still has a cost entry.
    assert_eq!(cancelled["commands"][0]["kind"], "command");
    assert!(cancelled["commands"][0]["wall_ms"].is_u64(), "{cancelled}");
}

#[test]
fn non_run_commands_never_write_history() {
    let p = Project::new("[settings]\nhistory = true\n[[jobs]]\nname='a'\ncommand='true'\n");
    for args in [
        vec!["validate", "--history"],
        vec!["list", "--history"],
        vec!["list", "--workflows"],
    ] {
        let output = p.run(&args);
        success(&output);
    }
    // init rejects run flags such as --history.
    assert_eq!(
        p.run(&["init", "--force", "--history"]).status.code(),
        Some(2)
    );
    assert!(!p.dir.join("goodflows/history").exists());
    // Reports upload rejects every history and retention flag, naming it.
    std::fs::create_dir(p.dir.join("spool")).unwrap();
    for (flag, value) in [
        ("--history", None),
        ("--no-history", None),
        ("--history-dir", Some("x")),
        ("--log-runs", Some("1")),
        ("--history-runs", Some("1")),
        ("--history-bytes", Some("1")),
    ] {
        let mut args = vec!["reports", "upload", "spool", flag];
        args.extend(value);
        let output = p.run(&args);
        assert_eq!(output.status.code(), Some(2), "{flag}");
        assert!(
            stderr(&output).contains(&format!("{flag} cannot be used with reports upload")),
            "{flag}: {}",
            stderr(&output)
        );
    }
    assert!(!p.dir.join("goodflows/history").exists());
}

#[test]
fn history_records_the_run_context() {
    let p = Project::new(&format!(
        "{CI}[environments.fast.settings]\nparallelism = 2\n"
    ));
    let git = |args: &[&str]| {
        std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .current_dir(&p.dir)
            .output()
            .is_ok_and(|o| o.status.success())
    };
    let in_git = git(&["init", "-q"])
        && git(&["add", "goodflows.toml"])
        && git(&["commit", "-q", "-m", "init"]);
    let output = p.run(&[
        "run",
        "ci",
        "--json",
        "--history",
        "--env",
        "fast",
        "--jobs",
        "test",
    ]);
    success(&output);
    let first = record(Path::new(
        summary_of(&output)["history_file"].as_str().unwrap(),
    ));
    assert_eq!(first["environment"], "fast");
    assert_eq!(first["requested_jobs"], serde_json::json!(["test"]));
    if in_git {
        let commit = first["source"]["commit"].as_str().unwrap();
        assert_eq!(commit.len(), 40, "{first}");
        assert_eq!(first["source"]["dirty"], false);
        // Only commit and dirty: never the branch or remotes.
        assert_eq!(first["source"].as_object().unwrap().len(), 2);
        std::fs::write(p.dir.join("goodflows.toml"), format!("{CI}# edited\n")).unwrap();
        let output = p.run(&["run", "ci", "--json", "--history"]);
        let edited = record(Path::new(
            summary_of(&output)["history_file"].as_str().unwrap(),
        ));
        assert_eq!(edited["source"]["dirty"], true);
        assert!(edited.get("environment").is_none());
        assert!(edited.get("requested_jobs").is_none());
    }
    // Outside a checkout, `source` is omitted.
    let outside = Project::new(CI);
    let output = outside
        .command()
        .env("GIT_CEILING_DIRECTORIES", outside.dir.parent().unwrap())
        .args(["run", "ci", "--json", "--history"])
        .output()
        .unwrap();
    let bare = record(Path::new(
        summary_of(&output)["history_file"].as_str().unwrap(),
    ));
    assert!(bare.get("source").is_none(), "{bare}");
}

#[test]
fn workflow_directories_are_encoded_and_never_escape() {
    let p = Project::new(
        "[[workflows.ci.jobs]]\nname='a'\ncommand='true'\n\
         [[workflows.CI.jobs]]\nname='a'\ncommand='true'\n\
         [[workflows.\"%43%49\".jobs]]\nname='a'\ncommand='true'\n\
         [[workflows.\"../escape\".jobs]]\nname='a'\ncommand='true'\n",
    );
    let base = p.dir.join("goodflows/history");
    for (workflow, component) in [
        ("ci", "ci"),
        ("CI", "%43%49"),
        ("%43%49", "%2543%2549"),
        ("../escape", "%2E%2E%2Fescape"),
    ] {
        let output = p.run(&["run", workflow, "--json", "--history"]);
        success(&output);
        let files = history_files(&base.join(component));
        assert_eq!(files.len(), 1, "{workflow}");
        assert_eq!(
            summary_of(&output)["history_file"],
            files[0].to_str().unwrap()
        );
        assert_eq!(record(&files[0])["workflow"], workflow);
    }
    // Distinct names never share a directory, and nothing lands outside.
    let mut dirs: Vec<_> = std::fs::read_dir(&base)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    dirs.sort();
    assert_eq!(dirs, ["%2543%2549", "%2E%2E%2Fescape", "%43%49", "ci"]);
    assert!(!p.dir.join("escape").exists());
    let mut top: Vec<_> = std::fs::read_dir(&p.dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    top.sort();
    // `.goodflows` holds the last-run record, which every run writes.
    assert_eq!(top, [".goodflows", "goodflows", "goodflows.toml"]);
}

#[test]
fn profile_partition_counts_change_the_graph_hash() {
    let p = Project::new(&format!(
        "{CI}[environments.wide.partitions]\ntest = 4\n[environments.same.settings]\nparallelism = 1\n"
    ));
    let hash = |args: &[&str]| {
        let output = p.run(&[&["run", "ci", "--json"], args].concat());
        success(&output);
        summary_of(&output)["graph_sha256"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let base = hash(&[]);
    assert_ne!(hash(&["--env", "wide"]), base);
    // A profile that changes only settings leaves the graph alone.
    assert_eq!(hash(&["--env", "same"]), base);
}

#[test]
fn zero_caps_in_workflow_settings_fail_before_jobs_run() {
    for cap in ["log_runs", "history_runs", "history_bytes"] {
        let p = Project::new(&format!(
            "[workflows.ci.settings]\n{cap} = 0\n[[workflows.ci.jobs]]\nname='a'\ncommand='touch ran'\n"
        ));
        let output = p.run(&["run", "ci", "--history", "--log-dir", "logs"]);
        assert_eq!(output.status.code(), Some(2), "{cap}");
        assert!(
            stderr(&output).contains(&format!("{cap} must be at least 1")),
            "{cap}: {}",
            stderr(&output)
        );
        assert!(!p.dir.join("ran").exists(), "{cap}");
        assert!(!p.dir.join("logs").exists(), "{cap}");
        assert!(!p.dir.join("goodflows/history").exists(), "{cap}");
    }
}

#[test]
fn skipped_instances_are_recorded_without_commands() {
    let p = Project::new(
        "[settings]\nfail_fast = false\n\
         [[jobs]]\nname='broken'\ncommand='exit 2'\n\
         [[jobs]]\nname='dependent'\ndepends_on=['broken']\ncommand='true'\n",
    );
    let output = p.run(&["--json", "--history"]);
    assert_eq!(output.status.code(), Some(1));
    let record = record(Path::new(
        summary_of(&output)["history_file"].as_str().unwrap(),
    ));
    let skipped = &record["results"][1];
    assert_eq!(skipped["status"], "skipped");
    assert_eq!(skipped["started"], false);
    assert_eq!(skipped["queued_ms"], 0);
    assert!(skipped["exit_code"].is_null(), "{skipped}");
    assert_eq!(skipped["error"], "dependency did not pass");
    assert!(skipped.get("commands").is_none(), "{skipped}");
    assert_eq!(record["results"][0]["commands"][0]["kind"], "command");
}

#[cfg(target_os = "linux")]
#[test]
fn non_utf8_history_dir_is_reported_lossily() {
    use std::os::unix::ffi::OsStrExt;
    let p = Project::new("[[jobs]]\nname='a'\ncommand='true'\n");
    let name = std::ffi::OsStr::from_bytes(b"hist\xff");
    let output = p
        .command()
        .args(["--json", "--history-dir"])
        .arg(name)
        .output()
        .unwrap();
    success(&output);
    let files = history_files(&p.dir.join(name).join("default"));
    assert_eq!(files.len(), 1);
    let reported = summary_of(&output)["history_file"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(reported, files[0].to_string_lossy());
    assert!(reported.contains("hist\u{fffd}/default/"), "{reported}");
}

// ---- workflow-call jobs ----

const CALLS: &str = r#"
[settings.env]
SECRET_VALUE = "history-secret-9d1e"
[workflows.ci.settings]
history = false
[[workflows.ci.jobs]]
name = "prepare"
command = "true"
[[workflows.ci.jobs]]
name = "call"
workflow = "suite"
depends_on = ["prepare"]
[workflows.suite.settings]
history = true
[[workflows.suite.jobs]]
name = "a"
command = "true"
[[workflows.suite.jobs]]
name = "b"
command = "test -n \"$SECRET_VALUE\""
"#;

#[test]
fn child_history_links_its_parent_and_caller_only() {
    let p = Project::new(CALLS);
    let output = p.run(&["run", "ci", "--jobs", "call", "--json", "--log-dir", "logs"]);
    success(&output);
    let events = events(&output);
    let root = events.last().unwrap();
    assert!(root.get("history_file").is_none());
    assert!(!p.dir.join("goodflows/history/ci").exists());
    let files = history_files(&p.dir.join("goodflows/history/suite"));
    assert_eq!(files.len(), 1);
    let child = record(&files[0]);
    assert_eq!(child["parent_run_id"], root["run_id"]);
    assert_eq!(child["caller_job"], "call");
    // The child ran its complete workflow; the root --jobs list is not copied.
    assert!(child.get("requested_jobs").is_none());
    let mut keys: Vec<_> = child
        .as_object()
        .unwrap()
        .keys()
        .filter(|k| *k != "source")
        .cloned()
        .collect();
    keys.sort();
    let mut expected = vec![
        "schema_version",
        "workflow",
        "run_id",
        "parent_run_id",
        "caller_job",
        "started_at",
        "outcome",
        "duration_ms",
        "parallelism",
        "graph_sha256",
        "max_in_flight",
        "host",
        "execution",
        "results",
    ];
    expected.sort();
    assert_eq!(keys, expected);
    assert_eq!(child["schema_version"], 1);
    // A child inherits the root's scope and id, even running all its jobs.
    assert_eq!(child["execution"]["scope"], "selected");
    assert_ne!(child["execution"]["root_run_id"], child["run_id"]);
    assert_eq!(child["execution"]["root_run_id"], child["parent_run_id"]);
    // Child command measurements stay in the child record.
    for result in child["results"].as_array().unwrap() {
        assert_eq!(result["commands"][0]["kind"], "command");
        assert!(result.get("workflow").is_none() && result.get("child_run_id").is_none());
    }
    let text = std::fs::read_to_string(&files[0]).unwrap();
    for leaked in ["history-secret-9d1e", p.dir.to_str().unwrap(), "logs/"] {
        assert!(!text.contains(leaked), "{leaked}: {text}");
    }
    // --no-history disables every invocation.
    let output = p.run(&["run", "ci", "--no-history", "--json"]);
    success(&output);
    assert_eq!(
        history_files(&p.dir.join("goodflows/history/suite")).len(),
        1
    );
    assert!(common::events(&output)
        .iter()
        .all(|e| e.get("history_file").is_none()));
}

#[test]
fn call_instances_record_their_target_child_and_no_synthetic_cost() {
    let p = Project::new(&CALLS.replace("history = false", "history = true"));
    let output = p.run(&["run", "ci", "--json", "--parallelism", "1"]);
    success(&output);
    let events = events(&output);
    let root = events.last().unwrap();
    let parent = record(Path::new(root["history_file"].as_str().unwrap()));
    assert!(parent.get("parent_run_id").is_none() && parent.get("caller_job").is_none());
    let call = &parent["results"][1];
    let mut keys: Vec<_> = call.as_object().unwrap().keys().cloned().collect();
    keys.sort();
    let mut expected = vec![
        "name",
        "workflow",
        "child_run_id",
        "status",
        "started",
        "executed",
        "exit_code",
        "command",
        "error",
        "blocked_ms",
        "queued_ms",
        "duration_ms",
    ];
    expected.sort();
    assert_eq!(keys, expected, "{call}");
    assert_eq!(call["workflow"], "suite");
    // The call inherits execution evidence from its child's passing leaves.
    assert_eq!(call["executed"], true);
    assert!(call["duration_ms"].is_u64() && call["command"].is_null());
    let child = record(&history_files(&p.dir.join("goodflows/history/suite"))[0]);
    assert_eq!(call["child_run_id"], child["run_id"]);
    // A waiting call takes no slot: one command at a time, not two.
    assert_eq!(parent["max_in_flight"], 1);
    assert_eq!(child["max_in_flight"], 1);
    assert_eq!(parent["results"][0].get("workflow"), None);
}

#[test]
fn reachable_called_graphs_change_the_root_hash() {
    let base = r#"
[settings.env]
A = "1"
[[workflows.ci.jobs]]
name = "call"
workflow = "suite"
condition = { expression = 'env.A == "2"' }
[[workflows.suite.jobs]]
name = "test"
command = "true"
partitions = 2
[[workflows.suite.jobs]]
name = "nested"
workflow = "leaf"
[[workflows.leaf.jobs]]
name = "deep"
command = "true"
[[workflows.unrelated.jobs]]
name = "x"
command = "true"
[environments.wide.partitions]
test = 3
"#;
    let hash = |config: &str, args: &[&str]| {
        let p = Project::new(config);
        let output = p.run(&[&["run", "ci", "--json"], args].concat());
        success(&output);
        // The call condition is false, so no child runs, yet the target counts.
        let events = events(&output);
        assert_eq!(events.iter().filter(|e| e["type"] == "summary").count(), 1);
        summary_of(&output)["graph_sha256"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let root = hash(base, &[]);
    assert_eq!(hash(base, &[]), root);
    for (from, to) in [
        // Child command and grandchild command.
        (
            "name = \"test\"\ncommand = \"true\"",
            "name = \"test\"\ncommand = \"false\"",
        ),
        (
            "name = \"deep\"\ncommand = \"true\"",
            "name = \"deep\"\ncommand = \"false\"",
        ),
        ("partitions = 2", "partitions = 4"),
    ] {
        let changed = base.replace(from, to);
        assert_ne!(changed, base, "{from}");
        assert_ne!(hash(&changed, &[]), root, "{from}");
    }
    assert_ne!(hash(base, &["--env", "wide"]), root);
    // Env values and unreachable workflows do not change the hash.
    assert_eq!(hash(&base.replace("A = \"1\"", "A = \"3\""), &[]), root);
    let unrelated = base.replace(
        "name = \"x\"\ncommand = \"true\"",
        "name = \"x\"\ncommand = \"false\"",
    );
    assert_eq!(hash(&unrelated, &[]), root);
}

#[test]
fn repeated_nested_calls_hash_each_workflow_once() {
    // Each level calls the next twice: 2^40 call paths from 82 written jobs.
    // Expanding every path would never finish; hashing each workflow once does.
    let config = |leaf: &str| {
        let mut config = String::from(
            "[[workflows.ci.jobs]]\nname = 'call'\nworkflow = 'l0'\n\
             condition = { expression = 'false' }\n",
        );
        for level in 0..40 {
            for name in ["a", "b"] {
                config.push_str(&format!(
                    "[[workflows.l{level}.jobs]]\nname = '{name}'\nworkflow = 'l{}'\n",
                    level + 1
                ));
            }
        }
        config.push_str(&format!(
            "[[workflows.l40.jobs]]\nname = 'leaf'\ncommand = '{leaf}'\n"
        ));
        config
    };
    let hash = |config: &str| {
        let p = Project::new(config);
        let output = p.run(&["run", "ci", "--json"]);
        success(&output);
        summary_of(&output)["graph_sha256"]
            .as_str()
            .unwrap()
            .to_owned()
    };
    let root = hash(&config("true"));
    assert_eq!(hash(&config("true")), root);
    // The deepest command still reaches the root hash.
    assert_ne!(hash(&config("false")), root);
}

// ---- run links ----

const SESSION: &str = "T-3bb6cad7-8c04-413a-b23c-5fca67cd4f7b";
const FIRST: &str = "T-0e54fb55-a115-4ac7-80fe-8fde26e76afb";
const SECOND: &str = "T-7a1c2d3e-4f50-4617-8829-a0b1c2d3e4f5";

fn thread(id: &str) -> String {
    format!("https://ampcode.com/threads/{id}")
}

/// git in `dir` with a fixed identity and none of the machine's hooks, which
/// may add trailers.
fn git_in(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args([
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/nonexistent",
        ])
        .args(["-c", "init.defaultBranch=main"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// The links of the history file a run's summary names.
fn links_of(output: &std::process::Output) -> Value {
    success(output);
    let path = summary_of(output)["history_file"]
        .as_str()
        .unwrap()
        .to_owned();
    record(Path::new(&path))
        .get("links")
        .cloned()
        .unwrap_or(Value::Null)
}

const FIRST_MESSAGE: &str = "Add the first part\n\nfollow-up to GOO-200";
const SECOND_MESSAGE: &str = "Add the second part";

#[test]
fn runs_link_their_session_branch_and_squash_commits() {
    let p = Project::new(&format!("[settings]\nticket_prefixes = [\"GOO\"]\n{CI}"));
    git_in(&p.dir, &["init", "-q"]);
    git_in(&p.dir, &["add", "goodflows.toml"]);
    git_in(&p.dir, &["commit", "-q", "-m", "Base"]);
    let base = git_in(&p.dir, &["rev-parse", "HEAD"]);
    git_in(&p.dir, &["update-ref", "refs/remotes/origin/HEAD", &base]);
    git_in(&p.dir, &["checkout", "-q", "-b", "goo-291-fix"]);
    let first = format!("{FIRST_MESSAGE}\n\nAmp-Thread-ID: {}", thread(FIRST));
    let second = format!("{SECOND_MESSAGE}\n\nAmp-Thread-ID: {}", thread(SECOND));
    for message in [&first, &second] {
        git_in(&p.dir, &["commit", "-q", "--allow-empty", "-m", message]);
    }

    // A feature branch in an agent session, with a flag.
    let output = p
        .command()
        .env("AMP_CURRENT_THREAD_ID", SESSION)
        .args(["run", "ci", "--json", "--history", "--ticket", "GOO-300"])
        .output()
        .unwrap();
    // The branch names the ticket; the body's GOO-200 is not one.
    assert_eq!(
        links_of(&output),
        serde_json::json!({
            "threads": [thread(SESSION), thread(SECOND), thread(FIRST)],
            "tickets": ["GOO-300", "GOO-291"],
        })
    );

    // `main` after a squash merge: GitHub's default message copies each
    // commit's message into the body, where the thread lines survive.
    git_in(&p.dir, &["checkout", "-q", "main"]);
    let squash = format!("GOO-291: Fix the thing (#45)\n\n* {first}\n\n* {second}\n");
    git_in(&p.dir, &["commit", "-q", "--allow-empty", "-m", &squash]);
    let head = git_in(&p.dir, &["rev-parse", "HEAD"]);
    git_in(&p.dir, &["update-ref", "refs/remotes/origin/HEAD", &head]);
    let output = p.run(&["run", "ci", "--json", "--history"]);
    assert_eq!(
        links_of(&output),
        serde_json::json!({
            "threads": [thread(FIRST), thread(SECOND)],
            "tickets": ["GOO-291"],
        })
    );

    // A squash message trimmed to its title keeps only the ticket.
    git_in(
        &p.dir,
        &[
            "commit",
            "-q",
            "--amend",
            "--allow-empty",
            "-m",
            "GOO-291: Fix the thing (#45)",
        ],
    );
    let head = git_in(&p.dir, &["rev-parse", "HEAD"]);
    git_in(&p.dir, &["update-ref", "refs/remotes/origin/HEAD", &head]);
    let output = p.run(&["run", "ci", "--json", "--history"]);
    assert_eq!(
        links_of(&output),
        serde_json::json!({"tickets": ["GOO-291"]})
    );
}

#[test]
fn every_invocation_that_records_has_the_runs_links() {
    // A called child records the root's links, also when only it records.
    let p = Project::new(CALLS);
    let suite = p.dir.join("goodflows/history/suite");
    for (args, root_records) in [
        (&["run", "ci", "--json", "--ticket", "GOO-291"][..], false),
        (
            &["run", "ci", "--json", "--ticket", "GOO-291", "--history"],
            true,
        ),
    ] {
        let output = p.run(args);
        success(&output);
        let child = record(history_files(&suite).last().unwrap());
        assert_eq!(child["links"], serde_json::json!({"tickets": ["GOO-291"]}));
        let root = common::events(&output).pop().unwrap();
        match root.get("history_file") {
            Some(path) => {
                assert!(root_records);
                let root = record(Path::new(path.as_str().unwrap()));
                assert_eq!(root["links"], child["links"]);
            }
            None => assert!(!root_records),
        }
    }

    // Outside a git checkout, flags and the session still supply links.
    let outside = Project::new(CI);
    let output = outside
        .command()
        .env("GIT_CEILING_DIRECTORIES", outside.dir.parent().unwrap())
        .env("AMP_CURRENT_THREAD_ID", SESSION)
        .args(["run", "ci", "--json", "--history", "--ticket", "GOO-1"])
        .output()
        .unwrap();
    assert_eq!(
        links_of(&output),
        serde_json::json!({"threads": [thread(SESSION)], "tickets": ["GOO-1"]})
    );

    // Settings `env` never supplies links: only the caller's environment does.
    let p = Project::new(&format!(
        "[settings.env]\nGOODFLOWS_TICKETS = \"GOO-9\"\n\
         GOODFLOWS_THREAD_URLS = \"{}\"\nAMP_CURRENT_THREAD_ID = \"{SESSION}\"\n{CI}",
        thread(FIRST)
    ));
    let output = p.run(&["run", "ci", "--json", "--history"]);
    assert_eq!(links_of(&output), Value::Null);
}

#[test]
fn links_are_collected_once_and_only_when_a_record_is_built() {
    let tools = tempfile::tempdir().unwrap();
    let path = fake_git(tools.path(), None);
    let reports = "[reporting]\nproject = \"p\"\n\
         [[jobs]]\nname = \"t\"\ncommand = \"true\"\nreports = [\"test-timings\"]\n";
    let run = |p: &Project, args: &[&str]| {
        let output = p.command().env("PATH", &path).args(args).output().unwrap();
        success(&output);
        output
    };
    // Neither the file nor the upload: reporting captures `source` with git,
    // but nothing scans for links.
    let p = Project::new(reports);
    git_in(&p.dir, &["init", "-q"]);
    run(&p, &["--json", "--ticket", "GOO-1"]);
    assert!(std::fs::read_to_string(tools.path().join("git.log"))
        .unwrap()
        .contains("rev-parse HEAD"));
    assert_eq!(link_scans(tools.path()), 0);
    // An upload skipped for missing credentials sends nothing.
    let p = Project::new(&reports.replace("\"p\"\n", "\"p\"\nhistory = true\n"));
    run(&p, &["--json", "--ticket", "GOO-1"]);
    assert_eq!(link_scans(tools.path()), 0);

    // History on for a run that calls three workflows: one scan.
    let p = Project::new(
        "[[workflows.ci.jobs]]\nname = \"one\"\nworkflow = \"a\"\n\
         [[workflows.ci.jobs]]\nname = \"two\"\nworkflow = \"b\"\n\
         [[workflows.ci.jobs]]\nname = \"three\"\nworkflow = \"c\"\n\
         [[workflows.a.jobs]]\nname = \"x\"\ncommand = \"true\"\n\
         [[workflows.b.jobs]]\nname = \"y\"\ncommand = \"true\"\n\
         [[workflows.c.jobs]]\nname = \"z\"\ncommand = \"true\"\n",
    );
    git_in(&p.dir, &["init", "-q"]);
    git_in(&p.dir, &["add", "goodflows.toml"]);
    git_in(&p.dir, &["commit", "-q", "-m", "GOO-5 init"]);
    let output = run(
        &p,
        &["run", "ci", "--json", "--history", "--ticket", "GOO-1"],
    );
    assert_eq!(link_scans(tools.path()), 1);
    let files: Vec<_> = common::events(&output)
        .iter()
        .filter_map(|e| e["history_file"].as_str().map(str::to_owned))
        .collect();
    assert_eq!(files.len(), 4);
    for file in files {
        assert_eq!(
            record(Path::new(&file))["links"],
            serde_json::json!({"tickets": ["GOO-1"]})
        );
    }
}

#[test]
fn a_scan_past_its_timeout_adds_no_git_links_and_keeps_the_source() {
    let p = Project::new(&format!("[settings]\nticket_prefixes = [\"GOO\"]\n{CI}"));
    std::fs::write(p.dir.join(".gitignore"), "goodflows/history/\n").unwrap();
    git_in(&p.dir, &["init", "-q"]);
    git_in(&p.dir, &["add", "."]);
    git_in(&p.dir, &["commit", "-q", "-m", "Base"]);
    let base = git_in(&p.dir, &["rev-parse", "HEAD"]);
    git_in(&p.dir, &["update-ref", "refs/remotes/origin/HEAD", &base]);
    // The branch names no ticket, so only the scan supplies git links.
    git_in(&p.dir, &["checkout", "-q", "-b", "feature"]);
    let message = format!("GOO-7 part\n\nAmp-Thread-ID: {}", thread(FIRST));
    git_in(&p.dir, &["commit", "-q", "--allow-empty", "-m", &message]);
    let args = ["run", "ci", "--json", "--history", "--ticket", "GOO-300"];
    let history = |output: &std::process::Output| {
        success(output);
        let path = summary_of(output)["history_file"]
            .as_str()
            .unwrap()
            .to_owned();
        record(Path::new(&path))
    };

    // Without the stall, git supplies the branch's links.
    let scanned = history(&p.run(&args));
    assert_eq!(
        scanned["links"],
        serde_json::json!({"threads": [thread(FIRST)], "tickets": ["GOO-300", "GOO-7"]})
    );

    // A shallow check that outlasts the 2-second timeout: the run still
    // succeeds, with the flag's ticket alone and the same `source`.
    let tools = tempfile::tempdir().unwrap();
    let path = fake_git(tools.path(), Some(10));
    let started = std::time::Instant::now();
    let output = p.command().env("PATH", &path).args(args).output().unwrap();
    let elapsed = started.elapsed();
    let stalled = history(&output);
    assert_eq!(link_scans(tools.path()), 1);
    assert!(elapsed >= std::time::Duration::from_secs(2), "{elapsed:?}");
    assert!(elapsed < std::time::Duration::from_secs(10), "{elapsed:?}");
    assert_eq!(
        stalled["links"],
        serde_json::json!({"tickets": ["GOO-300"]})
    );
    assert_eq!(stalled["source"], scanned["source"]);
    assert!(scanned["source"]["commit"].is_string(), "{scanned}");
}

#[test]
fn history_commands_with_an_unset_project_env_send_nothing() {
    let mock = common::mock::Mock::start(|_, _| {
        common::mock::Reply::Status(200, vec![], r#"{"data":[]}"#.into())
    });
    let p = Project::new(&format!(
        "[reporting]\nproject_env = \"GOODFLOWS_PROJECT\"\n{CI}"
    ));
    for (args, command) in [
        (&["history", "list"][..], "history list"),
        (
            &["history", "show", "0e54fb55-a115-4ac7-80fe-8fde26e76afb"],
            "history show",
        ),
    ] {
        let output = p
            .command()
            .env("GOODFLOWS_URL", &mock.url)
            .env("GOODFLOWS_API_KEY", "sk_test")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        assert!(
            stderr(&output).contains(&format!("{command} requires a project: set GOODFLOWS_PROJECT (reporting project_env) or write [reporting] project = \"<slug>\"")),
            "{}",
            stderr(&output)
        );
    }
    assert!(mock.requests().is_empty());
}
