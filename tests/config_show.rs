mod common;
use common::*;
use serde_json::Value;

const BASE: &str = r#"
[[jobs]]
name = "test"
command = "cargo test"

[[jobs]]
name = "lint"
command = "cargo clippy"

[reporting]
project = "acme"
"#;

fn config_event(output: &std::process::Output) -> Value {
    success(output);
    let text = stdout(output);
    let lines: Vec<_> = text.lines().collect();
    assert_eq!(lines.len(), 1, "{text}");
    let event: Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(event["type"], "config", "{text}");
    event
}

#[test]
fn base_only_config_prints_merged_toml_and_one_json_event() {
    let project = Project::new(BASE);
    let output = project.run(&["config", "show"]);
    success(&output);
    let shown: toml::Table = toml::from_str(&stdout(&output)).unwrap();
    assert_eq!(shown["jobs"][0]["command"].as_str(), Some("cargo test"));
    assert!(!stdout(&output).contains("Layers:"));

    let output = project.run(&["config", "show", "--sources"]);
    success(&output);
    let text = stdout(&output);
    assert!(
        text.contains("Layers:\n  base   goodflows.toml  applied\n"),
        "{text}"
    );
    assert!(text.contains("\nSources:\n"), "{text}");
    assert!(text.contains("  project: acme (literal)\n"), "{text}");
    assert!(
        text.contains("  url_env: GOODFLOWS_URL (unset)\n"),
        "{text}"
    );
    assert!(
        text.contains("  token_env: GOODFLOWS_API_KEY (unset)\n"),
        "{text}"
    );

    let event = config_event(&project.run(&["config", "show", "--json"]));
    assert_eq!(event["schema_version"], 1);
    assert_eq!(event["config"]["jobs"][0]["command"], "cargo test");
    assert_eq!(event["layers"][0]["role"], "base");
    assert_eq!(event["layers"][0]["state"], "applied");
    assert!(event.get("sources").is_none(), "{event}");
    assert_eq!(event["reporting"]["project"], "acme");
    assert_eq!(event["reporting"]["project_source"], "literal");
    assert_eq!(event["reporting"]["project_env"], Value::Null);

    let event = config_event(&project.run(&["config", "show", "--sources", "--json"]));
    assert!(event["sources"].is_object(), "{event}");
}

#[test]
fn no_reporting_block_omits_reporting() {
    let project = Project::new("[[jobs]]\nname = \"test\"\ncommand = \"true\"\n");
    let output = project.run(&["config", "show", "--sources"]);
    success(&output);
    assert!(
        !stdout(&output).contains("Reporting:"),
        "{}",
        stdout(&output)
    );
    let event = config_event(&project.run(&["config", "show", "--json"]));
    assert_eq!(event["reporting"], Value::Null);
}

#[test]
fn credentials_show_only_variable_names() {
    let project = Project::new(BASE);
    let run = |args: &[&str]| {
        project
            .command()
            .args(args)
            .env("GOODFLOWS_API_KEY", "sk_secret_value")
            .env("GOODFLOWS_URL", "https://secret.example")
            .output()
            .unwrap()
    };
    let text = run(&["config", "show", "--sources"]);
    success(&text);
    let json = run(&["config", "show", "--sources", "--json"]);
    for output in [&text, &json] {
        let out = stdout(output) + &stderr(output);
        assert!(!out.contains("sk_secret_value"), "{out}");
        assert!(!out.contains("secret.example"), "{out}");
    }
    let text = stdout(&text);
    assert!(text.contains("  url_env: GOODFLOWS_URL (set)\n"), "{text}");
    assert!(
        text.contains("  token_env: GOODFLOWS_API_KEY (set)\n"),
        "{text}"
    );
    let event = config_event(&json);
    let reporting = &event["reporting"];
    assert_eq!(reporting["url_env"]["name"], "GOODFLOWS_URL");
    assert_eq!(reporting["url_env"]["set"], true);
    assert_eq!(reporting["token_env"]["name"], "GOODFLOWS_API_KEY");
    assert_eq!(reporting["token_env"]["set"], true);
}

#[test]
fn credential_variables_cannot_be_printed_as_project_slugs() {
    for name in [
        "SPRITE_TOKEN",
        "SPRITES_TOKEN",
        "GOODFLOWS_API_KEY",
        "GOODFLOWS_CACHE_KEY",
    ] {
        let p = Project::new(&BASE.replace(
            "project = \"acme\"",
            &format!("project_env = '{name}'\ntoken_env = 'CUSTOM_KEY'"),
        ));
        let output = p
            .command()
            .env(name, "synthetic_test_marker")
            .args(["config", "show", "--json"])
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{name}");
        assert!(stdout(&output).contains("project_env"));
        assert!(
            !format!("{}{}", stdout(&output), stderr(&output)).contains("synthetic_test_marker")
        );
    }
}

#[test]
fn repo_layer_override_is_attributed_to_the_repo_file() {
    let project = Project::new(BASE);
    project.write_layers(
        Some("[[jobs]]\nname = \"test\"\ncommand = \"cargo nextest run\"\n"),
        None,
    );
    let output = project.run(&["config", "show", "--sources"]);
    success(&output);
    let text = stdout(&output);
    assert!(text.contains("command = \"cargo nextest run\""), "{text}");
    assert!(
        text.contains("  jobs.test.command → goodflows.repo.toml\n"),
        "{text}"
    );
    assert!(
        text.contains("  jobs.lint.command → goodflows.toml\n"),
        "{text}"
    );
    assert!(
        text.contains("  repo   goodflows.repo.toml  applied\n"),
        "{text}"
    );
    assert!(
        text.contains("  local  goodflows.local.toml  absent\n"),
        "{text}"
    );

    let event = config_event(&project.run(&["config", "show", "--sources", "--json"]));
    assert_eq!(event["sources"]["jobs.test.command"], "repo");
    assert_eq!(event["config"]["jobs"][0]["command"], "cargo nextest run");
    let roles: Vec<_> = event["layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|layer| layer["role"].as_str().unwrap())
        .collect();
    assert_eq!(roles, ["base", "repo", "local"]);
}

#[test]
fn replacing_a_condition_preserves_sources_for_dotted_job_names() {
    let p = Project::new(
        "[[jobs]]\nname='build'\ncommand='true'\ncondition={shell='true'}\n\
        [[jobs]]\nname='build.condition'\ncommand='true'\n",
    );
    p.write_layers(
        Some("[[jobs]]\nname='build'\ncondition={expression='false'}\n"),
        None,
    );
    let event = config_event(&p.run(&["config", "show", "--sources", "--json"]));
    assert_eq!(
        event["config"]["jobs"][0]["condition"],
        serde_json::json!({"expression": "false"})
    );
    let sources = &event["sources"];
    assert_eq!(sources["jobs.build.condition.expression"], "repo");
    assert!(sources.get("jobs.build.condition.shell").is_none());
    assert_eq!(sources[r#"jobs."build.condition".command"#], "base");
}

#[test]
fn non_utf8_config_names_still_find_their_layers_and_emit_json() {
    use std::os::unix::ffi::OsStrExt;
    let p = Project::new(BASE);
    let base = std::ffi::OsStr::from_bytes(b"ci\xff.toml");
    let repo = std::ffi::OsStr::from_bytes(b"ci\xff.repo.toml");
    std::fs::write(p.dir.join(base), BASE).unwrap();
    std::fs::write(p.dir.join(repo), "[reporting]\nproject='other'\n").unwrap();
    let output = p
        .command()
        .args(["config", "show", "--json", "--config"])
        .arg(base)
        .output()
        .unwrap();
    let event = config_event(&output);
    assert_eq!(event["reporting"]["project"], "other");
}

#[test]
fn local_layer_is_skipped_under_ci() {
    let project = Project::new(BASE);
    project.write_layers(
        None,
        Some("[[jobs]]\nname = \"test\"\ncommand = \"local\"\n"),
    );
    let output = project
        .command()
        .args(["config", "show", "--sources"])
        .env("CI", "true")
        .output()
        .unwrap();
    success(&output);
    let text = stdout(&output);
    assert!(
        text.contains("  local  goodflows.local.toml  skipped_ci\n"),
        "{text}"
    );
    assert!(text.contains("command = \"cargo test\""), "{text}");

    let output = project
        .command()
        .args(["config", "show", "--json"])
        .env("CI", "true")
        .output()
        .unwrap();
    let event = config_event(&output);
    let local = event["layers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|layer| layer["role"] == "local")
        .cloned()
        .unwrap();
    assert_eq!(local["state"], "skipped_ci");
    assert_eq!(event["config"]["jobs"][0]["command"], "cargo test");
}

#[test]
fn project_env_shows_the_project_and_whether_it_is_set() {
    let project = Project::new(
        "[[jobs]]\nname = \"test\"\ncommand = \"true\"\n\n[reporting]\nproject_env = \"GOODFLOWS_PROJECT\"\n",
    );
    let unset = project.run(&["config", "show", "--sources"]);
    success(&unset);
    let text = stdout(&unset);
    assert!(
        text.contains("  project: (none) from $GOODFLOWS_PROJECT (unset)\n"),
        "{text}"
    );
    let event = config_event(&project.run(&["config", "show", "--json"]));
    assert_eq!(event["reporting"]["project"], Value::Null);
    assert_eq!(event["reporting"]["project_source"], "env");
    assert_eq!(event["reporting"]["project_env"], "GOODFLOWS_PROJECT");

    let set = |args: &[&str]| {
        project
            .command()
            .args(args)
            .env("GOODFLOWS_PROJECT", "from-env")
            .output()
            .unwrap()
    };
    let output = set(&["config", "show", "--sources"]);
    success(&output);
    let text = stdout(&output);
    assert!(
        text.contains("  project: from-env from $GOODFLOWS_PROJECT (set)\n"),
        "{text}"
    );
    let event = config_event(&set(&["config", "show", "--json"]));
    assert_eq!(event["reporting"]["project"], "from-env");
    assert_eq!(event["reporting"]["project_source"], "env");
}

#[test]
fn run_flags_are_usage_errors() {
    let project = Project::new(BASE);
    for args in [
        &["config", "show", "--jobs", "test"][..],
        &["config", "show", "--env", "ci"],
    ] {
        let output = project.run(args);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{args:?}: {}",
            stderr(&output)
        );
    }
}
