mod common;
use common::*;

#[test]
fn selection_includes_transitive_dependencies() {
    let p = Project::new(
        r#"
[[jobs]]
name = "setup"
command = "echo setup >> order"
[[jobs]]
name = "build"
command = "echo build >> order"
depends_on = ["setup"]
[[jobs]]
name = "test"
command = "echo test >> order"
depends_on = ["build"]
[[jobs]]
name = "other"
command = "touch other"
"#,
    );
    success(&p.run(&["--jobs", "test"]));
    assert_eq!(p.read("order"), "setup\nbuild\ntest\n");
    assert!(!p.dir.join("other").exists());
    let output = p.run(&["--jobs", "test,typo"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("unknown job 'typo'"));
}

#[test]
fn validation_rejects_invalid_configs_before_commands_execute() {
    let cases = [
        ("", "no jobs"),
        ("[[jobs]]\nname='a'\ncommand='touch ran'\n[[jobs]]\nname='a'\ncommand='true'", "duplicate job"),
        ("[[jobs]]\nname=' '\ncommand='touch ran'", "job name must be nonempty"),
        ("[[jobs]]\nname='a'\ncommand=' '", "empty command"),
        ("[[jobs]]\nname='a'\ncommand='touch ran'\ncondition=' '", "condition must be nonempty"),
        ("[[jobs]]\nname='a'\ncommand='touch ran'\ncondition=\"true\\u0000\"", "condition must be nonempty"),
        ("[[jobs]]\nname='a'\ncommand='touch ran'\ncondition=true", "untagged enum Condition"),
        ("[[jobs]]\nname='a'\ncommand='touch ran'\ndepends_on=['missing']", "unknown job"),
        ("[[jobs]]\nname='a'\ncommand='touch ran'\ndepends_on=['a']", "itself"),
        ("[[jobs]]\nname='a'\ncommand='touch ran'\ndepends_on=['b']\n[[jobs]]\nname='b'\ncommand='true'\ndepends_on=['a']", "cycle"),
        ("[[jobs]]\nname='a'\ncommand='touch ran'\ntimeout_secs=0", "timeout"),
        ("[[jobs]]\nname='a'\ncommand='touch ran'\ntimout_secs=1", "unknown field"),
        ("[settings]\nfail_fats=true\n[[jobs]]\nname='a'\ncommand='touch ran'", "unknown field"),
        ("oops=true\n[[jobs]]\nname='a'\ncommand='touch ran'", "unknown field"),
        ("[[jobs]]\nname='a'\ncommand=\"echo 'unclosed\"\nshell=false", "quot"),
        ("[[jobs]]\nname='a'\ncommand=\"'' arg\"\nshell=false", "empty command executable"),
        ("[[jobs]]\nname='a'\ncommand='# no program'\nshell=false", "empty command executable"),
        ("[[jobs]]\nname='a'\ncommand='touch ran'\ndepends_on=['b','b']\n[[jobs]]\nname='b'\ncommand='true'", "duplicate dependency"),
        ("[[jobs]]\nname='a'\ncommand='touch ran'\nenv={'BAD=NAME'='value'}", "invalid environment"),
        ("[[jobs]]\nname='a'\ncommand='touch ran'\nenv={''='value'}", "invalid environment"),
    ];
    for (config, error) in cases {
        let p = Project::new(config);
        for args in [&[][..], &["validate"][..], &["list"][..]] {
            let output = p.run(args);
            assert!(!output.status.success(), "accepted {config:?} {args:?}");
            assert!(
                stderr(&output).contains(error),
                "expected {error}: {}",
                stderr(&output)
            );
            assert!(!p.dir.join("ran").exists());
        }
    }
}

#[test]
fn validate_does_not_execute_jobs_and_validates_unselected_jobs() {
    let p = Project::new("[[jobs]]\nname='a'\ncommand='touch ran'");
    success(&p.run(&["validate"]));
    assert!(!p.dir.join("ran").exists());
    let output = p.run(&["validate", "--jobs", "typo"]);
    assert!(!output.status.success());
    let p = Project::new("[[jobs]]\nname='a'\ncommand='touch ran'\n[[jobs]]\nname='b'\ncommand='true'\ndepends_on=['missing']");
    assert!(!p.run(&["--jobs", "a"]).status.success());
    assert!(!p.dir.join("ran").exists());
}

#[test]
fn nested_config_resolves_relative_workdir_from_config_directory() {
    let p = Project::new("");
    std::fs::create_dir_all(p.dir.join("ci/app")).unwrap();
    std::fs::write(
        p.dir.join("ci/checks.toml"),
        "[settings]\nworkdir='app'\n[[jobs]]\nname='a'\ncommand='pwd > location'",
    )
    .unwrap();
    success(&p.run(&["--config", "ci/checks.toml"]));
    assert_eq!(
        p.read("ci/app/location").trim(),
        p.dir
            .join("ci/app")
            .canonicalize()
            .unwrap()
            .to_str()
            .unwrap()
    );
    std::fs::write(
        p.dir.join("ci/checks.toml"),
        "[settings]\nworkdir='missing'\n[[jobs]]\nname='a'\ncommand='true'",
    )
    .unwrap();
    assert!(!p
        .run(&["validate", "--config", "ci/checks.toml"])
        .status
        .success());
}

#[test]
fn contradictory_fail_fast_flags_are_rejected() {
    let p = Project::new("[[jobs]]\nname='a'\ncommand='touch ran'");
    let output = p.run(&["--fail-fast", "--no-fail-fast"]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("cannot be used with"));
    assert!(!p.dir.join("ran").exists());
}

/// Three jobs; `a` fails.
const CHOSEN: &str = "[environments.ci.settings]\nparallelism=1\n\
[[jobs]]\nname='a'\ncommand='exit 1'\n\
[[jobs]]\nname='b'\ncommand='true'\n\
[[jobs]]\nname='c'\ncommand='true'\n";

#[test]
fn flags_after_the_subcommand_override_those_before_it() {
    let p = Project::new("[[jobs]]\nname='ok'\ncommand='true'\n");
    std::fs::write(p.dir.join("chosen.toml"), CHOSEN).unwrap();
    let before = [
        "--config=missing.toml",
        "-p1",
        "--env=missing",
        "--jobs=a",
        "--jobs=missing",
        "--require-passed=missing",
        "--history-dir=old",
        "--history-runs=1",
        "--history-bytes=2",
        "--log-runs=3",
        "--no-history",
        "--fail-fast",
        "--base-only",
        "--json=summary",
    ];
    let after = [
        "--config=chosen.toml",
        "--parallelism=3",
        "--env",
        "ci",
        "--jobs=b",
        "--jobs",
        "c",
        "--require-passed=c",
        "--require-passed=b",
        "--history-dir=new",
        "--history-runs=4",
        "--history-bytes=5",
        "--log-runs=6",
        "--history",
        "--no-fail-fast",
        "--base-only",
        "--json",
    ];
    let one = |args: &[&str]| {
        let output = p.run(args);
        success(&output);
        let mut events = events(&output);
        assert_eq!(events.len(), 1, "{events:?}");
        events.remove(0)
    };
    for command in ["list", "validate"] {
        let event = one(&[&before[..], &[command], &after].concat());
        assert_eq!(event["environment"], "ci");
        let settings = &event["settings"];
        for (key, value) in [
            ("parallelism", 3),
            ("history_runs", 4),
            ("history_bytes", 5),
            ("log_runs", 6),
        ] {
            assert_eq!(settings[key], value, "{command} {key}");
        }
        assert_eq!(settings["history_dir"], p.dir.join("new").to_str().unwrap());
        // These two stick from either side.
        assert_eq!(settings["fail_fast"], true);
        assert_eq!(settings["history"], false);
        // A later list replaces the earlier one; within a side they add up.
        if command == "validate" {
            assert_eq!(event["requested_jobs"], serde_json::json!(["b", "c"]));
            assert_eq!(
                event["requirements"]["sources"]["cli"],
                serde_json::json!(["c", "b"])
            );
        } else {
            let jobs = event["jobs"].as_array().unwrap();
            let names: Vec<_> = jobs.iter().map(|job| job["name"].as_str()).collect();
            assert_eq!(names, [Some("b"), Some("c")]);
        }
    }

    let output = p.run(&[
        "-cmissing",
        "--log-dir=old",
        "--json",
        "run",
        "--config=chosen.toml",
        "--log-dir=logs",
        "--json=summary",
        "--jobs=a",
    ]);
    assert_eq!(output.status.code(), Some(1));
    let run = events(&output);
    assert_eq!(run.len(), 2, "{run:?}");
    assert_eq!(
        run[1]["rerun_command"],
        "goodflows run default --config=chosen.toml --jobs=a"
    );
    assert!(p.dir.join("logs").is_dir() && !p.dir.join("old").exists());

    let shown = one(&[
        "-cmissing",
        "config",
        "--config=other",
        "show",
        "--json",
        "-c",
        "chosen.toml",
    ]);
    assert_eq!(shown["config"]["jobs"][0]["name"], "a");
    // Repeating a flag on one side is an error even if the other side sets it.
    for args in [
        &["-cx", "--config=y", "run", "-cchosen.toml", "--json"][..],
        &["-p0", "-p1", "validate", "-p2", "-cchosen.toml", "--json"],
        &["config", "-cx", "-cy", "show", "-cchosen.toml", "--json"],
        &["config", "show", "-cx", "-cchosen.toml", "--json"],
        &["config", "show", "--json", "-cchosen.toml", "--json"],
    ] {
        let output = p.run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert_eq!(events(&output)[0]["code"], "usage", "{args:?}");
    }

    // Turning requirements off on either side wins over naming some on the other.
    let event = one(&[
        "-cchosen.toml",
        "--no-require-passed",
        "validate",
        "--require-passed=b,c",
        "--json",
    ]);
    assert_eq!(event["requirements"]["enforced"], false);
    assert_eq!(
        event["requirements"]["required"],
        serde_json::json!(["b", "c"])
    );
    // The jobs pass, but an unenforced run is never complete.
    let output = p.run(&[
        "--require-complete",
        "--require-passed=ok",
        "run",
        "--no-require-passed",
        "--json=summary",
    ]);
    assert_eq!(output.status.code(), Some(1));
    let summary = events(&output).pop().unwrap();
    assert_eq!(summary["success"], true);
    assert_eq!(summary["exit_code"], 1);
    assert_eq!(summary["requirements"]["complete"], false);
}

#[test]
fn short_flags_accept_attached_values() {
    let p = Project::new("[[jobs]]\nname='other'\ncommand='true'\n");
    let config = |parallelism: u32| format!("[settings]\nparallelism={parallelism}\n{CHOSEN}");
    std::fs::write(p.dir.join("one.toml"), config(1)).unwrap();
    std::fs::write(p.dir.join("cpus.toml"), config(0)).unwrap();
    let parallelism = |args: &[&str]| {
        let output = p.run(&[&["list", "--json"], args].concat());
        success(&output);
        let event = events(&output).remove(0);
        assert_eq!(event["jobs"][0]["name"], "a", "{args:?}");
        event["settings"]["parallelism"].as_u64().unwrap()
    };
    for args in [
        &["-cone.toml", "-p3"][..],
        &["-c=one.toml", "-p=3"],
        &["-c", "one.toml", "-p", "3"],
    ] {
        assert_eq!(parallelism(args), 3, "{args:?}");
    }
    assert_eq!(parallelism(&["-cone.toml"]), 1);
    // Zero means the CPU count, as in the config.
    let cpus = parallelism(&["-ccpus.toml"]);
    assert!(cpus > 0);
    assert_eq!(parallelism(&["-cone.toml", "-p", "0"]), cpus);
}

#[test]
fn validate_and_list_reject_log_dir_which_only_a_run_uses() {
    let p = Project::new("[[jobs]]\nname='a'\ncommand='true'");
    for (args, command) in [
        (&["validate", "--log-dir", "logs"][..], "validate"),
        (&["--log-dir", "logs", "list"], "list"),
    ] {
        let output = p.run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(
            stderr(&output).contains(&format!("--log-dir cannot be used with {command}")),
            "{args:?}: {}",
            stderr(&output)
        );
        // Their help leaves it out, but keeps the flags they resolve.
        let help = stdout(&p.run(&[command, "--help"]));
        assert!(!help.contains("--log-dir"), "{help}");
        assert!(help.contains("--env") && help.contains("--jobs"), "{help}");
    }
    assert!(!p.dir.join("logs").exists());
}

#[test]
fn invalid_or_too_many_link_flags_fail_before_any_job() {
    let p = Project::new("[[jobs]]\nname='a'\ncommand='touch ran'");
    let many = |flag: &'static str, value: fn(usize) -> String| {
        (1..=33)
            .flat_map(|n| [flag.to_owned(), value(n)])
            .collect::<Vec<_>>()
    };
    let tickets = many("--ticket", |n| format!("GOO-{n}"));
    let threads = many("--thread-url", |n| format!("https://h.example/{n}"));
    for (args, message) in [
        (
            vec!["--ticket".to_owned(), "GOO-1,GOO-2".into()],
            "invalid value",
        ),
        (vec!["--ticket".to_owned(), "x".repeat(65)], "invalid value"),
        (
            vec![
                "run".to_owned(),
                "--thread-url".into(),
                "https://ampcode.com/threads/T-1?token=x".into(),
            ],
            "invalid value",
        ),
        (tickets, "--ticket can be given at most 32 times"),
        (threads, "--thread-url can be given at most 32 times"),
        (
            ["--ticket", "A", "run", "--ticket", "B"]
                .map(String::from)
                .to_vec(),
            "--ticket must be given on one side of the subcommand",
        ),
        (
            [
                "--thread-url=https://h/y",
                "run",
                "--thread-url=https://h/x",
            ]
            .map(String::from)
            .to_vec(),
            "--thread-url must be given on one side of the subcommand",
        ),
        (
            ["--ticket", "A", "validate", "--ticket", "B"]
                .map(String::from)
                .to_vec(),
            "--ticket must be given on one side of the subcommand",
        ),
        (
            ["--ticket", "A", "list", "--ticket", "B"]
                .map(String::from)
                .to_vec(),
            "--ticket must be given on one side of the subcommand",
        ),
    ] {
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let output = p.run(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(stderr(&output).contains(message), "{}", stderr(&output));
        assert!(!p.dir.join("ran").exists(), "{args:?}");
    }
    // 32 of each is the limit, not an error.
    let mut args = Vec::new();
    for n in 1..=32 {
        args.extend([
            "--ticket".to_owned(),
            format!("GOO-{n}"),
            "--thread-url".to_owned(),
            format!("https://h.example/{n}"),
        ]);
    }
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    success(&p.run(&args));
    assert!(p.dir.join("ran").exists());
}

#[test]
fn link_flags_are_run_flags() {
    let p = Project::new("[[jobs]]\nname='a'\ncommand='touch ran'\n[reporting]\nproject='p'\n");
    // `history show` rejects them, like every run flag, before any request.
    let output = p.run(&[
        "history",
        "show",
        "fb7d2711-6b67-4f5a-9104-492032a9e1e5",
        "--ticket",
        "X",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("--ticket cannot be used with history commands"),
        "{}",
        stderr(&output)
    );
    let output = p.run(&["--thread-url", "https://h/x", "last"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("--thread-url cannot be used with last"));
    // `validate` and `list` accept and ignore them, as they do `--history`.
    for command in ["validate", "list"] {
        success(&p.run(&[
            command,
            "--ticket",
            "GOO-1",
            "--thread-url",
            "https://h/x",
            "--history",
        ]));
    }
    assert!(!p.dir.join("ran").exists());
}

#[test]
fn direct_exec_preserves_quoted_arguments() {
    let p = Project::new(
        r#"[[jobs]]
name = "direct"
shell = false
command = "printf '%s' 'hello world'"
"#,
    );
    let output = p.run(&["--output=stream"]);
    success(&output);
    assert!(stdout(&output).contains("hello world"));

    // Words split as in a shell, but nothing is expanded or interpreted.
    let p = Project::new(
        r#"[[jobs]]
name = "direct"
shell = false
command = '''sh args.sh 'two words' "" pre'fix' a\ b "$HOME" "\q" λ * ; touch escaped # ignored'''
"#,
    );
    std::fs::write(p.dir.join("args.sh"), "printf '<%s>\\n' \"$@\" > args\n").unwrap();
    success(&p.run(&[]));
    assert_eq!(
        p.read("args").lines().collect::<Vec<_>>(),
        [
            "<two words>",
            "<>",
            "<prefix>",
            "<a b>",
            "<$HOME>",
            "<\\q>",
            "<λ>",
            "<*>",
            "<;>",
            "<touch>",
            "<escaped>"
        ]
    );
    assert!(!p.dir.join("escaped").exists());
}

#[test]
fn commands_inherit_env_and_direct_spawn_failure_preserves_diagnostics() {
    let p = Project::new("[[jobs]]\nname='env'\ncommand=\"printf '%s' \\\"$CI_TEST_VALUE\\\" > value\"\nenv={CI_TEST_VALUE='hello world'}");
    success(&p.run(&[]));
    assert_eq!(p.read("value"), "hello world");
    let p = Project::new(
        "[[jobs]]\nname='spawn'\ncommand='goodflows-nonexistent-program-7f98'\nshell=false",
    );
    let output = p.run(&["--json"]);
    assert!(!output.status.success());
    let summary: serde_json::Value =
        serde_json::from_str(stdout(&output).lines().last().unwrap()).unwrap();
    assert_eq!(summary["results"][0]["status"], "failed");
    assert!(summary["results"][0]["error"]
        .as_str()
        .unwrap()
        .contains("failed to spawn"));
}

#[test]
fn each_instance_has_its_own_timeout_budget_and_failure_tails() {
    // Parallelism 1 runs the instances back to back. Instance 3 starts after
    // instance 2 has used its whole 1s budget, so its passing proves the budget is
    // per instance; each passing instance stays far below 1s to avoid flakes.
    let p = Project::new(
        r#"
[settings]
parallelism = 1
fail_fast = false
[[jobs]]
name = "test"
partitions = 3
timeout_secs = 1
command = "printf 'out %s' $GOODFLOWS_PARTITION; if [ $GOODFLOWS_PARTITION = 2 ]; then sleep 5; else sleep 0.35; fi"
"#,
    );
    let output = p.run(&["--json"]);
    assert_eq!(output.status.code(), Some(1));
    let events = events(&output);
    let results = events.last().unwrap()["results"]
        .as_array()
        .unwrap()
        .clone();
    let statuses: Vec<_> = results
        .iter()
        .map(|r| r["status"].as_str().unwrap())
        .collect();
    assert_eq!(statuses, ["passed", "timed_out", "passed"]);
    assert_eq!(results[1]["error"], "timed out after 1s");
    assert_eq!(results[1]["stdout_tail"], "out 2");
    for index in [0, 2] {
        assert!(results[index].get("stdout_tail").is_none());
    }
}

const PARTITION_PROBE: &str =
    r#"printf '%s/%s' "$GOODFLOWS_PARTITION" "$GOODFLOWS_PARTITION_COUNT""#;

#[test]
fn instances_receive_partition_identity_in_every_command_and_condition() {
    let p = Project::new(&format!(
        r#"
[settings]
parallelism = 1
[[jobs]]
name = "shell"
partitions = 3
condition = {{ shell = '''{PARTITION_PROBE} > cond.$GOODFLOWS_PARTITION''' }}
command = '''{PARTITION_PROBE} > shell.$GOODFLOWS_PARTITION'''
[[jobs]]
name = "direct"
partitions = 2
shell = false
command = '''sh -c 'printf %s/%s "$GOODFLOWS_PARTITION" "$GOODFLOWS_PARTITION_COUNT" > direct.$GOODFLOWS_PARTITION' '''
[[jobs]]
name = "stepped"
partitions = {{ count = 2 }}
env = {{ OTHER = "x" }}
[[jobs.steps]]
id = "a"
condition = {{ shell = '''{PARTITION_PROBE} > stepcond.$GOODFLOWS_PARTITION''' }}
command = '''{PARTITION_PROBE} > step.$GOODFLOWS_PARTITION'''
[[jobs]]
name = "first"
partitions = 3
condition = {{ expression = 'env.GOODFLOWS_PARTITION == "1" && env.GOODFLOWS_PARTITION_COUNT == "3"' }}
command = "touch first.$GOODFLOWS_PARTITION"
"#,
    ));
    // Inherited values must be overridden for instances.
    let output = p
        .command()
        .env("GOODFLOWS_PARTITION", "99")
        .env("GOODFLOWS_PARTITION_COUNT", "99")
        .arg("--json")
        .output()
        .unwrap();
    success(&output);
    for index in 1..=3 {
        assert_eq!(p.read(&format!("shell.{index}")), format!("{index}/3"));
        assert_eq!(p.read(&format!("cond.{index}")), format!("{index}/3"));
    }
    for index in 1..=2 {
        assert_eq!(p.read(&format!("direct.{index}")), format!("{index}/2"));
        assert_eq!(p.read(&format!("step.{index}")), format!("{index}/2"));
        assert_eq!(p.read(&format!("stepcond.{index}")), format!("{index}/2"));
    }
    assert!(p.dir.join("first.1").exists());
    assert!(!p.dir.join("first.2").exists() && !p.dir.join("first.3").exists());
    let events = events(&output);
    let results = events.last().unwrap()["results"]
        .as_array()
        .unwrap()
        .clone();
    let first: Vec<_> = results.iter().filter(|r| r["name"] == "first").collect();
    assert_eq!(first[0]["status"], "passed");
    for skipped in &first[1..] {
        assert_eq!(skipped["status"], "skipped");
        assert_eq!(skipped["error"], "condition expression was false");
    }
}

#[test]
fn selected_profile_reaches_commands_and_unselected_runs_hide_it() {
    let p = Project::new(
        r#"
[environments.local.settings]
parallelism = 1
[[jobs]]
name = "seen"
condition = { expression = 'env.GOODFLOWS_ENVIRONMENT == "local"' }
command = 'test "$GOODFLOWS_ENVIRONMENT" = local && touch seen'
[[jobs]]
name = "direct"
shell = false
command = "sh -c 'test \"$GOODFLOWS_ENVIRONMENT\" = local && touch direct'"
[[jobs]]
name = "stepped"
[[jobs.steps]]
id = "a"
condition = { shell = 'test "$GOODFLOWS_ENVIRONMENT" = local' }
command = 'test "$GOODFLOWS_ENVIRONMENT" = local && touch stepped'
"#,
    );
    let output = p
        .command()
        .args(["--env", "local", "--json"])
        .output()
        .unwrap();
    success(&output);
    for file in ["seen", "direct", "stepped"] {
        assert!(p.dir.join(file).exists(), "{file}: {}", stdout(&output));
    }

    let hidden = Project::new(
        r#"
[[jobs]]
name = "plain"
condition = { expression = 'env.GOODFLOWS_ENVIRONMENT == null' }
command = 'test -z "${GOODFLOWS_ENVIRONMENT+x}" && touch plain'
[[jobs]]
name = "direct"
shell = false
command = "sh -c 'test -z \"${GOODFLOWS_ENVIRONMENT+x}\" && touch direct'"
"#,
    );
    let output = hidden
        .command()
        .env("GOODFLOWS_ENVIRONMENT", "orb")
        .arg("--json")
        .output()
        .unwrap();
    success(&output);
    for file in ["plain", "direct"] {
        assert!(
            hidden.dir.join(file).exists(),
            "{file}: {}",
            stdout(&output)
        );
    }
}

#[test]
fn unpartitioned_jobs_never_see_inherited_partition_variables() {
    let p = Project::new(
        r#"
[[jobs]]
name = "plain"
condition = { expression = 'env.GOODFLOWS_PARTITION == null && env.GOODFLOWS_PARTITION_COUNT == null' }
command = 'test -z "${GOODFLOWS_PARTITION+x}" && test -z "${GOODFLOWS_PARTITION_COUNT+x}" && touch plain'
[[jobs]]
name = "direct"
shell = false
command = "sh -c 'test -z \"${GOODFLOWS_PARTITION+x}${GOODFLOWS_PARTITION_COUNT+x}\" && touch direct'"
[[jobs]]
name = "stepped"
[[jobs.steps]]
id = "a"
condition = { shell = 'test -z "${GOODFLOWS_PARTITION+x}${GOODFLOWS_PARTITION_COUNT+x}"' }
command = 'test -z "${GOODFLOWS_PARTITION+x}${GOODFLOWS_PARTITION_COUNT+x}" && touch stepped'
"#,
    );
    let output = p
        .command()
        .env("GOODFLOWS_PARTITION", "2")
        .env("GOODFLOWS_PARTITION_COUNT", "3")
        .arg("--json")
        .output()
        .unwrap();
    success(&output);
    for file in ["plain", "direct", "stepped"] {
        assert!(p.dir.join(file).exists(), "{file}: {}", stdout(&output));
    }
}

#[test]
fn instances_keep_partition_variables_when_a_reporting_block_exists() {
    let p = Project::new(&format!(
        r#"
[reporting]
project = "goodcases"
[[jobs]]
name = "test"
partitions = 2
condition = {{ expression = 'env.GOODFLOWS_PARTITION != null' }}
command = '''{PARTITION_PROBE} > out.$GOODFLOWS_PARTITION'''
"#
    ));
    let output = p.run(&["--json"]);
    success(&output);
    assert_eq!(p.read("out.1"), "1/2");
    assert_eq!(p.read("out.2"), "2/2");
}

#[test]
fn each_instance_writes_its_own_logs() {
    let p = Project::new(
        r#"
[[jobs]]
name = "compile"
command = "true"
[[jobs]]
name = "test"
partitions = 3
command = "printf 'out %s' $GOODFLOWS_PARTITION; printf 'err %s' $GOODFLOWS_PARTITION >&2"
"#,
    );
    success(&p.run(&["--log-dir", "logs"]));
    let run = run_dir(&p.dir.join("logs"));
    assert_eq!(
        log_names(&run),
        [
            "001-compile.stderr.log",
            "001-compile.stdout.log",
            "002-test.p01.stderr.log",
            "002-test.p01.stdout.log",
            "002-test.p02.stderr.log",
            "002-test.p02.stdout.log",
            "002-test.p03.stderr.log",
            "002-test.p03.stdout.log",
        ]
    );
    let read = |name: String| std::fs::read_to_string(run.join(name)).unwrap();
    for index in 1..=3 {
        assert_eq!(
            read(format!("002-test.p{index:02}.stdout.log")),
            format!("out {index}")
        );
        assert_eq!(
            read(format!("002-test.p{index:02}.stderr.log")),
            format!("err {index}")
        );
    }
    // A later run keeps the first run's six instance logs in their directory.
    let first: Vec<_> = log_names(&run)
        .into_iter()
        .filter(|name| name.starts_with("002-"))
        .map(|name| (name.clone(), read(name)))
        .collect();
    assert_eq!(first.len(), 6);
    success(&p.run(&["--log-dir", "logs", "--log-runs", "2"]));
    let runs = run_dirs(&p.dir.join("logs"));
    assert_eq!(runs.len(), 2);
    assert!(runs.contains(&run));
    for (name, content) in &first {
        assert_eq!(&read(name.clone()), content);
    }
    let second = runs.iter().find(|dir| **dir != run).unwrap();
    let second_logs: Vec<_> = log_names(second)
        .into_iter()
        .filter(|name| name.starts_with("002-"))
        .collect();
    assert_eq!(second_logs.len(), 6);
}

#[test]
fn settings_env_sits_between_caller_and_job_and_step_env() {
    let p = Project::new(
        r#"
[settings.env]
MIX_ENV = "test"
VALUE = "settings"
[[jobs]]
name = "shell"
command = 'printf %s "$MIX_ENV" > shell.out'
[[jobs]]
name = "direct"
shell = false
command = "sh -c 'printf %s \"$MIX_ENV\" > direct.out'"
[[jobs]]
name = "stepped"
env = { VALUE = "job" }
[[jobs.steps]]
id = "override"
env = { VALUE = "step" }
command = 'printf %s "$VALUE" > step1.out'
[[jobs.steps]]
id = "after"
command = 'printf %s "$VALUE" > step2.out'
[[jobs]]
name = "plain"
command = 'printf %s "$VALUE" > plain.out'
"#,
    );
    let output = p
        .command()
        .env("MIX_ENV", "dev")
        .env("VALUE", "caller")
        .output()
        .unwrap();
    success(&output);
    assert_eq!(p.read("shell.out"), "test");
    assert_eq!(p.read("direct.out"), "test");
    assert_eq!(p.read("step1.out"), "step");
    assert_eq!(p.read("step2.out"), "job");
    assert_eq!(p.read("plain.out"), "settings");
}

#[test]
fn without_settings_env_commands_see_the_caller_environment_unchanged() {
    let p = Project::new(
        r#"
[[jobs]]
name = "shell"
env = { JOB = "job" }
command = 'printf %s/%s "$MIX_ENV" "$JOB" > shell.out'
"#,
    );
    let output = p.command().env("MIX_ENV", "dev").output().unwrap();
    success(&output);
    assert_eq!(p.read("shell.out"), "dev/job");
}

#[test]
fn conditions_and_job_outputs_observe_settings_and_profile_env() {
    let p = Project::new(
        r#"
[settings.env]
VALUE = "settings"
[environments.local.settings.env]
RUN_CHECKS = "1"
[[jobs]]
name = "expression"
condition = { expression = 'env.RUN_CHECKS == "1"' }
command = 'test "$RUN_CHECKS" = 1 && touch expression'
[[jobs]]
name = "shell"
condition = { shell = 'test "$RUN_CHECKS" = 1' }
command = 'test "$RUN_CHECKS" = 1 && touch shell'
[[jobs]]
name = "stepped"
outputs = { seen = "env.VALUE" }
[[jobs.steps]]
id = "a"
env = { VALUE = "step" }
condition = { expression = 'env.VALUE == "step"' }
command = 'test "$VALUE" = step && touch step-expression'
[[jobs.steps]]
id = "b"
env = { VALUE = "step" }
condition = { shell = 'test "$VALUE" = step' }
command = 'test "$VALUE" = step && touch step-shell'
[[jobs]]
name = "consumer"
depends_on = ["stepped"]
condition = { expression = 'needs.stepped.outputs.seen == "settings"' }
command = "touch consumer"
"#,
    );
    let output = p
        .command()
        .env("RUN_CHECKS", "0")
        .args(["--env", "local", "--json"])
        .output()
        .unwrap();
    success(&output);
    for file in [
        "expression",
        "shell",
        "step-expression",
        "step-shell",
        "consumer",
    ] {
        assert!(p.dir.join(file).exists(), "{file}: {}", stdout(&output));
    }
    let summary = events(&output).last().unwrap().clone();
    let stepped = summary["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "stepped")
        .unwrap()
        .clone();
    assert_eq!(stepped["outputs"], serde_json::json!({"seen":"settings"}));
    // Without the profile, the conditions observe the caller's value and skip.
    let output = p
        .command()
        .env("RUN_CHECKS", "0")
        .arg("--json")
        .output()
        .unwrap();
    success(&output);
    let summary = events(&output).last().unwrap().clone();
    for name in ["expression", "shell"] {
        let result = summary["results"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["name"] == name)
            .unwrap()
            .clone();
        assert_eq!(result["status"], "skipped", "{name}");
    }
}

#[test]
fn runner_owned_variables_stay_authoritative_with_settings_env() {
    let p = Project::new(
        r#"
[settings.env]
SHARED = "yes"
[environments.local.settings.env]
PROFILE = "yes"
[[jobs]]
name = "split"
partitions = 2
condition = { expression = 'env.GOODFLOWS_PARTITION != null && env.GOODFLOWS_PARTITION_COUNT == "2" && env.GOODFLOWS_ENVIRONMENT == "local" && env.SHARED == "yes"' }
command = 'printf %s/%s/%s "$GOODFLOWS_PARTITION" "$GOODFLOWS_PARTITION_COUNT" "$GOODFLOWS_ENVIRONMENT" > split.$GOODFLOWS_PARTITION'
[[jobs]]
name = "plain"
condition = { expression = 'env.GOODFLOWS_PARTITION == null && env.GOODFLOWS_PARTITION_COUNT == null && env.GOODFLOWS_ENVIRONMENT == "local"' }
outputs = { profile = "env.GOODFLOWS_ENVIRONMENT" }
[[jobs.steps]]
id = "a"
condition = { shell = 'test -z "${GOODFLOWS_PARTITION+x}${GOODFLOWS_PARTITION_COUNT+x}" && test "$GOODFLOWS_ENVIRONMENT" = local' }
command = 'test -z "${GOODFLOWS_PARTITION+x}${GOODFLOWS_PARTITION_COUNT+x}" && test "$GOODFLOWS_ENVIRONMENT" = local && test -n "$GOODFLOWS_OUTPUT" && test "$GOODFLOWS_OUTPUT" != /nonexistent/outer && test "$PROFILE" = yes && touch plain'
"#,
    );
    let run = |args: &[&str]| {
        p.command()
            .env("GOODFLOWS_PARTITION", "9")
            .env("GOODFLOWS_PARTITION_COUNT", "9")
            .env("GOODFLOWS_ENVIRONMENT", "outer")
            .env("GOODFLOWS_OUTPUT", "/nonexistent/outer")
            .args(args)
            .output()
            .unwrap()
    };
    let output = run(&["--env", "local", "--json"]);
    success(&output);
    assert_eq!(p.read("split.1"), "1/2/local");
    assert_eq!(p.read("split.2"), "2/2/local");
    assert!(p.dir.join("plain").exists());
    let summary = events(&output).last().unwrap().clone();
    let plain = summary["results"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "plain")
        .unwrap()
        .clone();
    // Job output expressions see the profile name.
    assert_eq!(plain["outputs"]["profile"], "local");

    // Without a profile, inherited GOODFLOWS_ENVIRONMENT is removed everywhere.
    let p = Project::new(
        r#"
[settings.env]
SHARED = "yes"
[[jobs]]
name = "plain"
condition = { expression = 'env.GOODFLOWS_ENVIRONMENT == null && env.SHARED == "yes"' }
outputs = { profile = "env.GOODFLOWS_ENVIRONMENT ?? \"none\"" }
[[jobs.steps]]
id = "a"
condition = { shell = 'test -z "${GOODFLOWS_ENVIRONMENT+x}"' }
command = 'test -z "${GOODFLOWS_ENVIRONMENT+x}" && touch hidden'
"#,
    );
    let output = p
        .command()
        .env("GOODFLOWS_ENVIRONMENT", "outer")
        .arg("--json")
        .output()
        .unwrap();
    success(&output);
    assert!(p.dir.join("hidden").exists());
    let summary = events(&output).last().unwrap().clone();
    assert_eq!(summary["results"][0]["outputs"]["profile"], "none");
}

#[test]
fn inherited_goodflows_output_never_reaches_expressions() {
    let p = Project::new(
        r#"
[[jobs]]
name = "command"
condition = { expression = 'env.GOODFLOWS_OUTPUT == null' }
command = 'test -n "$GOODFLOWS_OUTPUT" && test "$GOODFLOWS_OUTPUT" != /nonexistent/outer'
[[jobs]]
name = "stepped"
outputs = { path = "env.GOODFLOWS_OUTPUT ?? \"none\"" }
[[jobs.steps]]
id = "a"
condition = { expression = 'env.GOODFLOWS_OUTPUT == null' }
command = 'test -n "$GOODFLOWS_OUTPUT" && test "$GOODFLOWS_OUTPUT" != /nonexistent/outer'
[[jobs]]
name = "explicit"
env = { GOODFLOWS_OUTPUT = "job" }
outputs = { path = "env.GOODFLOWS_OUTPUT ?? \"none\"" }
[[jobs.steps]]
id = "a"
command = 'test "$GOODFLOWS_OUTPUT" != job'
"#,
    );
    let output = p
        .command()
        .env("GOODFLOWS_OUTPUT", "/nonexistent/outer")
        .arg("--json")
        .output()
        .unwrap();
    success(&output);
    let summary = events(&output).last().unwrap().clone();
    let results = summary["results"].as_array().unwrap();
    let path = |name: &str| {
        let result = results.iter().find(|r| r["name"] == name).unwrap();
        assert_eq!(result["status"], "passed", "{name}: {result}");
        result["outputs"]["path"].clone()
    };
    // The command-only job's condition and command checks passed.
    path("command");
    assert_eq!(path("stepped"), "none");
    // An explicit job env value keeps its existing expression behavior.
    assert_eq!(path("explicit"), "job");
}

#[test]
fn job_shell_conditions_see_profile_and_settings_but_not_the_token() {
    let config = |condition: &str| {
        format!(
            r#"
[reporting]
project = "goodcases"
[settings.env]
SHARED = "yes"
[environments.local.settings]
fail_fast = true
[[jobs]]
name = "guarded"
condition = {{ shell = '{condition}' }}
command = "touch ran"
"#
        )
    };
    let run = |p: &Project, args: &[&str]| {
        p.command()
            .env("GOODFLOWS_API_KEY", "secret-value")
            .env("GOODFLOWS_ENVIRONMENT", "outer")
            .args(args)
            .output()
            .unwrap()
    };
    let p = Project::new(&config(
        r#"test "$GOODFLOWS_ENVIRONMENT" = local && test -z "${GOODFLOWS_API_KEY+x}" && test "$SHARED" = yes"#,
    ));
    success(&run(&p, &["--env", "local"]));
    assert!(p.dir.join("ran").exists());
    // Without --env, the inherited profile name is removed as well.
    let p = Project::new(&config(
        r#"test -z "${GOODFLOWS_ENVIRONMENT+x}" && test -z "${GOODFLOWS_API_KEY+x}" && test "$SHARED" = yes"#,
    ));
    success(&run(&p, &[]));
    assert!(p.dir.join("ran").exists());
}

/// Declared count 3; the `local` profile raises it to 6 and `one` lowers it to 1.
fn profile_count_project(extra: &str) -> Project {
    Project::new(&format!(
        r#"
[settings]
parallelism = 5
{extra}
[[jobs]]
name = "test"
partitions = {{ count = 3, strategy = "index" }}
command = '''{PARTITION_PROBE} > out.$GOODFLOWS_PARTITION; printf 'out %s' $GOODFLOWS_PARTITION; printf 'err %s' $GOODFLOWS_PARTITION >&2'''
[environments.local.partitions]
test = 6
[environments.one.partitions]
test = 1
[environments.other.settings]
fail_fast = false
"#
    ))
}

fn partition_outputs(p: &Project) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(&p.dir)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with("out."))
        .collect();
    names.sort();
    names.iter().map(|name| p.read(name)).collect()
}

#[test]
fn selected_profile_count_drives_instances_identity_and_logs() {
    let p = profile_count_project("");
    let output = p.run(&["--json", "--env", "local", "--log-dir", "logs"]);
    success(&output);
    assert_eq!(
        partition_outputs(&p),
        (1..=6).map(|i| format!("{i}/6")).collect::<Vec<_>>()
    );
    let events = events(&output);
    assert_eq!(events[0]["type"], "run_started");
    assert_eq!(events[0]["jobs"], 6);
    // Started events tag the instance; finished events carry it in the result.
    for (kind, path) in [
        ("job_started", "/partition"),
        ("job_finished", "/result/partition"),
    ] {
        let tagged: Vec<_> = events
            .iter()
            .filter(|e| e["type"] == kind)
            .map(|e| e.pointer(path).cloned().unwrap_or_default())
            .collect();
        assert_eq!(tagged.len(), 6, "{kind}");
        for partition in tagged {
            assert_eq!(partition["count"], 6, "{kind}");
        }
    }
    let summary = events.last().unwrap();
    assert_eq!(summary["type"], "summary");
    assert_eq!(summary["passed"], 6);
    let results = summary["results"].as_array().unwrap();
    assert_eq!(results.len(), 6);
    for (index, result) in results.iter().enumerate() {
        assert_eq!(
            result["partition"],
            serde_json::json!({"index": index + 1, "count": 6})
        );
    }
    let run = run_dir(&p.dir.join("logs"));
    let names = log_names(&run);
    let expected: Vec<_> = (1..=6)
        .flat_map(|i| {
            [
                format!("001-test.p{i:02}.stderr.log"),
                format!("001-test.p{i:02}.stdout.log"),
            ]
        })
        .collect();
    assert_eq!(names, expected);
    let read = |name: String| std::fs::read_to_string(run.join(name)).unwrap();
    for index in 1..=6 {
        assert_eq!(
            read(format!("001-test.p{index:02}.stdout.log")),
            format!("out {index}")
        );
        assert_eq!(
            read(format!("001-test.p{index:02}.stderr.log")),
            format!("err {index}")
        );
    }
}

#[test]
fn selected_profile_count_drives_step_identities() {
    let p = Project::new(&format!(
        r#"
[[jobs]]
name = "stepped"
partitions = {{ count = 3, strategy = "index" }}
[[jobs.steps]]
id = "a"
command = '''{PARTITION_PROBE} > a.$GOODFLOWS_PARTITION'''
[[jobs.steps]]
id = "b"
command = "true"
[environments.local.partitions]
stepped = 6
"#
    ));
    let output = p.run(&["--json", "--env", "local"]);
    success(&output);
    for index in 1..=6 {
        assert_eq!(p.read(&format!("a.{index}")), format!("{index}/6"));
    }
    let events = events(&output);
    for kind in ["step_started", "step_finished"] {
        let mut indexes: Vec<_> = events
            .iter()
            .filter(|e| e["type"] == kind)
            .map(|e| {
                assert_eq!(e["partition"]["count"], 6, "{kind}: {e}");
                e["partition"]["index"].as_u64().unwrap()
            })
            .collect();
        indexes.sort();
        let expected: Vec<u64> = (1..=6).flat_map(|i| [i, i]).collect();
        assert_eq!(indexes, expected, "{kind}");
    }
}

#[test]
fn profile_count_of_one_and_declared_count_without_override() {
    let p = profile_count_project("");
    success(&p.run(&["--env", "one"]));
    assert_eq!(partition_outputs(&p), ["1/1"]);
    for args in [&["--env", "other"][..], &[][..]] {
        let p = profile_count_project("");
        success(&p.run(args));
        assert_eq!(partition_outputs(&p), ["1/3", "2/3", "3/3"], "{args:?}");
    }
}

#[test]
fn profile_count_does_not_change_parallelism() {
    // Each instance records how many instances are running alongside it.
    let p = Project::new(
        r#"
[[jobs]]
name = "test"
partitions = 3
command = "touch running.$GOODFLOWS_PARTITION; sleep 0.3; ls running.* | wc -l > seen.$GOODFLOWS_PARTITION; rm running.$GOODFLOWS_PARTITION"
[environments.local.partitions]
test = 6
"#,
    );
    let output = p.run(&["--json", "--env", "local", "--parallelism", "2"]);
    success(&output);
    let events = events(&output);
    assert_eq!(events[0]["parallelism"], 2);
    let mut running = 0;
    let mut peak = 0;
    for event in &events {
        match event["type"].as_str() {
            Some("job_started") => running += 1,
            Some("job_finished") => running -= 1,
            _ => continue,
        }
        peak = peak.max(running);
    }
    assert_eq!(peak, 2);
    for index in 1..=6 {
        let seen: u32 = p.read(&format!("seen.{index}")).trim().parse().unwrap();
        assert!(seen <= 2, "instance {index} saw {seen} running");
    }
}

#[test]
fn profile_partition_map_keeps_parallelism_precedence() {
    let p = profile_count_project("[environments.local.settings]\nparallelism = 2\n");
    for (args, parallelism) in [
        (vec!["--json", "--env", "local"], 2),
        (vec!["--json", "--env", "local", "--parallelism", "3"], 3),
        (vec!["--json", "--env", "one"], 5),
        (vec!["--json"], 5),
    ] {
        let output = p.run(&args);
        success(&output);
        let events = events(&output);
        assert_eq!(events[0]["parallelism"], parallelism, "{args:?}");
    }
    let output = p.run(&["list", "--json", "--env", "local"]);
    success(&output);
    let event: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(event["settings"]["parallelism"], 2);
    assert_eq!(event["jobs"][0]["partitions"]["count"], 6);
}

#[test]
fn plain_text_labels_instances_with_the_profile_count() {
    let p = profile_count_project("");
    let output = p.run(&["--env", "local"]);
    success(&output);
    let out = stdout(&output);
    for index in 1..=6 {
        assert!(out.contains(&format!("test ({index}/6) PASSED")), "{out}");
    }
    assert!(!out.contains("/3)"), "{out}");
}

/// A config with one workflow, environment profile, job, step id and output
/// key, each named by `name(kind)`, plus jobs whose names are valid only
/// because spaces, punctuation and non-ASCII text are allowed.
fn names_config(name: impl Fn(&str) -> String) -> String {
    format!(
        r#"
[[jobs]]
name = "{job}"
outputs = {{ "{output}" = "steps.{step}.outputs.value" }}
[[jobs.steps]]
id = "{step}"
command = "true"
[[jobs]]
name = "{wide}"
command = "true"
[[jobs]]
name = "a b,c"
command = "true"
[[jobs]]
name = "-x"
command = "true"
[[jobs]]
name = "it's"
command = "true"
[[workflows."{workflow}".jobs]]
name = "w"
command = "true"
[environments."{environment}".settings]
parallelism = 1
"#,
        job = name("job"),
        output = name("output"),
        step = name("step"),
        workflow = name("workflow"),
        environment = name("environment"),
        wide = "é".repeat(32),
    )
}

#[test]
fn every_kind_of_name_follows_one_64_byte_rule() {
    let p = Project::new(&names_config(|kind| kind[..1].repeat(64)));
    success(&p.run(&["validate"]));
    for long in ["workflow", "environment", "job", "step", "output"] {
        let p = Project::new(&names_config(|kind| {
            kind[..1].repeat(if kind == long { 65 } else { 64 })
        }));
        let output = p.run(&["validate"]);
        assert_eq!(output.status.code(), Some(2), "{long}");
        let error = stderr(&output);
        assert!(
            error.contains(&format!(
                "{long} name must be nonempty, at most 64 UTF-8 bytes, and contain no control characters"
            )),
            "{long}: {error}"
        );
    }
}

#[test]
fn long_job_names_are_refused_in_every_workflow_before_anything_runs() {
    let long = "j".repeat(65);
    let job = format!("name = \"{long}\"\ncommand = \"touch ran\"\n");
    let root = format!("[[jobs]]\n{job}");
    let other = format!(
        "[[jobs]]\nname = \"ok\"\ncommand = \"touch ran\"\n[[workflows.other.jobs]]\n{job}"
    );
    for config in [root, other] {
        let p = Project::new(&config);
        for args in [&["validate"][..], &["list"], &["run"], &[]] {
            let output = p.run(args);
            assert_eq!(output.status.code(), Some(2), "{config} {args:?}");
            let error = stderr(&output);
            assert!(
                error.contains(&format!(
                    "job '{long}': job name must be nonempty, at most 64 UTF-8 bytes"
                )),
                "{args:?}: {error}"
            );
            assert!(!p.dir.join("ran").exists());
        }
    }
    let p = Project::new(
        "[[jobs]]\nname = \"a\"\ncommand = \"touch ran\"\n[[jobs]]\nname = \"a\"\ncommand = \"true\"\n",
    );
    let output = p.run(&["validate"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("duplicate job name 'a'"));
}

#[test]
fn blank_and_control_character_job_names_are_refused_escaped() {
    let cases = [
        ("   ", "   "),
        ("", ""),
        ("a\\u001b[2Jb", "a\\u{1b}[2Jb"),
        ("a\\tb", "a\\tb"),
        ("a\\nb", "a\\nb"),
        ("a\\rb", "a\\rb"),
        ("a\\u0000b", "a\\0b"),
        ("a\\u009bb", "a\\u{9b}b"),
    ];
    for (name, escaped) in cases {
        let p = Project::new(&format!(
            "[[jobs]]\nname = \"{name}\"\ncommand = \"touch ran\"\n"
        ));
        for args in [&["validate"][..], &["run"]] {
            let output = p.run(args);
            assert_eq!(output.status.code(), Some(2), "{name:?}");
            let error = stderr(&output);
            assert!(
                error.contains(&format!(
                    "job '{escaped}': job name must be nonempty, at most 64 UTF-8 bytes, and contain no control characters"
                )),
                "{name:?}: {error}"
            );
            assert!(
                !output
                    .stderr
                    .iter()
                    .chain(&output.stdout)
                    .any(|&b| b != b'\n' && b.is_ascii_control()),
                "{name:?}: {error:?}"
            );
            assert!(!error.contains('\u{9b}'), "{error:?}");
            assert!(!p.dir.join("ran").exists());
        }
    }
    // The name is reported before the job's other problems.
    let p =
        Project::new("[[jobs]]\nname = \"a\\u001bb\"\ncommand = \"touch ran\"\ntimeout_secs = 0\n");
    let output = p.run(&["validate"]);
    assert_eq!(output.status.code(), Some(2));
    let error = stderr(&output);
    let name = error.find("job name must be").expect(&error);
    let timeout = error.find("timeout_secs").expect(&error);
    assert!(name < timeout, "{error}");
    assert!(!error.contains('\u{1b}'), "{error:?}");
}

#[test]
fn workflow_and_environment_names_are_escaped_in_every_error() {
    let rule = "must be nonempty, at most 64 UTF-8 bytes, and contain no control characters";
    let p = Project::new(
        r#"[[workflows."w\u001b[2Jx".jobs]]
name = "j"
command = "touch ran"
timeout_secs = 0

[environments."e\u001b[2Jx".partitions]
nope = 2

[environments."e\u001b[2Jx".settings.env]
GOODFLOWS_OUTPUT = "x"
"#,
    );
    for args in [&["validate"][..], &["list"], &["run"]] {
        let output = p.run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let error = stderr(&output);
        for expected in [
            format!("workflow 'w\\u{{1b}}[2Jx': workflow name {rule}"),
            "workflow 'w\\u{1b}[2Jx': job 'j' timeout_secs must be greater than zero".to_owned(),
            format!("environment 'e\\u{{1b}}[2Jx': environment name {rule}"),
            "environment 'e\\u{1b}[2Jx': unknown job 'nope'".to_owned(),
            "environment 'e\\u{1b}[2Jx' settings env".to_owned(),
        ] {
            assert!(error.contains(&expected), "{args:?} {expected}: {error}");
        }
        assert!(
            !output
                .stderr
                .iter()
                .chain(&output.stdout)
                .any(|&b| b != b'\n' && b.is_ascii_control()),
            "{args:?}: {error:?}"
        );
        assert!(!p.dir.join("ran").exists());
    }
}

#[test]
fn step_ids_and_output_keys_are_escaped_in_every_error() {
    let p = Project::new(
        r#"[settings.secrets]
TOKEN = "op://dev/item/token"

[[jobs]]
name = "j"
secrets = ["TOKEN"]
outputs = { "k\u001b[2Jx" = "@", "r\u001b[2Jx" = "steps['n\\u001b[2Jx'].outputs.v" }

[[jobs.steps]]
id = "s\u001b[2Jx"
command = "touch ran"
env = { TOKEN = "x" }

[[jobs.steps]]
id = "s\u001b[2Jx"
command = "touch ran"
"#,
    );
    for args in [&["validate"][..], &["list"], &["run"]] {
        let output = p.run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let error = stderr(&output);
        for expected in [
            "step 's\\u{1b}[2Jx': step name must be",
            "step 's\\u{1b}[2Jx': env must not set TOKEN: the job lists it in secrets",
            "step 's\\u{1b}[2Jx': duplicate step id 's\\u{1b}[2Jx'",
            "output 'k\\u{1b}[2Jx': output name must be",
            "output 'k\\u{1b}[2Jx': expected scalar literal",
            "output 'r\\u{1b}[2Jx': output reference requires an earlier step 'n\\u{1b}[2Jx'",
        ] {
            assert!(error.contains(expected), "{args:?} {expected}: {error}");
        }
        assert!(
            !output
                .stderr
                .iter()
                .chain(&output.stdout)
                .any(|&b| b != b'\n' && b.is_ascii_control()),
            "{args:?}: {error:?}"
        );
        assert!(!p.dir.join("ran").exists());
    }
}
