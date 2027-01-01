mod common;
use common::*;
use serde_json::Value;
use std::time::{Duration, Instant};

const BASE: &str = "[[jobs]]\nname = 'a'\ncommand = 'echo base > out'\n";

fn last_event(output: &std::process::Output) -> Value {
    let text = stdout(output);
    serde_json::from_str(text.lines().last().unwrap()).unwrap_or_else(|_| panic!("{text}"))
}

#[test]
fn code_review_preferences_are_checked_offline() {
    let p = Project::new(BASE);
    success(&p.run(&["validate"]));
    p.write_layers(
        Some(
            "[code_review]\nproviders=['thread','codex','host']\nmodels=['unavailable/model']\n\
             fallback='configured'\neffort='xhigh'\nprefer_cross_vendor=false\ntimeout_secs=1\nmax_parallel=2",
        ),
        None,
    );
    success(&p.run(&["validate"]));
    for setting in [
        "timeout_secs=0",
        "max_parallel=-1",
        "prefer_cross_vendor='yes'",
        "providers=['host','host']",
        "providers=['unknown']",
        "models=[]",
        "models=['   ']",
        "roles.typo={effort='low'}",
        "roles.tests.models=['a','a']",
        "roles.security.effort='unknown'",
        "roles.documentation.timeout_secs=1",
        "api_key='fake'",
        "command='echo'",
        "allow_spending=true",
        "fallback='configured'",
        "fallback='unknown'",
    ] {
        p.write_layers(Some(&format!("[code_review]\n{setting}")), None);
        let output = p.run(&["validate", "--json"]);
        assert_eq!(output.status.code(), Some(2), "{setting}");
        let (key, _) = setting.split_once('=').unwrap();
        assert!(
            stdout(&output).contains(&format!("code_review.{key}")),
            "{}",
            stdout(&output)
        );
    }
}

#[test]
fn code_review_role_sources_follow_layers_without_materializing_defaults() {
    let p = Project::new(&format!(
        "{BASE}[code_review]\neffort='high'\nfallback='configured'\nroles.refutation.models=['a','b']"
    ));
    p.write_layers(
        Some("[code_review]\nproviders=['subagent']\nroles.refutation.models=['repo-id']"),
        Some("[code_review.roles.refutation]\neffort='max'"),
    );
    let show = p.run(&["config", "show", "--sources", "--json"]);
    success(&show);
    let event = last_event(&show);
    let review = &event["config"]["code_review"];
    assert_eq!(review["effort"], "high");
    assert_eq!(
        review["roles"]["refutation"],
        serde_json::json!({"models":["repo-id"], "effort":"max"})
    );
    let sources = &event["sources"];
    assert_eq!(sources["code_review.effort"], "base");
    assert_eq!(sources["code_review.roles.refutation.models"], "repo");
    assert_eq!(sources["code_review.roles.refutation.effort"], "local");

    let ci = p
        .command()
        .env("CI", "true")
        .args(["config", "show", "--sources"])
        .output()
        .unwrap();
    success(&ci);
    let text = stdout(&ci);
    assert!(text.contains("[code_review.roles.refutation]\nmodels = [\"repo-id\"]"));
    assert!(text.contains("code_review.roles.refutation.models → goodflows.repo.toml"));
    assert!(!text.contains("code_review.roles.refutation.effort"));
    assert_eq!(text.matches("effort = ").count(), 1);
    assert!(text.contains("effort = \"high\""));
}

fn job_names(output: &std::process::Output) -> Vec<String> {
    success(output);
    let event = last_event(output);
    assert_eq!(event["type"], "jobs");
    event["jobs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|job| job["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_repo_layer_job_is_listed_and_runs() {
    let p = Project::new(BASE);
    p.write_layers(
        Some("[[jobs]]\nname = 'extra'\ncommand = 'touch extra-ran'\n"),
        None,
    );
    let names = job_names(&p.run(&["list", "--json"]));
    assert_eq!(names, ["a", "extra"]);
    let run = p.run(&["run", "--jobs", "extra"]);
    success(&run);
    assert!(p.dir.join("extra-ran").exists());
}

#[test]
fn the_local_layer_applies_outside_ci_only() {
    let p = Project::new(BASE);
    p.write_layers(
        None,
        Some("[[jobs]]\nname = 'a'\ncommand = 'echo local > out'\n"),
    );
    success(&p.run(&["run"]));
    assert_eq!(p.read("out").trim(), "local");

    std::fs::remove_file(p.dir.join("out")).unwrap();
    success(&p.command().arg("run").env("CI", "false").output().unwrap());
    assert_eq!(p.read("out").trim(), "local");

    std::fs::remove_file(p.dir.join("out")).unwrap();
    success(&p.command().arg("run").env("CI", "true").output().unwrap());
    assert_eq!(p.read("out").trim(), "base");
}

#[test]
fn a_broken_repo_symlink_cannot_silently_restore_the_base_project() {
    let p = Project::new(&format!("{BASE}\n[reporting]\nproject='upstream'\n"));
    std::os::unix::fs::symlink("missing.toml", p.dir.join("goodflows.repo.toml")).unwrap();
    let output = p.run(&["validate", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    let event = last_event(&output);
    assert_eq!(event["code"], "missing_config");
    assert!(event["message"]
        .as_str()
        .unwrap()
        .contains("goodflows.repo.toml"));
}

#[test]
fn non_utf8_environment_values_are_set_and_invalid_slugs_are_private() {
    use std::os::unix::ffi::OsStrExt;
    let p = Project::new(&format!(
        "{BASE}\n[reporting]\nproject_env='GOODFLOWS_PROJECT'\n"
    ));
    p.write_layers(None, Some("invalid toml"));
    let value = std::ffi::OsStr::from_bytes(b"private\xff");
    let mut cmd = p.command();
    cmd.args(["validate", "--json"]).env("CI", value);
    success(&cmd.output().unwrap());
    let output = cmd.env("GOODFLOWS_PROJECT", value).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(last_event(&output)["code"], "config_invalid");
    assert!(stdout(&output).contains("GOODFLOWS_PROJECT"));
    assert!(!format!("{}{}", stdout(&output), stderr(&output)).contains("private"));
}

#[test]
fn an_unknown_key_in_the_local_layer_names_that_file() {
    let p = Project::new(BASE);
    p.write_layers(None, Some("[settings]\nbogus = 1\n"));
    let output = p.run(&["list", "--json"]);
    assert_eq!(output.status.code(), Some(2), "{}", stdout(&output));
    let event = last_event(&output);
    assert_eq!(event["type"], "error", "{event}");
    assert_eq!(event["code"], "config_parse", "{event}");
    let message = event["message"].as_str().unwrap();
    assert!(message.contains("goodflows.local.toml"), "{message}");
}

#[test]
fn a_cycle_across_layers_is_config_invalid_with_a_merge_hint() {
    let p = Project::new(
        "[[jobs]]\nname = 'a'\ncommand = 'true'\ndepends_on = ['b']\n\
         [[jobs]]\nname = 'b'\ncommand = 'true'\n",
    );
    p.write_layers(
        Some("[[jobs]]\nname = 'b'\ncommand = 'true'\ndepends_on = ['a']\n"),
        None,
    );
    let output = p.run(&["run", "--json"]);
    assert_eq!(output.status.code(), Some(2), "{}", stdout(&output));
    let event = last_event(&output);
    assert_eq!(event["type"], "error", "{event}");
    assert_eq!(event["code"], "config_invalid", "{event}");
    let hint = event["hint"].as_str().unwrap_or_default();
    assert!(
        hint.contains("goodflows.toml, goodflows.repo.toml"),
        "{event}"
    );
}

#[test]
fn an_explicit_config_picks_up_its_own_repo_layer() {
    let p = Project::new(BASE);
    std::fs::create_dir(p.dir.join("sub")).unwrap();
    std::fs::write(
        p.dir.join("sub/x.toml"),
        "[[jobs]]\nname = 'x'\ncommand = 'true'\n",
    )
    .unwrap();
    std::fs::write(
        p.dir.join("sub/x.repo.toml"),
        "[[jobs]]\nname = 'x-repo'\ncommand = 'true'\n",
    )
    .unwrap();
    let names = job_names(&p.run(&["--config", "sub/x.toml", "list", "--json"]));
    assert_eq!(names, ["x", "x-repo"]);
    std::fs::remove_file(p.dir.join("sub/x.toml")).unwrap();
    let output = p.run(&["--config", "sub/x.toml", "list", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    let event = last_event(&output);
    let hint = event["hint"].as_str().unwrap();
    assert!(hint.contains("sub/x.repo.toml") && hint.contains("sub/x.toml"));
}

#[test]
fn a_symlinked_config_runs_beside_its_target() {
    let p = Project::new("");
    let project = p.dir.join("project");
    std::fs::create_dir(&project).unwrap();
    std::fs::write(project.join("goodflows.toml"), BASE).unwrap();
    std::fs::write(
        project.join("goodflows.repo.toml"),
        "[[jobs]]\nname = 'a'\ncommand = 'touch ran; exit 1'\n",
    )
    .unwrap();
    let alias = "team's config.toml";
    std::os::unix::fs::symlink(project.join("goodflows.toml"), p.dir.join(alias)).unwrap();
    let run = p.run(&["run", "-c", alias, "--json=summary"]);
    assert_eq!(run.status.code(), Some(1), "{}", stdout(&run));
    assert!(project.join("ran").exists() && !p.dir.join("ran").exists());
    let summary = last_event(&run);

    // The hint names the config as given, quoted for a shell.
    let hint = summary["rerun_command"].as_str().unwrap();
    let words = std::process::Command::new("sh")
        .args(["-c", &format!("printf '%s\\n' {hint}")])
        .output()
        .unwrap();
    assert_eq!(
        stdout(&words).lines().collect::<Vec<_>>(),
        [
            "goodflows",
            "run",
            "default",
            &format!("--config={alias}"),
            "--jobs=a"
        ]
    );
    // The record is the target's own last run.
    let last = p
        .command()
        .current_dir(&project)
        .args(["last", "--json"])
        .output()
        .unwrap();
    assert_eq!(last.status.code(), Some(1), "{}", stdout(&last));
    assert_eq!(last_event(&last), summary);
}

#[test]
fn a_layer_replaces_a_command_with_a_workflow_and_merges_env_per_key() {
    let p = Project::new(
        "[settings.env]\nKEEP = 'base'\nREPO = 'base'\nMODE = 'base'\n\
         [[jobs]]\nname = 'build'\ncommand = 'echo base > out'\n\
         [[workflows.pack.jobs]]\nname = 'compile'\ncommand = 'echo $KEEP:$REPO:$MODE > out'\n",
    );
    p.write_layers(
        Some(
            "[settings.env]\nREPO = 'repo'\nMODE = 'repo'\n\
             [[jobs]]\nname = 'build'\nworkflow = 'pack'\n",
        ),
        Some("[settings.env]\nMODE = 'local'\n"),
    );
    success(&p.run(&[]));
    assert_eq!(p.read("out"), "base:repo:local\n");
    success(&p.run(&["--base-only"]));
    assert_eq!(p.read("out"), "base\n");
}

#[test]
fn duplicate_overlay_jobs_report_a_structured_problem() {
    let p = Project::new(BASE);
    p.write_layers(Some("[[jobs]]\nname='a'\n[[jobs]]\nname='a'\n"), None);
    let output = p.run(&["validate", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    let event = last_event(&output);
    assert_eq!(event["code"], "config_invalid");
    assert_eq!(event["problems"][0], event["message"]);
    assert!(event["message"]
        .as_str()
        .unwrap()
        .contains("goodflows.repo.toml"));
}

#[test]
fn a_repo_layer_without_its_base_hints_at_the_base() {
    let p = Project::new(BASE);
    std::fs::remove_file(p.dir.join("goodflows.toml")).unwrap();
    p.write_layers(Some("[[jobs]]\nname = 'a'\ncommand = 'true'\n"), None);
    let output = p.run(&["list", "--json"]);
    assert_eq!(output.status.code(), Some(2), "{}", stdout(&output));
    let event = last_event(&output);
    assert_eq!(event["code"], "missing_config", "{event}");
    let hint = event["hint"].as_str().unwrap();
    assert!(hint.contains("goodflows.repo.toml"), "{hint}");
    assert!(hint.contains("goodflows.toml beside it"), "{hint}");
}

#[test]
fn status_sees_a_detached_run_started_with_layers() {
    let p = Project::new(BASE);
    p.write_layers(
        Some("[[jobs]]\nname = 'extra'\ncommand = 'true'\n"),
        Some("[[jobs]]\nname = 'a'\ncommand = 'echo local > out'\n"),
    );
    let output = p.run(&["run", "--detach", "--json"]);
    success(&output);
    let id = stdout(&output)
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .find(|event| event["type"] == "run_detached")
        .unwrap_or_else(|| panic!("{}", stdout(&output)))["run_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let status = p.run(&["status", &id, "--json"]);
        success(&status);
        let event = last_event(&status);
        assert_eq!(event["type"], "run_status", "{event}");
        assert_eq!(event["run_id"], id.as_str());
        if event["state"] == "finished" {
            assert_eq!(event["jobs"], 2, "{event}");
            assert_eq!(event["exit_code"], 0, "{event}");
            break;
        }
        assert!(Instant::now() < deadline, "the run never finished");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(p.read("out").trim(), "local");
}

/// The `error` event of a refused `--reject-overrides` run: exit 2,
/// `overrides_rejected`, naming the layer by role and file name only.
fn rejected(p: &Project, output: &std::process::Output, role: &str, file: &str) {
    assert_eq!(output.status.code(), Some(2), "{}", stdout(output));
    let event = last_event(output);
    assert_eq!(event["type"], "error", "{event}");
    assert_eq!(event["code"], "overrides_rejected", "{event}");
    let message = event["message"].as_str().unwrap();
    assert!(
        message.contains(&format!("{role} layer {file}")),
        "{message}"
    );
    assert!(
        !message.contains(p.dir.to_str().unwrap()),
        "a machine path leaked: {message}"
    );
}

#[test]
fn base_only_runs_the_base_command_a_repo_layer_replaces_with_true() {
    // E17: the overlay would make the check vacuous.
    let p = Project::new(BASE);
    p.write_layers(Some("[[jobs]]\nname = 'a'\ncommand = 'true'\n"), None);
    success(&p.run(&["run"]));
    assert!(
        !p.dir.join("out").exists(),
        "the repo layer applies by default"
    );
    success(&p.run(&["run", "--base-only"]));
    assert_eq!(p.read("out").trim(), "base");
}

#[test]
fn reject_overrides_ignores_a_local_layer_skipped_in_ci() {
    // E18: a local layer that CI skips would not apply, so it is not refused.
    let p = Project::new(BASE);
    p.write_layers(
        None,
        Some("[[jobs]]\nname = 'a'\ncommand = 'echo local > out'\n"),
    );
    let output = p
        .command()
        .args(["run", "--reject-overrides"])
        .env("CI", "true")
        .output()
        .unwrap();
    success(&output);
    assert_eq!(p.read("out").trim(), "base");
    let output = p.run(&["run", "--reject-overrides", "--json"]);
    rejected(&p, &output, "local", "goodflows.local.toml");
}

#[test]
fn reject_overrides_refuses_an_untracked_repo_layer_on_a_clean_git_status() {
    // E19: existence decides; an ignored, untracked overlay still applies.
    let p = Project::new(BASE);
    p.write_layers(Some("[[jobs]]\nname = 'a'\ncommand = 'true'\n"), None);
    std::fs::write(p.dir.join(".gitignore"), "goodflows.repo.toml\nout\n").unwrap();
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .args(args)
            .current_dir(&p.dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        success(&output);
        stdout(&output)
    };
    git(&["init", "-q"]);
    git(&["add", "."]);
    git(&[
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "commit",
        "-qm",
        "base",
    ]);
    assert_eq!(git(&["status", "--porcelain"]), "");
    for command in ["run", "validate", "list"] {
        let output = p.run(&[command, "--reject-overrides", "--json"]);
        rejected(&p, &output, "repo", "goodflows.repo.toml");
    }
    assert!(!p.dir.join("out").exists(), "a job started");
    let output = p.run(&["run", "--reject-overrides", "--json"]);
    assert!(
        events(&output)
            .iter()
            .all(|event| event["type"] != "job_started"),
        "{}",
        stdout(&output)
    );
    std::fs::remove_file(p.dir.join("goodflows.repo.toml")).unwrap();
    success(&p.run(&["run", "--reject-overrides"]));
    assert_eq!(p.read("out").trim(), "base");
}

#[test]
fn trust_modes_apply_to_an_explicit_configs_own_siblings() {
    let p = Project::new(BASE);
    std::fs::write(
        p.dir.join("ci.toml"),
        "[[jobs]]\nname = 'c'\ncommand = 'echo base > ci-out'\n",
    )
    .unwrap();
    std::fs::write(
        p.dir.join("ci.repo.toml"),
        "[[jobs]]\nname = 'c'\ncommand = 'true'\n",
    )
    .unwrap();
    // goodflows.toml's own siblings are not ci.toml's layers.
    p.write_layers(Some("invalid toml"), Some("invalid toml"));
    success(&p.run(&["--config", "ci.toml", "run", "--base-only"]));
    assert_eq!(p.read("ci-out").trim(), "base");
    let output = p.run(&["--config", "ci.toml", "run", "--reject-overrides", "--json"]);
    rejected(&p, &output, "repo", "ci.repo.toml");

    std::fs::remove_file(p.dir.join("ci.repo.toml")).unwrap();
    std::fs::write(
        p.dir.join("ci.local.toml"),
        "[[jobs]]\nname = 'c'\ncommand = 'true'\n",
    )
    .unwrap();
    let output = p.run(&["--config", "ci.toml", "run", "--reject-overrides", "--json"]);
    rejected(&p, &output, "local", "ci.local.toml");
    std::fs::remove_file(p.dir.join("ci-out")).unwrap();
    let output = p
        .command()
        .args(["--config", "ci.toml", "run", "--reject-overrides"])
        .env("CI", "true")
        .output()
        .unwrap();
    success(&output);
    assert_eq!(p.read("ci-out").trim(), "base");
}

#[test]
fn base_only_never_parses_a_malformed_sibling() {
    let p = Project::new(BASE);
    p.write_layers(Some("invalid toml"), Some("[[[ also invalid"));
    let output = p.run(&["validate", "--json"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(last_event(&output)["code"], "config_parse");
    for args in [
        &["validate", "--base-only"][..],
        &["list", "--base-only"],
        &["run", "--base-only"],
    ] {
        success(&p.run(args));
    }
    assert_eq!(p.read("out").trim(), "base");
}

#[test]
fn base_only_conflicts_with_reject_overrides() {
    let p = Project::new(BASE);
    for args in [
        &["run", "--base-only", "--reject-overrides"][..],
        &["--reject-overrides", "validate", "--base-only"],
        &["config", "show", "--base-only", "--reject-overrides"],
    ] {
        let output = p.run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(
            stderr(&output).contains("cannot be used with"),
            "{args:?}: {}",
            stderr(&output)
        );
    }
    assert!(!p.dir.join("out").exists());
}
