mod common;
use common::*;
use serde_json::Value;
use std::time::{Duration, Instant};

const BASE: &str = "[[jobs]]\nname = 'a'\ncommand = 'echo base > out'\n";

fn last_event(output: &std::process::Output) -> Value {
    let text = stdout(output);
    serde_json::from_str(text.lines().last().unwrap()).unwrap_or_else(|_| panic!("{text}"))
}

fn job_names(output: &std::process::Output) -> Vec<String> {
    success(output);
    let mut names: Vec<String> = stdout(output)
        .lines()
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .flat_map(|event| {
            let mut found = Vec::new();
            collect_names(&event, &mut found);
            found
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

fn collect_names(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            if let Some(Value::String(name)) = map.get("name") {
                found.push(name.clone());
            }
            map.values().for_each(|v| collect_names(v, found));
        }
        Value::Array(items) => items.iter().for_each(|v| collect_names(v, found)),
        _ => {}
    }
}

#[test]
fn a_repo_layer_job_is_listed_and_runs() {
    let p = Project::new(BASE);
    p.write_layers(
        Some("[[jobs]]\nname = 'extra'\ncommand = 'touch extra-ran'\n"),
        None,
    );
    let names = job_names(&p.run(&["list", "--json"]));
    assert!(names.contains(&"a".to_owned()), "{names:?}");
    assert!(names.contains(&"extra".to_owned()), "{names:?}");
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
    assert!(names.contains(&"x".to_owned()), "{names:?}");
    assert!(names.contains(&"x-repo".to_owned()), "{names:?}");
    assert!(!names.contains(&"a".to_owned()), "{names:?}");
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
