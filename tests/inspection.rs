mod common;
use common::*;

#[test]
fn list_shows_all_job_fields_and_effective_settings() {
    let p = Project::new(
        r#"
[settings]
parallelism = 9
fail_fast = true
[[jobs]]
name = "setup"
command = "true"
[[jobs]]
name = "test"
command = "printf '%s' 'hello world'"
condition = "touch evaluated"
depends_on = ["setup"]
timeout_secs = 30
env = { FOO = "bar" }
shell = false
"#,
    );
    let output = p.run(&[
        "list",
        "--json",
        "--jobs",
        "test",
        "--parallelism",
        "2",
        "--no-fail-fast",
    ]);
    success(&output);
    let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(event["settings"]["parallelism"], 2);
    assert_eq!(event["settings"]["fail_fast"], false);
    assert_eq!(
        event["settings"]["workdir"],
        p.dir.canonicalize().unwrap().to_str().unwrap()
    );
    let jobs = event["jobs"].as_array().unwrap();
    assert_eq!(jobs.len(), 2);
    assert_eq!(jobs[1]["timeout_secs"], 30);
    assert_eq!(jobs[1]["env"]["FOO"], "bar");
    assert_eq!(jobs[1]["shell"], false);
    assert_eq!(jobs[1]["condition"], "touch evaluated");
    for (key, value) in [
        ("condition", serde_json::Value::Null),
        ("timeout_secs", serde_json::Value::Null),
        ("env", serde_json::json!({})),
        ("shell", serde_json::json!(true)),
        ("depends_on", serde_json::json!([])),
    ] {
        assert_eq!(jobs[0].get(key), Some(&value));
    }
    let output = p.run(&["list", "--parallelism", "2", "--no-fail-fast"]);
    success(&output);
    let text = stdout(&output);
    for field in [
        "parallelism=2",
        "fail_fast=false",
        "workdir:",
        "timeout_secs=30",
        "shell=false",
        "FOO",
        "bar",
        "condition: touch evaluated",
    ] {
        assert!(text.contains(field), "missing {field}: {text}");
    }
    success(&p.run(&["validate"]));
    assert!(!p.dir.join("evaluated").exists());
}

#[test]
fn automatic_parallelism_is_resolved_for_list_as_for_run() {
    let p = Project::new(
        "[settings]\nparallelism=0\nfail_fast=false\n[[jobs]]\nname='a'\ncommand='true'",
    );
    let list = p.run(&["list", "--json"]);
    let run = p.run(&["--json"]);
    success(&list);
    success(&run);
    let list: serde_json::Value = serde_json::from_slice(&list.stdout).unwrap();
    let run: serde_json::Value =
        serde_json::from_str(stdout(&run).lines().next().unwrap()).unwrap();
    assert_eq!(
        list["settings"]["parallelism"],
        std::thread::available_parallelism()
            .map(usize::from)
            .unwrap_or(1)
    );
    for field in ["parallelism", "fail_fast", "workdir"] {
        assert_eq!(list["settings"][field], run[field]);
    }
}

#[test]
fn inspection_includes_steps_conditions_and_output_mappings_without_execution() {
    let p = Project::new(
        r#"
[[jobs]]
name = "checks"
condition = { expression = 'env.ENABLED == "1"' }
outputs = { flag = "steps.scan.outputs.flag" }
[[jobs.steps]]
id = "scan"
command = "touch evaluated"
env = { MODE = "scan" }
shell = false
condition = { shell = "touch evaluated" }
"#,
    );
    for args in [vec!["list", "--json"], vec!["list"], vec!["validate"]] {
        let output = p.run(&args);
        success(&output);
        if args.contains(&"--json") {
            let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
            assert!(event["jobs"][0]["command"].is_null());
            assert_eq!(
                event["jobs"][0]["outputs"]["flag"],
                "steps.scan.outputs.flag"
            );
            assert_eq!(event["jobs"][0]["steps"][0]["env"]["MODE"], "scan");
            assert_eq!(event["jobs"][0]["steps"][0]["shell"], false);
        } else if args[0] == "list" {
            for field in [
                "step scan",
                "env.ENABLED",
                "steps.scan.outputs.flag",
                "MODE",
                "shell=false",
            ] {
                assert!(stdout(&output).contains(field));
            }
        }
        assert!(!p.dir.join("evaluated").exists());
    }
}

#[test]
fn validation_describes_requested_selected_and_total_jobs() {
    let p = Project::new("[[jobs]]\nname='fmt'\ncommand='true'\n[[jobs]]\nname='test'\ncommand='true'\ndepends_on=['fmt']\n[[jobs]]\nname='other'\ncommand='true'");
    for (args, requested, selected) in [
        (
            vec!["validate", "--json", "--jobs", "test"],
            serde_json::json!(["test"]),
            serde_json::json!(["fmt", "test"]),
        ),
        (
            vec!["validate", "--json"],
            serde_json::json!([]),
            serde_json::json!(["fmt", "test", "other"]),
        ),
    ] {
        let output = p.run(&args);
        success(&output);
        let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(event["requested_jobs"], requested);
        assert_eq!(event["selected_jobs"], selected);
        assert_eq!(event["jobs"], selected.as_array().unwrap().len());
        assert_eq!(event["total_defined_jobs"], 3);
    }
    let output = p.run(&["validate", "--jobs", "test"]);
    success(&output);
    for field in ["2 selected", "3 defined", "fmt", "test"] {
        assert!(stdout(&output).contains(field));
    }
}

#[test]
fn cycle_error_names_one_actual_cycle_without_downstream_jobs() {
    let p = Project::new("[[jobs]]\nname='innocent'\ncommand='true'\ndepends_on=['a']\n[[jobs]]\nname='a'\ncommand='true'\ndepends_on=['b']\n[[jobs]]\nname='b'\ncommand='true'\ndepends_on=['a']");
    let output = p.run(&["validate", "--json"]);
    assert!(!output.status.success());
    let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(event["type"], "error");
    assert!(event["message"]
        .as_str()
        .unwrap()
        .contains("dependency cycle detected: a -> b -> a"));
    assert!(!event["message"].as_str().unwrap().contains("innocent"));
}

/// Runs `validate`, `list` and a plain run for a config that must be rejected
/// before any command executes, and checks the error message.
fn assert_rejected(config: &str, message: &str) {
    let p = Project::new(config);
    for args in [&["validate"][..], &["list"][..], &[][..]] {
        let output = p.run(args);
        assert_eq!(
            output.status.code(),
            Some(2),
            "accepted {config:?} {args:?}"
        );
        assert!(
            stderr(&output).contains(message),
            "expected {message:?} for {config:?}: {}",
            stderr(&output)
        );
        assert!(!p.dir.join("ran").exists());
    }
}

#[test]
fn invalid_partition_configs_fail_validation_before_execution() {
    const SAFE: &str = "name='safe'\ncommand='touch ran'\n";
    const REPORTING: &str = "[reporting]\nproject='goodcases'\n";
    let jobs = [
        ("name='test'\ncommand='true'\npartitions=0\n", "job 'test': partitions count must be from 1 to 64, got 0"),
        ("name='test'\ncommand='true'\npartitions=65\n", "job 'test': partitions count must be from 1 to 64, got 65"),
        ("name='test'\ncommand='true'\npartitions=-1\n", "job 'test': partitions count must be from 1 to 64, got -1"),
        ("name='test'\ncommand='true'\npartitions={count=-1}\n", "job 'test': partitions count must be from 1 to 64, got -1"),
        ("name='test'\ncommand='true'\npartitions=9223372036854775807\n", "job 'test': partitions count must be from 1 to 64, got 9223372036854775807"),
        ("name='test'\ncommand='true'\npartitions={count=4294967296}\n", "job 'test': partitions count must be from 1 to 64, got 4294967296"),
        ("name='test'\ncommand='true'\npartitions={count=3,strategy='timings'}\n", "partitions strategy 'timings' is not supported"),
        ("name='test'\ncommand='true'\npartitions={count=3,files=['a']}\n", "partitions key 'files' is not supported"),
        ("name='test'\ncommand='true'\npartitions='three'\n", "expected a partition count integer"),
        ("name='test'\npartitions=2\noutputs={x='steps.a.outputs.x'}\n[[JOBS.steps]]\nid='a'\ncommand='true'\n", "partitioned jobs publish no job outputs"),
        ("name='test'\ncommand='true'\npartitions=2\nenv={GOODFLOWS_PARTITION='1'}\n", "reserved variable GOODFLOWS_PARTITION"),
        ("name='test'\ncommand='true'\nenv={GOODFLOWS_PARTITION_COUNT='1'}\n", "reserved variable GOODFLOWS_PARTITION_COUNT"),
        ("name='test'\ncommand='true'\nenv={GOODFLOWS_ENVIRONMENT='local'}\n", "reserved variable GOODFLOWS_ENVIRONMENT"),
        ("name='test'\n[[JOBS.steps]]\nid='a'\ncommand='true'\nenv={GOODFLOWS_ENVIRONMENT='local'}\n", "reserved variable GOODFLOWS_ENVIRONMENT"),
        ("name='test'\n[[JOBS.steps]]\nid='a'\ncommand='true'\nenv={GOODFLOWS_PARTITION='1'}\n", "reserved variable GOODFLOWS_PARTITION"),
        ("name='test'\ncommand='true'\npartitions=2\n[[JOBS]]\nname='after'\ncommand='true'\ndepends_on=['test']\ncondition={expression='needs.test.outputs.x == 1'}\n", "partitioned job 'test' publishes no outputs"),
        ("name='test'\ncommand='true'\npartitions=2\n[[JOBS]]\nname='after'\ndepends_on=['test']\n[[JOBS.steps]]\nid='a'\ncommand='true'\ncondition={expression='needs.test.outputs.x'}\n", "partitioned job 'test' publishes no outputs"),
        ("name='test'\ncommand='true'\npartitions=2\n[[JOBS]]\nname='after'\ndepends_on=['test']\noutputs={x='needs.test.outputs.x'}\n[[JOBS.steps]]\nid='a'\ncommand='true'\n", "partitioned job 'test' publishes no outputs"),
    ];
    for (job, message) in jobs {
        let top = format!("[[jobs]]\n{SAFE}[[jobs]]\n{}", job.replace("JOBS", "jobs"));
        assert_rejected(&top, message);
        let named = format!(
            "[[workflows.ci.jobs]]\n{SAFE}[[workflows.ci.jobs]]\n{}",
            job.replace("JOBS", "workflows.ci.jobs")
        );
        // Parse errors carry a TOML location instead of workflow/job context.
        if message.starts_with("job ") {
            assert_rejected(&named, &format!("workflow 'ci': {message}"));
        } else {
            assert_rejected(&named, message);
        }
    }
    // Partitioned jobs may declare reports; each instance collects its own directory.
    for jobs in ["jobs", "workflows.ci.jobs"] {
        let p = Project::new(&format!(
            "{REPORTING}[[{jobs}]]\n{SAFE}[[{jobs}]]\nname='test'\ncommand='true'\npartitions=3\nreports=['test-timings']\n"
        ));
        let output = p.run(&["validate", "--json"]);
        success(&output);
        assert!(!p.dir.join("ran").exists());
        assert!(!p.dir.join(".goodflows").exists());
    }
    // Reporting credential variables must not name a partition variable.
    for (field, name) in [
        ("token_env", "GOODFLOWS_PARTITION"),
        ("url_env", "GOODFLOWS_PARTITION"),
        ("token_env", "GOODFLOWS_PARTITION_COUNT"),
        ("url_env", "GOODFLOWS_PARTITION_COUNT"),
        ("token_env", "GOODFLOWS_ENVIRONMENT"),
        ("url_env", "GOODFLOWS_ENVIRONMENT"),
    ] {
        for jobs in [
            format!("[[jobs]]\n{SAFE}"),
            format!("[[workflows.ci.jobs]]\n{SAFE}"),
        ] {
            assert_rejected(
                &format!("{REPORTING}{field}='{name}'\n{jobs}"),
                &format!("{field} must not name a reserved goodflows variable"),
            );
        }
    }
}

#[test]
fn list_shows_partition_configuration_without_execution() {
    let p = Project::new(
        r#"
[[jobs]]
name = "compile"
command = "touch ran"
[[jobs]]
name = "test"
command = "touch ran"
depends_on = ["compile"]
partitions = 3
[[jobs]]
name = "table"
command = "touch ran"
partitions = { count = 2, strategy = "index" }
"#,
    );
    let output = p.run(&["list", "--json"]);
    success(&output);
    let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let jobs = event["jobs"].as_array().unwrap();
    assert_eq!(jobs.len(), 3);
    assert!(jobs[0].get("partitions").is_none());
    assert_eq!(
        jobs[1]["partitions"],
        serde_json::json!({"count": 3, "strategy": "index"})
    );
    assert_eq!(
        jobs[2]["partitions"],
        serde_json::json!({"count": 2, "strategy": "index"})
    );

    let output = p.run(&["list"]);
    success(&output);
    let text = stdout(&output);
    assert_eq!(text.matches("  test  depends_on").count(), 1, "{text}");
    assert!(text.contains("partitions: 3 (strategy=index)"), "{text}");
    assert!(text.contains("partitions: 2 (strategy=index)"), "{text}");
    assert_eq!(text.matches("partitions:").count(), 2, "{text}");

    let output = p.run(&["validate", "--json"]);
    success(&output);
    let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(event["total_defined_jobs"], 3);
    assert_eq!(event["jobs"], 3);
    assert_eq!(
        event["selected_jobs"],
        serde_json::json!(["compile", "test", "table"])
    );
    let output = p.run(&["validate", "--jobs", "test"]);
    success(&output);
    assert!(stdout(&output).contains("Config valid (2 selected / 3 defined jobs)"));
    assert!(!p.dir.join("ran").exists());
}

#[test]
fn validate_counts_configured_jobs_not_instances() {
    let p = Project::new(
        "[[jobs]]\nname='compile'\ncommand='true'\n[[jobs]]\nname='test'\ncommand='true'\npartitions=3\n[[workflows.ci.jobs]]\nname='test'\ncommand='true'\npartitions=3\n",
    );
    let output = p.run(&["validate", "default", "--json"]);
    success(&output);
    let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(event["total_defined_jobs"], 2);
    let output = p.run(&["validate", "--json"]);
    success(&output);
    let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(event["total_defined_jobs"], 3);
    assert_eq!(event["workflows"][0]["jobs"], 1);
    assert_eq!(event["workflows"][1]["jobs"], 2);
}

#[test]
fn invalid_profile_partitions_fail_before_execution_even_when_unselected() {
    const JOBS: &str = "[[jobs]]\nname='safe'\ncommand='touch ran'\n[[jobs]]\nname='test'\ncommand='touch ran'\npartitions=3\n[[workflows.ci.jobs]]\nname='plain'\ncommand='touch ran'\n[environments.local.partitions]\n";
    for (entry, message) in [
        (
            "test = -1",
            "environment 'local': job 'test': partitions count must be from 1 to 64, got -1",
        ),
        (
            "test = 0",
            "environment 'local': job 'test': partitions count must be from 1 to 64, got 0",
        ),
        (
            "test = 65",
            "environment 'local': job 'test': partitions count must be from 1 to 64, got 65",
        ),
        (
            "missing = 2",
            "environment 'local': unknown job 'missing' (partitioned jobs: test)",
        ),
        (
            "plain = 2",
            "environment 'local': job 'plain' is not partitioned",
        ),
    ] {
        assert_rejected(&format!("{JOBS}{entry}\n"), message);
    }
    // Type errors keep native TOML diagnostics: location, entry, expected type.
    for entry in ["test = 'six'", "test = { count = 6 }"] {
        let config = format!("{JOBS}{entry}\n");
        assert_rejected(&config, "line 12");
        assert_rejected(&config, entry);
        assert_rejected(&config, "expected i64");
    }
    // An omitted map and an empty table are accepted.
    for config in [
        JOBS.replace("partitions]", "settings]\nfail_fast = false"),
        JOBS.to_owned(),
    ] {
        let p = Project::new(&config);
        success(&p.run(&["validate"]));
        success(&p.run(&["validate", "--env", "local"]));
        assert!(!p.dir.join("ran").exists());
    }
}

#[test]
fn list_shows_profile_partition_count() {
    let p = Project::new(
        r#"
[[jobs]]
name = "compile"
command = "touch ran"
[[jobs]]
name = "test"
command = "touch ran"
partitions = 3
[environments.local.partitions]
test = 6
"#,
    );
    for (args, count) in [
        (vec!["list", "--json", "--env", "local"], 6),
        (vec!["list", "--json"], 3),
    ] {
        let output = p.run(&args);
        success(&output);
        let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(event["type"], "jobs");
        let jobs = event["jobs"].as_array().unwrap();
        assert_eq!(jobs.len(), 2);
        assert_eq!(
            jobs[1]["partitions"],
            serde_json::json!({"count": count, "strategy": "index"})
        );
    }
    for (args, count) in [(vec!["list", "--env", "local"], 6), (vec!["list"], 3)] {
        let output = p.run(&args);
        success(&output);
        let text = stdout(&output);
        assert_eq!(text.matches("  test").count(), 1, "{text}");
        assert!(
            text.contains(&format!("partitions: {count} (strategy=index)")),
            "{text}"
        );
    }
    let output = p.run(&["validate", "--json", "--env", "local"]);
    success(&output);
    let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(event["total_defined_jobs"], 2);
    assert_eq!(event["jobs"], 2);
    let output = p.run(&["validate", "--env", "local"]);
    success(&output);
    assert!(stdout(&output).contains("2 defined"), "{}", stdout(&output));
    assert!(!p.dir.join("ran").exists());
}

#[test]
fn inspection_shows_default_history_settings_without_writing_history() {
    let p = Project::new(
        "[[jobs]]\nname='a'\ncommand='true'\n[[workflows.ci.jobs]]\nname='b'\ncommand='true'\n",
    );
    let history = p.dir.join("goodflows/history");
    let expected = serde_json::json!({
        "history": false,
        "history_dir": history.to_str().unwrap(),
        "log_runs": 10,
        "history_runs": 1000,
        "history_bytes": 10485760,
    });
    let check = |settings: &serde_json::Value| {
        for (key, value) in expected.as_object().unwrap() {
            assert_eq!(&settings[key], value, "{key}: {settings}");
        }
    };
    let list = |args: &[&str]| -> serde_json::Value {
        let output = p.run(args);
        success(&output);
        serde_json::from_slice(&output.stdout).unwrap()
    };
    check(&list(&["list", "--json"])["settings"]);
    check(&list(&["validate", "--json"])["workflows"][0]["settings"]);
    check(&list(&["list", "--workflows", "--json"])["workflows"][1]["settings"]);
    check(&list(&["validate", "default", "--json"])["settings"]);
    let output = p.run(&["list"]);
    success(&output);
    let text = stdout(&output);
    assert!(
        text.contains(
            "History: history=false history_runs=1000 history_bytes=10485760 log_runs=10"
        ),
        "{text}"
    );
    assert!(
        text.contains(&format!("history_dir: {}", history.display())),
        "{text}"
    );
    let output = p.run(&["list", "--workflows"]);
    success(&output);
    assert!(
        stdout(&output).contains("    History: history=false"),
        "{}",
        stdout(&output)
    );
    // Inspection never writes history, even when history is forced on.
    for args in [
        vec!["list", "--history"],
        vec!["validate", "--history"],
        vec!["list", "--workflows", "--history"],
        vec!["validate", "ci", "--history-dir", "runs"],
    ] {
        success(&p.run(&args));
    }
    assert!(!history.exists());
    assert!(!p.dir.join("runs").exists());
}

#[test]
fn inspection_applies_history_overrides_like_parallelism() {
    let p = Project::new(
        "[settings]\nhistory = true\nhistory_dir = 'shared'\nlog_runs = 3\n\
         [[jobs]]\nname='a'\ncommand='true'\n\
         [environments.quiet.settings]\nhistory = false\nhistory_dir = 'profile'\nhistory_runs = 7\n",
    );
    let settings = |args: &[&str]| -> serde_json::Value {
        let output = p.run(args);
        success(&output);
        serde_json::from_slice::<serde_json::Value>(&output.stdout).unwrap()["settings"].clone()
    };
    let shared = settings(&["list", "--json"]);
    assert_eq!(shared["history"], true);
    assert_eq!(
        shared["history_dir"],
        p.dir.join("shared").to_str().unwrap()
    );
    assert_eq!(shared["log_runs"], 3);
    let profile = settings(&["list", "--json", "--env", "quiet"]);
    assert_eq!(profile["history"], false);
    assert_eq!(
        profile["history_dir"],
        p.dir.join("profile").to_str().unwrap()
    );
    assert_eq!(profile["history_runs"], 7);
    let cli = settings(&[
        "validate",
        "default",
        "--json",
        "--env",
        "quiet",
        "--history-dir",
        "cli",
        "--log-runs",
        "4",
        "--history-runs",
        "5",
        "--history-bytes",
        "6",
    ]);
    assert_eq!(cli["history"], true);
    assert_eq!(cli["history_dir"], p.dir.join("cli").to_str().unwrap());
    assert_eq!(
        (
            &cli["log_runs"],
            &cli["history_runs"],
            &cli["history_bytes"]
        ),
        (&4.into(), &5.into(), &6.into())
    );
    assert_eq!(
        settings(&["list", "--json", "--no-history"])["history"],
        false
    );
    for flag in ["--log-runs", "--history-runs", "--history-bytes"] {
        let output = p.run(&["list", flag, "0"]);
        assert_eq!(output.status.code(), Some(2), "{flag}");
    }
    let output = p.run(&["list", "--history", "--no-history"]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn sprite_configuration_is_inspectable_offline_without_values() {
    let p = Project::new(
        r#"
[settings]
sprite_prefix = "goodflows"
[sprite]
setup = "bash scripts/sprite-setup.sh"
resume = "true"
pass_env = ["GF_TEST_UNSET_ALLOWLISTED"]
[[jobs]]
name = "test"
command = "true"
"#,
    );
    // No Sprite CLI on PATH and the allowlisted variable unset: still valid.
    let run = |args: &[&str]| {
        p.command()
            .args(args)
            .env("PATH", "/usr/bin:/bin")
            .env_remove("GF_TEST_UNSET_ALLOWLISTED")
            .env_remove("SPRITE_TOKEN")
            .env_remove("SPRITES_TOKEN")
            .output()
            .unwrap()
    };
    let output = run(&["validate", "--json"]);
    success(&output);
    let output = run(&["list", "--json"]);
    success(&output);
    let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(event["settings"]["workdir"], p.dir.to_str().unwrap());
    // A local run ignores the Sprite settings and runs no hook.
    let output = run(&["run", "--json"]);
    success(&output);
    assert!(!p.dir.join("scripts").exists());
}

#[test]
fn unknown_job_exits_2_and_names_the_jobs_that_exist() {
    let p = Project::new(
        "[[jobs]]\nname='fmt'\ncommand='touch ran'\n[[jobs]]\nname='test'\ncommand='touch ran'\n[[jobs]]\nname='lint'\ncommand='touch ran'\n",
    );
    let output = p.run(&["--jobs", "nope"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("unknown job 'nope' (available: fmt, test, lint)"),
        "{}",
        stderr(&output)
    );
    // Nothing is close to `nope`, so there is no hint.
    assert!(!stderr(&output).contains("Hint:"), "{}", stderr(&output));
    let output = p.run(&["--jobs", "tset", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(event["type"], "error");
    assert_eq!(event["code"], "unknown_job");
    assert_eq!(
        event["message"],
        "unknown job 'tset' (available: fmt, test, lint)"
    );
    assert_eq!(event["hint"], "did you mean 'test'?");
    assert!(!p.dir.join("ran").exists());

    // The error names the workflow and environment the job was looked up in.
    let p = Project::new(
        "[environments.small.settings]\nparallelism=1\n[[workflows.split.jobs]]\nname='test'\ncommand='touch ran'\n",
    );
    let output = p.run(&["run", "split", "--env=small", "--jobs=tset", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(event["workflow"], "split");
    assert_eq!(event["environment"], "small");
}

#[test]
fn validate_reports_every_problem_in_one_pass() {
    let p = Project::new(
        "[[jobs]]\nname='a'\ncommand=''\n[[jobs]]\nname='b'\ncommand='true'\ndepends_on=['missing']\n",
    );
    let output = p.run(&["validate", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(event["code"], "config_invalid");
    assert_eq!(
        event["problems"],
        serde_json::json!([
            "job 'a': empty command",
            "job 'b' depends on unknown job 'missing'"
        ])
    );
    let output = p.run(&["validate"]);
    assert_eq!(output.status.code(), Some(2));
    let text = stderr(&output);
    assert!(text.contains("2 config problems:"), "{text}");
    assert!(text.contains("  - job 'a': empty command"), "{text}");
    assert!(
        text.contains("  - job 'b' depends on unknown job 'missing'"),
        "{text}"
    );
    // A profile that does not resolve for two workflows reports both.
    let p = Project::new(
        "[[workflows.a.jobs]]\nname='test'\ncommand='true'\n\
         [[workflows.b.jobs]]\nname='test'\ncommand='true'\n\
         [[workflows.c.jobs]]\nname='test'\ncommand='true'\npartitions=2\n\
         [environments.local.partitions]\ntest = 3\n",
    );
    let not_partitioned = |workflow: &str| {
        format!("environment 'local': workflow '{workflow}': job 'test' is not partitioned")
    };
    for args in [
        &["validate", "--json"][..],
        &["validate", "--env", "local", "--json"],
    ] {
        let output = p.run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(event["code"], "config_invalid", "{args:?}");
        assert_eq!(
            event["problems"],
            serde_json::json!([not_partitioned("a"), not_partitioned("b")]),
            "{args:?}"
        );
    }
    // One workflow: one problem, still listed.
    let output = p.run(&["run", "a", "--env", "local", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(event["message"], not_partitioned("a"));
    assert_eq!(event["problems"], serde_json::json!([not_partitioned("a")]));
}

#[test]
fn usage_and_config_errors_have_stable_codes_and_exit_2() {
    let p = Project::new("[workflows.ci]\njobs = [{ name = 'test', command = 'touch ran' }]\n");
    for (args, code) in [
        (&["--json"][..], "no_default_workflow"),
        (&["run", "cl", "--json"], "unknown_workflow"),
        (
            &["run", "ci", "--env", "nope", "--json"],
            "unknown_environment",
        ),
        (&["validate", "--jobs", "test", "--json"], "usage"),
        (&["--parallelism", "x", "--json"], "usage"),
        (&["run", "ci", "--json", "--json"], "usage"),
        (&["run", "ci", "-p", "1", "-p", "2", "--json"], "usage"),
        (
            &[
                "run",
                "ci",
                "--output=stream",
                "--output=failures",
                "--json",
            ],
            "usage",
        ),
        (
            &[
                "run",
                "ci",
                "--config",
                "goodflows.toml",
                "--config",
                "goodflows.toml",
                "--json",
            ],
            "usage",
        ),
        (
            &[
                "run",
                "ci",
                "--require-reporting",
                "--require-reporting",
                "--json",
            ],
            "usage",
        ),
        (&["--history-runs=0", "run", "ci", "--json"], "usage"),
        (&["--config", "absent.toml", "--json"], "missing_config"),
    ] {
        let output = p.run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(
            (event["type"].as_str(), event["code"].as_str()),
            (Some("error"), Some(code)),
            "{args:?}: {event}"
        );
    }
    let event: serde_json::Value =
        serde_json::from_slice(&p.run(&["run", "cl", "--json"]).stdout).unwrap();
    assert_eq!(event["hint"], "did you mean 'ci'?");
    std::fs::write(p.dir.join("goodflows.toml"), "[[jobs]]\nnmae = 'x'\n").unwrap();
    let output = p.run(&["validate", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(event["code"], "config_parse");
    // A failed job is not a config error.
    std::fs::write(
        p.dir.join("goodflows.toml"),
        "[[jobs]]\nname = 'x'\ncommand = 'false'\n",
    )
    .unwrap();
    assert_eq!(p.run(&[]).status.code(), Some(1));
    assert!(!p.dir.join("ran").exists());
}

#[test]
fn list_shows_each_jobs_caches_without_restoring_them() {
    let p = Project::new(
        r#"
[[jobs]]
name = "versions"
command = "true"
[[jobs]]
name = "dialyzer"
command = "mix dialyzer"
depends_on = ["versions"]
[[jobs.caches]]
name = "plts"
paths = ["priv/plts", "~/.hex"]
key.files = ["mix.lock"]
key.values = ["needs.versions.outputs.otp"]
key.unique = ["env.GITHUB_SHA"]
"#,
    );
    let output = p.run(&["list", "--json"]);
    success(&output);
    let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let cache = &event["jobs"][1]["caches"][0];
    assert_eq!(cache["name"], "plts");
    assert_eq!(cache["paths"], serde_json::json!(["priv/plts", "~/.hex"]));
    assert_eq!(cache["key"]["files"], serde_json::json!(["mix.lock"]));
    assert_eq!(
        cache["key"]["values"],
        serde_json::json!(["needs.versions.outputs.otp"])
    );
    assert_eq!(
        cache["key"]["unique"],
        serde_json::json!(["env.GITHUB_SHA"])
    );
    assert_eq!(cache["save"], "passed");
    assert_eq!(cache["fallback"], true);
    assert_eq!(cache["timeout_secs"], 300);
    // A job without caches keeps its shape.
    assert!(event["jobs"][0].get("caches").is_none());
    let output = p.run(&["list"]);
    success(&output);
    let text = stdout(&output);
    for field in [
        "cache plts: paths: priv/plts, ~/.hex",
        "key.files: mix.lock",
        "key.values: needs.versions.outputs.otp",
        "key.unique: env.GITHUB_SHA",
        "fallback=true save=passed timeout_secs=300",
    ] {
        assert!(text.contains(field), "missing {field}: {text}");
    }
    success(&p.run(&["validate"]));
    assert!(!p.dir.join(".goodflows/cache-stamps").exists());
}

#[test]
fn invalid_caches_fail_validation_naming_the_job_and_cache() {
    assert_rejected(
        "[[workflows.other.jobs]]\nname='a'\ncommand='true'\n[[workflows.other.jobs.caches]]\nname='deps'\npaths=['../deps']\n[[jobs]]\nname='b'\ncommand='true'\n",
        "workflow 'other': job 'a': cache 'deps': path '../deps' must stay inside the workdir",
    );
    let cache = "[[jobs]]\nname='safe'\ncommand='touch ran'\n[[jobs]]\nname='b'\ncommand='true'\n[[jobs.caches]]\nname='deps'\n";
    for (path, message) in [
        ("", "must not be empty"),
        (".", "not the workdir itself"),
        ("a/../../b", "must stay inside the workdir"),
        ("/etc", "must be relative"),
        ("~", "must be relative to the workdir or start with ~/"),
        (
            "~root/x",
            "must be relative to the workdir or start with ~/",
        ),
        ("~/", "not ~/ itself"),
        ("~/../x", "must not climb out of the home directory"),
        ("~//etc", "must name a directory below the home directory"),
        ("~/.cache/*", "globs are allowed only in workdir paths"),
        ("~/.ssh", "must not be or contain .ssh"),
        ("~/x/.aws", "must not be or contain .aws"),
        ("~/.gnupg/keys", "must not be or contain .gnupg"),
        (".git", "unsafe cache path"),
    ] {
        assert_rejected(
            &format!("{cache}paths=['{path}']\nkey.files=['lock']\n"),
            message,
        );
    }
    // Every profile is checked, including one no command selects.
    assert_rejected(
        "[environments.unused.cache]\nlocal_bytes=0\n[[jobs]]\nname='a'\ncommand='touch ran'\n",
        "local_bytes must be positive",
    );
}

#[test]
fn a_dry_run_shows_the_plan_without_running_or_reading_anything() {
    use std::os::unix::fs::PermissionsExt;
    let p = Project::new(
        r#"
[settings]
history = true
[settings.secrets]
KEY = 'op://vault/item/field'
[reporting]
project_env = 'PROJECT'
history = true
[[jobs]]
name = 'build'
command = 'touch ran'
[[jobs]]
name = 'test'
depends_on = ['build']
condition = 'touch ran'
command = 'touch ran'
partitions = 2
secrets = ['KEY']
[[jobs]]
name = 'deploy'
depends_on = ['test']
workflow = 'release'
[[workflows.release.jobs]]
name = 'publish'
command = 'touch ran'
"#,
    );
    let op = p.dir.join("op");
    std::fs::write(&op, "#!/bin/sh\ntouch ran\nexit 1\n").unwrap();
    std::fs::set_permissions(&op, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!("{}:{}", p.dir.display(), std::env::var("PATH").unwrap());
    let run = |args: &[&str]| {
        p.command()
            .args(args)
            .arg("--json")
            .env("PATH", &path)
            .env("PROJECT", "invalid/project")
            .env("GOODFLOWS_API_KEY", "private-token")
            .output()
            .unwrap()
    };
    let inspect = |args: &[&str]| -> serde_json::Value {
        let output = run(args);
        success(&output);
        let text = stdout(&output) + &stderr(&output);
        assert!(!text.contains("op://") && !text.contains("private-token"));
        serde_json::from_slice(&output.stdout).unwrap()
    };
    let plan = inspect(&["run", "--dry-run", "--require-reporting"]);
    let names = |plan: &serde_json::Value| -> Vec<String> {
        let jobs = plan["jobs"].as_array().unwrap().iter();
        jobs.map(|job| job["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(names(&plan), ["build", "test", "test", "deploy"]);
    assert_eq!(plan["jobs"][1]["secrets"], serde_json::json!(["KEY"]));
    assert_eq!(
        plan["jobs"][3]["depends_on"],
        serde_json::json!(["test (1/2)", "test (2/2)"])
    );
    assert_eq!(plan["workflows"][0]["name"], "release");
    assert_eq!(plan["workflows"][0]["jobs"][0]["name"], "publish");

    // A selection adds dependencies and leaves out a call it does not reach.
    let plan = inspect(&["run", "--dry-run", "--jobs=test"]);
    assert_eq!(names(&plan), ["build", "test", "test"]);
    assert_eq!(plan["workflows"], serde_json::json!([]));
    assert_eq!(inspect(&["list"])["reporting"]["project_env"], "PROJECT");
    inspect(&["validate"]);

    for args in [
        &["run", "--dry-run", "--detach"][..],
        &["list", "release", "--workflows"],
    ] {
        let output = run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(stdout(&output).contains("\"usage\""), "{args:?}");
    }
    let mut left: Vec<_> = std::fs::read_dir(&p.dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    left.sort();
    assert_eq!(left, ["goodflows.toml", "op"]);
}

#[test]
fn an_unusable_workdir_in_any_profile_fails_before_execution() {
    for workdir in ["missing", "goodflows.toml"] {
        let p = Project::new(&format!(
            "[environments.unused.settings]\nworkdir='{workdir}'\n[[jobs]]\nname='a'\ncommand='touch ran'\n"
        ));
        let output = p.run(&["run", "--json"]);
        assert_eq!(output.status.code(), Some(2), "{workdir}");
        let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
        assert_eq!(event["code"], "config_invalid", "{workdir}");
        assert!(!p.dir.join("ran").exists());
    }
}

#[test]
fn the_documented_demo_config_is_valid() {
    let p = Project::new("");
    let demo = concat!(env!("CARGO_MANIFEST_DIR"), "/cli/demo.toml");
    let output = p.run(&["validate", "--config", demo]);
    success(&output);
    let output = p.run(&["run", "ci", "--dry-run", "--config", demo, "--json"]);
    success(&output);
}
