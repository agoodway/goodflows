mod common;
use common::*;
use serde_json::Value;

fn events(output: &std::process::Output) -> Vec<Value> {
    stdout(output)
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

fn summaries(output: &std::process::Output) -> Vec<Value> {
    events(output)
        .into_iter()
        .filter(|event| event["type"] == "summary")
        .collect()
}

fn error_code(output: &std::process::Output) -> Value {
    let events = events(output);
    let error = events.last().unwrap();
    assert_eq!(error["type"], "error", "{}", stdout(output));
    error["code"].clone()
}

/// `bad` fails until the file `fixed` exists; `after` depends on it; `ok`
/// passes; `late` is skipped by a false condition and never rerun.
const CI: &str = "[settings]\nfail_fast = false\n\
[environments.staging.settings]\nparallelism = 2\n\
[[workflows.ci.jobs]]\nname = 'prep'\ncommand = 'true'\n\
[[workflows.ci.jobs]]\nname = 'bad'\ncommand = 'echo out-$GOODFLOWS_PARTITION; echo err >&2; test -f fixed'\npartitions = 2\ndepends_on = ['prep']\n\
[[workflows.ci.jobs]]\nname = 'after'\ncommand = 'true'\ndepends_on = ['bad']\n\
[[workflows.ci.jobs]]\nname = 'ok'\ncommand = 'true'\n\
[[workflows.ci.jobs]]\nname = 'late'\ncommand = 'true'\ncondition = { shell = 'false' }\n\
[[workflows.other.jobs]]\nname = 'x'\ncommand = 'true'\n";

/// The saved last run of `goodflows.toml`.
const RECORD: &str = ".goodflows/last/goodflows.toml.json";

#[test]
fn both_commands_report_when_there_is_no_previous_run() {
    let p = Project::new(CI);
    for args in [
        &["last"][..],
        &["run", "--failed"],
        &["run", "ci", "--failed"],
    ] {
        let output = p.run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(
            stderr(&output).contains("no previous local run"),
            "{args:?}: {}",
            stderr(&output)
        );
        let json = p.run(&[args, &["--json"]].concat());
        assert_eq!(error_code(&json), "no_last_run", "{args:?}");
    }
}

#[test]
fn last_prints_the_failed_runs_report_again() {
    let p = Project::new(CI);
    let run = p.run(&[
        "run",
        "ci",
        "--env",
        "staging",
        "--output",
        "failures",
        "--log-dir",
        "logs",
    ]);
    assert_eq!(run.status.code(), Some(1), "{}", stderr(&run));
    // `last` exits with the recorded run's exit code.
    let last = p.run(&["last"]);
    assert_eq!(last.status.code(), Some(1), "{}", stderr(&last));
    let (run, last) = (stdout(&run), stdout(&last));
    // The whole closing report, failures, logs and rerun hint included,
    // without the run's live status lines.
    let report = &run[run.find("\nci  FAILED").expect(&run)..];
    assert_eq!(last, report);
    assert!(
        last.contains("  stdout:\n    out-2\n  stderr:\n    err\n"),
        "{last}"
    );
    assert!(last.contains("stderr log: logs/ci/"), "{last}");
    assert!(last.ends_with("Rerun failed: goodflows run ci --env=staging --jobs='bad,after'\n"));

    // `--json` repeats the run's summary event unchanged.
    let run = p.run(&["run", "ci", "--json"]);
    let last = p.run(&["last", "--json"]);
    assert_eq!(last.status.code(), Some(1));
    assert_eq!(summaries(&last), summaries(&run));
    assert_eq!(events(&last).len(), 1);

    // The record leaves log paths out; `last` derives them from the log
    // directory again.
    let run = p.run(&["run", "ci", "--json", "--log-dir", "json-logs"]);
    let summary = summaries(&p.run(&["last", "--json"])).pop().unwrap();
    assert_eq!(summary, summaries(&run)[0]);
    let record = p.read(RECORD);
    assert!(!record.contains("stdout_log") && !record.contains("stderr_log"));
    let logs = run_dir(&p.dir.join("json-logs/ci"));
    for (key, name, text) in [
        ("stdout_log", "002-bad.p02.stdout.log", "out-2\n"),
        ("stderr_log", "002-bad.p02.stderr.log", "err\n"),
    ] {
        let path = p.dir.join(summary["results"][2][key].as_str().unwrap());
        assert_eq!(path, logs.join(name));
        assert_eq!(std::fs::read_to_string(path).unwrap(), text);
    }

    // A run of another workflow replaces the record, and it passed.
    success(&p.run(&["run", "other"]));
    let last = p.run(&["last", "--json"]);
    success(&last);
    assert_eq!(summaries(&last)[0]["workflow"], "other");
    // Run-only flags do not apply.
    assert_eq!(
        error_code(&p.run(&["last", "--json", "--jobs", "ok"])),
        "usage"
    );
}

#[test]
fn last_shows_called_workflow_reports_before_the_root() {
    let p = Project::new(
        "[[workflows.ci.jobs]]\nname = 'call'\nworkflow = 'suite'\n\
         [[workflows.suite.jobs]]\nname = 'work'\ncommand = 'false'\n",
    );
    let run = p.run(&["run", "ci", "--json"]);
    assert_eq!(run.status.code(), Some(1));
    let last = p.run(&["last", "--json"]);
    let shown = summaries(&last);
    assert_eq!(shown, summaries(&run));
    assert_eq!(shown.len(), 2);
    assert_eq!(shown[0]["workflow"], "suite");
    assert_eq!(shown[0]["parent_run_id"], shown[1]["invocation_id"]);
}

#[test]
fn run_failed_reruns_the_rerun_hint_jobs() {
    let p = Project::new(CI);
    let first = p.run(&[
        "run",
        "ci",
        "--env",
        "staging",
        "--config",
        "goodflows.toml",
    ]);
    assert_eq!(first.status.code(), Some(1));
    // The hint the failed run printed.
    let hint = stdout(&first)
        .lines()
        .find_map(|line| line.strip_prefix("Rerun failed: "))
        .expect("rerun hint")
        .to_owned();
    assert_eq!(
        hint,
        "goodflows run ci --config=goodflows.toml --env=staging --jobs='bad,after'"
    );

    // Still failing: the same jobs, with their dependency, in the same
    // workflow and environment, keeping the explicit --config.
    let again = p.run(&["run", "--failed", "--json"]);
    assert_eq!(again.status.code(), Some(1));
    let summary = summaries(&again).pop().unwrap();
    assert_eq!(summary["workflow"], "ci");
    assert_eq!(summary["environment"], "staging");
    assert_eq!(summary["parallelism"], 2);
    let names: Vec<_> = summary["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["prep", "bad", "bad", "after"]);
    // Its own hint names the same jobs; it was not given --config.
    let text = stdout(&p.run(&["last"]));
    assert!(
        text.ends_with("Rerun failed: goodflows run ci --env=staging --jobs='bad,after'\n"),
        "{text}"
    );

    // A named workflow or environment must match the last run's.
    let other = p.run(&["run", "other", "--failed", "--json"]);
    assert_eq!(error_code(&other), "no_last_run");
    let env = p.run(&["run", "--failed", "--env", "prod", "--json"]);
    assert_eq!(error_code(&env), "no_last_run");
    assert_eq!(
        error_code(&p.run(&["run", "--failed", "--jobs", "ok", "--json"])),
        "usage"
    );

    // Fixed: the rerun passes, and then nothing is left to rerun.
    std::fs::write(p.dir.join("fixed"), "").unwrap();
    success(&p.run(&["run", "ci", "--failed", "--env", "staging"]));
    let nothing = p.run(&["run", "--failed", "--json"]);
    assert_eq!(nothing.status.code(), Some(2));
    assert_eq!(error_code(&nothing), "no_failed_jobs");
}

#[test]
fn a_run_leaves_git_status_clean_and_keeps_a_users_gitignore() {
    let p = Project::new("[[jobs]]\nname = 'a'\ncommand = 'true'\n");
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(&p.dir)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    git(&["init", "-q"]);
    success(&p.run(&[]));
    assert_eq!(p.read(".goodflows/.gitignore"), "*\n");
    assert_eq!(git(&["status", "--short"]), "?? goodflows.toml\n");

    // A user's own rules stay.
    std::fs::write(p.dir.join(".goodflows/.gitignore"), "last/\n").unwrap();
    success(&p.run(&[]));
    assert_eq!(p.read(".goodflows/.gitignore"), "last/\n");
}

#[test]
fn last_exits_with_the_recorded_runs_exit_code() {
    let p = Project::new(
        "[[workflows.pass.jobs]]\nname = 'a'\ncommand = 'true'\n\
         [[workflows.fail.jobs]]\nname = 'a'\ncommand = 'false'\n\
         [[workflows.slow.jobs]]\nname = 'a'\ncommand = 'touch started; sleep 30'\n",
    );
    assert_eq!(p.run(&["last"]).status.code(), Some(2));
    for (workflow, code) in [("fail", 1), ("pass", 0)] {
        assert_eq!(p.run(&["run", workflow]).status.code(), Some(code));
        assert_eq!(p.run(&["last"]).status.code(), Some(code), "{workflow}");
        assert_eq!(p.run(&["last", "--json"]).status.code(), Some(code));
    }

    // A run stopped by SIGTERM exits 143, and so does `last`.
    let mut run = p
        .command()
        .args(["run", "slow"])
        .stdout(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !p.dir.join("started").exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "the job never started"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    // SAFETY: kill only sends a signal to the child this test spawned.
    unsafe { libc::kill(run.id() as i32, libc::SIGTERM) };
    assert_eq!(run.wait().unwrap().code(), Some(143));
    assert_eq!(p.run(&["last"]).status.code(), Some(143));

    // A record written before the exit code was kept falls back to the
    // summary: a failed run exits 1.
    let path = p.dir.join(RECORD);
    assert_eq!(p.run(&["run", "fail"]).status.code(), Some(1));
    let mut record: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(record["exit_code"], 1);
    record.as_object_mut().unwrap().remove("exit_code");
    std::fs::write(&path, record.to_string()).unwrap();
    assert_eq!(p.run(&["last"]).status.code(), Some(1));
}

/// The shared acceptance case `id`, read as-is from the Web-owned corpus.
fn case(id: &str) -> Value {
    let path = format!(
        "{}/tests/fixtures/enforcement/cases/{id}.json",
        env!("CARGO_MANIFEST_DIR")
    );
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

/// Check a root summary against a case step's `expect`.
fn expect_step(output: &std::process::Output, expect: &Value) {
    assert_eq!(
        output.status.code().map(i64::from),
        expect["exit"].as_i64(),
        "{}",
        stderr(output)
    );
    let summary = summaries(output).pop().expect("a root summary");
    let record = &expect["record"];
    assert_eq!(summary["outcome"], record["outcome"]);
    assert_eq!(summary["execution"]["scope"], record["scope"]);
    assert_eq!(summary["requirements"], record["requirements"]);
    let statuses: serde_json::Map<_, _> = summary["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| (r["name"].as_str().unwrap().to_owned(), r["status"].clone()))
        .collect();
    assert_eq!(Value::Object(statuses), record["statuses"]);
    assert_eq!(summary["delivery"], expect["delivery"]);
    assert_eq!(summary["exit_code"], expect["exit"]);
}

#[test]
fn e14_a_retry_of_the_failed_cli_requirement_is_partial() {
    let case = case("E14");
    let p = Project::new(case["cli"]["config"].as_str().unwrap());
    for step in case["cli"]["sequence"].as_array().unwrap() {
        if let Some(before) = step["before"].as_str() {
            let status = std::process::Command::new("sh")
                .args(["-c", before])
                .current_dir(&p.dir)
                .status()
                .unwrap();
            assert!(status.success(), "{before}");
        }
        // `--require-passed lint,test` is comma-separated in the case.
        let argv: Vec<&str> = step["argv"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap())
            .chain(["--json"])
            .collect();
        expect_step(&p.run(&argv), &step["expect"]);
    }
    // `last` shows the retry as partial, and exits with its exit code.
    let last = p.run(&["last"]);
    success(&last);
    let text = stdout(&last);
    assert!(
        text.contains("\nscope: retry  partial: 1 required job not selected (lint)\n"),
        "{text}"
    );
}

#[test]
fn e14_the_failed_runs_hints_never_reassert_a_passed_cli_name() {
    let case = case("E14");
    let p = Project::new(case["cli"]["config"].as_str().unwrap());
    let run = p.run(&["run", "backend", "--require-passed", "lint,test"]);
    assert_eq!(run.status.code(), Some(1));
    let text = stdout(&run);
    assert!(text.contains("Required not met: test (failed)"), "{text}");
    // `lint` passed: a partial rerun requiring it again would exit 2.
    let hint = "goodflows run backend --jobs=test --require-passed=test";
    assert!(text.ends_with(&format!("Rerun failed: {hint}\n")), "{text}");
    std::fs::write(p.dir.join("fixed"), "").unwrap();
    let words: Vec<&str> = hint.split(' ').skip(1).collect();
    success(&p.run(&words));
}

/// E01's config: `test`, required by the workflow, is skipped by its condition.
#[test]
fn last_after_a_skip_only_failure_offers_a_retry_of_the_required_job() {
    let case = case("E01");
    let p = Project::new(case["cli"]["config"].as_str().unwrap());
    let run = p.run(&["run", "backend", "--base-only"]);
    assert_eq!(run.status.code(), Some(1));
    let last = p.run(&["last"]);
    assert_eq!(last.status.code(), Some(1));
    let text = stdout(&last);
    assert!(text.contains("backend  FAILED"), "{text}");
    assert!(
        text.contains("\nRequired not met: test (skipped_condition)\n"),
        "{text}"
    );
    // No job failed, so there is no Failures section, but a retry is offered.
    assert!(!text.contains("Failures"), "{text}");
    assert!(
        text.ends_with("Rerun failed: goodflows run backend --jobs=test --base-only\n"),
        "{text}"
    );
    let json = summaries(&p.run(&["last", "--json"])).pop().unwrap();
    assert_eq!(
        json["rerun_command"],
        "goodflows run backend --jobs=test --base-only"
    );

    // The retry reruns only the required job, in the original trust mode,
    // which another mode cannot replace, and never counts as complete.
    for flag in ["--reject-overrides", "--require-complete"] {
        let output = p.run(&["run", "--failed", flag, "--json"]);
        assert_eq!(error_code(&output), "usage", "{flag}");
    }
    let retry = p.run(&["run", "--failed", "--json"]);
    assert_eq!(retry.status.code(), Some(1));
    let summary = summaries(&retry).pop().unwrap();
    assert_eq!(summary["execution"]["scope"], "retry");
    assert_eq!(summary["execution"]["config_mode"], "base_only");
    assert_eq!(summary["results"].as_array().unwrap().len(), 1);
    assert_eq!(summary["results"][0]["name"], "test");
    assert_eq!(
        summary["requirements"]["out_of_scope"],
        serde_json::json!([{"job":"lint", "reason":"not_selected"}])
    );

    // A partial retry cannot meet --require-complete, so the whole run is
    // offered as well.
    let run = p.run(&[
        "run",
        "backend",
        "--base-only",
        "--require-passed=lint",
        "--require-complete",
        "--json",
    ]);
    assert_eq!(run.status.code(), Some(1));
    let failed = "goodflows run backend --jobs=test --base-only";
    let whole = "goodflows run backend --require-passed=lint --require-complete --base-only";
    let summary = summaries(&run).pop().unwrap();
    assert_eq!(summary["rerun_command"], failed);
    assert_eq!(summary["rerun_workflow_command"], whole);
    let text = stdout(&p.run(&["last"]));
    assert!(
        text.ends_with(&format!(
            "Rerun failed: {failed}\nRerun workflow: {whole}\n"
        )),
        "{text}"
    );
}

#[test]
fn run_failed_refuses_a_required_job_removed_from_the_config() {
    let config = |required: &str, jobs: &[&str]| {
        let mut config = format!("[workflows.ci]\nrequire_passed = [{required}]\n");
        for job in jobs {
            let command = if *job == "test" { "false" } else { "true" };
            config += &format!("[[workflows.ci.jobs]]\nname = '{job}'\ncommand = '{command}'\n");
        }
        config
    };
    for cli in [&[][..], &["--require-passed", "lint,test"]] {
        let p = Project::new(&config("'lint', 'test'", &["lint", "test"]));
        let run = p.run(&[&["run", "ci"], cli].concat());
        assert_eq!(run.status.code(), Some(1), "{cli:?}");
        let record = p.read(RECORD);
        // Without the job, or with the job no longer required.
        for changed in [
            config("'lint'", &["lint"]),
            config("'lint'", &["lint", "test"]),
        ] {
            std::fs::write(p.dir.join("goodflows.toml"), &changed).unwrap();
            let retry = p.run(&["run", "--failed", "--json"]);
            assert_eq!(retry.status.code(), Some(2), "{cli:?}: {}", stdout(&retry));
            assert_eq!(
                error_code(&retry),
                "required_jobs_changed",
                "{cli:?} {changed}"
            );
            assert!(summaries(&retry).is_empty(), "{cli:?}");
            assert_eq!(p.read(RECORD), record, "{cli:?}");
        }
    }
}

#[test]
fn a_retry_of_a_diagnostic_run_stays_diagnostic() {
    let p = Project::new(
        "require_passed = ['test']\n[[jobs]]\nname = 'test'\ncommand = 'test -f fixed'\n",
    );
    let run = p.run(&["run", "--no-require-passed"]);
    assert_eq!(run.status.code(), Some(1));
    std::fs::write(p.dir.join("fixed"), "").unwrap();
    let retry = p.run(&["run", "--failed", "--json"]);
    success(&retry);
    let summary = summaries(&retry).pop().unwrap();
    assert_eq!(summary["execution"]["scope"], "diagnostic");
    assert_eq!(summary["requirements"]["enforced"], false);
    assert_eq!(summary["requirements"]["met"], Value::Null);
}

#[test]
fn an_invalid_record_stops_last_and_retry() {
    let p = Project::new("[[jobs]]\nname = 'a'\ncommand = 'echo ran >> runs; exit 1'\n");
    assert_eq!(p.run(&[]).status.code(), Some(1));
    let path = p.dir.join(RECORD);
    let valid: Value = serde_json::from_str(&p.read(RECORD)).unwrap();
    let mut mistyped = valid.clone();
    mistyped["enforcement"]["require_reporting"] = "false".into();
    let mut empty = valid.clone();
    empty["summaries"] = serde_json::json!([]);
    let truncated = valid.to_string()[..200].to_owned();
    for record in [
        Some(truncated),
        Some(empty.to_string()),
        Some(mistyped.to_string()),
        None,
    ] {
        std::fs::remove_file(&path).unwrap();
        match &record {
            Some(text) => std::fs::write(&path, text).unwrap(),
            None => std::os::unix::fs::symlink("missing.json", &path).unwrap(),
        }
        for args in [&["last", "--json"][..], &["run", "--failed", "--json"]] {
            let output = p.run(args);
            assert_eq!(output.status.code(), Some(2), "{args:?} {record:?}");
            assert_eq!(error_code(&output), "invalid_record", "{args:?} {record:?}");
        }
    }
    assert_eq!(p.read("runs"), "ran\n");
}

#[test]
fn a_custom_config_keeps_its_own_record_and_trust_mode() {
    let p = Project::new("[[jobs]]\nname = 'other'\ncommand = 'true'\n");
    std::fs::write(
        p.dir.join("custom ci.toml"),
        "[workflows.ci]\nrequire_passed = ['lint', 'test']\n\
         [[workflows.ci.jobs]]\nname = 'lint'\ncommand = 'true'\n\
         [[workflows.ci.jobs]]\nname = 'test'\ncommand = 'false'\n",
    )
    .unwrap();
    let config = "--config=custom ci.toml";
    let run = p.run(&[
        "run",
        "ci",
        config,
        "--require-complete",
        "--reject-overrides",
        "--json",
    ]);
    assert_eq!(run.status.code(), Some(1), "{}", stdout(&run));
    assert_eq!(
        summaries(&p.run(&["last", config, "--json"])),
        summaries(&run)
    );
    assert_eq!(error_code(&p.run(&["last", "--json"])), "no_last_run");

    let retry = p.run(&["run", config, "--failed", "--json"]);
    assert_eq!(retry.status.code(), Some(1), "{}", stdout(&retry));
    let summary = summaries(&retry).pop().unwrap();
    assert_eq!(summary["results"].as_array().unwrap().len(), 1);
    assert_eq!(summary["results"][0]["name"], "test");
    assert_eq!(summary["execution"]["config_mode"], "reject_overrides");
    // A retry is partial, so it never offers to rerun the complete workflow.
    assert!(summary.get("rerun_workflow_command").is_none(), "{summary}");
}

#[test]
fn a_record_in_the_old_location_is_used_until_a_run_replaces_it() {
    let p = Project::new("[[jobs]]\nname = 'a'\ncommand = 'test -f fixed'\n");
    let run = p.run(&["run", "--base-only", "--json"]);
    assert_eq!(run.status.code(), Some(1));
    // The old record kept only delivery and completeness in `enforcement`.
    let mut record: Value = serde_json::from_str(&p.read(RECORD)).unwrap();
    record["enforcement"] =
        serde_json::json!({"require_reporting": false, "require_complete": false});
    let old = ".goodflows/blood-last/goodflows.toml.json";
    std::fs::create_dir(p.dir.join(".goodflows/blood-last")).unwrap();
    std::fs::write(p.dir.join(old), record.to_string()).unwrap();
    std::fs::remove_file(p.dir.join(RECORD)).unwrap();

    assert_eq!(summaries(&p.run(&["last", "--json"])), summaries(&run));
    assert!(!p.dir.join(RECORD).exists());
    std::fs::write(p.dir.join("fixed"), "").unwrap();
    let retry = p.run(&["run", "--failed", "--json"]);
    success(&retry);
    let summary = summaries(&retry).pop().unwrap();
    assert_eq!(summary["execution"]["config_mode"], "base_only");
    // The retry saved a shared record, which now wins; the old one is kept.
    assert_eq!(summaries(&p.run(&["last", "--json"])), [summary]);
    assert_eq!(p.read(old), record.to_string());
}

#[test]
fn a_retry_still_requires_the_reporting_its_run_required() {
    let jobs = "[[jobs]]\nname = 'a'\ncommand = 'echo ran >> runs; exit 1'\n";
    let p = Project::new(&format!(
        "[reporting]\nproject = 'p'\nhistory = true\n{jobs}"
    ));
    let run = p
        .command()
        .args(["run", "--require-reporting"])
        .env("GOODFLOWS_URL", "http://127.0.0.1:9")
        .env("GOODFLOWS_API_KEY", "test-key")
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(1), "{}", stderr(&run));
    std::fs::write(p.dir.join("goodflows.toml"), jobs).unwrap();
    let retry = p.run(&["run", "--failed", "--json"]);
    assert_eq!(error_code(&retry), "reporting_unavailable");
    assert_eq!(p.read("runs"), "ran\n");
}

#[test]
fn last_exits_nonzero_when_only_the_required_delivery_failed() {
    let p = Project::new(
        "[reporting]\nproject = 'p'\nhistory = true\n\
         [[jobs]]\nname = 'a'\ncommand = 'true'\n",
    );
    // Nothing listens on the discard port: the upload cannot be acknowledged.
    let run = p
        .command()
        .args(["run", "--require-reporting"])
        .env("GOODFLOWS_URL", "http://127.0.0.1:9")
        .env("GOODFLOWS_API_KEY", "test-key")
        .output()
        .unwrap();
    assert_eq!(run.status.code(), Some(1), "{}", stderr(&run));
    let last = p.run(&["last", "--json"]);
    assert_eq!(last.status.code(), Some(1));
    let summary = summaries(&last).pop().unwrap();
    assert_eq!(
        (&summary["success"], &summary["exit_code"]),
        (&true.into(), &1.into())
    );
    let delivery = summary["delivery"].as_str().unwrap();
    assert!(
        !matches!(delivery, "acknowledged" | "disabled"),
        "{delivery}"
    );
    // The text report never presents the run as an overall success.
    let text = stdout(&p.run(&["last"]));
    assert!(text.contains("PASSED  EXIT 1"), "{text}");
    assert!(
        text.contains(&format!("\ndelivery: {delivery}\n")),
        "{text}"
    );
    assert!(
        text.contains("exit 1: the jobs passed, but --require-reporting: the server did not acknowledge every run record"),
        "{text}"
    );
}
