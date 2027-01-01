//! Required-jobs enforcement through the real binary. The shared corpus in
//! `tests/fixtures/enforcement/` (owned by GoodFlows Web, never edited here)
//! is read at run time: each case's `cli` block says what to run and what
//! the exit code, summary, history file and delivery must be, and every
//! comparison is exact. The tests after it cover invocations the corpus
//! does not: malformed or contradictory enforcement flags, and partial runs
//! that select every job.

mod common;
use common::mock::{Mock, Reply};
use common::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

const CORPUS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/enforcement");

fn read_json(path: &Path) -> Value {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn manifest() -> Value {
    read_json(&Path::new(CORPUS).join("manifest.json"))
}

/// Every case the manifest lists, as `(id, case)`.
fn cases() -> Vec<(String, Value)> {
    manifest()["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| {
            let file = entry["file"].as_str().unwrap();
            (
                entry["id"].as_str().unwrap().to_owned(),
                read_json(&Path::new(CORPUS).join(file)),
            )
        })
        .collect()
}

#[test]
fn every_case_file_matches_its_manifest_digest() {
    let manifest = manifest();
    let entries = manifest["cases"].as_array().unwrap();
    let mut listed: Vec<_> = entries
        .iter()
        .map(|e| e["file"].as_str().unwrap().to_owned())
        .collect();
    for entry in entries {
        let file = entry["file"].as_str().unwrap();
        let bytes = std::fs::read(Path::new(CORPUS).join(file)).unwrap();
        let digest: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            entry["sha256"].as_str(),
            Some(digest.as_str()),
            "{file} drifted from the corpus manifest; take a fresh copy from GoodFlows Web"
        );
        // Every case with a `cli` block is listed for the CLI surface.
        let case: Value = serde_json::from_slice(&bytes).unwrap();
        let cli_surface = entry["surfaces"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s == "cli");
        assert!(cli_surface || case["cli"].is_null(), "{file} surfaces");
    }
    let mut present: Vec<_> = std::fs::read_dir(Path::new(CORPUS).join("cases"))
        .unwrap()
        .map(|e| format!("cases/{}", e.unwrap().file_name().to_string_lossy()))
        .collect();
    present.sort();
    listed.sort();
    assert_eq!(present, listed, "case files the manifest does not list");
}

/// Mismatches of one case, collected so a run reports every case at once.
struct Check {
    label: String,
    errors: Vec<String>,
}

impl Check {
    fn fail(&mut self, message: impl std::fmt::Display) {
        self.errors.push(format!("{}: {message}", self.label));
    }

    fn eq(&mut self, what: &str, expected: &Value, actual: &Value) {
        if expected != actual {
            self.fail(format_args!("{what}: expected {expected}, got {actual}"));
        }
    }

    /// A key the driver does not understand would otherwise be ignored.
    fn known(&mut self, what: &str, value: &Value, keys: &[&str]) {
        for key in value.as_object().into_iter().flat_map(|o| o.keys()) {
            if !keys.contains(&key.as_str()) {
                self.fail(format_args!(
                    "{what}.{key} is not understood by this driver"
                ));
            }
        }
    }
}

/// One invocation's exit code and JSON events.
struct Ran {
    code: Option<i32>,
    events: Vec<Value>,
}

impl Ran {
    fn summaries(&self) -> impl Iterator<Item = &Value> {
        self.events.iter().filter(|e| e["type"] == "summary")
    }

    fn root(&self) -> Option<&Value> {
        self.summaries().find(|s| s.get("parent_run_id").is_none())
    }
}

fn parse_events(check: &mut Check, stdout: &str) -> Vec<Value> {
    stdout
        .lines()
        .filter_map(|line| match serde_json::from_str(line) {
            Ok(event) => Some(event),
            Err(_) => {
                check.fail(format_args!("stdout line is not JSON: {line}"));
                None
            }
        })
        .collect()
}

/// Run `command`, and send `signal` once `job` emitted `job_started`.
fn run_signalled(check: &mut Check, mut command: Command, job: &str, signal: i32) -> Ran {
    let mut child = command
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut events = Vec::new();
    let mut sent = false;
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        let line = line.unwrap();
        let event: Value = match serde_json::from_str(&line) {
            Ok(event) => event,
            Err(_) => {
                check.fail(format_args!("stdout line is not JSON: {line}"));
                continue;
            }
        };
        if !sent && event["type"] == "job_started" && event["name"] == job {
            // SAFETY: the PID identifies the CLI this function spawned.
            assert_eq!(unsafe { libc::kill(child.id() as i32, signal) }, 0);
            sent = true;
        }
        events.push(event);
    }
    if !sent {
        check.fail(format_args!(
            "job {job} never started, so no signal was sent"
        ));
    }
    let code = child.wait().unwrap().code();
    Ran { code, events }
}

/// A result's key in `statuses`: `name`, or `name[index/count]`.
fn result_key(result: &Value) -> String {
    let name = result["name"].as_str().unwrap_or_default();
    match result.get("partition") {
        Some(p) if !p.is_null() => format!("{name}[{}/{}]", p["index"], p["count"]),
        _ => name.to_owned(),
    }
}

fn statuses(document: &Value) -> Value {
    let mut map = serde_json::Map::new();
    for result in document["results"].as_array().into_iter().flatten() {
        map.insert(result_key(result), result["status"].clone());
    }
    Value::Object(map)
}

/// Compare a `record` or `child_record` expectation with a summary or
/// history document: both carry `outcome`, `execution`, `requirements`
/// (absent when there is none) and `results`.
fn compare_record(check: &mut Check, what: &str, expected: &Value, document: &Value) {
    check.eq(
        &format!("{what} outcome"),
        &expected["outcome"],
        &document["outcome"],
    );
    check.eq(
        &format!("{what} execution.scope"),
        &expected["scope"],
        &document["execution"]["scope"],
    );
    if let Some(requirements) = expected.get("requirements") {
        let actual = document.get("requirements").cloned().unwrap_or(Value::Null);
        check.eq(&format!("{what} requirements"), requirements, &actual);
    }
    if let Some(expected) = expected.get("statuses") {
        check.eq(&format!("{what} statuses"), expected, &statuses(document));
    }
}

/// The history file a summary names, which must say what the summary says.
fn history_of(check: &mut Check, what: &str, summary: &Value) -> Option<Value> {
    let Some(path) = summary["history_file"].as_str() else {
        check.fail(format_args!("{what} summary has no history_file"));
        return None;
    };
    let history = read_json(Path::new(path));
    for key in ["outcome", "execution", "requirements"] {
        check.eq(
            &format!("{what} history {key} (against its summary)"),
            summary.get(key).unwrap_or(&Value::Null),
            history.get(key).unwrap_or(&Value::Null),
        );
    }
    Some(history)
}

/// The `[reporting]` block a delivery case needs, as `(project, spool dir)`;
/// `None` when the case's config has none that uploads run records.
fn reporting(config: &str) -> Option<(String, PathBuf)> {
    let config: toml::Value = toml::from_str(config).ok()?;
    let reporting = config.get("reporting")?;
    if reporting.get("history")?.as_bool() != Some(true) {
        return None;
    }
    let project = reporting.get("project")?.as_str()?.to_owned();
    let spool = reporting
        .get("spool_dir")
        .and_then(toml::Value::as_str)
        .unwrap_or(".goodflows/reports");
    Some((project, PathBuf::from(spool)))
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {}", stderr(&output));
    stdout(&output)
}

/// What a case's run checks besides its summary, set up before it runs.
#[derive(Default)]
struct Delivery {
    /// The old server, which answers every run record with 422.
    old_server: Option<Mock>,
    reporting: Option<(String, PathBuf)>,
}

const CASE_KEYS: &[&str] = &[
    "config", "files", "env", "argv", "signal", "expect", "sequence", "server",
];
const EXPECT_KEYS: &[&str] = &[
    "exit",
    "record",
    "delivery",
    "child_record",
    "config_layers",
    "exit_on_sigterm",
    "git",
    "jobs_started",
    "spool",
    "replay_after_upgrade",
];
const RECORD_KEYS: &[&str] = &["outcome", "scope", "requirements", "statuses"];

/// Drive one case's `cli` block; returns its mismatches.
fn drive(id: &str, cli: &Value) -> Vec<String> {
    let mut check = Check {
        label: id.to_owned(),
        errors: Vec::new(),
    };
    check.known("cli", cli, CASE_KEYS);
    let config = cli["config"].as_str().unwrap();
    let steps: Vec<&Value> = match cli.get("sequence") {
        Some(sequence) => sequence.as_array().unwrap().iter().collect(),
        None => vec![cli],
    };
    let sigterm = cli["expect"].get("exit_on_sigterm");
    // A signalled case runs again from scratch with SIGTERM.
    let signals: Vec<(i32, Option<&Value>)> = match &cli.get("signal") {
        None => vec![(0, None)],
        Some(signal) => {
            check.known("cli.signal", signal, &["name", "after"]);
            let first = match signal["name"].as_str() {
                Some("SIGINT") => libc::SIGINT,
                Some("SIGTERM") => libc::SIGTERM,
                other => {
                    check.fail(format_args!("unknown signal {other:?}"));
                    return check.errors;
                }
            };
            let mut signals = vec![(first, None)];
            if let Some(code) = sigterm {
                signals.push((libc::SIGTERM, Some(code)));
            }
            signals
        }
    };
    for (signal, exit_override) in signals {
        let p = Project::new(config);
        for (name, text) in cli["files"].as_object().into_iter().flatten() {
            let path = p.dir.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text.as_str().unwrap()).unwrap();
        }
        let mut delivery = Delivery::default();
        if cli.get("server").is_some() || cli["expect"].get("spool").is_some() {
            delivery.reporting = reporting(config);
            if delivery.reporting.is_none() {
                check.fail(
                    "cli.config has no [reporting] block with history = true and a project, \
                     so no run record can be uploaded or spooled; the driver does not invent one \
                     (route to the corpus owner)",
                );
            }
        }
        if cli.get("server").is_some() {
            delivery.old_server = Some(Mock::start(|request, _| {
                if request.path.ends_with("/workflow-runs") {
                    Reply::Status(
                        422,
                        vec![],
                        r#"{"errors":{"detail":"Unprocessable Entity"}}"#.into(),
                    )
                } else {
                    Reply::Status(404, vec![], r#"{"errors":{"detail":"Not Found"}}"#.into())
                }
            }));
        }
        for (index, step) in steps.iter().enumerate() {
            check.label = match (steps.len(), exit_override) {
                (1, None) => id.to_owned(),
                (1, Some(_)) => format!("{id} (SIGTERM)"),
                _ => format!("{id} step {}", index + 1),
            };
            let mut expect = step["expect"].clone();
            check.known("expect", &expect, EXPECT_KEYS);
            if let Some(code) = exit_override {
                expect["exit"] = code.clone();
            }
            if let Some(before) = step.get("before").and_then(Value::as_str) {
                let status = Command::new("sh")
                    .args(["-c", before])
                    .current_dir(&p.dir)
                    .status()
                    .unwrap();
                assert!(status.success(), "{id}: before {before:?}");
            }
            run_step(&mut check, &p, cli, step, &expect, signal, &delivery);
        }
    }
    check.errors
}

fn run_step(
    check: &mut Check,
    p: &Project,
    cli: &Value,
    step: &Value,
    expect: &Value,
    signal: i32,
    delivery: &Delivery,
) {
    if let Some(git_state) = expect.get("git") {
        if git_state != "base committed, goodflows.repo.toml untracked" {
            check.fail(format_args!(
                "git state {git_state} is not understood by this driver"
            ));
            return;
        }
        git(&p.dir, &["init", "-q", "-b", "main"]);
        git(&p.dir, &["add", "goodflows.toml"]);
        git(&p.dir, &["commit", "-q", "-m", "base"]);
        let untracked = git(&p.dir, &["ls-files", "--others", "--exclude-standard"]);
        check.eq(
            "untracked files before the run",
            &json!(["goodflows.repo.toml"]),
            &json!(untracked.lines().collect::<Vec<_>>()),
        );
    }
    let history = p.dir.join("history-out");
    let before = files_under(&history).len();
    // Job events are needed to time a signal and to count started jobs.
    let full = signal != 0 || expect.get("jobs_started").is_some();
    let mut command = p.command();
    for (name, value) in cli["env"].as_object().into_iter().flatten() {
        let value = value.as_str().unwrap();
        // `<mock of ...>` stands for the case's server, which this driver runs.
        if value.starts_with("<mock of ") {
            match &delivery.old_server {
                Some(server) => command.env(name, &server.url),
                None => {
                    check.fail(format_args!(
                        "env {name} names a mock, but the case has no server"
                    ));
                    return;
                }
            };
        } else {
            command.env(name, value);
        }
    }
    let argv: Vec<&str> = step["argv"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a.as_str().unwrap())
        .collect();
    command
        .args(&argv)
        .arg(if full { "--json" } else { "--json=summary" })
        .arg("--history")
        .arg("--history-dir")
        .arg(&history);
    let ran = if signal != 0 {
        let after = cli["signal"]["after"].as_str().unwrap_or_default();
        let Some(job) = after.strip_suffix(" started") else {
            check.fail(format_args!(
                "signal after {after:?} is not understood by this driver"
            ));
            return;
        };
        run_signalled(check, command, job, signal)
    } else {
        let output = command.output().unwrap();
        let events = parse_events(check, &stdout(&output));
        Ran {
            code: output.status.code(),
            events,
        }
    };
    check.eq("exit", &expect["exit"], &json!(ran.code));
    if let Some(count) = expect.get("jobs_started") {
        let started = ran
            .events
            .iter()
            .filter(|e| e["type"] == "job_started")
            .count();
        check.eq("jobs started", count, &json!(started));
    }
    let record = expect.get("record").unwrap_or(&Value::Null);
    if record.is_null() {
        if expect.get("record").is_some() {
            if ran.summaries().count() != 0 {
                check.fail("expected no completed record, but a summary was printed");
            }
            if files_under(&history).len() != before {
                check.fail("expected no completed record, but a history file was written");
            }
        }
        if expect.get("delivery").is_none() {
            return;
        }
    }
    let Some(root) = ran.root() else {
        check.fail(format_args!(
            "no root summary; events: {}",
            json!(ran.events)
        ));
        return;
    };
    check.known("record", record, RECORD_KEYS);
    if !record.is_null() {
        compare_record(check, "summary", record, root);
    }
    // Contract invariants every root summary keeps.
    check.eq(
        "summary success (outcome == passed)",
        &json!(root["outcome"] == "passed"),
        &root["success"],
    );
    check.eq("summary exit_code", &json!(ran.code), &root["exit_code"]);
    check.eq(
        "summary execution.root_run_id",
        &root["run_id"],
        &root["execution"]["root_run_id"],
    );
    if let Some(history) = history_of(check, "root", root) {
        if !record.is_null() {
            compare_record(check, "root history", record, &history);
        }
    }
    if let Some(expected) = expect.get("delivery") {
        check.eq(
            "delivery",
            expected,
            root.get("delivery").unwrap_or(&Value::Null),
        );
    }
    if let Some(expected) = expect.get("config_layers") {
        check.eq(
            "execution.config_layers",
            expected,
            &root["execution"]["config_layers"],
        );
    }
    if let Some(expected) = expect.get("child_record") {
        check.known(
            "child_record",
            expected,
            &[RECORD_KEYS, &["workflow"][..]].concat(),
        );
        let child = ran.summaries().find(|s| {
            s["workflow"] == expected["workflow"] && s["parent_run_id"] == root["run_id"]
        });
        match child {
            None => check.fail(format_args!(
                "no summary of child workflow {}",
                expected["workflow"]
            )),
            Some(child) => {
                compare_record(check, "child summary", expected, child);
                check.eq(
                    "child execution.root_run_id",
                    &root["run_id"],
                    &child["execution"]["root_run_id"],
                );
                if let Some(history) = history_of(check, "child", child) {
                    compare_record(check, "child history", expected, &history);
                }
            }
        }
    }
    check_spool(check, p, expect, root, delivery);
}

/// `spool` and `replay_after_upgrade`: the run record stays in the spool,
/// and an upgraded server accepts it from `goodflows reports upload`.
fn check_spool(check: &mut Check, p: &Project, expect: &Value, root: &Value, delivery: &Delivery) {
    let Some(spool) = expect.get("spool") else {
        return;
    };
    let Some((project, spool_dir)) = &delivery.reporting else {
        check.fail("spool expectations not checked: the case's config does not report");
        return;
    };
    let run_dir = p.dir.join(spool_dir).join(root["run_id"].as_str().unwrap());
    let Ok(spooled) = std::fs::read(run_dir.join("run-record.json")) else {
        check.fail(format_args!(
            "spool {spool}: no run-record.json in {}",
            run_dir.display()
        ));
        return;
    };
    let runs_path = format!("/api/v1/projects/{project}/workflow-runs");
    match spool.as_str() {
        Some("retained") => {}
        Some("retained byte-for-byte") => {
            let Some(server) = &delivery.old_server else {
                check.fail("byte-for-byte spool needs a server case");
                return;
            };
            let sent: Vec<_> = server
                .requests()
                .into_iter()
                .filter(|r| r.path == runs_path)
                .collect();
            match sent.last() {
                None => check.fail("the old server received no run record"),
                Some(request) if request.body != spooled => {
                    check.fail("the spooled run record differs from the bytes sent")
                }
                Some(_) => {}
            }
        }
        other => check.fail(format_args!(
            "spool {other:?} is not understood by this driver"
        )),
    }
    let Some(replay) = expect.get("replay_after_upgrade") else {
        return;
    };
    check.known("replay_after_upgrade", replay, &["http_status"]);
    let rows = Mutex::new(Default::default());
    let next = Mutex::new(0);
    let codes = Arc::new(Mutex::new(Vec::new()));
    let replies = codes.clone();
    let upgraded = Mock::start(move |request, _| {
        let reply = common::mock::store_reply(&rows, &next, request);
        if let Reply::Status(code, ..) = &reply {
            replies
                .lock()
                .unwrap()
                .push((request.path.clone(), request.body.clone(), *code));
        }
        reply
    });
    let output = p
        .command()
        .args(["reports", "upload"])
        .arg(&run_dir)
        .arg("--json")
        .env("GOODFLOWS_URL", &upgraded.url)
        .env("GOODFLOWS_API_KEY", "test-key")
        .output()
        .unwrap();
    let codes = codes.lock().unwrap();
    let replayed: Vec<_> = codes
        .iter()
        .filter(|(path, ..)| *path == runs_path)
        .collect();
    match replayed.last() {
        None => check.fail(format_args!(
            "reports upload sent no run record (exit {:?}): {}",
            output.status.code(),
            stdout(&output)
        )),
        Some((_, body, code)) => {
            if *body != spooled {
                check.fail("the replayed run record differs from the spooled bytes");
            }
            check.eq("replay http_status", &replay["http_status"], &json!(code));
        }
    }
}

#[test]
fn every_cli_case_in_the_corpus_holds() {
    let mut errors = Vec::new();
    let mut driven = 0;
    for (id, case) in cases() {
        if case["cli"].is_null() {
            continue;
        }
        driven += 1;
        errors.extend(drive(&id, &case["cli"]));
    }
    assert!(driven > 0, "the corpus has no CLI cases");
    assert!(
        errors.is_empty(),
        "{} mismatches across {driven} CLI cases:\n{}",
        errors.len(),
        errors.join("\n")
    );
}

// ---- Invocations the corpus does not cover ----

const FLOOR: &str = r#"[workflows.backend]
require_passed = ["lint", "test"]

[[workflows.backend.jobs]]
name = "lint"
command = "touch ran-lint"

[[workflows.backend.jobs]]
name = "test"
command = "touch ran-test"
"#;

const NO_FLOOR: &str = r#"[[workflows.backend.jobs]]
name = "lint"
command = "touch ran-lint"

[[workflows.backend.jobs]]
name = "test"
command = "touch ran-test"
"#;

/// Run `args` in a fresh project of `config` with summary JSON.
fn run_json(config: &str, args: &[&str]) -> (Project, std::process::Output) {
    let p = Project::new(config);
    let output = p.run(&[args, &["--json=summary"]].concat());
    (p, output)
}

fn root_summary(output: &std::process::Output) -> Value {
    events(output)
        .into_iter()
        .rfind(|e| e["type"] == "summary" && e.get("parent_run_id").is_none())
        .unwrap_or_else(|| panic!("no root summary: {}", stdout(output)))
}

#[test]
fn malformed_or_contradictory_enforcement_flags_exit_2_before_any_job_runs() {
    for (config, args) in [
        (NO_FLOOR, &["run", "backend", "--require-passed", ""][..]),
        (NO_FLOOR, &["run", "backend", "--require-passed", ","]),
        (NO_FLOOR, &["run", "backend", "--require-passed", "lint,"]),
        (NO_FLOOR, &["run", "backend", "--require-passed"]),
        (
            FLOOR,
            &["run", "backend", "--require-complete", "--jobs", "lint"],
        ),
        (
            FLOOR,
            &[
                "run",
                "backend",
                "--require-complete",
                "--no-require-passed",
            ],
        ),
        (NO_FLOOR, &["run", "backend", "--require-complete"]),
        // Nothing configures reporting.
        (FLOOR, &["run", "backend", "--require-reporting"]),
        (
            FLOOR,
            &[
                "run",
                "backend",
                "--no-require-passed",
                "--require-passed",
                "lint",
            ],
        ),
    ] {
        let (p, output) = run_json(config, args);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{args:?}: {}",
            stderr(&output)
        );
        assert!(
            !stdout(&output)
                .lines()
                .any(|l| l.contains(r#""type":"summary""#)),
            "{args:?} completed a run: {}",
            stdout(&output)
        );
        for job in ["lint", "test"] {
            assert!(
                !p.dir.join(format!("ran-{job}")).exists(),
                "{args:?} ran {job}"
            );
        }
    }
}

#[test]
fn the_trusted_invocation_passes_a_full_enforced_run() {
    // The control for the exits above: the same flags on a full run pass.
    let (p, output) = run_json(
        NO_FLOOR,
        &[
            "run",
            "backend",
            "--reject-overrides",
            "--require-complete",
            "--require-passed",
            "lint",
        ],
    );
    success(&output);
    let summary = root_summary(&output);
    assert_eq!(summary["execution"]["scope"], "full");
    assert_eq!(summary["execution"]["config_mode"], "reject_overrides");
    assert_eq!(
        summary["requirements"],
        json!({"enforced":true,"complete":true,"met":true,
            "sources":{"config":[],"cli":["lint"]},"required":["lint"],
            "passed":["lint"],"out_of_scope":[],"unmet":[]})
    );
    assert!(p.dir.join("ran-test").exists());
}

#[test]
fn a_selection_of_every_job_is_still_selected_and_incomplete() {
    let (_p, output) = run_json(FLOOR, &["run", "backend", "--jobs", "lint,test"]);
    success(&output);
    let summary = root_summary(&output);
    assert_eq!(summary["execution"]["scope"], "selected");
    assert_eq!(summary["requirements"]["complete"], false);
    assert_eq!(summary["requirements"]["met"], true);
    assert_eq!(summary["requirements"]["out_of_scope"], json!([]));
    assert_eq!(summary["requirements"]["passed"], json!(["lint", "test"]));
}

#[test]
fn config_and_cli_requirements_merge_without_repeats() {
    let config = format!("{FLOOR}\n[[workflows.backend.jobs]]\nname = 'docs'\ncommand = 'true'\n");
    let (_p, output) = run_json(
        &config,
        &[
            "run",
            "backend",
            "--jobs=docs,test",
            "--require-passed",
            "docs,test",
            "--require-passed=docs",
        ],
    );
    success(&output);
    assert_eq!(
        root_summary(&output)["requirements"],
        json!({"enforced":true,"complete":false,"met":true,
            "sources":{"config":["lint","test"],"cli":["docs","test"]},
            "required":["lint","test","docs"],"passed":["test","docs"],
            "out_of_scope":[{"job":"lint","reason":"not_selected"}],"unmet":[]})
    );
}

#[test]
fn no_require_passed_lifts_the_floor_of_a_called_workflow() {
    let config = "[[jobs]]\nname = 'checks'\nworkflow = 'ci'\n\
        [workflows.ci]\nrequire_passed = ['test']\n\
        [[workflows.ci.jobs]]\nname = 'test'\ncondition = 'false'\ncommand = 'true'\n";
    let (_p, output) = run_json(config, &["run"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(root_summary(&output)["results"][0]["status"], "failed");
    let (_p, output) = run_json(config, &["run", "--no-require-passed"]);
    success(&output);
    let summary = root_summary(&output);
    assert_eq!(summary["results"][0]["status"], "passed");
    assert_eq!(summary["execution"]["scope"], "diagnostic");
}

#[test]
fn a_retry_of_every_job_is_still_a_partial_retry() {
    let config = r#"[workflows.backend]
require_passed = ["lint", "test"]

[[workflows.backend.jobs]]
name = "lint"
command = "test -f fixed"

[[workflows.backend.jobs]]
name = "test"
command = "test -f fixed"
"#;
    let p = Project::new(config);
    let first = p.run(&["run", "backend", "--no-fail-fast", "--json=summary"]);
    assert_eq!(first.status.code(), Some(1), "{}", stderr(&first));
    std::fs::write(p.dir.join("fixed"), "").unwrap();
    let retry = p.run(&["run", "backend", "--failed", "--json=summary"]);
    success(&retry);
    let summary = root_summary(&retry);
    assert_eq!(summary["results"].as_array().unwrap().len(), 2);
    assert_eq!(summary["execution"]["scope"], "retry");
    assert_eq!(summary["requirements"]["complete"], false);
    assert_eq!(summary["requirements"]["met"], true);
}
