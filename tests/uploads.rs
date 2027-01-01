//! What `cr validate` refuses in scenario sets, claims, run notes and change
//! summaries, and what `cr scenarios` and `cr runs upload` send: exactly the
//! checked bytes, to the reserved place only, or nothing.

mod common;
use common::mock::{Mock, Reply};
use common::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use std::process::Output;
use std::sync::{Arc, Mutex};

const CONFIG: &str = "[reporting]\nproject = 'demo'\n\n[[jobs]]\nname = 'test'\ncommand = 'true'\n";
const API: &str = "/api/v1/projects/demo";
const SETS: &str = "/api/v1/projects/demo/change-requests/7/scenario-sets";

/// The two scenario sections of [`set`]: a `####` heading whose code fence
/// holds another scenario's heading, and one that ends the file without a
/// newline.
const ONE: &str = "#### 1. Login\r\n```text\r\n### 2. Ignore\r\n```\r\n";
const TWO: &str = "### 2. Logout\r\nCheck café";

const INTENT: &str = "source: intent\nchange: add-login\nspecs: uncommitted";
const DIFF: &str = "source: diff\nbranch: feat/login\nbase: main\nrevision: a1b2c3d";

/// A valid set with CRLF line endings, whose origin is [`INTENT`] or [`DIFF`].
fn set(origin: &str) -> String {
    let head = format!(
        "---\nformat: qa-scenarios/2\n{origin}\nreview: null\nscenarios:\n  \
         - id: 1\n    name: Login\n    priority: must\n  \
         - {{id: \"2\", name: Logout, priority: should}}\nregressions: []\n---\n\
         # QA\n## Scenarios\n### Group\n"
    );
    head.replace('\n', "\r\n") + ONE + TWO
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn run(p: &Project, mock: &Mock, args: &[&str]) -> Output {
    p.command()
        .env("GOODFLOWS_URL", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .env("TMPDIR", p.dir.join("tmp"))
        .args(["cr"])
        .args(args)
        .args(["-n", "7", "--json"])
        .output()
        .unwrap()
}

fn event(output: &Output) -> Value {
    serde_json::from_str(stdout(output).trim()).unwrap()
}

fn data(status: u16, data: Value) -> Reply {
    Reply::Status(status, vec![], json!({ "data": data }).to_string())
}

/// `cr validate` of one file: its errors, which it must have exactly when it
/// exits 1.
fn errors(p: &Project, path: &str) -> Vec<String> {
    let output = p.run(&["cr", "validate", path, "--json"]);
    let file = event(&output)["files"][0].clone();
    let errors: Vec<String> = serde_json::from_value(file["errors"].clone()).unwrap();
    assert_eq!(file["ok"], errors.is_empty(), "{file}");
    assert_eq!(output.status.code(), Some(i32::from(!errors.is_empty())));
    errors
}

#[test]
fn cr_validate_names_each_problem_of_every_format() {
    let p = Project::new("");
    std::fs::create_dir(p.dir.join("broken")).unwrap();
    std::fs::write(p.dir.join("broken/scenarios.md"), set(INTENT)).unwrap();
    let repeated = set(INTENT).replace(TWO, &ONE.repeat(2));
    let unheaded = set(INTENT).replace("## Scenarios", "## Other");
    for (path, text, problems) in [
        (
            "cr.md",
            "---\nformat: change-claims/1\ncr: -1\nquestions: [{id: 1}, {id: \" \"}]\ndecisions: [{}]\n---\n",
            &[
                "format must be change-claims/2",
                "cr must be a change request number",
                "head must be",
                "questions[0].id must be a quoted string",
                "questions[1].id must be a quoted string",
                "decisions[0].id must be a quoted string",
            ][..],
        ),
        (
            "qa-scenarios.md",
            "---\nsource: other\nscenarios: [{id: 0}, {id: 1}, {id: \"1\"}, {}]\n---\n",
            &[
                "format must be qa-scenarios/2",
                "source must be intent or diff",
                "scenarios[0]: every scenario needs an id",
                "scenario id 1 appears twice",
                "scenarios[3]: every scenario needs an id",
            ],
        ),
        (
            "repeated.md",
            &repeated,
            &[
                "scenario 1 has more than one heading",
                "scenario 2 has no \"### 2. <name>\" heading",
            ],
        ),
        (
            "unheaded.md",
            &unheaded,
            &["the body has no \"## Scenarios\" heading"],
        ),
        (
            "summary.md",
            "---\nformat: goodflows-change-summary/1\nid: Bad\nproject: Bad\nversion: 0\n\
             archived_at: yesterday\ncapabilities: [Bad]\nextra: true\n---\n",
            &[
                "unknown field extra",
                "title is required",
                "id must be",
                "project must be",
                "version must be",
                "archived_at must be",
                "capabilities must list",
                "the body is empty",
            ],
        ),
        (
            "broken/run.md",
            "---\nformat: verify-run-notes/1\ncommit: short\ndirty: wrong\n\
             results: [{id: 1, result: wrong}, {id: 1}, {id: 3, result: passed}, {}]\n\
             started_at: yesterday\nchanged_files: [/absolute]\n\
             features: [false, {id: login, entry_point: 4, result: wrong}]\ndrift: [true]\n---\n",
            &[
                "commit must be the full commit SHA",
                "dirty must be true or false",
                "scenario 1: result must be passed, failed or not_run",
                "scenario 1 has more than one result",
                "results[3] needs a scenario id",
                "(missing: 2; not in the set: 3)",
                "started_at must be an RFC 3339 time",
                "needs finished_at",
                "changed_files[0] must be a relative path",
                "features[0] must be a mapping",
                "features[1] (login): entry_point must be a string",
                "features[1] (login): result must be",
                "drift[0] must be a string",
            ],
        ),
    ] {
        std::fs::write(p.dir.join(path), text).unwrap();
        let found = errors(&p, path);
        assert_eq!(found.len(), problems.len(), "{path}: {found:#?}");
        for (error, problem) in found.iter().zip(problems) {
            assert!(error.contains(problem), "{path}: {error}");
        }
    }
    // A run folder is checked like its notes.
    assert_eq!(errors(&p, "broken"), errors(&p, "broken/run.md"));
}

#[test]
fn front_matter_is_plain_yaml_and_errors_never_quote_it() {
    let p = Project::new("");
    let check = |line: &str| {
        let text = set(INTENT).replace("regressions: []", line);
        std::fs::write(p.dir.join("qa-scenarios.md"), text).unwrap();
        errors(&p, "qa-scenarios.md")
    };
    for (line, problem) in [
        ("meta: &a [one, two]\ncopy: *a", "anchors and aliases"),
        ("meta: 1.5", "only integer numbers"),
        ("meta: !custom value", "tags are not supported"),
        // Different YAML keys, one JSON key.
        ("meta: {1: a, \"1\": b}", "duplicate key"),
        ("meta: bad: mapping", "not valid YAML"),
        ("links: [unfinished", "not valid YAML"),
        ("links: *missing", "anchors and aliases"),
        ("links: {x: 1, x: 2}", "not valid YAML"),
        (
            "links: {threads: [{\"sig=private\": 1, \"sig=private\": 2}]}",
            "not valid YAML",
        ),
    ] {
        let found = check(line);
        assert_eq!(found.len(), 1, "{line}: {found:?}");
        assert!(found[0].contains(problem), "{line}: {found:?}");
        assert!(!found[0].contains("sig=private"), "{found:?}");
        let text = p.run(&["cr", "validate", "qa-scenarios.md"]);
        let shown = stdout(&text) + &stderr(&text);
        assert!(!shown.contains("sig=private"), "{shown}");
    }
    // The same characters as text are not YAML syntax.
    let found = check("note: |\n  *text & more\nextra: \"&quoted\"");
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn scenario_commands_use_exact_sections_and_the_servers_versions() {
    let p = Project::new(CONFIG);
    let text = set(INTENT);
    std::fs::write(p.dir.join("qa.md"), &text).unwrap();
    let digest = sha256(text.as_bytes());
    let current = "c".repeat(64);
    let (stored, served) = (digest.clone(), current.clone());
    let mock = Mock::start(move |request, _| {
        let path = request.path.strip_prefix(API).unwrap();
        match (request.method.as_str(), path.split('?').next().unwrap()) {
            ("GET", "/change-requests/7") => {
                data(200, json!({"number": 7, "change_id": "add-login"}))
            }
            ("POST", "/change-requests/7/scenario-sets") => {
                data(201, json!({"version": 4, "digest": stored}))
            }
            ("GET", "/change-requests/7/scenario-sets") => data(
                200,
                json!({"intent": {"current": {"version": 4, "digest": served}}}),
            ),
            ("POST", _) => data(201, json!({"decision": "approve"})),
            ("GET", "/change-requests/7/verdict") => data(
                200,
                json!({"scenarios": {"diff": {"baseline_version": 2, "version": 4}}}),
            ),
            _ => data(200, json!({"from": 2, "to": 3, "changes": []})),
        }
    });
    let output = run(&p, &mock, &["scenarios", "upload", "qa.md"]);
    success(&output);
    assert_eq!(event(&output)["digest"], digest);
    let sent = mock.requests().pop().unwrap().json();
    assert_eq!(sent["content"], text);
    assert_eq!(
        sent["sections"],
        json!([{"id": "1", "sha256": sha256(ONE.as_bytes())},
            {"id": "2", "sha256": sha256(TWO.as_bytes())}])
    );

    // Without a file, approval is of the set the server holds now.
    success(&run(&p, &mock, &["scenarios", "approve"]));
    let approval = mock.requests().pop().unwrap();
    assert_eq!(approval.path, format!("{SETS}/intent/approvals"));
    assert_eq!(approval.json(), json!({"digest": current}));

    let args = ["scenarios", "diff", "--source", "diff", "--to", "3"];
    let output = run(&p, &mock, &args);
    success(&output);
    assert_eq!(event(&output)["from_baseline"], true);
    assert_eq!(
        mock.requests().pop().unwrap().path,
        format!("{SETS}/diff/compare?from=2&to=3")
    );
}

#[test]
fn a_set_that_is_not_valid_and_committed_is_never_sent() {
    let p = Project::new(CONFIG);
    let upload = |mock: &Mock, text: &str| {
        std::fs::write(p.dir.join("qa.md"), text).unwrap();
        let output = run(&p, mock, &["scenarios", "upload", "qa.md"]);
        (output.status.success(), stdout(&output))
    };
    let text = set(DIFF);
    let mock = Mock::start(|request, _| {
        let content = request.json()["content"].as_str().unwrap().to_owned();
        data(
            201,
            json!({"version": 1, "digest": sha256(content.as_bytes())}),
        )
    });
    assert!(upload(&mock, &text).0);
    assert_eq!(mock.connections(), 1);

    // The same set of uncommitted changes is well formed, but not sent.
    let dirty = text.replace("a1b2c3d", "a1b2c3d+dirty");
    let (sent, shown) = upload(&mock, &dirty);
    assert!(!sent && shown.contains("commit the changes"), "{shown}");
    assert_eq!(errors(&p, "qa.md"), [""; 0]);
    for invalid in [
        text.replace(TWO, ""),
        text.clone() + "\n" + TWO,
        text.replace("id: \"2\"", "id: \"1\""),
        text.replace("id: 1", "id: &alias 1"),
        text.replace("source: diff", "source: diff\nsource: intent"),
        text.replace("source: diff", "source: other"),
    ] {
        assert_ne!(invalid, text);
        assert!(!upload(&mock, &invalid).0, "{invalid}");
    }
    assert_eq!(mock.connections(), 1);

    // A server that stored something else did not store this set.
    let other = Mock::start(|_, _| data(201, json!({"version": 1, "digest": "a".repeat(64)})));
    let (stored, shown) = upload(&other, &text);
    assert!(
        !stored && shown.contains("stored scenario digest differs"),
        "{shown}"
    );
}

const RUN: &str = ".verify/web/20261119T143000Z-a1b2c3d";
const IMAGE: &[u8] = b"\x89PNG\0\xff\r\n";

/// A project with a finished verify run whose first scenario has a
/// screenshot, and the screenshot's path.
fn verify_run() -> (Project, PathBuf) {
    let p = Project::new(CONFIG);
    let shot = p.dir.join(RUN).join("shots/01.png");
    std::fs::create_dir_all(shot.parent().unwrap()).unwrap();
    std::fs::create_dir(p.dir.join("tmp")).unwrap();
    std::fs::write(&shot, IMAGE).unwrap();
    std::fs::write(p.dir.join(RUN).join("scenarios.md"), set(INTENT)).unwrap();
    let notes = format!(
        "---\nformat: verify-run-notes/1\nset: {{path: qa.md, sha256: \"{}\"}}\n\
         commit: \"{}\"\nbranch: feat/login\ndirty: false\n\
         started_at: 2026-11-19T14:30:00Z\nfinished_at: 2026-11-19T14:35:00Z\nresults:\n  \
         - {{id: 1, result: passed, evidence: [{RUN}/shots/01.png]}}\n  \
         - {{id: 2, result: not_run, reason: No seed data}}\n---\n# Run\n",
        sha256(set(INTENT).as_bytes()),
        "ab".repeat(20)
    );
    std::fs::write(p.dir.join(RUN).join("run.md"), notes).unwrap();
    (p, shot)
}

/// The staging directories `cr runs upload` has in the project's `TMPDIR`.
fn staged(tmp: &std::path::Path) -> Vec<String> {
    let entries = std::fs::read_dir(tmp).unwrap();
    entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with("goodflows-upload-"))
        .collect()
}

/// Uploads the run to a server that answers the reservation with `reserve`,
/// the signed PUT with `put` and each commit with `commit`. Whatever
/// happens, the signed URL and the key are not shown and no copy of the
/// evidence stays behind. Returns the output and `METHOD path` of each
/// request.
fn upload_run(
    p: &Project,
    reserve: impl Fn(&Value) + Send + Sync + 'static,
    status: &'static str,
    put: u16,
    commit: u16,
) -> (Output, Vec<String>) {
    let url = Arc::new(Mutex::new(String::new()));
    let (base, tmp) = (url.clone(), p.dir.join("tmp"));
    let mock = Mock::start(move |request, _| {
        if request.method == "PUT" {
            assert_eq!(staged(&tmp).len(), 1);
            let leak = vec![("Location".into(), "/leaked".into())];
            return Reply::Status(put, leak, String::new());
        }
        if request.path.ends_with("/verdict") {
            return data(200, json!({"state": "needs_review"}));
        }
        if request.path.ends_with("/commit") {
            let retry = vec![("Retry-After".into(), "0".into())];
            let body = json!({"data": {"status": "final"}}).to_string();
            return Reply::Status(commit, retry, body);
        }
        let document = request.json();
        reserve(&document);
        data(
            if status == "final" { 200 } else { 201 },
            json!({"run_id": document["run_id"], "status": status, "uploads": [{
                "artifact_id": document["artifacts"][0]["id"],
                "upload_url": format!("{}/object?sig=private", base.lock().unwrap()),
                "upload_headers": {"content-type": "image/png", "x-test": "signed"}}]}),
        )
    });
    *url.lock().unwrap() = mock.url.clone();
    let output = run(p, &mock, &["runs", "upload", RUN]);
    let shown = stdout(&output) + &stderr(&output);
    for private in ["sig=private", "/object", "sk_test"] {
        assert!(!shown.contains(private), "{shown}");
    }
    assert_eq!(staged(&p.dir.join("tmp")), [""; 0]);
    let requests = mock.requests();
    for request in requests.iter().filter(|r| r.method == "PUT") {
        assert_eq!(request.body, IMAGE);
        assert_eq!(request.headers["x-test"], "signed");
        assert!(!request.headers.contains_key("authorization"));
    }
    let lines = requests.iter().map(|r| format!("{} {}", r.method, r.path));
    (output, lines.collect())
}

#[test]
fn a_run_upload_sends_evidence_once_and_hides_where_it_went() {
    let (p, _) = verify_run();
    let reserve = format!("POST {API}/verify-runs");
    let verdict = format!("GET {API}/change-requests/7/verdict");
    let (output, sent) = upload_run(&p, |_| {}, "uploading", 204, 200);
    success(&output);
    let uploaded = event(&output);
    assert_eq!(uploaded["duplicate"], false);
    let id = uploaded["run_id"].as_str().unwrap();
    let commit = format!("POST {API}/verify-runs/{id}/commit");
    let put = "PUT /object?sig=private".to_owned();
    assert_eq!(
        sent,
        [
            reserve.clone(),
            put.clone(),
            commit.clone(),
            verdict.clone()
        ]
    );

    // A run the server already has is not sent or committed again.
    let (output, sent) = upload_run(&p, |_| {}, "final", 204, 200);
    success(&output);
    assert_eq!(event(&output)["duplicate"], true);
    assert_eq!(event(&output)["run_id"], id);
    assert_eq!(sent, [reserve.clone(), verdict]);

    // A refused commit is final; one the server cannot check yet is retried
    // five times.
    for (status, commits) in [(422, 1), (503, 6)] {
        let (output, sent) = upload_run(&p, |_| {}, "uploading", 204, status);
        assert_eq!(output.status.code(), Some(1), "{status}");
        assert_eq!(sent[..2], [reserve.clone(), put.clone()], "{status}");
        assert_eq!(sent[2..], vec![commit.clone(); commits], "{status}");
    }

    // A redirect could take the evidence anywhere, so it is not followed.
    let (output, sent) = upload_run(&p, |_| {}, "uploading", 307, 200);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(sent, [reserve, put]);
}

#[test]
fn evidence_that_changed_or_leaves_the_run_folder_is_not_sent() {
    let refused = |output: &Output, reason: &str| {
        let shown = stdout(output);
        assert!(
            !output.status.success() && shown.contains(reason),
            "{shown}"
        );
    };
    // Changed between the reservation, which fixed its digest, and the PUT.
    let (p, shot) = verify_run();
    let path = shot.clone();
    let change = move |_: &Value| std::fs::write(&path, "changed").unwrap();
    let (output, sent) = upload_run(&p, change, "uploading", 204, 200);
    refused(&output, "evidence changed during upload");
    assert_eq!(sent, [format!("POST {API}/verify-runs")]);

    // A link to a file outside the folder, even one with the right bytes.
    let (p, shot) = verify_run();
    std::fs::rename(&shot, p.dir.join("outside.png")).unwrap();
    std::os::unix::fs::symlink(p.dir.join("outside.png"), &shot).unwrap();
    let (output, sent) = upload_run(&p, |_| {}, "uploading", 204, 200);
    refused(&output, "shots/01.png must be a readable regular file");
    assert_eq!(sent, [""; 0]);

    // Notes that do not validate.
    let (p, _) = verify_run();
    let notes = p.dir.join(RUN).join("run.md");
    let text = std::fs::read_to_string(&notes).unwrap();
    std::fs::write(&notes, text.replace("dirty: false", "dirty: maybe")).unwrap();
    let (output, sent) = upload_run(&p, |_| {}, "uploading", 204, 200);
    refused(&output, "dirty must be true or false");
    assert_eq!(sent, [""; 0]);
}
