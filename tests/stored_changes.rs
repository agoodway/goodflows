mod common;
use common::mock::{Mock, Reply, Request};
use common::*;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;
use std::process::Output;
use std::sync::{Arc, Mutex};

const CONFIG: &str =
    "[reporting]\nproject = 'goodcases'\n\n[[jobs]]\nname = 'test'\ncommand = 'true'\n";
const PREFIX: &str = "/api/v1/projects/goodcases";

fn git(p: &Project, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(&p.dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {}", stderr(&output));
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// A checkout on branch `plan` with one commit.
fn checkout() -> Project {
    let p = Project::new(CONFIG);
    git(&p, &["init", "-q", "-b", "plan"]);
    std::fs::write(p.dir.join(".gitignore"), ".goodflows/\n").unwrap();
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "base"]);
    p
}

/// A valid `change.md` of `id` whose body ends with `note`, so two notes
/// make two different files. An `archived` one is a goodflows-change/1
/// file with `status: archived`, as archived directories stay.
fn change_md(id: &str, note: &str) -> String {
    if note == "archived" {
        return format!(
            "---\nformat: goodflows-change/1\nid: {id}\nstatus: archived\nsize: small\ndoor: two_way\ncapabilities: [auth]\ndepends_on: []\ngoals: [{{id: G1, text: Sign in}}]\nnon_goals: []\nanti_goals: []\ndecisions: []\nleft_to_builder: [The form]\n---\n\n## Why\n\nPeople sign in.\n"
        );
    }
    format!(
        "---\nformat: goodflows-change/2\nid: {id}\nsize: small\ndoor: two_way\ncapabilities: [auth]\ndepends_on: []\ngoals: [{{id: G1, text: Sign in}}]\nnon_goals: []\nanti_goals: []\ndecisions: []\nleft_to_builder: [The form]\n---\n\n## Why\n\nPeople sign in.\n\n{note}\n"
    )
}

const DELTA: &str =
    "## ADDED Requirements\n\n### Requirement: Sign in\nRefs: G1\nPeople SHALL sign in.\n";

fn qa(id: &str) -> String {
    format!(
        "---\nformat: qa-scenarios/2\nsource: intent\nchange: {id}\nspecs: uncommitted\nscenarios:\n  - id: 1\n    name: Sign in\n    priority: must\n    covers:\n      - {{capability: auth, requirement: Sign in, implied: true}}\n---\n\n# QA\n\n## Scenarios\n\n### 1. Sign in (Must)\n\nSign in.\n\n- Expect: signed in.\n"
    )
}

/// The files of a valid change, by path in its directory.
fn change_files(id: &str, note: &str) -> BTreeMap<String, String> {
    BTreeMap::from([
        ("change.md".to_owned(), change_md(id, note)),
        ("specs/auth/spec.md".to_owned(), DELTA.to_owned()),
        ("qa-scenarios.md".to_owned(), qa(id)),
    ])
}

fn write_files(dir: &Path, files: &BTreeMap<String, String>) {
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

fn write_change(p: &Project, id: &str) -> std::path::PathBuf {
    let dir = p.dir.join("goodflows/changes").join(id);
    write_files(&dir, &change_files(id, "proposed"));
    dir
}

/// Every file under `dir`, by relative path.
fn read_dir(dir: &Path) -> BTreeMap<String, String> {
    files_under(dir)
        .into_iter()
        .map(|path| {
            let relative = path
                .strip_prefix(dir)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            (relative, std::fs::read_to_string(&path).unwrap())
        })
        .collect()
}

fn run(p: &Project, mock: &Mock, args: &[&str]) -> Output {
    let output = p
        .command()
        .env("GOODFLOWS_URL", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .args(args)
        .output()
        .unwrap();
    for text in [stdout(&output), stderr(&output)] {
        assert!(!text.contains("sk_test"), "the key was printed: {text}");
    }
    output
}

fn event(output: &Output) -> Value {
    let text = stdout(output);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines.len(),
        1,
        "one JSON line: {text}\nstderr: {}",
        stderr(output)
    );
    serde_json::from_str(lines[0]).unwrap()
}

fn code(output: &Output) -> i32 {
    output.status.code().unwrap()
}

fn reply(status: u16, body: Value) -> Reply {
    Reply::Status(status, vec![], body.to_string())
}

fn posts(mock: &Mock) -> Vec<Request> {
    mock.requests()
        .into_iter()
        .filter(|r| r.method == "POST")
        .collect()
}

#[derive(Clone)]
struct Version {
    number: u64,
    /// Stored by an archive push.
    archived: bool,
    source: Value,
    /// Path to text, as pushed.
    files: Value,
    /// `[{path, size, content_type, sha256}]` by path, as the server lists them.
    artifacts: Value,
}

/// A change's own fields, apart from its versions.
#[derive(Clone)]
struct Meta {
    state: String,
    title: String,
    /// The type the change was created with, read until a version is pushed.
    kind: String,
    approved_version: Option<u64>,
    assignee: Value,
    priority: String,
    /// Tag names, as the change carries them.
    tags: Vec<String>,
}

impl Meta {
    fn new(title: &str) -> Self {
        Meta {
            state: "backlog".into(),
            title: title.into(),
            kind: "feature".into(),
            approved_version: None,
            assignee: Value::Null,
            priority: "none".into(),
            tags: Vec::new(),
        }
    }
}

/// The members of the account, by email.
const MEMBERS: [&str; 2] = ["t@example.com", "m@example.com"];

#[derive(Default)]
struct State {
    changes: BTreeMap<String, Vec<Version>>,
    meta: BTreeMap<String, Meta>,
    links: BTreeMap<String, Vec<u64>>,
    /// Ids whose list rows leave out `change_requests`, `assignee`,
    /// `valid` and `type`, as servers deployed before those fields were added do.
    unlinked_rows: std::collections::BTreeSet<String>,
    /// Ids the list leaves out, as when a change is pushed while the list
    /// is read, though a read of the change finds it.
    unlisted: BTreeSet<String>,
    /// Size and first declared content type of every digest the project
    /// stores or reserves.
    types: BTreeMap<String, (u64, String)>,
    /// The bytes in the object store, by SHA-256.
    objects: BTreeMap<String, Vec<u8>>,
    /// Pending pushes by id: the change id and the push body.
    pending: BTreeMap<String, (String, Value)>,
    next_push: u64,
    /// Where presigned URLs point; the API's own origin when unset.
    object_base: Option<String>,
    /// A server with stored changes but not artifacts: `artifacts` is an unknown field.
    no_artifacts: bool,
    /// Digests whose upload PUT answers 500.
    fail_put: BTreeSet<String>,
    /// Digests whose download answers other bytes of the same size.
    tamper: BTreeSet<String>,
    /// Downloads answer the stored bytes with one byte added (`true`) or
    /// the last byte cut (`false`).
    resize: Option<bool>,
    /// Answers to the next commits, before the real one.
    commit_replies: VecDeque<(u16, Value)>,
    /// The answer to every push, instead of the real one.
    push_reply: Option<(u16, Value)>,
    /// The `retry-after` header of `push_reply`, when it has one.
    push_retry_after: Option<String>,
    /// `expires_at` of pending pushes.
    expires_at: Option<String>,
    /// The download route answers 403, as for a pk_ key.
    forbid_downloads: bool,
    /// The object store answers downloads 403, as for an expired link.
    fail_download: bool,
    /// The body of the download route's redirect, empty when unset.
    redirect_body: Option<String>,
    /// The download route answers 200 with this body instead of a redirect.
    download_body: Option<String>,
    /// Every pending push answer carries an `expires_at` in the past, as a
    /// local clock ahead of the server's sees it.
    always_expired: bool,
    /// A resent pending push finds its digests stored, as when another
    /// push uploaded them meanwhile.
    uploaded_meanwhile: bool,
    /// Pending push answers given with `always_expired`; after 5 the push
    /// route answers 500, so a push that never stops asking fails.
    expired_answers: usize,
    /// Upload PUTs the object store is serving now, and the most at once.
    puts_in_flight: usize,
    most_puts_in_flight: usize,
    /// A file the next push request overwrites, to change an artifact
    /// after push declared it.
    rewrite: Option<(std::path::PathBuf, Vec<u8>)>,
    /// Requests whose path ends with this never get an answer.
    hang: Option<String>,
    /// Files another writer pushes as the next version of the change
    /// right after a read of the change answers, as a push landing
    /// between pull's reads does.
    push_after_read: Option<BTreeMap<String, String>>,
    /// The project's `default_branch`; `main` when unset.
    default_branch: Option<String>,
    /// The current specs snapshot: `{commit, files, archived}`.
    snapshot: Option<Value>,
    /// The project's tags as `(name, color)`, in creation order.
    tags: Vec<(String, String)>,
    /// Each change's recorded moves, oldest first.
    transitions: BTreeMap<String, Vec<Value>>,
    /// The board order of `sort=rank`; ids not in it follow in id order.
    rank: Vec<String>,
    /// `scenarios.approver` is `other_member` and refuses every approving move.
    approver_other: bool,
    /// Answers to the next moves, before the real one: status,
    /// `retry-after` and body.
    move_replies: VecDeque<(u16, Option<String>, Value)>,
    /// Answers to the next validations, before the real one.
    validate_replies: VecDeque<(u16, Option<String>, Value)>,
    /// Change ids whose every validation answers `503` with `retry-after: 0`.
    validate_busy: BTreeSet<String>,
    /// Change ids whose every validation answers the given status.
    validate_status: BTreeMap<String, u16>,
    /// How many archive pushes answer `503` with `retry-after: 0`, as an
    /// archive gate whose validation cannot finish does.
    archive_busy: usize,
    /// Every version's `pushed_at`, instead of the whole-second default.
    pushed_at: Option<String>,
    /// A server older than change types: `type` is an unknown field of a
    /// create, and no answer carries one.
    untyped: bool,
}

type Shared = Arc<Mutex<State>>;

const STATES: [&str; 7] = [
    "backlog",
    "ready_for_human",
    "ready_for_agent",
    "in_progress",
    "in_review",
    "done",
    "abandoned",
];

fn pushed_at(v: &Version) -> String {
    format!("2026-11-2{}T10:00:00Z", v.number % 10)
}

fn validation_result() -> Value {
    json!({"valid": true, "errors": [], "warnings": [], "errors_total": 0, "warnings_total": 0,
           "specs_commit": null, "validated_at": "2026-11-20T10:00:00Z"})
}

/// A version as goodflows_web's `StoredChangeJSON.data/2` renders it.
fn data(state: &State, id: &str, v: &Version) -> Value {
    let approved = state.meta[id].approved_version == Some(v.number);
    let mut out = json!({"change_id": id, "version": v.number, "archived": v.archived, "approved": approved,
           "size": "small", "door": "two_way", "capabilities": ["auth"], "depends_on": [],
           "pushed_at": state.pushed_at.clone().unwrap_or_else(|| pushed_at(v)),
           "source": v.source, "pushed_by": {"user_id": "u1"},
           "validation": validation_result()});
    if !state.untyped {
        out["type"] = json!(version_type(v));
    }
    out
}

/// The change's `state` and `approved_version`.
fn change_state(state: &State, id: &str) -> Value {
    let meta = &state.meta[id];
    json!({"state": meta.state, "approved_version": meta.approved_version})
}

fn merge_into(target: &mut Value, extra: Value) {
    for (k, v) in extra.as_object().unwrap() {
        target[k] = v.clone();
    }
}

/// The key `key` of the version's change.md front matter, null when it has none.
fn front_value(v: &Version, key: &str) -> Value {
    let text = v.files["change.md"].as_str().unwrap();
    let yaml = text.split("---\n").nth(1).unwrap_or_default();
    serde_yaml_ng::from_str::<Value>(yaml)
        .ok()
        .and_then(|fields| fields.get(key).cloned())
        .unwrap_or(Value::Null)
}

/// The version's `links` as goodflows_web stores them from change.md's
/// front matter, null when it has none.
fn version_links(v: &Version) -> Value {
    Some(front_value(v, "links"))
        .filter(Value::is_object)
        .unwrap_or(Value::Null)
}

/// The version's type as goodflows_web reads it: `feature` unless change.md
/// names another known one.
fn version_type(v: &Version) -> String {
    match front_value(v, "type").as_str() {
        Some(kind @ ("fix" | "chore")) => kind.to_owned(),
        _ => "feature".to_owned(),
    }
}

/// The version's files as the server sends them: `[{path, text}]` by path.
fn file_list(v: &Version) -> Value {
    json!(v
        .files
        .as_object()
        .unwrap()
        .iter()
        .map(|(path, text)| json!({"path": path, "text": text}))
        .collect::<Vec<_>>())
}

fn links(state: &State, id: &str) -> Value {
    json!(state
        .links
        .get(id)
        .into_iter()
        .flatten()
        .map(|n| json!({"number": n, "state": "open"}))
        .collect::<Vec<_>>())
}

/// A list row as goodflows_web's `listed/1` and `work_fields/2` render it.
fn listed(state: &State, id: &str) -> Value {
    let meta = &state.meta[id];
    let latest = state.changes[id].last();
    let mut row = json!({"change_id": id, "state": meta.state, "title": meta.title,
           "approved_version": meta.approved_version,
           "version": latest.map(|l| l.number), "size": "small", "door": "two_way",
           "capabilities": ["auth"], "depends_on": [], "priority": meta.priority,
           "tags": tag_values(state, &meta.tags),
           "updated_at": "2026-11-20T10:00:00Z",
           "last_pushed_at": latest.map(pushed_at)});
    if !state.unlinked_rows.contains(id) {
        row["change_requests"] = links(state, id);
        row["assignee"] = meta.assignee.clone();
        row["valid"] = json!(latest.map(|_| true));
        if !state.untyped {
            row["type"] = json!(latest.map_or(meta.kind.clone(), version_type));
        }
    }
    row
}

/// A change's tags as the server renders them: `[{name, color}]`.
fn tag_values(state: &State, names: &[String]) -> Value {
    json!(names
        .iter()
        .map(|name| {
            let color = state
                .tags
                .iter()
                .find(|(n, _)| n == name)
                .map_or("gray", |(_, c)| c.as_str());
            json!({"name": name, "color": color})
        })
        .collect::<Vec<_>>())
}

/// The tag named `name`, ignoring case, as its index in `state.tags`.
fn find_tag(state: &State, name: &str) -> Option<usize> {
    state
        .tags
        .iter()
        .position(|(n, _)| n.eq_ignore_ascii_case(name))
}

/// Whether `sent` only adds to `approved`, as a server at API 1.7.0 or
/// later decides for an archive push, approximated here: every line of
/// `approved` is still in `sent`, in order, and lines are only inserted.
fn only_adds(approved: &str, sent: &str) -> bool {
    let mut sent = sent.lines();
    approved.lines().all(|line| sent.any(|s| s == line))
}

/// goodflows_web's validation of a change's files, reduced to one rule:
/// a file holding `BROKEN` has an error on that file.
fn validate_files(files: &Value) -> Value {
    let errors: Vec<Value> = files
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, text)| text.as_str().is_some_and(|t| t.contains("BROKEN")))
        .map(|(path, _)| {
            json!({"path": path, "message": "covers requirement Nope, which no delta has\u{1b}[2J\u{9b}2J\u{85}"})
        })
        .collect();
    json!({"valid": errors.is_empty(), "errors_total": errors.len(), "errors": errors,
           "warnings": [], "warnings_total": 0, "specs_commit": null,
           "validated_at": "2026-11-20T10:00:00Z"})
}

/// The change as `GET .../changes/:id` renders it, files included.
fn shown(state: &State, id: &str) -> Value {
    let meta = &state.meta[id];
    let mut out = match state.changes[id].last() {
        Some(latest) => {
            let mut out = data(state, id, latest);
            out["files"] = file_list(latest);
            out["artifacts"] = latest.artifacts.clone();
            out["links"] = version_links(latest);
            out
        }
        None => json!({"change_id": id, "version": null, "archived": null,
                       "approved": null, "validation": null, "files": [],
                       "artifacts": [], "links": null}),
    };
    if state.changes[id].is_empty() && !state.untyped {
        out["type"] = json!(meta.kind);
    }
    merge_into(&mut out, change_state(state, id));
    out["title"] = json!(meta.title);
    out["assignee"] = meta.assignee.clone();
    out["priority"] = json!(meta.priority);
    out["tags"] = tag_values(state, &meta.tags);
    out["change_requests"] = links(state, id);
    out
}

/// `POST .../changes/:id/state` as goodflows_web's StoredChanges.move/3
/// decides it, recording each move that changes the state.
fn move_reply(state: &mut State, id: &str, body: &Value) -> Reply {
    let Some(meta) = state.meta.get(id) else {
        return not_found();
    };
    let from = meta.state.clone();
    let Some(to) = body["to"].as_str().filter(|t| STATES.contains(t)) else {
        return reply(422, json!({"errors": {"to": ["is invalid"]}}));
    };
    let latest = state.changes[id].last().map(|v| v.number);
    let conflict = |error: &str, extra: Value| {
        let mut errors = json!({"error": error, "detail": format!("{error} detail")});
        merge_into(&mut errors, extra);
        reply(409, json!({"errors": errors}))
    };
    let moves = json!({"from": from, "to": to});
    if from == "done" {
        return conflict("transition_not_allowed", moves);
    }
    if ["in_review", "done"].contains(&to) || (from == "in_review" && to == "in_progress") {
        return conflict("state_derived", moves);
    }
    let approving = to == "ready_for_agent" && from != "ready_for_agent";
    if from == to && (to != "ready_for_agent" || body["version"] == json!(meta.approved_version)) {
        return reply(
            200,
            json!({"data": {"change_id": id, "state": from, "title": meta.title,
                                          "approved_version": meta.approved_version}}),
        );
    }
    let allowed = match (from.as_str(), to) {
        ("backlog", "ready_for_human") => latest.is_some(),
        ("ready_for_human", "backlog") => true,
        ("ready_for_agent", "backlog" | "ready_for_human" | "in_progress") => true,
        (
            "backlog" | "ready_for_human" | "ready_for_agent" | "in_progress" | "in_review",
            "abandoned",
        ) => true,
        ("abandoned", "backlog") => true,
        ("backlog" | "ready_for_human", "ready_for_agent") => true,
        _ => false,
    };
    if !allowed {
        return conflict("transition_not_allowed", moves);
    }
    if to == "abandoned" && state.links.get(id).is_some_and(|l| !l.is_empty()) {
        return conflict(
            "change_request_active",
            json!({"change_requests": links(state, id)}),
        );
    }
    if approving {
        if state.approver_other {
            return reply(
                403,
                json!({"errors": {"error": "approver_forbidden", "detail": "The project's scenarios.approver does not let this key's member approve this version"}}),
            );
        }
        if body["version"].as_u64() != latest {
            return conflict(
                "version_conflict",
                json!({"latest_version": latest.unwrap_or(0)}),
            );
        }
    }
    if approving || (from == "backlog" && to == "ready_for_human") {
        let files = &state.changes[id].last().unwrap().files;
        let validation = validate_files(files);
        if validation["valid"] == false {
            return conflict("change_invalid", json!({"validation": validation}));
        }
    }
    let meta = state.meta.get_mut(id).unwrap();
    if approving {
        meta.approved_version = latest;
    } else if ["ready_for_agent", "in_progress", "in_review"].contains(&from.as_str())
        && ["backlog", "ready_for_human", "abandoned"].contains(&to)
    {
        meta.approved_version = None;
    }
    meta.state = to.to_owned();
    let answer = json!({"change_id": id, "state": to, "title": meta.title,
                        "approved_version": meta.approved_version});
    let moved = json!({"from": from, "to": to, "cause": "person", "version": body["version"],
                       "note": body["note"], "change_request_number": null,
                       "verdict_state": null, "member": {"user_id": "u1"}, "key_id": "k1",
                       "moved_at": "2026-11-21T10:00:00Z"});
    state
        .transitions
        .entry(id.to_owned())
        .or_default()
        .push(moved);
    reply(200, json!({"data": answer}))
}

/// `PATCH .../changes/:id` as goodflows_web's StoredChanges.update/4
/// decides it.
fn edit_reply(state: &mut State, id: &str, body: &Value) -> Reply {
    if !state.meta.contains_key(id) {
        return not_found();
    }
    let unprocessable = |errors: Value| reply(422, json!({"errors": errors}));
    if let Some(email) = body["assignee"].as_str() {
        if !MEMBERS.contains(&email) {
            return unprocessable(
                json!({"error": "unknown_assignee", "detail": "assignee is not the email of a member"}),
            );
        }
    }
    if let Some(tags) = body.get("tags") {
        let unknown: Vec<&str> = tags
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .filter(|t| find_tag(state, t).is_none())
            .collect();
        if !unknown.is_empty() {
            return unprocessable(
                json!({"error": "unknown_tag", "names": unknown, "detail": "The project has no such tag"}),
            );
        }
    }
    if let Some(rank) = body.get("rank") {
        let (before, neighbor) = match (rank["before"].as_str(), rank["after"].as_str()) {
            (Some(n), None) => (true, n),
            (None, Some(n)) => (false, n),
            _ => return unprocessable(json!({"rank": ["is invalid"]})),
        };
        if neighbor == id || !state.meta.contains_key(neighbor) {
            return unprocessable(
                json!({"error": "unknown_neighbor", "detail": "rank must name another change"}),
            );
        }
        let mut order: Vec<String> = state.rank.clone();
        for other in state.meta.keys() {
            if !order.contains(other) {
                order.push(other.clone());
            }
        }
        order.retain(|o| o != id);
        let at = order.iter().position(|o| o == neighbor).unwrap();
        order.insert(if before { at } else { at + 1 }, id.to_owned());
        state.rank = order;
    }
    let tags: Option<Vec<String>> = body.get("tags").map(|tags| {
        tags.as_array()
            .unwrap()
            .iter()
            .map(|t| {
                state.tags[find_tag(state, t.as_str().unwrap()).unwrap()]
                    .0
                    .clone()
            })
            .collect()
    });
    let meta = state.meta.get_mut(id).unwrap();
    if let Some(title) = body["title"].as_str() {
        meta.title = title.to_owned();
    }
    if let Some(assignee) = body.get("assignee") {
        meta.assignee = match assignee.as_str() {
            Some(email) => json!({"user_id": "u-assignee", "email": email}),
            None => Value::Null,
        };
    }
    if let Some(priority) = body["priority"].as_str() {
        meta.priority = priority.to_owned();
    }
    if let Some(tags) = tags {
        meta.tags = tags;
    }
    let mut out = shown(state, id);
    out.as_object_mut().unwrap().remove("files");
    reply(200, json!({"data": out}))
}

/// The tag routes of goodflows_web's ChangeTagController.
fn tag_reply(state: &mut State, method: &str, name: Option<&str>, body: Option<Value>) -> Reply {
    let render = |name: &str, color: &str| json!({"data": {"name": name, "color": color}});
    let exists = |state: &State, at: usize| {
        let (name, color) = &state.tags[at];
        reply(
            409,
            json!({"errors": {"error": "tag_exists", "name": name, "color": color,
                              "detail": "The project already has a tag with this name"}}),
        )
    };
    match (method, name) {
        ("GET", None) => {
            let mut tags = state.tags.clone();
            tags.sort_by_key(|(n, _)| n.to_lowercase());
            let rows: Vec<Value> = tags
                .iter()
                .map(|(n, c)| json!({"name": n, "color": c}))
                .collect();
            reply(200, json!({"data": rows}))
        }
        ("POST", None) => {
            let body = body.unwrap();
            let name = body["name"].as_str().unwrap().to_owned();
            let color = body["color"].as_str().unwrap_or("gray").to_owned();
            if let Some(at) = find_tag(state, &name) {
                return exists(state, at);
            }
            state.tags.push((name.clone(), color.clone()));
            Reply::Status(201, vec![], render(&name, &color).to_string())
        }
        ("PATCH", Some(name)) => {
            let Some(at) = find_tag(state, name) else {
                return not_found();
            };
            let body = body.unwrap();
            if let Some(new) = body["name"].as_str() {
                if find_tag(state, new).is_some_and(|other| other != at) {
                    return exists(state, find_tag(state, new).unwrap());
                }
                let old = state.tags[at].0.clone();
                for meta in state.meta.values_mut() {
                    for tag in meta.tags.iter_mut().filter(|t| **t == old) {
                        *tag = new.to_owned();
                    }
                }
                state.tags[at].0 = new.to_owned();
            }
            if let Some(color) = body["color"].as_str() {
                state.tags[at].1 = color.to_owned();
            }
            let (name, color) = &state.tags[at];
            reply(200, render(name, color))
        }
        ("DELETE", Some(name)) => {
            let Some(at) = find_tag(state, name) else {
                return not_found();
            };
            let (old, _) = state.tags.remove(at);
            for meta in state.meta.values_mut() {
                meta.tags.retain(|t| *t != old);
            }
            Reply::Status(204, vec![], String::new())
        }
        _ => not_found(),
    }
}

fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines()
        .find_map(|l| l.strip_prefix(&format!("{key}: ")))
}

fn query(path: &str, key: &str) -> Option<String> {
    let query = path.split_once('?')?.1;
    query
        .split('&')
        .find_map(|kv| kv.strip_prefix(&format!("{key}=")).map(str::to_owned))
}

/// One page of `rows` from the `cursor` query, `limit` or `page` rows long.
fn paged(rows: Vec<Value>, path: &str, page: usize) -> Reply {
    let page = query(path, "limit").map_or(page, |l| page.min(l.parse().unwrap()));
    let start: usize = query(path, "cursor").map_or(0, |c| c.parse().unwrap());
    let end = (start + page).min(rows.len());
    let next = (end < rows.len()).then(|| end.to_string());
    reply(200, json!({"data": rows[start..end], "next_cursor": next}))
}

fn not_found() -> Reply {
    reply(404, json!({"errors": {"detail": "Not Found"}}))
}

/// A push body's artifacts as `(path, sha256, size, content_type)`.
fn declared(body: &Value) -> Vec<(String, String, u64, String)> {
    body["artifacts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| {
            (
                a["path"].as_str().unwrap().to_owned(),
                a["sha256"].as_str().unwrap().to_owned(),
                a["size"].as_u64().unwrap(),
                a["content_type"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

/// The artifacts of a push body as a version lists them: each digest
/// with the type the project stored first.
fn version_artifacts(state: &State, body: &Value) -> Value {
    json!(declared(body)
        .into_iter()
        .map(|(path, sha, size, _)| {
            let stored = state.types[&sha].1.clone();
            json!({"path": path, "size": size, "content_type": stored, "sha256": sha})
        })
        .collect::<Vec<_>>())
}

/// The checks goodflows_web makes of a push to `id`, in its order, before
/// it stores the version: an answer when the push is refused or a
/// duplicate.
fn refused(state: &State, id: &str, body: &Value) -> Option<Reply> {
    let Some(meta) = state.meta.get(id) else {
        return Some(not_found());
    };
    let Some(base) = body["base_version"].as_u64() else {
        return Some(reply(
            422,
            json!({"errors": {"base_version": ["can't be blank"]}}),
        ));
    };
    let text = body["files"]["change.md"].as_str().unwrap_or_default();
    if field(text, "status").is_some()
        || field(text, "format") != Some("goodflows-change/2")
        || field(text, "id") != Some(id)
    {
        return Some(reply(
            422,
            json!({"errors": {"files": ["change.md must be goodflows-change/2 without status, for this id"]}}),
        ));
    }
    let archive = body["archive"] == true;
    if archive && body["files"].get("verification.md").is_none() {
        return Some(reply(
            422,
            json!({"errors": {"files.verification.md": ["is required on an archive push; record the verification before archiving"]}}),
        ));
    }
    let versions = &state.changes[id];
    let latest = versions.last();
    let artifacts = version_artifacts(state, body);
    if let Some(latest) = latest {
        if latest.files == body["files"]
            && latest.artifacts == artifacts
            && latest.archived == archive
        {
            let mut out = data(state, id, latest);
            merge_into(&mut out, change_state(state, id));
            out["duplicate"] = json!(true);
            out["replaced_version"] = json!(latest.number);
            return Some(reply(200, json!({"data": out})));
        }
        if meta.state == "done" && latest.archived {
            let detail =
                format!("{id} is archived and takes no further pushes; give a new change a new id");
            return Some(reply(
                409,
                json!({"errors": {"error": "change_archived", "detail": detail}}),
            ));
        }
    }
    if archive {
        if !["in_progress", "in_review", "done"].contains(&meta.state.as_str()) {
            return Some(reply(
                409,
                json!({"errors": {"error": "archive_not_allowed", "state": meta.state,
                                  "detail": format!("An archive push is accepted only while the change is in_progress, in_review, or done while its latest version is not archived; this change is {}", meta.state)}}),
            ));
        }
    } else if ["in_progress", "in_review", "done", "abandoned"].contains(&meta.state.as_str()) {
        return Some(reply(
            409,
            json!({"errors": {"error": "change_locked", "state": meta.state,
                              "detail": format!("The change is {} and takes no ordinary push", meta.state)}}),
        ));
    }
    let number = latest.map_or(0, |l| l.number);
    if base != number {
        let mut errors = json!({"error": "version_conflict", "latest_version": number,
                                "detail": format!("The latest version is {number}")});
        match latest {
            Some(latest) => {
                errors["files"] = file_list(latest);
                errors["artifacts"] = latest.artifacts.clone();
            }
            None => {
                errors["files"] = json!([]);
                errors["artifacts"] = json!([]);
            }
        }
        return Some(reply(409, json!({"errors": errors})));
    }
    if archive {
        let approved = meta
            .approved_version
            .and_then(|n| versions.iter().find(|v| v.number == n))
            .map(|v| v.files["qa-scenarios.md"].clone());
        let sent = body["files"].get("qa-scenarios.md").and_then(Value::as_str);
        let approved = approved.as_ref().and_then(Value::as_str);
        // A chore has no set in either version.
        let accepted = match (approved, sent) {
            (None, None) => true,
            (Some(approved), Some(sent)) => only_adds(approved, sent),
            _ => false,
        };
        if !accepted {
            return Some(reply(
                422,
                json!({"errors": {"files.qa-scenarios.md": ["must only add scenarios to the approved version's qa-scenarios.md: an approved scenario changed"]}}),
            ));
        }
        let validation = validate_files(&body["files"]);
        if validation["valid"] != true {
            return Some(reply(
                409,
                json!({"errors": {"error": "change_invalid", "validation": validation,
                    "detail": "The change's latest version does not validate against the project's specs"}}),
            ));
        }
    }
    None
}

/// Stores the push `body` as the next version of `id`, or answers as the
/// server refuses it.
fn store_version(state: &mut State, id: &str, body: Value) -> Reply {
    if let Some(answer) = refused(state, id, &body) {
        return answer;
    }
    let artifacts = version_artifacts(state, &body);
    let latest = state.changes[id].last().cloned();
    let version = Version {
        number: latest.as_ref().map_or(1, |l| l.number + 1),
        archived: body["archive"] == true,
        source: body["source"].clone(),
        files: body["files"].clone(),
        artifacts,
    };
    state.changes.get_mut(id).unwrap().push(version.clone());
    let meta = state.meta.get_mut(id).unwrap();
    if meta.state == "ready_for_agent" {
        meta.state = "ready_for_human".into();
        meta.approved_version = None;
    }
    let mut out = data(state, id, &version);
    merge_into(&mut out, change_state(state, id));
    out["duplicate"] = json!(false);
    out["replaced_version"] = json!(latest.map(|l| l.number));
    reply(201, json!({"data": out}))
}

/// `POST .../changes/:id/versions` as the server with artifacts answers
/// it: a size mismatch, a pending push with one upload per missing
/// digest, or a stored version.
fn push_reply(state: &mut State, id: &str, body: Value, base: &str) -> Reply {
    let artifacts = declared(&body);
    for (_, sha, size, _) in &artifacts {
        if let Some((stored, _)) = state.types.get(sha) {
            if stored != size {
                return reply(
                    422,
                    json!({"errors": {"error": "artifact_size_mismatch", "detail": "size",
                                      "sha256": sha, "size": stored}}),
                );
            }
        }
    }
    for (_, sha, size, content_type) in &artifacts {
        state
            .types
            .entry(sha.clone())
            .or_insert((*size, content_type.clone()));
    }
    if state.uploaded_meanwhile && state.pending.values().any(|(_, b)| *b == body) {
        for (_, sha, ..) in &artifacts {
            state.objects.entry(sha.clone()).or_default();
        }
    }
    let mut missing: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (path, sha, ..) in &artifacts {
        if !state.objects.contains_key(sha) {
            missing.entry(sha.clone()).or_default().push(path.clone());
        }
    }
    if missing.is_empty() {
        return store_version(state, id, body);
    }
    if let Some(answer) = refused(state, id, &body) {
        return answer;
    }
    // Resending a pending push's body reuses its id.
    let push_id = match state.pending.iter().find(|(_, (_, b))| *b == body) {
        Some((push, _)) => push.clone(),
        None => {
            state.next_push += 1;
            let push = format!("00000000-0000-4000-8000-{:012}", state.next_push);
            state.pending.insert(push.clone(), (id.to_owned(), body));
            push
        }
    };
    let uploads: Vec<Value> = missing
        .into_iter()
        .map(|(sha, paths)| {
            json!({"sha256": sha, "paths": paths,
                   "url": format!("{base}/object-store/upload/{sha}?X-Amz-Signature=presigned-secret"),
                   "headers": {"x-amz-checksum-sha256": "signed-header-secret"}})
        })
        .collect();
    // An expiry set by a test applies to one answer.
    let expires = match state.expires_at.take() {
        Some(expires) => expires,
        None if state.always_expired => "2000-01-01T00:00:00Z".to_owned(),
        None => "2999-01-01T00:00:00Z".to_owned(),
    };
    reply(
        202,
        json!({"data": {"push_id": push_id, "expires_at": expires, "uploads": uploads}}),
    )
}

/// The object store behind the presigned URLs: PUT stores bytes under
/// their digest, GET serves them.
fn object_reply(state: &mut State, r: &Request) -> Reply {
    let bare = r.path.split('?').next().unwrap();
    let segments: Vec<&str> = bare.trim_start_matches('/').split('/').collect();
    match (r.method.as_str(), segments.as_slice()) {
        ("PUT", ["object-store", "upload", sha]) => {
            if state.fail_put.contains(*sha) {
                return Reply::Status(500, vec![], "<Error>signed presigned-secret</Error>".into());
            }
            state.objects.insert((*sha).to_owned(), r.body.clone());
            Reply::Status(200, vec![], String::new())
        }
        ("GET", ["object-store", "download", _]) if state.fail_download => Reply::Status(
            403,
            vec![],
            "<Error>Request has expired presigned-secret</Error>".into(),
        ),
        ("GET", ["object-store", "download", sha]) => match state.objects.get(*sha) {
            None => Reply::Status(404, vec![], "<Error>presigned-secret</Error>".into()),
            Some(bytes) => {
                let mut bytes = bytes.clone();
                if state.tamper.contains(*sha) {
                    bytes[0] ^= 0xff;
                }
                match state.resize {
                    Some(true) => bytes.push(b'!'),
                    Some(false) => {
                        bytes.pop();
                    }
                    None => {}
                }
                Reply::Bytes(200, bytes)
            }
        },
        _ => Reply::Status(404, vec![], String::new()),
    }
}

/// The stored changes API of project goodcases as goodflows_web's main
/// c1f60c3 serves it (StoredChangeController, StoredChangeJSON and
/// FallbackController), in memory, with `page` rows per page.
fn store(state: Shared, page: usize) -> Mock {
    Mock::start(move |r: &Request, _| {
        let mut state = state.lock().unwrap();
        if r.path.starts_with("/object-store/") {
            return object_reply(&mut state, r);
        }
        let Some(path) = r.path.strip_prefix(PREFIX) else {
            return not_found();
        };
        if state
            .hang
            .as_ref()
            .is_some_and(|h| r.path.ends_with(h.as_str()))
        {
            return Reply::Hang(std::time::Duration::from_secs(20));
        }
        let bare = path.split('?').next().unwrap();
        let segments: Vec<&str> = bare.trim_start_matches('/').split('/').collect();
        match (r.method.as_str(), segments.as_slice()) {
            ("GET", ["change-requests"]) => reply(200, json!({"data": [], "next_cursor": null})),
            ("POST", ["changes"]) => {
                let body = r.json();
                let (Some(id), Some(title)) = (body["id"].as_str(), body["title"].as_str()) else {
                    return reply(422, json!({"errors": {"id": ["can't be blank"]}}));
                };
                let kind = match body.get("type") {
                    Some(_) if state.untyped => {
                        return reply(422, json!({"errors": {"body": ["has an unknown field"]}}));
                    }
                    Some(kind)
                        if !["feature", "fix", "chore"].contains(&kind.as_str().unwrap_or("")) =>
                    {
                        return reply(
                            422,
                            json!({"errors": {"type": ["must be feature, fix, chore; leave it out for a feature"]}}),
                        );
                    }
                    kind => kind.and_then(Value::as_str).unwrap_or("feature").to_owned(),
                };
                if let Some(meta) = state.meta.get(id) {
                    return reply(
                        409,
                        json!({"errors": {"error": "change_exists", "state": meta.state,
                                          "title": meta.title, "detail": "The project already has this change"}}),
                    );
                }
                let mut meta = Meta::new(title.trim());
                meta.kind = kind.clone();
                state.meta.insert(id.to_owned(), meta);
                state.changes.insert(id.to_owned(), Vec::new());
                let created = json!({"from": null, "to": "backlog", "cause": "person",
                    "version": null, "note": null, "change_request_number": null,
                    "verdict_state": null, "member": {"user_id": "u1"}, "key_id": "k1",
                    "moved_at": "2026-11-20T09:00:00Z"});
                state.transitions.insert(id.to_owned(), vec![created]);
                let mut out = change_state(&state, id);
                merge_into(
                    &mut out,
                    json!({"change_id": id, "title": title.trim(), "version": null, "files": [],
                           "artifacts": [], "links": null, "assignee": null, "change_requests": []}),
                );
                if !state.untyped {
                    out["type"] = json!(kind);
                }
                reply(201, json!({"data": out}))
            }
            ("POST", ["changes", id, "versions"]) => {
                if let Some((status, body)) = &state.push_reply {
                    let headers = state
                        .push_retry_after
                        .iter()
                        .map(|s| ("retry-after".into(), s.clone()))
                        .collect();
                    return Reply::Status(*status, headers, body.to_string());
                }
                if let Some((path, bytes)) = state.rewrite.take() {
                    std::fs::write(path, bytes).unwrap();
                }
                if state.always_expired {
                    state.expired_answers += 1;
                    if state.expired_answers > 5 {
                        return reply(500, json!({"errors": {"detail": "too many pushes"}}));
                    }
                }
                let body = r.json();
                if body["archive"] == true && state.archive_busy > 0 {
                    state.archive_busy -= 1;
                    let body = json!({"errors": {"detail": "Validating the change could not finish; nothing was changed, so retry the request"}});
                    return Reply::Status(
                        503,
                        vec![("retry-after".into(), "0".into())],
                        body.to_string(),
                    );
                }
                if state.no_artifacts && body.get("artifacts").is_some() {
                    return reply(422, json!({"errors": {"body": ["has an unknown field"]}}));
                }
                let base = state
                    .object_base
                    .clone()
                    .unwrap_or_else(|| format!("http://{}", r.headers["host"]));
                push_reply(&mut state, id, body, &base)
            }
            ("POST", ["changes", "pushes", push_id, "commit"]) => {
                if let Some((status, body)) = state.commit_replies.pop_front() {
                    return Reply::Status(
                        status,
                        vec![("retry-after".into(), "0".into())],
                        body.to_string(),
                    );
                }
                let Some((id, body)) = state.pending.get(*push_id).cloned() else {
                    return not_found();
                };
                let missing: Vec<String> = declared(&body)
                    .into_iter()
                    .filter(|(_, sha, _, _)| !state.objects.contains_key(sha))
                    .map(|(path, ..)| path)
                    .collect();
                if !missing.is_empty() {
                    return reply(
                        409,
                        json!({"errors": {"error": "uploads_missing", "detail": "missing", "paths": missing}}),
                    );
                }
                state.pending.remove(*push_id);
                store_version(&mut state, &id, body)
            }
            ("GET", ["changes", id, "versions", n, "artifacts", rest @ ..]) => {
                if state.forbid_downloads {
                    return reply(403, json!({"errors": {"detail": "Forbidden"}}));
                }
                let path = format!("artifacts/{}", rest.join("/"));
                let found = state.changes.get(*id).and_then(|versions| {
                    let v = versions.iter().find(|v| v.number.to_string() == *n)?;
                    v.artifacts
                        .as_array()
                        .unwrap()
                        .iter()
                        .find(|a| a["path"] == path.as_str())
                        .cloned()
                });
                match found {
                    None => not_found(),
                    Some(_) if state.download_body.is_some() => {
                        Reply::Status(200, Vec::new(), state.download_body.clone().unwrap())
                    }
                    Some(artifact) => {
                        let base = state
                            .object_base
                            .clone()
                            .unwrap_or_else(|| format!("http://{}", r.headers["host"]));
                        let location = format!(
                            "{base}/object-store/download/{}?X-Amz-Signature=presigned-secret",
                            artifact["sha256"].as_str().unwrap()
                        );
                        let body = state.redirect_body.clone().unwrap_or_default();
                        Reply::Status(302, vec![("location".into(), location)], body)
                    }
                }
            }
            ("GET", ["changes"]) => {
                if query(path, "status").is_some() {
                    return reply(422, json!({"errors": {"status": ["is not a parameter"]}}));
                }
                let wanted: Option<Vec<String>> =
                    query(path, "state").map(|s| s.split("%2C").map(str::to_owned).collect());
                if let Some(wanted) = &wanted {
                    if wanted.iter().any(|w| !STATES.contains(&w.as_str())) {
                        return reply(422, json!({"errors": {"state": ["is invalid"]}}));
                    }
                }
                let split = |key: &str| -> Option<Vec<String>> {
                    query(path, key).map(|s| s.split("%2C").map(str::to_owned).collect())
                };
                let tags = split("tag");
                if tags.iter().flatten().any(|t| find_tag(&state, t).is_none()) {
                    return reply(422, json!({"errors": {"tag": ["is unknown"]}}));
                }
                let priorities = split("priority");
                let assignee = query(path, "assignee").map(|a| a.replace("%40", "@"));
                let mut ids: Vec<String> = state.meta.keys().cloned().collect();
                match query(path, "sort").as_deref() {
                    None | Some("updated") => {}
                    Some("rank") => {
                        let mut order = state.rank.clone();
                        order.extend(ids.iter().filter(|i| !state.rank.contains(i)).cloned());
                        ids = order;
                    }
                    Some(_) => return reply(422, json!({"errors": {"sort": ["is invalid"]}})),
                }
                let rows: Vec<Value> = ids
                    .iter()
                    .filter(|id| !state.unlisted.contains(*id))
                    .filter(|id| {
                        let m = &state.meta[*id];
                        wanted.as_ref().is_none_or(|w| w.contains(&m.state))
                            && priorities.as_ref().is_none_or(|p| p.contains(&m.priority))
                            && tags
                                .iter()
                                .flatten()
                                .all(|t| m.tags.iter().any(|have| have.eq_ignore_ascii_case(t)))
                            && assignee.as_deref().is_none_or(|a| match a {
                                "none" => m.assignee.is_null(),
                                email => m.assignee["email"] == email,
                            })
                    })
                    .map(|id| listed(&state, id))
                    .collect();
                paged(rows, path, page)
            }
            ("GET", [""]) => {
                let branch = state.default_branch.clone().unwrap_or("main".into());
                reply(
                    200,
                    json!({"data": {"slug": "goodcases", "default_branch": branch}}),
                )
            }
            ("GET", ["specs"]) => match &state.snapshot {
                Some(snapshot) => reply(200, json!({"data": snapshot})),
                None => reply(
                    404,
                    json!({"errors": {"detail": "This project has no specs snapshot"}}),
                ),
            },
            ("PUT", ["specs"]) => {
                let body = r.json();
                let unchanged = state.snapshot.as_ref() == Some(&body);
                let answer = json!({"data": {"commit": body["commit"],
                    "file_count": body["files"].as_object().unwrap().len(),
                    "uploaded_at": "2026-11-21T10:00:00Z", "unchanged": unchanged}});
                state.snapshot = Some(body);
                reply(if unchanged { 200 } else { 201 }, answer)
            }
            ("POST", ["changes", "validate"]) => {
                let text = r.json()["files"]["change.md"]
                    .as_str()
                    .unwrap_or("")
                    .to_owned();
                if state
                    .validate_busy
                    .iter()
                    .any(|id| text.contains(&format!("\nid: {id}\n")))
                {
                    let headers = vec![("retry-after".into(), "0".into())];
                    let body = json!({"errors": {"detail": "busy"}}).to_string();
                    return Reply::Status(503, headers, body);
                }
                if let Some(status) = state
                    .validate_status
                    .iter()
                    .find(|(id, _)| text.contains(&format!("\nid: {id}\n")))
                    .map(|(_, status)| *status)
                {
                    let body = json!({"errors": {"detail": "refused"}}).to_string();
                    return Reply::Status(status, Vec::new(), body);
                }
                if let Some((status, retry, body)) = state.validate_replies.pop_front() {
                    let headers = retry
                        .map(|r| ("retry-after".into(), r))
                        .into_iter()
                        .collect();
                    return Reply::Status(status, headers, body.to_string());
                }
                reply(200, json!({"data": validate_files(&r.json()["files"])}))
            }
            ("POST", ["changes", id, "state"]) => {
                if let Some((status, retry, body)) = state.move_replies.pop_front() {
                    let headers = retry
                        .map(|r| ("retry-after".into(), r))
                        .into_iter()
                        .collect();
                    return Reply::Status(status, headers, body.to_string());
                }
                move_reply(&mut state, id, &r.json())
            }
            ("PATCH", ["changes", id]) => edit_reply(&mut state, id, &r.json()),
            ("GET", ["changes", id, "transitions"]) => match state.meta.get(*id) {
                None => not_found(),
                Some(_) => {
                    let rows = state
                        .transitions
                        .get(*id)
                        .cloned()
                        .unwrap_or_default()
                        .into_iter()
                        .rev()
                        .collect();
                    paged(rows, path, page)
                }
            },
            (method, ["tags"]) => {
                let body = (method != "GET").then(|| r.json());
                tag_reply(&mut state, method, None, body)
            }
            (method, ["tags", name]) => {
                let body = (method == "PATCH").then(|| r.json());
                let name = name.replace("%20", " ");
                tag_reply(&mut state, method, Some(&name), body)
            }
            ("GET", ["changes", id]) => {
                if !state.meta.contains_key(*id) {
                    return not_found();
                }
                let out = shown(&state, id);
                if let Some(files) = state.push_after_read.take() {
                    let base = state.changes[*id].last().map_or(0, |v| v.number);
                    let body = json!({"files": files_value(&files), "base_version": base,
                                      "source": {"commit": null, "branch": null, "dirty": true}});
                    store_version(&mut state, id, body);
                }
                reply(200, json!({"data": out}))
            }
            ("GET", ["changes", id, "versions"]) => match state.changes.get(*id) {
                None => not_found(),
                Some(versions) => {
                    let last = versions.len();
                    let rows = versions
                        .iter()
                        .enumerate()
                        .rev()
                        .map(|(i, v)| {
                            let mut out = data(&state, id, v);
                            out["valid"] = json!(true);
                            out.as_object_mut().unwrap().remove("validation");
                            out["latest"] = json!(i + 1 == last);
                            out
                        })
                        .collect();
                    paged(rows, path, page)
                }
            },
            ("GET", ["changes", id, "versions", n]) => {
                let found = state.changes.get(*id).and_then(|versions| {
                    let n: u64 = n.parse().ok()?;
                    versions.iter().find(|v| v.number == n)
                });
                match found {
                    None => not_found(),
                    Some(v) => {
                        let mut out = data(&state, id, v);
                        out["files"] = file_list(v);
                        out["artifacts"] = v.artifacts.clone();
                        out["links"] = version_links(v);
                        out["state"] = json!(state.meta[*id].state);
                        reply(200, json!({"data": out}))
                    }
                }
            }
            ("DELETE", ["changes", id]) => {
                if !state.meta.contains_key(*id) {
                    return not_found();
                }
                if state.links.get(*id).is_some_and(|l| !l.is_empty()) {
                    let crs = links(&state, id);
                    let numbers: Vec<String> = crs
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|cr| format!("#{} ({})", cr["number"], cr["state"].as_str().unwrap()))
                        .collect();
                    let detail = format!(
                        "Change requests {} link this change, so it cannot be deleted while they exist",
                        numbers.join(", ")
                    );
                    return reply(
                        409,
                        json!({"errors": {"detail": detail, "change_requests": crs}}),
                    );
                }
                state.changes.remove(*id);
                state.meta.remove(*id);
                Reply::Status(204, vec![], String::new())
            }
            _ => not_found(),
        }
    })
}

/// Files as the server sends them back: `[{path, text}]` sorted by path.
fn files_list(files: &BTreeMap<String, String>) -> Value {
    json!(files
        .iter()
        .map(|(path, text)| json!({"path": path, "text": text}))
        .collect::<Vec<_>>())
}

fn files_value(files: &BTreeMap<String, String>) -> Value {
    Value::Object(
        files
            .iter()
            .map(|(k, v)| (k.clone(), json!(v)))
            .collect::<Map<_, _>>(),
    )
}

/// Creates `id` on the server, in `backlog` with no version, as
/// `POST .../changes` does.
fn create(state: &Shared, id: &str) {
    let mut state = state.lock().unwrap();
    state.meta.insert(id.to_owned(), Meta::new(id));
    state.changes.entry(id.to_owned()).or_default();
}

/// A server where `ids` exist with no version.
fn created(ids: &[&str]) -> Shared {
    let state = Shared::default();
    for id in ids {
        create(&state, id);
    }
    state
}

/// A server where the ids the push tests use exist with no version.
fn fresh() -> Shared {
    created(&["add-login", "add-twin", "plain", "add-shot", "add-big"])
}

/// Stores `versions` of `id`, oldest first, each with its files. A
/// version named `archived` was stored by an archive push and leaves the
/// change `done`.
fn seed(state: &Shared, id: &str, versions: &[(&str, BTreeMap<String, String>)]) {
    create(state, id);
    let mut state = state.lock().unwrap();
    let rows: Vec<Version> = versions
        .iter()
        .enumerate()
        .map(|(i, (kind, files))| Version {
            number: i as u64 + 1,
            archived: *kind == "archived",
            source: json!({"commit": "a".repeat(40), "branch": "main", "dirty": false}),
            files: files_value(files),
            artifacts: json!([]),
        })
        .collect();
    if rows.last().is_some_and(|v| v.archived) {
        state.meta.get_mut(id).unwrap().state = "done".into();
    }
    state.changes.insert(id.to_owned(), rows);
}

/// Another writer pushes `files` over the latest version of `id`, as the
/// dashboard editor or another checkout does.
fn other_push(state: &Shared, id: &str, files: &BTreeMap<String, String>) -> u64 {
    other_push_with(state, id, files, &[])
}

/// As [`other_push`], with `artifacts` uploaded and declared.
fn other_push_with(
    state: &Shared,
    id: &str,
    files: &BTreeMap<String, String>,
    artifacts: &[(&str, &[u8])],
) -> u64 {
    let mut state = state.lock().unwrap();
    let latest = state.changes[id].last().map_or(0, |v| v.number);
    let mut body = json!({"files": files_value(files), "base_version": latest,
                          "source": {"commit": null, "branch": null, "dirty": true}});
    if !artifacts.is_empty() {
        let declared: Vec<Value> = artifacts
            .iter()
            .map(|(path, bytes)| {
                json!({"path": path, "size": bytes.len(), "content_type": "image/png", "sha256": sha(bytes)})
            })
            .collect();
        for (_, bytes) in artifacts {
            state.objects.insert(sha(bytes), bytes.to_vec());
            state
                .types
                .entry(sha(bytes))
                .or_insert((bytes.len() as u64, "image/png".into()));
        }
        body["artifacts"] = json!(declared);
    }
    let answer = store_version(&mut state, id, body);
    assert!(
        matches!(answer, Reply::Status(201, ..)),
        "the other writer's push was not stored"
    );
    state.changes[id].last().unwrap().number
}

// Scenario 1
#[test]
fn push_refuses_stray_files_invalid_changes_and_a_reused_id_and_sends_nothing() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);

    std::fs::write(dir.join("notes.txt"), "x\n").unwrap();
    std::fs::create_dir_all(dir.join("specs/auth/extra")).unwrap();
    std::fs::write(dir.join("specs/auth/extra/readme.md"), "x\n").unwrap();
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    assert!(stderr(&output).contains("notes.txt"), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("specs/auth/extra/readme.md"),
        "{}",
        stderr(&output)
    );
    assert!(mock.requests().is_empty());
    std::fs::remove_file(dir.join("notes.txt")).unwrap();
    std::fs::remove_dir_all(dir.join("specs/auth/extra")).unwrap();

    // A change.md that is not goodflows-change/2 for this id refuses the push.
    for (from, to) in [
        ("format: goodflows-change/2", "format: goodflows-change/1"),
        ("id: add-login", "id: add-other"),
        ("door: two_way", "door: two_way\nstatus: proposed"),
    ] {
        let text = change_md("add-login", "proposed").replace(from, to);
        std::fs::write(dir.join("change.md"), text).unwrap();
        let output = run(&p, &mock, &["change", "push", "add-login"]);
        assert_eq!(code(&output), 1, "{to}");
        assert!(stderr(&output).contains("change.md"), "{}", stderr(&output));
        assert!(mock.requests().is_empty());
    }
    std::fs::write(dir.join("change.md"), change_md("add-login", "proposed")).unwrap();

    // A symlinked file refuses the push.
    std::fs::rename(dir.join("qa-scenarios.md"), p.dir.join("qa.md")).unwrap();
    std::os::unix::fs::symlink(p.dir.join("qa.md"), dir.join("qa-scenarios.md")).unwrap();
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("symlink"), "{}", stderr(&output));
    assert!(mock.requests().is_empty());
    std::fs::remove_file(dir.join("qa-scenarios.md")).unwrap();
    std::fs::rename(p.dir.join("qa.md"), dir.join("qa-scenarios.md")).unwrap();

    // A file name with an LF prints escaped, so it cannot forge a line.
    for symlink in [false, true] {
        let name = dir.join("x\nError: spoofed");
        if symlink {
            std::os::unix::fs::symlink(p.dir.join("missing"), &name).unwrap();
        } else {
            std::fs::write(&name, "x\n").unwrap();
        }
        let output = run(&p, &mock, &["change", "push", "add-login"]);
        assert_eq!(code(&output), 1, "{}", stderr(&output));
        let err = stderr(&output);
        assert!(err.contains("x\\nError: spoofed"), "{err}");
        assert!(
            !err.trim_end().contains('\n') && !err.contains("\nError: spoofed"),
            "{err}"
        );
        assert!(mock.requests().is_empty());
        std::fs::remove_file(&name).unwrap();
    }

    // A warning alone does not stop it.
    let warned = change_md("add-login", "proposed").replace(
        "decisions: []",
        "decisions: [{id: D1, question: Form?, answer: Plain, by: agent, why: Simple, rejected: []}]",
    );
    std::fs::write(dir.join("change.md"), warned).unwrap();
    let validate = p.run(&["change", "validate", "add-login", "--json", "--local"]);
    assert_eq!(code(&validate), 0);
    assert!(!event(&validate)["files"][0]["warnings"]
        .as_array()
        .unwrap()
        .is_empty());
    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    success(&output);
    assert_eq!(event(&output)["version"], 1);
    assert_eq!(event(&output)["status"], "created");

    // An archived directory beside the active one is not read (D8).
    let archived = p.dir.join("goodflows/changes/archive/2026-11-20-add-login");
    write_files(&archived, &change_files("add-login", "archived"));
    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    success(&output);
    assert_eq!(event(&output)["status"], "unchanged");
    let before = mock.requests().len();

    // Archived directories and no active one: push does not read them.
    std::fs::remove_dir_all(&dir).unwrap();
    let second = p.dir.join("goodflows/changes/archive/2026-11-22-add-login");
    write_files(&second, &change_files("add-login", "archived"));
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("goodflows/changes/add-login/ does not exist"),
        "{}",
        stderr(&output)
    );
    assert_eq!(mock.requests().len(), before);

    // No directory at all.
    let output = run(&p, &mock, &["change", "push", "add-nothing"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("add-nothing"),
        "{}",
        stderr(&output)
    );
    assert_eq!(mock.requests().len(), before);

    // A change that is done with an archived version: the server refuses.
    let fresh = checkout();
    let dir = write_change(&fresh, "add-login");
    let archived_state = Shared::default();
    seed(
        &archived_state,
        "add-login",
        &[("archived", change_files("add-login", "proposed"))],
    );
    let server = store(archived_state.clone(), 50);
    std::fs::write(dir.join("change.md"), change_md("add-login", "edited")).unwrap();
    write_record(&fresh, "add-login", 1);
    let output = run(&fresh, &server, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("stored change add-login is archived"),
        "{}",
        stderr(&output)
    );
    assert_eq!(archived_state.lock().unwrap().changes["add-login"].len(), 1);
}

/// Writes a sync record of `id` at `version`, with the local copy's
/// files as they are now, on the current branch.
fn write_record(p: &Project, id: &str, version: u64) {
    let dir = p.dir.join("goodflows/changes").join(id);
    let files: BTreeMap<String, String> = files_under(&dir)
        .into_iter()
        .map(|path| {
            let relative = path
                .strip_prefix(&dir)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            (relative, sha(&std::fs::read(&path).unwrap()))
        })
        .collect();
    let branch = git(p, &["symbolic-ref", "--short", "-q", "HEAD"]);
    let record = json!({"id": id, "version": version, "branch": branch, "files": files});
    let path = p.dir.join(".goodflows/changes").join(format!("{id}.json"));
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, record.to_string()).unwrap();
}

fn read_record(p: &Project, id: &str) -> Option<Value> {
    let path = p.dir.join(".goodflows/changes").join(format!("{id}.json"));
    let text = std::fs::read_to_string(path).ok()?;
    Some(serde_json::from_str(&text).unwrap())
}

// Scenario 3
#[test]
fn push_sends_every_file_and_its_provenance_in_one_request() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "plan add-login"]);
    let head = git(&p, &["rev-parse", "HEAD"]);
    let state = fresh();
    let mock = store(state.clone(), 50);

    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    success(&output);
    // Without a sync record push reads the versions list for its base.
    let requests = mock.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].method, "GET");
    assert_eq!(
        requests[0].path,
        format!("{PREFIX}/changes/add-login/versions?limit=20")
    );
    assert_eq!(requests[1].method, "POST");
    assert_eq!(
        requests[1].path,
        format!("{PREFIX}/changes/add-login/versions")
    );
    assert_eq!(requests[1].headers["authorization"], "Bearer sk_test");
    assert_eq!(
        requests[1].json(),
        json!({"files": files_value(&change_files("add-login", "proposed")),
               "source": {"commit": head, "branch": "plan", "dirty": false},
               "base_version": 0})
    );
    let show = run(&p, &mock, &["--json", "change", "show", "add-login"]);
    success(&show);
    assert_eq!(event(&show)["files"], files_list(&read_dir(&dir)));

    // Uncommitted edit on a detached HEAD. The record was written on
    // plan, so the detached push finds its base by matching (D28).
    std::fs::write(dir.join("change.md"), change_md("add-login", "approved")).unwrap();
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    git(&p, &["checkout", "-q", "--detach"]);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    assert_eq!(posts(&mock).last().unwrap().json()["base_version"], 2);
    let source = posts(&mock).last().unwrap().json()["source"].clone();
    assert_eq!(
        source,
        json!({"commit": head, "branch": null, "dirty": true})
    );
    git(&p, &["checkout", "-q", "plan"]);

    // Exactly HEAD's files: clean.
    git(&p, &["commit", "-q", "-am", "edit add-login"]);
    let head = git(&p, &["rev-parse", "HEAD"]);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    assert_eq!(
        posts(&mock).last().unwrap().json()["source"],
        json!({"commit": head, "branch": "plan", "dirty": false})
    );

    // Without the key nothing is sent.
    let before = mock.requests().len();
    let output = p
        .command()
        .env("GOODFLOWS_URL", &mock.url)
        .args(["change", "push", "add-login"])
        .output()
        .unwrap();
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("GOODFLOWS_URL and GOODFLOWS_API_KEY"),
        "{}",
        stderr(&output)
    );
    assert_eq!(mock.requests().len(), before);

    // A branch name the server refuses is refused before sending.
    let long = vec!["ab"; 130].join("/");
    git(&p, &["checkout", "-q", "-b", &long]);
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("256 bytes"), "{}", stderr(&output));
    assert_eq!(mock.requests().len(), before);

    // So is one with a control character; git refuses C0 in branch names
    // but takes C1, such as U+0085 and U+009F.
    for branch in ["plan\u{85}x", "plan\u{9f}x"] {
        git(&p, &["checkout", "-q", "-b", branch]);
        let output = run(&p, &mock, &["change", "push", "add-login"]);
        assert_eq!(code(&output), 1, "{branch:?}: {}", stderr(&output));
        assert!(
            stderr(&output).contains("control characters"),
            "{}",
            stderr(&output)
        );
        assert_eq!(mock.requests().len(), before, "{branch:?}");
    }
}

/// Artifacts are not validated, so they can come and go freely.
#[test]
fn only_exactly_heads_files_make_a_clean_push() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    write_artifact(&dir, "artifacts/a.png", b"a");
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "plan"]);
    let mock = store(fresh(), 50);
    let dirty = || {
        success(&run(&p, &mock, &["change", "push", "add-login"]));
        pushes(&mock).last().unwrap().json()["source"]["dirty"].clone()
    };
    assert_eq!(dirty(), false);
    // A deleted tracked file.
    std::fs::remove_file(dir.join("artifacts/a.png")).unwrap();
    assert_eq!(dirty(), true);
    git(&p, &["checkout", "-q", "--", "."]);
    // An untracked file.
    std::fs::remove_file(dir.join("artifacts/a.png")).unwrap();
    git(&p, &["commit", "-q", "-am", "drop a"]);
    assert_eq!(dirty(), false);
    write_artifact(&dir, "artifacts/a.png", b"b");
    assert_eq!(dirty(), true);
    // An ignored file.
    std::fs::write(p.dir.join(".gitignore"), ".goodflows/\na.png\n").unwrap();
    git(&p, &["commit", "-q", "-am", "ignore"]);
    assert_eq!(dirty(), true);
    std::fs::remove_file(dir.join("artifacts/a.png")).unwrap();
    assert_eq!(dirty(), false);
}

#[test]
fn push_from_a_repository_without_commits_sends_a_null_commit() {
    let p = Project::new(CONFIG);
    git(&p, &["init", "-q", "-b", "fresh"]);
    write_change(&p, "add-login");
    let mock = store(fresh(), 50);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    assert_eq!(
        posts(&mock)[0].json()["source"],
        json!({"commit": null, "branch": "fresh", "dirty": true})
    );
}

// Scenario 4
#[test]
fn identical_push_is_unchanged_and_a_later_push_names_the_version_it_replaced() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    let first = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    success(&first);
    let first = event(&first);
    assert_eq!(first["type"], "change_push");
    assert_eq!(first["schema_version"], 2);
    assert_eq!(read_record(&p, "add-login").unwrap()["version"], 1);
    assert_eq!(first["id"], "add-login");
    assert_eq!(first["status"], "created");
    assert_eq!(first["replaced_version"], Value::Null);
    assert_eq!(first["version"], 1);
    assert_eq!(first["latest_version"], first["version"]);
    assert_eq!(first["conflicted"], json!([]));
    let second = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    success(&second);
    let second = event(&second);
    assert_eq!(second["status"], "unchanged");
    assert_eq!(second["version"], first["version"]);
    assert_eq!(second["latest_version"], second["version"]);
    assert_eq!(second["conflicted"], json!([]));
    assert_eq!(second["replaced_version"], first["version"]);
    assert_eq!(second["change"]["state"], "backlog");
    assert_eq!(second["change"]["approved_version"], Value::Null);
    assert!(second["change"].get("status").is_none());
    assert_eq!(posts(&mock).last().unwrap().json()["base_version"], 1);
    // `change` is the server's stored-change object without the push result fields.
    assert_eq!(second["change"]["change_id"], "add-login");
    assert_eq!(second["change"]["version"], first["version"]);
    assert!(second["change"].get("duplicate").is_none());
    assert!(second["change"].get("replaced_version").is_none());
    // From another branch the kept version still shows where it came from.
    git(&p, &["checkout", "-q", "-b", "other"]);
    let unchanged = run(&p, &mock, &["change", "push", "add-login"]);
    success(&unchanged);
    let text = stdout(&unchanged);
    assert!(text.contains("unchanged"), "{text}");
    let kept = text
        .lines()
        .find(|l| l.contains("version 1 was pushed from"))
        .unwrap_or_else(|| panic!("{text}"));
    assert!(kept.contains("branch plan"), "{text}");
    assert!(!kept.contains("branch other"), "{text}");
    assert!(
        text.lines()
            .any(|l| l.contains("this push came from") && l.contains("branch other")),
        "{text}"
    );
    git(&p, &["checkout", "-q", "plan"]);
    // The record was written on other, so this push finds version 1 by
    // matching and writes the record on plan again.
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    assert_eq!(read_record(&p, "add-login").unwrap()["branch"], "plan");

    // Someone else pushes version 2 in between: push merges it first.
    let mut theirs = change_files("add-login", "proposed");
    theirs.insert(
        "qa-scenarios.md".into(),
        qa("add-login").replace("Sign in.\n\n", "Sign in again.\n\n"),
    );
    other_push(&state, "add-login", &theirs);
    std::fs::write(dir.join("change.md"), change_md("add-login", "approved")).unwrap();
    let merged = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    assert_eq!(code(&merged), 1, "{}", stderr(&merged));
    assert_eq!(event(&merged)["status"], "merged", "{}", stdout(&merged));
    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    success(&output);
    let third = event(&output);
    assert_eq!(third["status"], "created");
    assert_eq!(third["version"], 3);
    assert_eq!(third["replaced_version"], 2);
    std::fs::write(dir.join("change.md"), change_md("add-login", "proposed")).unwrap();
    let text = run(&p, &mock, &["change", "push", "add-login"]);
    success(&text);
    assert!(stdout(&text).contains("version 4"), "{}", stdout(&text));
    assert!(
        stdout(&text).contains("replaced version 3"),
        "{}",
        stdout(&text)
    );
}

// Scenario 5
#[test]
fn list_follows_every_page_and_filters_by_state() {
    let p = checkout();
    let state = Shared::default();
    for id in ["add-a", "add-b", "add-c", "add-d"] {
        seed(&state, id, &[("proposed", change_files(id, "proposed"))]);
    }
    seed(
        &state,
        "add-e",
        &[
            ("proposed", change_files("add-e", "proposed")),
            ("approved", change_files("add-e", "approved")),
        ],
    );
    state
        .lock()
        .unwrap()
        .links
        .insert("add-e".into(), vec![7, 9]);
    state.lock().unwrap().links.insert("add-b".into(), vec![3]);
    // add-b's row comes from an older server, without the field.
    state.lock().unwrap().unlinked_rows.insert("add-b".into());
    {
        let mut state = state.lock().unwrap();
        let meta = state.meta.get_mut("add-e").unwrap();
        meta.state = "ready_for_agent".into();
        meta.title = "Sign in".into();
        meta.approved_version = Some(2);
    }
    let mock = store(state.clone(), 2);

    let output = run(&p, &mock, &["--json", "change", "list"]);
    success(&output);
    let listed = event(&output);
    assert_eq!(listed["type"], "change_list");
    // Without --state the filter is null, and there is no status (D37).
    assert_eq!(listed["state"], Value::Null);
    assert!(listed.get("status").is_none());
    let changes = listed["changes"].as_array().unwrap();
    let ids: Vec<&str> = changes
        .iter()
        .map(|c| c["change_id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["add-a", "add-b", "add-c", "add-d", "add-e"]);
    // The event carries each row's linked change requests as the server sent them.
    assert_eq!(
        changes[4]["change_requests"],
        json!([{"number": 7, "state": "open"}, {"number": 9, "state": "open"}])
    );
    assert_eq!(changes[0]["change_requests"], json!([]));
    assert!(changes[1].get("change_requests").is_none());
    let paths: Vec<String> = mock.requests().iter().map(|r| r.path.clone()).collect();
    assert_eq!(
        paths,
        [
            format!("{PREFIX}/changes?sort=updated&limit=200"),
            format!("{PREFIX}/changes?sort=updated&limit=200&cursor=2"),
            format!("{PREFIX}/changes?sort=updated&limit=200&cursor=4"),
        ]
    );

    assert_eq!(listed["schema_version"], 2);
    assert_eq!(changes[4]["state"], "ready_for_agent");
    assert_eq!(changes[4]["title"], "Sign in");
    assert!(changes.iter().all(|c| c.get("status").is_none()));

    let text = run(&p, &mock, &["change", "list"]);
    success(&text);
    let lines: Vec<String> = stdout(&text).lines().map(str::to_owned).collect();
    assert_eq!(lines.len(), 5, "{lines:?}");
    assert_eq!(
        lines[4],
        "add-e  ready_for_agent  feature  Sign in  unassigned  none  no tags  v2  2026-11-22T10:00:00Z  #7, #9"
    );
    // No linking change request, and a row without the field, both read `-`.
    assert_eq!(
        lines[0],
        "add-a  backlog  feature  add-a  unassigned  none  no tags  v1  2026-11-21T10:00:00Z  -"
    );
    assert_eq!(
        lines[1],
        "add-b  backlog  not reported  add-b  not reported  none  no tags  v1  2026-11-21T10:00:00Z  -"
    );

    let ready = run(
        &p,
        &mock,
        &[
            "--json",
            "change",
            "list",
            "--state",
            "ready_for_agent,in_progress",
        ],
    );
    success(&ready);
    assert_eq!(event(&ready)["state"], "ready_for_agent,in_progress");
    assert!(event(&ready).get("status").is_none());
    let changes = event(&ready)["changes"].clone();
    assert_eq!(changes.as_array().unwrap().len(), 1);
    assert_eq!(changes[0]["change_id"], "add-e");
    assert!(mock
        .requests()
        .last()
        .unwrap()
        .path
        .contains("state=ready_for_agent%2Cin_progress"));

    // An unknown state is the server's 422; --status no longer exists.
    let bad = run(&p, &mock, &["change", "list", "--state", "nope"]);
    assert_eq!(code(&bad), 1);
    assert!(stderr(&bad).contains("HTTP 422"), "{}", stderr(&bad));
    let before = mock.requests().len();
    let gone = run(&p, &mock, &["change", "list", "--status", "approved"]);
    assert_eq!(code(&gone), 2);
    assert_eq!(mock.requests().len(), before);

    // A change with no version lists as having none.
    create(&state, "add-f");
    let text = run(&p, &mock, &["change", "list"]);
    assert!(
        stdout(&text).contains(
            "add-f  backlog  feature  add-f  unassigned  none  no tags  no version  -  -"
        ),
        "{}",
        stdout(&text)
    );
}

/// A query value as a web server decodes it.
fn decoded(value: &str) -> String {
    let value = value.replace('+', " ");
    let mut parts = value.split('%');
    let mut bytes = parts.next().unwrap().as_bytes().to_vec();
    for part in parts {
        bytes.push(u8::from_str_radix(&part[..2], 16).unwrap());
        bytes.extend_from_slice(&part.as_bytes()[2..]);
    }
    String::from_utf8(bytes).unwrap()
}

#[test]
fn paging_encodes_filters_and_cursors_and_stops_at_a_repeated_cursor() {
    let p = checkout();
    let filters = [
        ("state", "backlog,in_progress"),
        ("assignee", "a+b@example.com"),
        ("tag", "x & y"),
        ("priority", "high,urgent"),
    ];
    let mut list = vec!["--json", "change", "list"];
    for (flag, (_, value)) in ["--state", "--assignee", "--tag", "--priority"]
        .into_iter()
        .zip(filters)
    {
        list.extend([flag, value]);
    }
    let moves = vec!["--json", "change", "moves", "add-login"];
    for (args, key, sent) in [(list, "changes", &filters[..]), (moves, "moves", &[])] {
        let mock = Mock::start(|r: &Request, _| {
            let cursor = query(&r.path, "cursor").map(|c| decoded(&c));
            match cursor.as_deref() {
                None => reply(200, json!({"data": [{"n": 1}], "next_cursor": "a+b&c/d"})),
                Some("a+b&c/d") => reply(200, json!({"data": [{"n": 2}], "next_cursor": null})),
                Some(_) => reply(422, json!({"errors": {"cursor": ["is invalid"]}})),
            }
        });
        let output = run(&p, &mock, &args);
        success(&output);
        assert_eq!(event(&output)[key], json!([{"n": 1}, {"n": 2}]));
        let requests = mock.requests();
        assert_eq!(requests.len(), 2, "{args:?}");
        for r in &requests {
            for (name, value) in sent {
                let got = query(&r.path, name).map(|v| decoded(&v));
                assert_eq!(got.as_deref(), Some(*value), "{}", r.path);
            }
        }

        // The mock ends the pages after five, so a loop fails, not hangs.
        let mock = Mock::start(|_: &Request, n| {
            let next = (n < 5).then_some("again");
            reply(200, json!({"data": [], "next_cursor": next}))
        });
        let output = run(&p, &mock, &args);
        assert_eq!(code(&output), 1, "{args:?}: {}", stdout(&output));
        assert!(
            stdout(&output).contains("repeated page cursor"),
            "{}",
            stdout(&output)
        );
        assert_eq!(mock.requests().len(), 2, "{args:?}");
    }
}

// Scenario 6
#[test]
fn show_prints_metadata_an_older_version_or_one_file() {
    let p = checkout();
    let state = Shared::default();
    let mut v2 = change_files("add-login", "approved");
    let controls = "verified\tonce\r\nthen \u{1b}[31mred\u{9b}2J\n";
    v2.insert("verification.md".into(), controls.into());
    seed(
        &state,
        "add-login",
        &[
            ("proposed", change_files("add-login", "proposed")),
            ("approved", v2),
        ],
    );
    state
        .lock()
        .unwrap()
        .links
        .insert("add-login".into(), vec![7]);
    {
        let mut state = state.lock().unwrap();
        let meta = state.meta.get_mut("add-login").unwrap();
        meta.state = "ready_for_agent".into();
        meta.title = "Sign in".into();
        meta.approved_version = Some(2);
    }
    let mock = store(state.clone(), 50);

    let old = run(
        &p,
        &mock,
        &["--json", "change", "show", "add-login", "--version", "1"],
    );
    success(&old);
    let shown = event(&old);
    assert_eq!(shown["type"], "change_show");
    assert_eq!(shown["version"], 1);
    assert_eq!(shown["schema_version"], 2);
    assert_eq!(shown["state"], "ready_for_agent");
    assert_eq!(shown["title"], "Sign in");
    assert_eq!(shown["approved_version"], 2);
    assert_eq!(shown["approved"], false);
    // Version 1 is not the change's latest (D38).
    assert_eq!(shown["latest"], false);
    assert!(shown.get("status").is_none());
    // The version read has no linked change requests, so they come from the change (D52).
    assert_eq!(
        shown["change_requests"],
        json!([{"number": 7, "state": "open"}])
    );
    let reads: Vec<String> = mock.requests().iter().map(|r| r.path.clone()).collect();
    assert_eq!(
        reads,
        [
            format!("{PREFIX}/changes/add-login/versions/1"),
            format!("{PREFIX}/changes/add-login"),
        ]
    );
    let text = run(
        &p,
        &mock,
        &["change", "show", "add-login", "--version", "1"],
    );
    success(&text);
    let text = stdout(&text);
    assert!(
        text.contains("Version 1: type feature, not approved, not archived, valid"),
        "{text}"
    );
    assert!(text.contains("Sign in  state ready_for_agent"), "{text}");
    assert!(text.contains("Approved: version 2 approved"), "{text}");
    assert!(text.contains("Change requests: #7"), "{text}");
    assert!(!text.contains("verification.md"), "{text}");

    let latest = run(&p, &mock, &["change", "show", "add-login"]);
    success(&latest);
    let latest = stdout(&latest);
    for part in [
        "Version 2 (latest): type feature, approved, not archived, valid",
        "2026-11-22T10:00:00Z",
        "aaaaaaaaaaaa",
        "main",
        "#7",
        "verification.md",
        "qa-scenarios.md",
        "specs/auth/spec.md",
    ] {
        assert!(latest.contains(part), "{part}: {latest}");
    }
    for args in [
        &["--json", "change", "show", "add-login"][..],
        &["--json", "change", "show", "add-login", "--version", "2"][..],
    ] {
        let output = run(&p, &mock, args);
        success(&output);
        assert_eq!(event(&output)["version"], 2, "{args:?}");
        assert_eq!(event(&output)["latest"], true, "{args:?}");
    }

    let file = run(
        &p,
        &mock,
        &["change", "show", "add-login", "--file", "qa-scenarios.md"],
    );
    success(&file);
    assert_eq!(stdout(&file), qa("add-login"));
    // Terminal controls are escaped, tabs and line ends are not, and JSON
    // carries the text as stored.
    let show = ["change", "show", "add-login", "--file", "verification.md"];
    let file = run(&p, &mock, &show);
    success(&file);
    assert_eq!(
        stdout(&file),
        "verified\tonce\r\nthen \\u{1b}[31mred\\u{9b}2J\n"
    );
    let file = run(&p, &mock, &[&["--json"], &show[..]].concat());
    success(&file);
    assert_eq!(event(&file)["text"], controls);

    let missing = run(
        &p,
        &mock,
        &["change", "show", "add-login", "--file", "nope.md"],
    );
    assert_eq!(code(&missing), 1);
    assert!(stderr(&missing).contains("nope.md"), "{}", stderr(&missing));
    assert!(
        stderr(&missing).contains("qa-scenarios.md"),
        "{}",
        stderr(&missing)
    );
    let before = mock.requests().len();
    assert_eq!(
        code(&run(
            &p,
            &mock,
            &["change", "show", "add-login", "--version", "0"]
        )),
        2
    );
    assert_eq!(mock.requests().len(), before);
    let unknown = run(&p, &mock, &["change", "show", "no-such-change"]);
    assert_eq!(code(&unknown), 1);
    assert!(
        stderr(&unknown).contains("change show failed: not found (HTTP 404)"),
        "{}",
        stderr(&unknown)
    );
    assert_eq!(
        code(&run(
            &p,
            &mock,
            &["change", "show", "add-login", "--version", "9"]
        )),
        1
    );

    // A change with no version shows its id, title, type and state.
    create(&state, "add-empty");
    let empty = run(&p, &mock, &["change", "show", "add-empty"]);
    success(&empty);
    assert!(
        stdout(&empty).contains("add-empty  add-empty  type feature  state backlog"),
        "{}",
        stdout(&empty)
    );
    assert!(
        stdout(&empty).contains("No content yet"),
        "{}",
        stdout(&empty)
    );

    // Fields the server leaves out are not reported, and do not fail (D26).
    let sparse = Mock::start(|_: &Request, _| {
        reply(
            200,
            json!({"data": {"change_id": "add-login", "version": 1, "state": "backlog",
                                    "pushed_at": "2026-11-21T10:00:00Z", "files": []}}),
        )
    });
    let output = run(&p, &sparse, &["change", "show", "add-login"]);
    success(&output);
    let text = stdout(&output);
    assert!(
        text.contains("add-login  not reported  state backlog"),
        "{text}"
    );
    assert!(text.contains("Approved: not reported"), "{text}");
    assert!(text.contains("validity not reported"), "{text}");
    assert!(text.contains("type not reported"), "{text}");
}

// Scenario 7
#[test]
fn versions_lists_the_history_newest_first() {
    let p = checkout();
    let state = Shared::default();
    seed(
        &state,
        "add-login",
        &[
            ("proposed", change_files("add-login", "proposed")),
            ("approved", change_files("add-login", "approved")),
            ("archived", change_files("add-login", "archived")),
        ],
    );
    state
        .lock()
        .unwrap()
        .meta
        .get_mut("add-login")
        .unwrap()
        .approved_version = Some(2);
    let mock = store(state.clone(), 2);
    let output = run(&p, &mock, &["--json", "change", "versions", "add-login"]);
    success(&output);
    let listed = event(&output);
    assert_eq!(listed["type"], "change_versions");
    let versions = listed["versions"].as_array().unwrap();
    let numbers: Vec<u64> = versions
        .iter()
        .map(|v| v["version"].as_u64().unwrap())
        .collect();
    assert_eq!(numbers, [3, 2, 1]);
    assert_eq!(versions[0]["latest"], true);
    assert_eq!(versions[1]["latest"], false);
    assert_eq!(listed["schema_version"], 2);
    let flags = |key: &str| versions.iter().map(|v| v[key].clone()).collect::<Vec<_>>();
    assert_eq!(flags("approved"), [json!(false), json!(true), json!(false)]);
    assert_eq!(flags("archived"), [json!(true), json!(false), json!(false)]);
    assert_eq!(flags("valid"), [json!(true), json!(true), json!(true)]);
    for v in versions {
        assert!(v["pushed_at"].is_string() && v["source"]["commit"].is_string());
        assert!(v["source"]["branch"].is_string() && v["source"]["dirty"].is_boolean());
        assert_eq!(v["pushed_by"]["user_id"], "u1");
    }
    assert_eq!(mock.requests().len(), 2);
    let text = run(&p, &mock, &["change", "versions", "add-login"]);
    success(&text);
    let lines: Vec<String> = stdout(&text).lines().map(str::to_owned).collect();
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(
        lines[0].starts_with("v3") && lines[0].contains("latest"),
        "{lines:?}"
    );
    assert!(
        lines[2].starts_with("v1") && !lines[2].contains("latest"),
        "{lines:?}"
    );
    assert!(
        lines[2].contains("main")
            && lines[2].contains("aaaaaaaaaaaa")
            && lines[2].contains("clean"),
        "{lines:?}"
    );
    assert!(lines[0].contains("valid  archived"), "{lines:?}");
    assert!(
        lines[1].contains("valid  approved") && !lines[1].contains("archived"),
        "{lines:?}"
    );
}

// Scenario 8
#[test]
fn pull_writes_a_version_and_refuses_over_differing_local_files() {
    let p = checkout();
    let state = Shared::default();
    let v1 = change_files("add-login", "proposed");
    let mut v2 = change_files("add-login", "approved");
    v2.insert("verification.md".into(), "verified\n".into());
    seed(
        &state,
        "add-login",
        &[("proposed", v1.clone()), ("approved", v2.clone())],
    );
    let mock = store(state.clone(), 50);
    let dir = p.dir.join("goodflows/changes/add-login");

    let output = run(&p, &mock, &["--json", "change", "pull", "add-login"]);
    success(&output);
    assert_eq!(event(&output)["type"], "change_pull");
    assert_eq!(read_dir(&dir), v2);
    let status = git(&p, &["status", "--porcelain"]);
    assert_eq!(status, "?? goodflows/");
    assert_eq!(git(&p, &["diff", "--cached", "--name-only"]), "");

    // The same files again: nothing to write, exit 0.
    success(&run(&p, &mock, &["change", "pull", "add-login"]));
    assert_eq!(read_dir(&dir), v2);

    std::fs::create_dir_all(dir.join("specs/extra")).unwrap();
    std::fs::write(dir.join("specs/extra/spec.md"), "mine\n").unwrap();
    std::fs::write(dir.join("change.md"), "edited\n").unwrap();
    let before = read_dir(&dir);
    let output = run(&p, &mock, &["change", "pull", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("specs/extra/spec.md"),
        "{}",
        stderr(&output)
    );
    assert!(stderr(&output).contains("change.md"), "{}", stderr(&output));
    assert!(stderr(&output).contains("--force"), "{}", stderr(&output));
    assert_eq!(read_dir(&dir), before);

    success(&run(&p, &mock, &["change", "pull", "add-login", "--force"]));
    assert_eq!(read_dir(&dir), v2);
    assert!(!dir.join("specs/extra").exists());

    success(&run(
        &p,
        &mock,
        &["change", "pull", "add-login", "--version", "1", "--force"],
    ));
    assert_eq!(read_dir(&dir), v1);
    let before = mock.requests().len();
    assert_eq!(
        code(&run(
            &p,
            &mock,
            &["change", "pull", "add-login", "--version", "0"]
        )),
        2
    );
    assert_eq!(mock.requests().len(), before);

    // Nothing is left under goodflows/ besides the change.
    let leftovers: Vec<_> = files_under(&p.dir.join("goodflows"))
        .into_iter()
        .filter(|f| !f.starts_with(&dir))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
    assert!(
        std::fs::read_dir(p.dir.join("goodflows/changes"))
            .unwrap()
            .count()
            == 1
    );

    // From a subdirectory, it writes under the checkout's top level.
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::create_dir_all(p.dir.join("lib")).unwrap();
    let output = p
        .command()
        .current_dir(p.dir.join("lib"))
        .env("GOODFLOWS_URL", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .args([
            "--config",
            p.dir.join("goodflows.toml").to_str().unwrap(),
            "change",
            "pull",
            "add-login",
        ])
        .output()
        .unwrap();
    success(&output);
    assert_eq!(read_dir(&dir), v2);
}

// Scenario 9
#[test]
fn pull_refuses_a_change_whose_latest_version_is_archived() {
    let p = checkout();
    let state = Shared::default();
    seed(
        &state,
        "add-login",
        &[
            ("approved", change_files("add-login", "approved")),
            ("archived", change_files("add-login", "proposed")),
        ],
    );
    let mock = store(state.clone(), 50);
    let dir = p.dir.join("goodflows/changes/add-login");
    for args in [
        &["change", "pull", "add-login", "--force"][..],
        &["change", "pull", "add-login"][..],
    ] {
        let output = run(&p, &mock, args);
        assert_eq!(code(&output), 1, "{args:?}");
        assert!(stderr(&output).contains("done"), "{}", stderr(&output));
        assert!(!dir.exists());
    }
    // In progress with an archived version is refused too.
    state
        .lock()
        .unwrap()
        .meta
        .get_mut("add-login")
        .unwrap()
        .state = "in_progress".into();
    let output = run(&p, &mock, &["change", "pull", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("archived version"),
        "{}",
        stderr(&output)
    );
    // With --version and no directory, one version can be read back (D23).
    let output = run(
        &p,
        &mock,
        &["change", "pull", "add-login", "--version", "1"],
    );
    success(&output);
    assert_eq!(read_dir(&dir), change_files("add-login", "approved"));
    let output = run(
        &p,
        &mock,
        &["change", "pull", "add-login", "--version", "2", "--force"],
    );
    assert_eq!(code(&output), 1);
    assert_eq!(read_dir(&dir), change_files("add-login", "approved"));
    std::fs::remove_dir_all(&dir).unwrap();

    // A local archive of the id refuses even an active stored change.
    seed(
        &state,
        "add-login",
        &[("approved", change_files("add-login", "approved"))],
    );
    let archived = p.dir.join("goodflows/changes/archive/2026-11-20-add-login");
    write_files(&archived, &change_files("add-login", "archived"));
    let output = run(&p, &mock, &["change", "pull", "add-login", "--force"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("goodflows/changes/archive/2026-11-20-add-login"),
        "{}",
        stderr(&output)
    );
    assert!(!dir.exists());
}

/// `GET /changes/add-login` as the shipped server answers it, with one file.
/// Version 1 of add-login, `ready_for_human`, as the change read gives it.
fn version_data() -> Value {
    json!({"change_id": "add-login", "version": 1, "state": "ready_for_human", "title": "Sign in",
           "approved_version": null, "archived": false, "approved": false, "size": "small",
           "door": "two_way", "capabilities": [], "depends_on": [], "pushed_at": "t",
           "source": {"commit": null, "branch": null, "dirty": true}, "pushed_by": {"user_id": "u"},
           "files": [{"path": "change.md", "text": "new\n"}], "change_requests": []})
}

/// A server whose change add-login has one version, `data`: the change
/// read and the version read answer it, the versions list lists it.
fn one_version(data: Value) -> Mock {
    Mock::start(move |r: &Request, _| {
        assert_eq!(r.method, "GET");
        if r.path.split('?').next().unwrap().ends_with("/versions") {
            let row = json!({"version": 1, "archived": false, "approved": false, "latest": true});
            return reply(200, json!({"data": [row], "next_cursor": null}));
        }
        reply(200, json!({"data": data}))
    })
}

// Scenario 10
#[test]
fn pull_refuses_a_version_with_a_path_outside_the_change_files() {
    let p = checkout();
    let config = p.read(".git/config");
    let dir = p.dir.join("goodflows/changes/add-login");
    write_files(&dir, &change_files("add-login", "proposed"));
    let local = read_dir(&dir);
    let outside = std::env::temp_dir().join(format!("goodflows-outside-{}", std::process::id()));
    for (path, text) in [
        ("specs/../../../.git/config", json!("pwned")),
        (outside.to_str().unwrap(), json!("pwned")),
        ("notes.txt", json!("pwned")),
        ("specs//spec.md", json!("pwned")),
        ("specs/./spec.md", json!("pwned")),
        ("specs/Auth/spec.md", json!("pwned")),
        ("qa-scenarios.md", Value::Null),
        ("qa-scenarios.md", json!(7)),
        ("qa-scenarios.md", json!("missing")),
        ("change.md", json!("a second change.md")),
    ] {
        let mut entry = json!({"path": path, "text": text});
        if text == "missing" {
            entry.as_object_mut().unwrap().remove("text");
        }
        let files = json!([{"path": "change.md", "text": "---\nid: add-login\n---\n"}, entry]);
        let mut data = version_data();
        data["files"] = files;
        let mock = one_version(data);
        let output = run(&p, &mock, &["change", "pull", "add-login", "--force"]);
        assert_eq!(code(&output), 1, "{path}: {}", stderr(&output));
        assert!(
            stderr(&output).contains(path),
            "{path}: {}",
            stderr(&output)
        );
        assert_eq!(read_dir(&dir), local, "{path}");
        assert_eq!(p.read(".git/config"), config);
        assert!(!outside.exists());
        assert!(!p.dir.join("goodflows/changes/add-login/notes.txt").exists());
    }

    // A symlink in the local directory refuses the pull.
    let good = one_version(version_data());
    std::fs::write(p.dir.join("target.md"), "keep\n").unwrap();
    std::os::unix::fs::symlink(p.dir.join("target.md"), dir.join("verification.md")).unwrap();
    let output = run(&p, &good, &["change", "pull", "add-login", "--force"]);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("symlink"), "{}", stderr(&output));
    assert_eq!(p.read("target.md"), "keep\n");
    assert!(dir.join("specs/auth/spec.md").exists());
    std::fs::remove_file(dir.join("verification.md")).unwrap();

    // So does a symlinked change directory.
    let elsewhere = p.dir.join("elsewhere");
    std::fs::rename(&dir, &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &dir).unwrap();
    let output = run(&p, &good, &["change", "pull", "add-login", "--force"]);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("symlink"), "{}", stderr(&output));
    assert_eq!(read_dir(&elsewhere), local);
}

// Scenario 11, the signal half.
#[test]
fn an_interrupted_pull_exits_128_plus_the_signal_and_writes_nothing() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let local = read_dir(&dir);
    let mock = Mock::start(|_: &Request, _| Reply::Hang(std::time::Duration::from_secs(20)));
    let child = p
        .command()
        .env("GOODFLOWS_URL", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .args(["change", "pull", "add-login", "--force"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    while mock.requests().is_empty() && start.elapsed().as_secs() < 10 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(unsafe { libc::kill(child.id() as i32, libc::SIGINT) }, 0);
    let output = child.wait_with_output().unwrap();
    assert_eq!(code(&output), 130, "{}", stderr(&output));
    assert_eq!(read_dir(&dir), local);
}

// Scenario 11, the write failure half through pull itself: a read-only
// goodflows/changes blocks the swap, while files in the change directory
// stay writable, so a pull that wrote in place would change them.
#[test]
fn a_pull_whose_write_fails_leaves_the_directory_as_it_was() {
    // SAFETY: geteuid has no preconditions.
    if unsafe { libc::geteuid() } == 0 {
        return; // Permissions do not stop root.
    }
    use std::os::unix::fs::PermissionsExt;
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let local = read_dir(&dir);
    let state = Shared::default();
    let mut files = change_files("add-login", "approved");
    files.insert("verification.md".into(), "verified\n".into());
    seed(&state, "add-login", &[("approved", files)]);
    let mock = store(state, 50);
    let changes = p.dir.join("goodflows/changes");
    std::fs::set_permissions(&changes, std::fs::Permissions::from_mode(0o555)).unwrap();
    let output = run(&p, &mock, &["change", "pull", "add-login", "--force"]);
    std::fs::set_permissions(&changes, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    assert!(
        stderr(&output).contains("nothing was written"),
        "{}",
        stderr(&output)
    );
    assert_eq!(read_dir(&dir), local);
    let left: Vec<String> = std::fs::read_dir(p.dir.join("goodflows"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != "changes")
        .collect();
    assert!(left.is_empty(), "staging left behind: {left:?}");
}

// D35: a broken record or one naming another change stops push, status
// and pull; new replaces it and delete removes it.
#[test]
fn a_broken_sync_record_stops_push_status_and_pull_and_new_and_delete_replace_it() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let local = read_dir(&dir);
    let state = Shared::default();
    seed(&state, "add-login", &[("approved", local.clone())]);
    let mock = store(state.clone(), 50);
    let record = p.dir.join(".goodflows/changes/add-login.json");
    let other = json!({"id": "other", "version": 1, "branch": "plan", "files": {}}).to_string();
    for broken in ["{not json".to_owned(), other] {
        std::fs::create_dir_all(record.parent().unwrap()).unwrap();
        std::fs::write(&record, &broken).unwrap();
        for args in [
            &["change", "push", "add-login"][..],
            &["change", "status", "add-login"][..],
            &["change", "pull", "add-login"][..],
        ] {
            let output = run(&p, &mock, args);
            assert_eq!(code(&output), 1, "{args:?} {broken}");
            assert!(
                stderr(&output).contains(".goodflows/changes/add-login.json")
                    && stderr(&output).contains("delete it"),
                "{args:?}: {}",
                stderr(&output)
            );
            assert_eq!(read_dir(&dir), local, "{args:?}");
            assert_eq!(std::fs::read_to_string(&record).unwrap(), broken);
        }
    }
    assert!(mock.requests().iter().all(|r| r.method == "GET"));
    assert_eq!(state.lock().unwrap().changes["add-login"].len(), 1);

    let drop = p.dir.join(".goodflows/changes/drop-me.json");
    std::fs::write(&drop, "{not json").unwrap();
    success(&run(
        &p,
        &mock,
        &["change", "new", "drop-me", "--title", "Drop"],
    ));
    let replaced = read_record(&p, "drop-me").unwrap();
    assert_eq!(replaced["id"], "drop-me");
    assert_eq!(replaced["version"], 0);
    std::fs::write(&drop, "{not json").unwrap();
    success(&run(&p, &mock, &["change", "delete", "drop-me", "--yes"]));
    assert!(!drop.exists());
}

// Scenario 12
#[test]
fn delete_needs_yes_and_names_the_linking_change_requests() {
    let p = checkout();
    let state = Shared::default();
    seed(
        &state,
        "add-login",
        &[("approved", change_files("add-login", "approved"))],
    );
    seed(
        &state,
        "drop-me",
        &[("proposed", change_files("drop-me", "proposed"))],
    );
    state
        .lock()
        .unwrap()
        .links
        .insert("add-login".into(), vec![7]);
    let mock = store(state.clone(), 50);

    let output = run(&p, &mock, &["change", "delete", "add-login"]);
    assert_eq!(code(&output), 2);
    assert!(stderr(&output).contains("--yes"), "{}", stderr(&output));
    for args in [
        &["change", "delete", "drop-me", "--yes=false"][..],
        &["change", "delete", "../bad", "--yes"],
        &["change", "show", "../bad"],
        &["change", "moves", "../bad"],
        &["change", "push", "../bad"],
    ] {
        let output = run(&p, &mock, args);
        assert_eq!(code(&output), 2, "{args:?}: {}", stderr(&output));
    }
    assert!(mock.requests().is_empty());

    let output = run(&p, &mock, &["change", "delete", "add-login", "--yes"]);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("#7"), "{}", stderr(&output));
    assert_eq!(mock.requests()[0].method, "DELETE");
    assert_eq!(
        mock.requests()[0].path,
        format!("{PREFIX}/changes/add-login")
    );
    assert!(state.lock().unwrap().changes.contains_key("add-login"));

    let output = run(
        &p,
        &mock,
        &["--json", "change", "delete", "drop-me", "--yes"],
    );
    success(&output);
    let deleted = event(&output);
    assert_eq!(deleted["type"], "change_delete");
    assert_eq!(deleted["id"], "drop-me");
    assert_eq!(code(&run(&p, &mock, &["change", "show", "drop-me"])), 1);
    let text = run(&p, &mock, &["change", "delete", "drop-me", "--yes"]);
    assert_eq!(code(&text), 1);
    assert!(
        stderr(&text).contains("not found (HTTP 404)"),
        "{}",
        stderr(&text)
    );
}

// Scenario 13
#[test]
fn an_older_server_says_it_does_not_store_changes_yet() {
    let p = checkout();
    write_change(&p, "add-login");
    let older = Mock::start(|r: &Request, _| {
        if r.path.starts_with(&format!("{PREFIX}/change-requests")) {
            reply(200, json!({"data": [], "next_cursor": null}))
        } else {
            reply(404, json!({"errors": {"detail": "Not Found"}}))
        }
    });
    for args in [
        &["change", "push", "add-login"][..],
        &["change", "list"][..],
        &["change", "status"][..],
    ] {
        let output = run(&p, &older, args);
        assert_eq!(code(&output), 1, "{args:?}");
        assert!(
            stderr(&output).contains("does not store changes yet"),
            "{}",
            stderr(&output)
        );
    }
    let calls: Vec<String> = older
        .requests()
        .iter()
        .map(|r| format!("{} {}", r.method, r.path.split('?').next().unwrap()))
        .collect();
    // push: its first request, the read of the change, the list, then
    // the change requests probe; list and status: the list, then the
    // probe (D34).
    assert_eq!(
        calls,
        [
            format!("GET {PREFIX}/changes/add-login/versions"),
            format!("GET {PREFIX}/changes/add-login"),
            format!("GET {PREFIX}/changes"),
            format!("GET {PREFIX}/change-requests"),
            format!("GET {PREFIX}/changes"),
            format!("GET {PREFIX}/change-requests"),
            format!("GET {PREFIX}/changes"),
            format!("GET {PREFIX}/change-requests"),
        ]
    );

    // A server with stored changes but not this one: run change new (D18).
    let state = Shared::default();
    let current = store(state.clone(), 50);
    let output = run(&p, &current, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("has no change add-login")
            && stderr(&output).contains("goodflows change new add-login"),
        "{}",
        stderr(&output)
    );
    assert!(posts(&current).is_empty());
    assert!(state.lock().unwrap().meta.is_empty());
    // With a record it is the push itself that is answered 404.
    write_record(&p, "add-login", 0);
    let output = run(&p, &current, &["change", "push", "add-login"]);
    assert!(
        stderr(&output).contains("goodflows change new add-login"),
        "{}",
        stderr(&output)
    );

    // A missing project: the probe fails too, so the 404 stays.
    let missing =
        Mock::start(|_: &Request, _| reply(404, json!({"errors": {"detail": "Not Found"}})));
    let output = run(&p, &missing, &["change", "list"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains(
            r#"change list failed: not found (HTTP 404): {"errors":{"detail":"Not Found"}}"#
        ),
        "{}",
        stderr(&output)
    );
    assert_eq!(missing.requests().len(), 2);

    // show never probes.
    let routes = store(Shared::default(), 50);
    let output = run(&p, &routes, &["change", "show", "no-such-change"]);
    assert_eq!(code(&output), 1);
    assert!(
        !stderr(&output).contains("does not store"),
        "{}",
        stderr(&output)
    );
    assert_eq!(routes.requests().len(), 1);
}

// Scenario 14 and 15
#[test]
fn stored_change_commands_follow_the_change_request_conventions() {
    let p = checkout();
    write_change(&p, "add-login");
    let state = Shared::default();
    let mock = store(state.clone(), 50);
    let commands = [
        (
            &["change", "new", "add-login", "--title", "Sign in"][..],
            "change_new",
        ),
        (&["change", "push", "add-login"][..], "change_push"),
        (&["change", "status"][..], "change_status"),
        (&["change", "status", "add-login"][..], "change_status"),
        (&["change", "list"][..], "change_list"),
        (&["change", "show", "add-login"][..], "change_show"),
        (
            &["change", "show", "add-login", "--version", "1"][..],
            "change_show",
        ),
        (&["change", "versions", "add-login"][..], "change_versions"),
        (
            &["change", "pull", "add-login", "--force"][..],
            "change_pull",
        ),
        (
            &["change", "pull", "add-login", "--version", "1", "--force"][..],
            "change_pull",
        ),
        (
            &["change", "delete", "add-login", "--yes"][..],
            "change_delete",
        ),
    ];
    // Every request of every command goes to the [reporting] project with
    // the key from token_env as a bearer token.
    let each_command = |config: &[&str], env: &[(&str, &str)], key: &str| {
        for (args, kind) in commands {
            let before = mock.requests().len();
            let mut command = p.command();
            command.args(config).arg("--json").args(args);
            for (name, value) in env {
                command.env(name, value);
            }
            let output = command.output().unwrap();
            success(&output);
            let e = event(&output);
            assert_eq!(e["type"], kind);
            assert_eq!(e["schema_version"], 2);
            let sent = &mock.requests()[before..];
            assert!(!sent.is_empty(), "{args:?} sent nothing");
            for r in sent {
                assert!(
                    r.path.starts_with(&format!("{PREFIX}/")),
                    "{args:?}: {}",
                    r.path
                );
                assert_eq!(
                    r.headers["authorization"],
                    format!("Bearer {key}"),
                    "{args:?}"
                );
            }
            if args.contains(&"--version") {
                let path = format!("{PREFIX}/changes/add-login/versions/1");
                assert!(sent.iter().any(|r| r.path == path), "{args:?}");
            }
        }
    };
    each_command(
        &[],
        &[
            ("GOODFLOWS_URL", &mock.url),
            ("GOODFLOWS_API_KEY", "sk_test"),
        ],
        "sk_test",
    );

    // Custom url_env and token_env names are honored, and the default
    // variables are ignored.
    std::fs::write(
        p.dir.join("custom.toml"),
        CONFIG.replace(
            "project = 'goodcases'",
            "project = 'goodcases'\nurl_env = 'STORE_URL'\ntoken_env = 'STORE_KEY'",
        ),
    )
    .unwrap();
    let custom = ["--config", "custom.toml"];
    each_command(
        &custom,
        &[
            ("STORE_URL", &mock.url),
            ("STORE_KEY", "sk_custom"),
            ("GOODFLOWS_URL", "http://127.0.0.1:1"),
            ("GOODFLOWS_API_KEY", "sk_default"),
        ],
        "sk_custom",
    );
    let before = mock.requests().len();
    let output = p
        .command()
        .args(custom)
        .args(["change", "list"])
        .env("STORE_URL", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_default")
        .output()
        .unwrap();
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("STORE_URL and STORE_KEY"),
        "{}",
        stderr(&output)
    );
    assert_eq!(mock.requests().len(), before);
    std::fs::remove_file(p.dir.join("custom.toml")).unwrap();

    // Unreachable server.
    let output = p
        .command()
        .env("GOODFLOWS_URL", "http://127.0.0.1:1")
        .env("GOODFLOWS_API_KEY", "sk_test")
        .args(["--json", "change", "list"])
        .output()
        .unwrap();
    assert_eq!(code(&output), 1);
    assert_eq!(
        event(&output),
        json!({"code": "runtime", "message": "change list failed: could not reach the server", "schema_version": 1, "type": "error"})
    );

    // --config works for the server commands, and not for the offline ones.
    std::fs::rename(p.dir.join("goodflows.toml"), p.dir.join("other.toml")).unwrap();
    success(&run(
        &p,
        &mock,
        &["--config", "other.toml", "change", "list"],
    ));
    let output = p.run(&[
        "--config",
        "other.toml",
        "change",
        "validate",
        "add-login",
        "--local",
    ]);
    assert_eq!(code(&output), 2);
    assert!(stderr(&output).contains("--config cannot be used with change commands"));

    // No goodflows.toml: validate needs none, list exits 2.
    let before = mock.requests().len();
    success(&p.run(&["change", "validate", "add-login", "--local"]));
    let output = run(&p, &mock, &["change", "list"]);
    assert_eq!(code(&output), 2, "{}", stderr(&output));
    assert_eq!(mock.requests().len(), before);
    std::fs::rename(p.dir.join("other.toml"), p.dir.join("goodflows.toml")).unwrap();

    // A run-only flag is a usage error.
    assert_eq!(code(&run(&p, &mock, &["change", "list", "--env", "ci"])), 2);

    // A key that cannot read file contents gets the ordinary 403.
    let forbidden = Mock::start(|r: &Request, _| {
        if r.path.starts_with(&format!("{PREFIX}/changes?")) {
            reply(200, json!({"data": [], "next_cursor": null}))
        } else {
            Reply::Status(403, vec![], String::new())
        }
    });
    success(&run(&p, &forbidden, &["change", "list"]));
    let dir = p.dir.join("goodflows/changes/add-login");
    let local = read_dir(&dir);
    for args in [
        &["change", "show", "add-login", "--file", "change.md"][..],
        &["change", "pull", "add-login", "--force"][..],
    ] {
        let output = run(&p, &forbidden, args);
        assert_eq!(code(&output), 1);
        let name = format!("change {} failed: forbidden (HTTP 403)", args[1]);
        assert!(
            stderr(&output).trim_end().ends_with(&name),
            "{}",
            stderr(&output)
        );
    }
    assert_eq!(read_dir(&dir), local);
}

// add-change-artifacts: artifacts travel with push, show and pull.

/// Bytes a terminal would act on and that are not UTF-8, so a test sees
/// any escaping or text decoding.
const MOCKUP: &[u8] = b"\x89PNG\r\n\x1a\n mockup \x1b[2J \xff\xfe\x00";
const ERROR_SHOT: &[u8] = b"\x89PNG\r\n\x1a\n error screenshot";

fn sha(bytes: &[u8]) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Whether two of `names` differ only in the case of one path component.
/// A case-insensitive filesystem, such as macOS's default, cannot hold
/// both, so a case where they collide can only run where it can.
fn collides_in_case(names: &[&str]) -> bool {
    names.iter().any(|a| {
        names.iter().any(|b| {
            a.split('/')
                .zip(b.split('/'))
                .find(|(x, y)| x != y)
                .is_some_and(|(x, y)| x.eq_ignore_ascii_case(y))
        })
    })
}

fn case_sensitive(dir: &Path) -> bool {
    let probe = dir.join("case-probe");
    std::fs::write(&probe, b"").unwrap();
    let sensitive = !dir.join("CASE-PROBE").exists();
    std::fs::remove_file(probe).unwrap();
    sensitive
}

fn write_artifact(dir: &Path, path: &str, bytes: &[u8]) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

/// `add-login` with `artifacts/login-mockup.png` and `artifacts/bug/error.png`.
fn artifact_change(p: &Project) -> std::path::PathBuf {
    let dir = write_change(p, "add-login");
    write_artifact(&dir, "artifacts/login-mockup.png", MOCKUP);
    write_artifact(&dir, "artifacts/bug/error.png", ERROR_SHOT);
    dir
}

/// Every file under `dir` with its bytes, by relative path.
fn read_bytes(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    files_under(dir)
        .into_iter()
        .map(|path| {
            let relative = path
                .strip_prefix(dir)
                .unwrap()
                .to_string_lossy()
                .into_owned();
            (relative, std::fs::read(&path).unwrap())
        })
        .collect()
}

/// The API and, on another port, the object store its presigned URLs name.
fn stores(state: &Shared) -> (Mock, Mock) {
    let api = store(state.clone(), 50);
    let shared = state.clone();
    // Each PUT holds a moment, so PUTs sent at once would overlap.
    let objects = Mock::start(move |r: &Request, _| {
        if r.method != "PUT" {
            return object_reply(&mut shared.lock().unwrap(), r);
        }
        {
            let mut state = shared.lock().unwrap();
            state.puts_in_flight += 1;
            state.most_puts_in_flight = state.most_puts_in_flight.max(state.puts_in_flight);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        let mut state = shared.lock().unwrap();
        state.puts_in_flight -= 1;
        object_reply(&mut state, r)
    });
    state.lock().unwrap().object_base = Some(objects.url.clone());
    (api, objects)
}

/// The push requests, without the commits.
fn pushes(mock: &Mock) -> Vec<Request> {
    posts(mock)
        .into_iter()
        .filter(|r| r.path.ends_with("/versions"))
        .collect()
}

fn puts(objects: &Mock) -> Vec<Request> {
    objects
        .requests()
        .into_iter()
        .filter(|r| r.method == "PUT")
        .collect()
}

fn downloads(mock: &Mock) -> usize {
    mock.requests()
        .iter()
        .filter(|r| r.path.contains("/artifacts/"))
        .count()
}

/// Stores version 1 of `id` with `artifacts`, their bytes in the object store.
fn seed_artifacts(state: &Shared, id: &str, artifacts: &[(&str, Vec<u8>)]) {
    seed(state, id, &[("approved", change_files(id, "approved"))]);
    let mut state = state.lock().unwrap();
    let mut listed = Vec::new();
    for (path, bytes) in artifacts {
        let digest = sha(bytes);
        listed.push(json!({"path": path, "size": bytes.len(), "content_type": "image/png", "sha256": digest}));
        state
            .types
            .insert(digest.clone(), (bytes.len() as u64, "image/png".into()));
        state.objects.insert(digest, bytes.clone());
    }
    state.changes.get_mut(id).unwrap()[0].artifacts = json!(listed);
}

/// Runs goodflows with stdout on a pseudo-terminal.
fn on_terminal(p: &Project, mock: &Mock, args: &[&str]) -> Output {
    use std::os::fd::FromRawFd;
    let (mut master, mut slave) = (0, 0);
    // SAFETY: openpty writes the two descriptors; the null arguments are optional.
    let opened = unsafe {
        libc::openpty(
            &mut master,
            &mut slave,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    assert_eq!(opened, 0);
    // SAFETY: slave is an open descriptor this test owns.
    let terminal = unsafe { std::fs::File::from_raw_fd(slave) };
    let output = p
        .command()
        .env("GOODFLOWS_URL", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .args(args)
        .stdout(terminal)
        .output()
        .unwrap();
    // SAFETY: master is an open descriptor this test owns.
    unsafe { libc::close(master) };
    output
}

// Scenario 1 of add-change-artifacts
#[test]
fn push_refuses_bad_artifact_paths_and_sends_nothing() {
    let p = checkout();
    let dir = artifact_change(&p);
    let state = fresh();
    let (mock, objects) = stores(&state);
    let long = format!(
        "artifacts/{}/{}/{}.png",
        "a".repeat(200),
        "a".repeat(200),
        "b".repeat(110)
    );
    let cases: [(&[&str], &[&str]); 5] = [
        (&["artifacts/bad name.png"], &["artifacts/bad name.png"]),
        (
            &["artifacts/Login-Mockup.png"],
            &["artifacts/Login-Mockup.png", "artifacts/login-mockup.png"],
        ),
        (
            &["artifacts/Bug/a.png", "artifacts/bug/b.png"],
            &["artifacts/Bug/a.png", "artifacts/bug/b.png"],
        ),
        (&["artifacts/.DS_Store"], &["artifacts/.DS_Store"]),
        (&[&long], &[&long, "512"]),
    ];
    let case_sensitive = case_sensitive(&dir);
    for (extra, named) in cases {
        if !case_sensitive && collides_in_case(named) {
            continue;
        }
        for path in extra {
            write_artifact(&dir, path, b"x");
        }
        let output = run(&p, &mock, &["change", "push", "add-login"]);
        assert_eq!(code(&output), 1, "{extra:?}: {}", stderr(&output));
        for name in named {
            assert!(
                stderr(&output).contains(name),
                "{name}: {}",
                stderr(&output)
            );
        }
        assert!(mock.requests().is_empty(), "{extra:?}");
        assert!(objects.requests().is_empty(), "{extra:?}");
        for path in extra {
            std::fs::remove_file(dir.join(path)).unwrap();
        }
    }
    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    success(&output);
    assert_eq!(event(&output)["version"], 1);
    assert_eq!(puts(&objects).len(), 2);
}

// Scenario 2 of add-change-artifacts
#[test]
fn push_declares_artifacts_and_leaves_the_key_out_without_them() {
    let p = checkout();
    let dir = artifact_change(&p);
    let state = fresh();
    let (mock, _objects) = stores(&state);
    success(&run(&p, &mock, &["--json", "change", "push", "add-login"]));
    let body = pushes(&mock)[0].json();
    assert_eq!(
        body["artifacts"],
        json!([
            {"path": "artifacts/bug/error.png", "size": ERROR_SHOT.len(), "content_type": "image/png", "sha256": sha(ERROR_SHOT)},
            {"path": "artifacts/login-mockup.png", "size": MOCKUP.len(), "content_type": "image/png", "sha256": sha(MOCKUP)},
        ])
    );
    assert_eq!(
        body["files"],
        files_value(&change_files("add-login", "proposed"))
    );
    let show = run(&p, &mock, &["--json", "change", "show", "add-login"]);
    success(&show);
    let shown = event(&show);
    assert_eq!(
        shown["files"],
        files_list(&change_files("add-login", "proposed"))
    );
    assert!(shown["artifacts"].as_array().unwrap().contains(&json!(
        {"path": "artifacts/login-mockup.png", "size": MOCKUP.len(), "content_type": "image/png", "sha256": sha(MOCKUP)}
    )));

    // dirty covers the artifacts.
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "plan"]);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    assert_eq!(
        pushes(&mock).last().unwrap().json()["source"]["dirty"],
        false
    );
    std::fs::write(dir.join("artifacts/login-mockup.png"), b"edited mockup").unwrap();
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    assert_eq!(
        pushes(&mock).last().unwrap().json()["source"]["dirty"],
        true
    );

    // Paths with the same bytes declare one content type: the first path's (D30).
    let twin = write_change(&p, "add-twin");
    write_artifact(&twin, "artifacts/a.bin", b"twin bytes");
    write_artifact(&twin, "artifacts/b.png", b"twin bytes");
    success(&run(&p, &mock, &["change", "push", "add-twin"]));
    let declared = pushes(&mock).last().unwrap().json()["artifacts"].clone();
    for artifact in declared.as_array().unwrap() {
        assert_eq!(
            artifact["content_type"], "application/octet-stream",
            "{declared}"
        );
    }

    // A server without artifacts takes a change without them: no artifacts key.
    let older = fresh();
    older.lock().unwrap().no_artifacts = true;
    let server = store(older.clone(), 50);
    write_change(&p, "plain");
    let output = run(&p, &server, &["--json", "change", "push", "plain"]);
    success(&output);
    assert!(pushes(&server)[0].json().get("artifacts").is_none());
    assert_eq!(older.lock().unwrap().changes["plain"].len(), 1);
}

// Scenario 3 of add-change-artifacts
#[test]
fn show_lists_artifacts_and_writes_one_artifacts_bytes() {
    let p = checkout();
    artifact_change(&p);
    let state = fresh();
    let (mock, objects) = stores(&state);
    success(&run(&p, &mock, &["change", "push", "add-login"]));

    let text = run(&p, &mock, &["change", "show", "add-login"]);
    success(&text);
    let text = stdout(&text);
    for part in [
        "artifacts/login-mockup.png".to_owned(),
        MOCKUP.len().to_string(),
        "image/png".to_owned(),
        sha(MOCKUP),
        "artifacts/bug/error.png".to_owned(),
    ] {
        assert!(text.contains(&part), "{part}: {text}");
    }

    let args = [
        "change",
        "show",
        "add-login",
        "--file",
        "artifacts/login-mockup.png",
    ];
    let output = run(&p, &mock, &args);
    success(&output);
    assert_eq!(output.stdout, MOCKUP);
    let nested = run(
        &p,
        &mock,
        &[
            "change",
            "show",
            "add-login",
            "--version",
            "1",
            "--file",
            "artifacts/bug/error.png",
        ],
    );
    success(&nested);
    assert_eq!(nested.stdout, ERROR_SHOT);

    let (before, fetched) = (mock.requests().len(), objects.requests().len());
    let output = on_terminal(&p, &mock, &args);
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    assert!(stderr(&output).contains("terminal"), "{}", stderr(&output));
    let mut json = vec!["--json"];
    json.extend(args);
    let output = run(&p, &mock, &json);
    assert_eq!(code(&output), 2, "{}", stderr(&output));
    assert!(!output.stdout.windows(MOCKUP.len()).any(|w| w == MOCKUP));
    assert_eq!(event(&output)["type"], "error");
    assert_eq!(mock.requests().len(), before);
    assert_eq!(objects.requests().len(), fetched);

    let missing = run(
        &p,
        &mock,
        &[
            "change",
            "show",
            "add-login",
            "--file",
            "artifacts/nope.png",
        ],
    );
    assert_eq!(code(&missing), 1);
    assert!(
        stderr(&missing).contains("artifacts/nope.png"),
        "{}",
        stderr(&missing)
    );
    assert!(
        stderr(&missing).contains("artifacts/login-mockup.png"),
        "{}",
        stderr(&missing)
    );

    // Bytes that do not match the listing are never written.
    state.lock().unwrap().tamper.insert(sha(MOCKUP));
    let output = run(&p, &mock, &args);
    assert_eq!(code(&output), 1);
    assert!(output.stdout.is_empty());
    assert!(
        stderr(&output).contains("artifacts/login-mockup.png"),
        "{}",
        stderr(&output)
    );
    state.lock().unwrap().tamper.clear();

    // The same bytes under another name keep the type the server stored first.
    let shot = write_change(&p, "add-shot");
    write_artifact(&shot, "artifacts/shot.bin", MOCKUP);
    success(&run(&p, &mock, &["change", "push", "add-shot"]));
    let output = run(&p, &mock, &["--json", "change", "show", "add-shot"]);
    success(&output);
    assert_eq!(event(&output)["artifacts"][0]["path"], "artifacts/shot.bin");
    assert_eq!(event(&output)["artifacts"][0]["content_type"], "image/png");
}

// Scenario 4 of add-change-artifacts
#[test]
fn pull_refuses_a_version_with_a_bad_artifact_path() {
    let p = checkout();
    let config = p.read(".git/config");
    let dir = write_change(&p, "add-login");
    let local = read_bytes(&dir);
    let artifact = |path: &str| json!({"path": path, "size": 1, "content_type": "image/png", "sha256": sha(b"x")});
    let cases: Vec<(Value, Value, &str)> = vec![
        (
            json!([]),
            json!([artifact("artifacts/../../.git/config")]),
            "artifacts/../../.git/config",
        ),
        (
            json!([]),
            json!([artifact("/artifacts/x.png")]),
            "/artifacts/x.png",
        ),
        (
            json!([]),
            json!([artifact("artifacts//x.png")]),
            "artifacts//x.png",
        ),
        (
            json!([]),
            json!([artifact("artifacts/./x.png")]),
            "artifacts/./x.png",
        ),
        (
            json!([]),
            json!([artifact("artifacts/bad name.png")]),
            "artifacts/bad name.png",
        ),
        (
            json!([]),
            json!([artifact("specs/auth/spec.md")]),
            "specs/auth/spec.md",
        ),
        (
            json!([]),
            json!([
                artifact("artifacts/Login.png"),
                artifact("artifacts/login.png")
            ]),
            "artifacts/Login.png",
        ),
        (
            json!([]),
            json!([
                artifact("artifacts/Bug/a.png"),
                artifact("artifacts/bug/b.png")
            ]),
            "artifacts/Bug/a.png",
        ),
        (
            json!([]),
            json!([artifact("artifacts/a.png"), artifact("artifacts/a.png")]),
            "artifacts/a.png",
        ),
        (
            json!([{"path": "artifacts/a.png", "text": "x"}]),
            json!([]),
            "artifacts/a.png",
        ),
        (
            json!([{"path": "artifacts/a.png", "text": "x"}]),
            json!([artifact("artifacts/a.png")]),
            "artifacts/a.png",
        ),
        (
            json!([]),
            json!([{"path": "artifacts/a.png", "size": 1, "content_type": "image/png", "sha256": "ABC"}]),
            "artifacts/a.png",
        ),
        (
            json!([]),
            json!([{"path": "artifacts/a.png", "size": -1, "content_type": "image/png", "sha256": sha(b"x")}]),
            "artifacts/a.png",
        ),
        (
            json!([]),
            json!([{"path": "artifacts/a.png", "content_type": "image/png", "sha256": sha(b"x")}]),
            "artifacts/a.png",
        ),
    ];
    let serving = |texts: Value, artifacts: Value| {
        let mut files = vec![json!({"path": "change.md", "text": "---\nid: add-login\n---\n"})];
        files.extend(texts.as_array().unwrap().iter().cloned());
        let mut data = version_data();
        data["files"] = json!(files);
        data["artifacts"] = artifacts;
        one_version(data)
    };
    for (texts, artifacts, named) in cases {
        let mock = serving(texts, artifacts);
        let output = run(&p, &mock, &["change", "pull", "add-login", "--force"]);
        assert_eq!(code(&output), 1, "{named}: {}", stderr(&output));
        assert!(
            stderr(&output).contains(named),
            "{named}: {}",
            stderr(&output)
        );
        assert_eq!(read_bytes(&dir), local, "{named}");
        assert_eq!(p.read(".git/config"), config);
        // The change read and the versions list; no download.
        assert_eq!(mock.requests().len(), 2, "{named}");
    }

    // A text file under artifacts/ is told to be an artifact, not that a
    // change cannot hold files under artifacts/.
    let mock = serving(json!([{"path": "artifacts/a.png", "text": "x"}]), json!([]));
    let output = run(&p, &mock, &["change", "pull", "add-login", "--force"]);
    assert_eq!(code(&output), 1);
    let error = stderr(&output);
    assert!(error.contains("must be listed as an artifact"), "{error}");
    assert!(!error.contains("a change holds only"), "{error}");

    // An artifact list that is not a list names the command that read it
    // and how to go on.
    let mock = serving(json!([]), json!({"path": "artifacts/a.png"}));
    for (args, command) in [
        (
            &["change", "pull", "add-login", "--force"][..],
            "change pull failed",
        ),
        (
            &["change", "show", "add-login", "--file", "artifacts/a.png"][..],
            "change show failed",
        ),
    ] {
        let output = run(&p, &mock, args);
        assert_eq!(code(&output), 1, "{args:?}");
        let error = stderr(&output);
        assert!(error.contains(command), "{args:?}: {error}");
        assert!(
            error.contains("goodflows change versions add-login"),
            "{args:?}: {error}"
        );
        assert!(stdout(&output).is_empty(), "{args:?}");
    }

    // show --file refuses the whole version when another artifact's
    // listing is bad, and downloads nothing, not even the good one.
    let mock = serving(
        json!([]),
        json!([
            artifact("artifacts/a.png"),
            {"path": "artifacts/b.png", "content_type": "image/png", "sha256": sha(b"x")}
        ]),
    );
    let output = run(
        &p,
        &mock,
        &["change", "show", "add-login", "--file", "artifacts/a.png"],
    );
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    assert!(
        stderr(&output).contains("artifacts/b.png"),
        "{}",
        stderr(&output)
    );
    assert!(stdout(&output).is_empty());
    assert!(mock
        .requests()
        .iter()
        .all(|r| !r.path.contains("/versions/")));
    assert_eq!(read_bytes(&dir), local);
}

// Scenario 5 of add-change-artifacts
#[test]
fn push_uploads_only_missing_artifacts_and_a_failed_upload_resumes() {
    let p = checkout();
    let dir = artifact_change(&p);
    let state = fresh();
    let (mock, objects) = stores(&state);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    let sent: Vec<String> = mock.requests().iter().map(|r| r.path.clone()).collect();
    assert_eq!(sent.len(), 3, "{sent:?}");
    assert_eq!(sent[1], format!("{PREFIX}/changes/add-login/versions"));
    assert!(
        sent[2].starts_with(&format!("{PREFIX}/changes/pushes/")) && sent[2].ends_with("/commit")
    );
    let uploaded = puts(&objects);
    assert_eq!(uploaded.len(), 2);
    for put in &uploaded {
        assert_eq!(put.headers["x-amz-checksum-sha256"], "signed-header-secret");
        assert!(!put.headers.contains_key("authorization"));
        assert!(put.body == MOCKUP || put.body == ERROR_SHOT);
    }
    let versions = || state.lock().unwrap().changes["add-login"].len();
    assert_eq!(versions(), 1);

    // One failed PUT: the others are still tried, and push exits 1 naming it.
    write_artifact(&dir, "artifacts/third.png", b"third");
    write_artifact(&dir, "artifacts/fourth.png", b"fourth");
    state.lock().unwrap().fail_put.insert(sha(b"third"));
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("artifacts/third.png"),
        "{}",
        stderr(&output)
    );
    assert!(
        !stderr(&output).contains("artifacts/fourth.png"),
        "{}",
        stderr(&output)
    );
    assert!(state.lock().unwrap().objects.contains_key(&sha(b"fourth")));
    assert_eq!(versions(), 1);

    // Run again: only the missing one is PUT, and the push is stored.
    state.lock().unwrap().fail_put.clear();
    let before = puts(&objects).len();
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    assert_eq!(puts(&objects).len(), before + 1);
    assert_eq!(puts(&objects).last().unwrap().body, b"third");
    assert_eq!(versions(), 2);

    let commits = |mock: &Mock| {
        mock.requests()
            .iter()
            .filter(|r| r.path.ends_with("/commit"))
            .count()
    };
    let mut n = 0;
    let mut next = |p: &Project| {
        n += 1;
        write_artifact(
            &dir,
            &format!("artifacts/new-{n}.png"),
            format!("new {n}").as_bytes(),
        );
        let _ = p;
    };

    // A commit answered 503 is retried.
    next(&p);
    state.lock().unwrap().commit_replies.extend([
        (503, json!({"errors": {"detail": "unavailable"}})),
        (503, json!({"errors": {"detail": "unavailable"}})),
    ]);
    let before = commits(&mock);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    assert_eq!(commits(&mock), before + 3);
    assert_eq!(versions(), 3);

    // uploads_missing names the paths.
    next(&p);
    state.lock().unwrap().commit_replies.push_back((409, json!({"errors": {"error": "uploads_missing", "detail": "missing", "paths": ["artifacts/a.png"]}})));
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("artifacts/a.png"),
        "{}",
        stderr(&output)
    );

    // A commit 404 says the pending push expired or ended, with no probe.
    next(&p);
    state
        .lock()
        .unwrap()
        .commit_replies
        .push_back((404, json!({"errors": {"detail": "Not Found"}})));
    let before = mock.requests().len();
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("expired or ended"),
        "{}",
        stderr(&output)
    );
    assert!(mock.requests()[before..]
        .iter()
        .all(|r| !r.path.contains("change-requests")));

    // A commit 409 change_archived says the stored change is archived.
    next(&p);
    state.lock().unwrap().commit_replies.push_back((
        409,
        json!({"errors": {"error": "change_archived", "detail": "add-login is archived"}}),
    ));
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("stored change add-login is archived"),
        "{}",
        stderr(&output)
    );

    // An expired pending push is sent again for fresh URLs before a PUT.
    next(&p);
    state.lock().unwrap().expires_at = Some("2000-01-01T00:00:00Z".into());
    let before = pushes(&mock)
        .iter()
        .filter(|r| r.path == format!("{PREFIX}/changes/add-login/versions"))
        .count();
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    let after = pushes(&mock)
        .iter()
        .filter(|r| r.path == format!("{PREFIX}/changes/add-login/versions"))
        .count();
    assert_eq!(after, before + 2);

    // An artifact whose bytes change after push declared them is named, not uploaded.
    next(&p);
    let changed = dir.join(format!("artifacts/new-{}.png", 6));
    state.lock().unwrap().rewrite = Some((changed, b"changed meanwhile".to_vec()));
    let before = puts(&objects).len();
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("artifacts/new-6.png"),
        "{}",
        stderr(&output)
    );
    assert_eq!(puts(&objects).len(), before);
    std::fs::remove_file(dir.join("artifacts/new-6.png")).unwrap();

    // A commit answered 503 every time is sent 6 times, the first and 5
    // retries, then push exits 1.
    next(&p);
    state.lock().unwrap().commit_replies.extend(
        std::iter::repeat_with(|| (503, json!({"errors": {"detail": "unavailable"}}))).take(7),
    );
    let before = commits(&mock);
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    assert_eq!(commits(&mock), before + 6);
    assert_eq!(state.lock().unwrap().commit_replies.len(), 1);
    state.lock().unwrap().commit_replies.clear();
    let stored = versions();

    // A resent push answered 201 ends the push with that answer: no PUT,
    // no commit.
    next(&p);
    {
        let mut state = state.lock().unwrap();
        state.expires_at = Some("2000-01-01T00:00:00Z".into());
        state.uploaded_meanwhile = true;
    }
    let (before_puts, before_commits) = (puts(&objects).len(), commits(&mock));
    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    success(&output);
    let pushed = event(&output);
    assert_eq!(pushed["status"], "created");
    assert_eq!(pushed["artifacts"]["uploaded"], 0);
    assert_eq!(puts(&objects).len(), before_puts);
    assert_eq!(commits(&mock), before_commits);
    assert_eq!(versions(), stored + 1);
    state.lock().unwrap().uploaded_meanwhile = false;

    // With the local clock ahead of the server's, every answer looks
    // expired: push asks for fresh links once, then PUTs and commits.
    next(&p);
    next(&p);
    state.lock().unwrap().always_expired = true;
    let (before_pushes, before_puts) = (pushes(&mock).len(), puts(&objects).len());
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    assert_eq!(pushes(&mock).len(), before_pushes + 2);
    assert_eq!(puts(&objects).len(), before_puts + 2);
    assert_eq!(versions(), stored + 2);
    state.lock().unwrap().always_expired = false;

    // Every PUT ran on its own.
    assert_eq!(state.lock().unwrap().most_puts_in_flight, 1);
}

// Scenario 6 of add-change-artifacts
#[test]
fn push_names_a_full_store_a_size_mismatch_and_a_server_without_artifacts() {
    let p = checkout();
    artifact_change(&p);
    let refused = |state: Shared| {
        let (mock, _objects) = stores(&state);
        let output = run(&p, &mock, &["change", "push", "add-login"]);
        assert_eq!(code(&output), 1, "{}", stderr(&output));
        stderr(&output)
    };
    let full = fresh();
    full.lock().unwrap().push_reply =
        Some((507, json!({"errors": {"detail": "Insufficient Storage"}})));
    let error = refused(full);
    assert!(error.contains("artifact storage is full"), "{error}");
    assert!(!error.contains("server error (HTTP 507)"), "{error}");

    let mismatch = fresh();
    mismatch
        .lock()
        .unwrap()
        .types
        .insert(sha(MOCKUP), (999, "image/png".into()));
    let error = refused(mismatch);
    assert!(error.contains("artifacts/login-mockup.png"), "{error}");
    assert!(error.contains("999"), "{error}");

    let older = fresh();
    older.lock().unwrap().no_artifacts = true;
    let error = refused(older);
    assert!(error.contains("cannot store artifacts"), "{error}");

    let unavailable = fresh();
    unavailable.lock().unwrap().push_reply =
        Some((503, json!({"errors": {"detail": "Service Unavailable"}})));
    let error = refused(unavailable);
    assert!(error.contains("cannot store artifacts"), "{error}");

    // A 503 with retry-after is the object store being briefly unreachable.
    let briefly = fresh();
    {
        let mut state = briefly.lock().unwrap();
        state.push_reply = Some((503, json!({"errors": {"detail": "Service Unavailable"}})));
        state.push_retry_after = Some("1".into());
    }
    let error = refused(briefly);
    assert!(error.contains("object store is unavailable"), "{error}");
    assert!(error.contains("push add-login again"), "{error}");
    assert!(!error.contains("cannot store artifacts"), "{error}");

    let invalid = fresh();
    invalid.lock().unwrap().push_reply = Some((422, json!({"errors": {"files": ["is invalid"]}})));
    let error = refused(invalid);
    assert!(error.contains("request rejected (HTTP 422)"), "{error}");

    // Without artifacts declared, an unknown-field 422 stays the ordinary error.
    write_change(&p, "plain");
    let strict = fresh();
    strict.lock().unwrap().push_reply =
        Some((422, json!({"errors": {"body": ["has an unknown field"]}})));
    let mock = store(strict, 50);
    let output = run(&p, &mock, &["change", "push", "plain"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("request rejected (HTTP 422)"),
        "{}",
        stderr(&output)
    );
    assert!(
        !stderr(&output).contains("cannot store artifacts"),
        "{}",
        stderr(&output)
    );
}

// Scenario 7 of add-change-artifacts
#[test]
fn push_reports_what_it_uploaded() {
    let p = checkout();
    let dir = artifact_change(&p);
    let state = fresh();
    let (mock, _objects) = stores(&state);
    let pushed = |id: &str| {
        let output = run(&p, &mock, &["--json", "change", "push", id]);
        success(&output);
        event(&output)["artifacts"].clone()
    };
    assert_eq!(
        pushed("add-login"),
        json!({"count": 2, "uploaded": 2, "bytes_uploaded": MOCKUP.len() + ERROR_SHOT.len()})
    );
    std::fs::write(dir.join("change.md"), change_md("add-login", "approved")).unwrap();
    assert_eq!(
        pushed("add-login"),
        json!({"count": 2, "uploaded": 0, "bytes_uploaded": 0})
    );
    let text = run(&p, &mock, &["change", "push", "add-login"]);
    success(&text);
    assert!(stdout(&text).contains("0 uploaded"), "{}", stdout(&text));
    assert!(
        stdout(&text).contains("2 already stored"),
        "{}",
        stdout(&text)
    );

    write_change(&p, "plain");
    assert_eq!(
        pushed("plain"),
        json!({"count": 0, "uploaded": 0, "bytes_uploaded": 0})
    );

    let twin = write_change(&p, "add-twin");
    write_artifact(&twin, "artifacts/one.png", b"same bytes");
    write_artifact(&twin, "artifacts/two.png", b"same bytes");
    assert_eq!(
        pushed("add-twin"),
        json!({"count": 2, "uploaded": 2, "bytes_uploaded": b"same bytes".len()})
    );
}

// Scenario 8 of add-change-artifacts
#[test]
fn pull_downloads_checks_and_refuses_tampered_artifacts() {
    let planner = checkout();
    let source = artifact_change(&planner);
    let state = fresh();
    let (mock, _objects) = stores(&state);
    success(&run(&planner, &mock, &["change", "push", "add-login"]));

    let p = checkout();
    let dir = p.dir.join("goodflows/changes/add-login");
    success(&run(&p, &mock, &["change", "pull", "add-login"]));
    assert_eq!(read_bytes(&dir), read_bytes(&source));
    let pulled = read_bytes(&dir);
    let no_staging = || {
        let names: Vec<String> = std::fs::read_dir(p.dir.join("goodflows"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["changes"]);
    };

    // A download whose SHA-256 differs refuses the whole version.
    std::fs::remove_file(dir.join("artifacts/login-mockup.png")).unwrap();
    std::fs::write(dir.join("change.md"), "local edit\n").unwrap();
    let before = read_bytes(&dir);
    state.lock().unwrap().tamper.insert(sha(MOCKUP));
    let output = run(&p, &mock, &["change", "pull", "add-login", "--force"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("artifacts/login-mockup.png"),
        "{}",
        stderr(&output)
    );
    assert_eq!(read_bytes(&dir), before);
    no_staging();
    state.lock().unwrap().tamper.clear();

    // A download longer or shorter than the listing is refused the same way,
    // by pull and by show --file.
    for longer in [true, false] {
        state.lock().unwrap().resize = Some(longer);
        let output = run(&p, &mock, &["change", "pull", "add-login", "--force"]);
        assert_eq!(code(&output), 1, "longer {longer}");
        assert!(
            stderr(&output).contains("artifacts/login-mockup.png"),
            "longer {longer}: {}",
            stderr(&output)
        );
        assert!(stdout(&output).is_empty(), "longer {longer}");
        assert_eq!(read_bytes(&dir), before, "longer {longer}");
        no_staging();
        let shown = run(
            &p,
            &mock,
            &[
                "change",
                "show",
                "add-login",
                "--file",
                "artifacts/login-mockup.png",
            ],
        );
        assert_eq!(code(&shown), 1, "longer {longer}");
        assert!(
            stderr(&shown).contains("artifacts/login-mockup.png"),
            "longer {longer}: {}",
            stderr(&shown)
        );
        assert!(shown.stdout.is_empty(), "longer {longer}");
    }
    state.lock().unwrap().resize = None;
    success(&run(&p, &mock, &["change", "pull", "add-login", "--force"]));
    assert_eq!(read_bytes(&dir), pulled);

    // A local artifact that differs needs --force, which restores it.
    std::fs::write(dir.join("artifacts/login-mockup.png"), b"local mockup").unwrap();
    let before = read_bytes(&dir);
    let output = run(&p, &mock, &["change", "pull", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("artifacts/login-mockup.png"),
        "{}",
        stderr(&output)
    );
    assert_eq!(read_bytes(&dir), before);
    let fetched = downloads(&mock);
    success(&run(&p, &mock, &["change", "pull", "add-login", "--force"]));
    assert_eq!(read_bytes(&dir), pulled);
    // Only the artifact that differed was downloaded; the matching one was kept.
    assert_eq!(downloads(&mock), fetched + 1);

    // A local artifact the version lacks needs --force, which deletes it.
    write_artifact(&dir, "artifacts/mine.png", b"mine");
    let output = run(&p, &mock, &["change", "pull", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("artifacts/mine.png"),
        "{}",
        stderr(&output)
    );
    success(&run(&p, &mock, &["change", "pull", "add-login", "--force"]));
    assert_eq!(read_bytes(&dir), pulled);

    // Every local file matching: nothing is downloaded.
    let fetched = downloads(&mock);
    let output = run(&p, &mock, &["--json", "change", "pull", "add-login"]);
    success(&output);
    assert_eq!(downloads(&mock), fetched);
    no_staging();
}

/// The peak resident memory of `goodflows args`, in KiB.
// wait4 reaps the child, which std's wait cannot do while reading its rusage.
#[allow(clippy::zombie_processes)]
fn peak_kib(p: &Project, mock: &Mock, args: &[&str]) -> i64 {
    let child = p
        .command()
        .env("GOODFLOWS_URL", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .args(args)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    let mut status = 0;
    // SAFETY: rusage is plain data that wait4 fills in for this child.
    let mut usage: libc::rusage = unsafe { std::mem::zeroed() };
    let waited = unsafe { libc::wait4(child.id() as i32, &mut status, 0, &mut usage) };
    assert_eq!(waited, child.id() as i32);
    assert!(
        libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0,
        "{args:?}"
    );
    // macOS reports ru_maxrss in bytes, Linux in KiB.
    if cfg!(target_os = "macos") {
        usage.ru_maxrss / 1024
    } else {
        usage.ru_maxrss
    }
}

// Scenario 8, step 5 of add-change-artifacts
#[test]
fn pull_holds_at_most_one_artifact_in_memory() {
    const SIZE: usize = 50 * 1024 * 1024;
    let p = checkout();
    let state = Shared::default();
    let big: Vec<(&str, Vec<u8>)> = ["a", "b", "c"]
        .iter()
        .zip(*b"abc")
        .map(|(_, fill)| vec![fill; SIZE])
        .zip(["artifacts/a.mp4", "artifacts/b.mp4", "artifacts/c.mp4"])
        .map(|(bytes, path)| (path, bytes))
        .collect();
    seed_artifacts(&state, "add-big", &big);
    drop(big);
    seed(
        &state,
        "plain",
        &[("approved", change_files("plain", "approved"))],
    );
    let (mock, _objects) = stores(&state);
    let baseline = peak_kib(&p, &mock, &["change", "pull", "plain"]);
    let pulled = peak_kib(&p, &mock, &["change", "pull", "add-big"]);
    let dir = p.dir.join("goodflows/changes/add-big/artifacts");
    for name in ["a.mp4", "b.mp4", "c.mp4"] {
        assert_eq!(
            std::fs::metadata(dir.join(name)).unwrap().len(),
            SIZE as u64
        );
    }
    assert!(
        pulled - baseline < 2 * (SIZE as i64 / 1024),
        "peak {pulled} KiB against a baseline of {baseline} KiB"
    );
}

// Scenario 5 of add-change-artifacts: push holds one artifact at a time.
#[test]
fn push_holds_at_most_one_artifact_in_memory() {
    const SIZE: usize = 50 * 1024 * 1024;
    let p = checkout();
    write_change(&p, "plain");
    let dir = write_change(&p, "add-big");
    for (name, fill) in [("a.mp4", b'a'), ("b.mp4", b'b'), ("c.mp4", b'c')] {
        write_artifact(&dir, &format!("artifacts/{name}"), &vec![fill; SIZE]);
    }
    let state = fresh();
    let (mock, objects) = stores(&state);
    let baseline = peak_kib(&p, &mock, &["change", "push", "plain"]);
    let pushed = peak_kib(&p, &mock, &["change", "push", "add-big"]);
    assert_eq!(puts(&objects).len(), 3);
    assert_eq!(state.lock().unwrap().changes["add-big"].len(), 1);
    assert!(
        pushed - baseline < 2 * (SIZE as i64 / 1024),
        "peak {pushed} KiB against a baseline of {baseline} KiB"
    );
}

// Scenario 9 of add-change-artifacts
#[test]
fn downloads_follow_one_redirect_without_the_key() {
    let planner = checkout();
    artifact_change(&planner);
    let state = fresh();
    let (mock, objects) = stores(&state);
    success(&run(&planner, &mock, &["change", "push", "add-login"]));

    let p = checkout();
    let dir = p.dir.join("goodflows/changes/add-login");
    success(&run(&p, &mock, &["change", "pull", "add-login"]));
    let gets: Vec<Request> = objects
        .requests()
        .into_iter()
        .filter(|r| r.method == "GET")
        .collect();
    assert_eq!(gets.len(), 2);
    assert!(gets
        .iter()
        .all(|r| !r.headers.contains_key("authorization")));
    let pulled = read_bytes(&dir);

    // A second redirect is not followed.
    let target = objects.url.clone();
    let again = Mock::start(move |r: &Request, _| {
        Reply::Status(
            302,
            vec![("location".into(), format!("{target}{}", r.path))],
            String::new(),
        )
    });
    std::fs::remove_file(dir.join("artifacts/login-mockup.png")).unwrap();
    let before = read_bytes(&dir);
    // Each error names the artifact and its version and says what to do,
    // never the link, nor a JSON body sent with a refused redirect.
    let leaked = r#"{"url": "http://example.com/leak?X-Amz-Signature=presigned-secret"}"#;
    for (base, body) in [
        (again.url.clone(), None),
        ("http://example.com".to_owned(), None),
        ("http://example.com".to_owned(), Some(leaked.to_owned())),
    ] {
        {
            let mut state = state.lock().unwrap();
            state.object_base = Some(base.clone());
            state.redirect_body = body;
        }
        let output = run(&p, &mock, &["change", "pull", "add-login", "--force"]);
        assert_eq!(code(&output), 1, "{base}");
        assert_eq!(read_bytes(&dir), before);
        let shown = run(
            &p,
            &mock,
            &[
                "change",
                "show",
                "add-login",
                "--file",
                "artifacts/login-mockup.png",
            ],
        );
        assert_eq!(code(&shown), 1, "{base}");
        assert!(stdout(&shown).is_empty(), "{base}");
        for (command, output) in [("change pull", &output), ("change show", &shown)] {
            let error = stderr(output);
            for expected in [
                command,
                "redirect not followed",
                "artifacts/login-mockup.png of version 1 of stored change add-login",
                "object store settings",
            ] {
                assert!(error.contains(expected), "{base}: {expected:?} in {error}");
            }
            for secret in [
                "example.com",
                "presigned-secret",
                "object-store",
                again.url.as_str(),
            ] {
                assert!(!error.contains(secret), "{base}: {secret:?} in {error}");
            }
        }
    }
    state.lock().unwrap().redirect_body = None;
    assert!(again
        .requests()
        .iter()
        .all(|r| !r.headers.contains_key("authorization")));
    state.lock().unwrap().object_base = Some(objects.url.clone());

    // A 2xx from the download route is not a redirect: nothing is written,
    // and the error names the artifact, its version and the change.
    state.lock().unwrap().download_body = Some("not the artifact".to_owned());
    let fetched = objects.requests().len();
    let output = run(&p, &mock, &["change", "pull", "add-login", "--force"]);
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    assert_eq!(read_bytes(&dir), before);
    let shown = run(
        &p,
        &mock,
        &[
            "change",
            "show",
            "add-login",
            "--file",
            "artifacts/login-mockup.png",
        ],
    );
    assert_eq!(code(&shown), 1, "{}", stderr(&shown));
    assert!(stdout(&shown).is_empty());
    for (command, output) in [("change pull", &output), ("change show", &shown)] {
        let error = stderr(output);
        for expected in [
            command,
            "HTTP 200 without a redirect",
            "artifacts/login-mockup.png of version 1 of stored change add-login",
            "GOODFLOWS_URL",
        ] {
            assert!(error.contains(expected), "{expected:?} in {error}");
        }
        assert!(!error.contains("not the artifact"), "{error}");
    }
    assert_eq!(objects.requests().len(), fetched);
    state.lock().unwrap().download_body = None;

    success(&run(&p, &mock, &["change", "pull", "add-login", "--force"]));
    assert_eq!(read_bytes(&dir), pulled);

    // Other routes still follow no redirect.
    let elsewhere = objects.url.clone();
    let redirecting = Mock::start(move |_: &Request, _| {
        Reply::Status(
            302,
            vec![("location".into(), format!("{elsewhere}/x"))],
            String::new(),
        )
    });
    let output = run(&p, &redirecting, &["change", "show", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("redirect not followed"),
        "{}",
        stderr(&output)
    );

    // An upload URL on plain http to a remote host is refused, unprinted.
    write_artifact(
        &planner.dir.join("goodflows/changes/add-login"),
        "artifacts/new.png",
        b"new",
    );
    state.lock().unwrap().object_base = Some("http://example.com".into());
    let output = run(&planner, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("artifacts/new.png"),
        "{}",
        stderr(&output)
    );
    assert!(
        !stderr(&output).contains("example.com"),
        "{}",
        stderr(&output)
    );
    assert_eq!(state.lock().unwrap().changes["add-login"].len(), 1);
}

// Scenario 10 of add-change-artifacts
#[test]
fn presigned_urls_never_appear_in_output() {
    let planner = checkout();
    let source = artifact_change(&planner);
    let state = fresh();
    let (mock, objects) = stores(&state);
    let host = objects.url.trim_start_matches("http://").to_owned();
    let secrets = [
        host.as_str(),
        "presigned-secret",
        "signed-header-secret",
        "X-Amz",
        "object-store/",
    ];
    let p = checkout();
    let dir = p.dir.join("goodflows/changes/add-login");
    let mut n = 0;
    for fail in [false, true] {
        for json in [false, true] {
            n += 1;
            {
                let mut s = state.lock().unwrap();
                s.fail_download = fail;
                s.fail_put.clear();
            }
            write_artifact(
                &source,
                &format!("artifacts/run-{n}.png"),
                format!("run {n}").as_bytes(),
            );
            if fail {
                state
                    .lock()
                    .unwrap()
                    .fail_put
                    .insert(sha(format!("run {n}").as_bytes()));
            }
            let flag: &[&str] = if json { &["--json"] } else { &[] };
            let push: Vec<&str> = flag
                .iter()
                .copied()
                .chain(["change", "push", "add-login"])
                .collect();
            let output = run(&planner, &mock, &push);
            assert_eq!(code(&output) == 0, !fail, "{}", stderr(&output));
            let mut seen = vec![stdout(&output) + &stderr(&output)];
            if fail {
                assert!(seen[0].contains("object store"), "{}", seen[0]);
                // Store it for the downloads below.
                state.lock().unwrap().fail_put.clear();
                success(&run(&planner, &mock, &["change", "push", "add-login"]));
            }
            let _ = std::fs::remove_dir_all(&dir);
            let pull: Vec<&str> = flag
                .iter()
                .copied()
                .chain(["change", "pull", "add-login", "--force"])
                .collect();
            let output = run(&p, &mock, &pull);
            assert_eq!(code(&output) == 0, !fail, "{}", stderr(&output));
            seen.push(stdout(&output) + &stderr(&output));
            if fail {
                assert!(seen[1].contains("object store"), "{}", seen[1]);
            }
            let show: Vec<&str> = flag
                .iter()
                .copied()
                .chain([
                    "change",
                    "show",
                    "add-login",
                    "--file",
                    "artifacts/login-mockup.png",
                ])
                .collect();
            let output = run(&p, &mock, &show);
            seen.push(String::from_utf8_lossy(&output.stdout).into_owned() + &stderr(&output));
            for text in seen {
                for secret in secrets {
                    assert!(!text.contains(secret), "{secret} in {text}");
                }
            }
        }
    }
}

// Scenario 15 of add-change-artifacts
#[test]
fn a_public_key_cannot_download_artifacts() {
    let planner = checkout();
    artifact_change(&planner);
    let state = fresh();
    let (mock, _objects) = stores(&state);
    success(&run(&planner, &mock, &["change", "push", "add-login"]));
    state.lock().unwrap().forbid_downloads = true;
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let local = read_bytes(&dir);
    let output = run(&p, &mock, &["change", "pull", "add-login", "--force"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("change pull failed: forbidden (HTTP 403)"),
        "{}",
        stderr(&output)
    );
    assert_eq!(read_bytes(&dir), local);
    let output = run(
        &p,
        &mock,
        &[
            "change",
            "show",
            "add-login",
            "--file",
            "artifacts/login-mockup.png",
        ],
    );
    assert_eq!(code(&output), 1);
    assert!(output.stdout.is_empty());
    assert!(
        stderr(&output).contains("change show failed: forbidden (HTTP 403)"),
        "{}",
        stderr(&output)
    );
}

// add-change-artifacts: change validate checks artifact citations.

/// `add-login`'s `qa-scenarios.md` with `cited` added to its one scenario's steps.
fn cite(dir: &Path, cited: &str) {
    let text = qa("add-login").replace("Sign in.\n\n- Expect", &format!("{cited}\n\n- Expect"));
    std::fs::write(dir.join("qa-scenarios.md"), text).unwrap();
}

/// The errors and warnings `change validate --json` reports for `add-login`.
fn validation(p: &Project, mock: &Mock) -> (i32, Vec<String>, Vec<String>) {
    let output = run(
        p,
        mock,
        &["--json", "change", "validate", "add-login", "--local"],
    );
    let event = event(&output);
    let strings = |key: &str| -> Vec<String> {
        event["files"][0][key]
            .as_array()
            .unwrap()
            .iter()
            .map(|e| match e["path"].as_str() {
                Some(path) => format!("{path}: {}", e["message"].as_str().unwrap()),
                None => e["message"].as_str().unwrap().to_owned(),
            })
            .collect()
    };
    (code(&output), strings("errors"), strings("warnings"))
}

#[test]
fn validate_checks_citations_and_skips_artifacts_for_leftover_markers() {
    let p = checkout();
    let dir = artifact_change(&p);
    let mock = Mock::start(|_: &Request, _| Reply::Status(500, vec![], String::new()));
    let mockup = format!("artifacts/login-mockup.png#sha256={}", sha(MOCKUP));
    let error = format!("artifacts/bug/error.png#sha256={}", sha(ERROR_SHOT));
    let good = format!("Match `{mockup}` and reproduce ({error}).");
    cite(&dir, &good);
    assert_eq!(validation(&p, &mock), (0, vec![], vec![]));

    // A changed byte: the error prints the citation with the new SHA-256.
    let mut changed = MOCKUP.to_vec();
    changed[9] ^= 1;
    write_artifact(&dir, "artifacts/login-mockup.png", &changed);
    let (status, errors, _) = validation(&p, &mock);
    assert_eq!(status, 1);
    assert_eq!(errors.len(), 1, "{errors:?}");
    let fixed = format!("artifacts/login-mockup.png#sha256={}", sha(&changed));
    assert!(errors[0].contains(&mockup), "{errors:?}");
    assert!(errors[0].contains(&fixed), "{errors:?}");

    // A stale citation no longer stops push: the server validates it (D20).
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    assert!(stderr(&output).contains("HTTP 500"), "{}", stderr(&output));
    let pushed = mock.requests().len();
    assert!(pushed > 0);
    write_artifact(&dir, "artifacts/login-mockup.png", MOCKUP);

    // A missing file and a malformed citation are one error each, also in a
    // code fence and with trailing punctuation the token grammar keeps.
    let missing = format!("artifacts/missing.png#sha256={}", "a".repeat(64));
    let cases = [
        format!("{good} Cite `{missing}`."),
        format!("{good} Cite artifacts/login-mockup.png#sha256=abc here."),
        format!("{good}\n\n```\n{mockup}.\n```"),
        format!("{good} See artifacts/.hidden.png#sha256={}", sha(MOCKUP)),
        format!(
            "{good} See artifacts/login-mockup.png#sha256={}",
            sha(MOCKUP).to_uppercase()
        ),
    ];
    let named = [
        missing.clone(),
        "artifacts/login-mockup.png#sha256=abc".to_owned(),
        format!("{mockup}."),
        format!("artifacts/.hidden.png#sha256={}", sha(MOCKUP)),
        sha(MOCKUP).to_uppercase(),
    ];
    for (case, name) in cases.iter().zip(named) {
        cite(&dir, case);
        let (status, errors, _) = validation(&p, &mock);
        assert_eq!(status, 1, "{case}");
        assert_eq!(errors.len(), 1, "{case}: {errors:?}");
        assert!(errors[0].contains(&name), "{name}: {errors:?}");
    }
    cite(
        &dir,
        &format!("{good} Cite `{missing}` and artifacts/login-mockup.png#sha256=abc"),
    );
    assert_eq!(validation(&p, &mock).1.len(), 2);

    // Square and angle brackets and both quotes end a token too.
    let wrong = format!("artifacts/login-mockup.png#sha256={}", "0".repeat(64));
    for (open, close) in [("[", "]"), ("<", ">"), ("\"", "\""), ("'", "'")] {
        cite(&dir, &format!("{good} See {open}{mockup}{close}."));
        assert_eq!(validation(&p, &mock), (0, vec![], vec![]), "{open}{close}");
        cite(&dir, &format!("{good} See {open}{wrong}{close}."));
        let (status, errors, _) = validation(&p, &mock);
        assert_eq!(status, 1, "{open}{close}");
        assert_eq!(errors.len(), 1, "{open}{close}: {errors:?}");
        assert!(errors[0].contains(&wrong), "{open}{close}: {errors:?}");
        assert!(
            !errors[0].contains(&format!("{wrong}{close}")),
            "{open}{close}: {errors:?}"
        );
    }

    // The front matter is not read for citations.
    let text = qa("add-login").replace(
        "specs: uncommitted",
        &format!("specs: uncommitted\n# {missing}"),
    );
    std::fs::write(dir.join("qa-scenarios.md"), text).unwrap();
    assert_eq!(validation(&p, &mock).0, 0);

    // An uncited artifact holding a leftover marker is neither an error nor a warning.
    cite(&dir, &good);
    write_artifact(&dir, "artifacts/notes.txt", b"TODO: TBD\n");
    write_artifact(&dir, "artifacts/logs/run.md", b"# TBD\n");
    assert_eq!(validation(&p, &mock), (0, vec![], vec![]));
    let marker = change_md("add-login", "proposed").replace("People sign in.", "TODO");
    std::fs::write(dir.join("change.md"), marker).unwrap();
    assert_eq!(
        validation(&p, &mock).0,
        1,
        "the marker check still reads change.md"
    );
    std::fs::write(dir.join("change.md"), change_md("add-login", "proposed")).unwrap();

    // Each path push refuses is an error naming it.
    let long = format!("artifacts/{}/{}.png", "a".repeat(250), "b".repeat(250));
    let refused: [&[&str]; 4] = [
        &["artifacts/.DS_Store"],
        &[&long],
        &["artifacts/Login-Mockup.png"],
        &["artifacts/Bug/a.png"],
    ];
    let named: [&[&str]; 4] = [
        &["artifacts/.DS_Store"],
        &[&long],
        &["artifacts/Login-Mockup.png", "artifacts/login-mockup.png"],
        &["artifacts/Bug/a.png", "artifacts/bug/error.png"],
    ];
    let case_sensitive = case_sensitive(&dir);
    for (paths, names) in refused.iter().zip(named) {
        if !case_sensitive && collides_in_case(names) {
            continue;
        }
        for path in *paths {
            write_artifact(&dir, path, b"x");
        }
        let (status, errors, _) = validation(&p, &mock);
        assert_eq!(status, 1, "{paths:?}");
        assert_eq!(errors.len(), names.len(), "{paths:?}: {errors:?}");
        for name in names {
            assert!(
                errors.iter().any(|e| e.contains(&format!("{name}:"))),
                "{name}: {errors:?}"
            );
        }
        for path in *paths {
            std::fs::remove_file(dir.join(path)).unwrap();
        }
    }
    assert_eq!(mock.requests().len(), pushed);
}

const THREAD: &str = "https://ampcode.com/threads/T-3bb6cad7-8c04-413a-b23c-5fca67cd4f7b";

/// `change.md` of `id` with `links: <yaml>` added to its front matter.
fn with_links(id: &str, note: &str, yaml: &str) -> String {
    change_md(id, note).replace(
        "left_to_builder: [The form]\n",
        &format!("left_to_builder: [The form]\nlinks: {yaml}\n"),
    )
}

// QA scenarios 1, 2 and 6 (add-change-links)
#[test]
fn links_are_pushed_shown_and_checked_before_sending() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);

    // Without links, show says nothing about them and the JSON carries null.
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    let text = run(&p, &mock, &["change", "show", "add-login"]);
    success(&text);
    let text = stdout(&text);
    for word in ["Tickets", "Threads", "Links", "links"] {
        assert!(!text.contains(word), "{word}: {text}");
    }
    let shown = run(&p, &mock, &["--json", "change", "show", "add-login"]);
    success(&shown);
    assert_eq!(event(&shown)["links"], Value::Null);

    // A token URL is named by position and never echoed, in text or JSON,
    // nor when it is a key YAML finds repeated.
    for (yaml, at) in [
        (
            r#"{threads: ["https://ampcode.com/threads/T-x?token=s3cret#m"]}"#,
            "links.threads[0]",
        ),
        (
            r#"{threads: [{"https://h/x?t=s3cret": 1, "https://h/x?t=s3cret": 2}]}"#,
            "links.threads[0] repeats a key",
        ),
        (
            r#"{"https://h/x?t=s3cret": [1], "https://h/x?t=s3cret": [2]}"#,
            "links repeats a key",
        ),
    ] {
        std::fs::write(
            dir.join("change.md"),
            with_links("add-login", "proposed", yaml),
        )
        .unwrap();
        let before = mock.requests().len();
        for output in [
            p.run(&["change", "validate", "add-login", "--local"]),
            p.run(&["change", "validate", "add-login", "--json", "--local"]),
            run(&p, &mock, &["change", "push", "add-login"]),
            run(&p, &mock, &["--json", "change", "push", "add-login"]),
        ] {
            assert_eq!(code(&output), 1);
            let all = format!("{}{}", stdout(&output), stderr(&output));
            assert!(all.contains(at), "{yaml}: {all}");
            assert!(!all.contains("s3cret"), "{yaml}: {all}");
        }
        assert_eq!(mock.requests().len(), before);
    }

    // Malformed links: push exits 1 and sends nothing.
    std::fs::write(
        dir.join("change.md"),
        with_links("add-login", "proposed", r#"{tickets: ["GOO,2"]}"#),
    )
    .unwrap();
    let before = mock.requests().len();
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("links.tickets[0]"),
        "{}",
        stderr(&output)
    );
    assert_eq!(mock.requests().len(), before);
    assert_eq!(state.lock().unwrap().changes["add-login"].len(), 1);

    // Well-formed links validate, push, and come back from show.
    let links = format!(r#"{{tickets: ["GOO-291", "eng-7"], threads: ["{THREAD}"]}}"#);
    std::fs::write(
        dir.join("change.md"),
        with_links("add-login", "proposed", &links),
    )
    .unwrap();
    success(&p.run(&["change", "validate", "add-login", "--local"]));
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    let shown = run(&p, &mock, &["--json", "change", "show", "add-login"]);
    success(&shown);
    assert_eq!(
        event(&shown)["links"],
        json!({"tickets": ["GOO-291", "eng-7"], "threads": [THREAD]})
    );
    let text = run(&p, &mock, &["change", "show", "add-login"]);
    success(&text);
    let text = stdout(&text);
    for part in ["GOO-291", "eng-7", THREAD] {
        assert!(text.contains(part), "{part}: {text}");
    }
    // An older version without links still shows none.
    let old = run(
        &p,
        &mock,
        &["change", "show", "add-login", "--version", "1"],
    );
    success(&old);
    assert!(!stdout(&old).contains("GOO-291"), "{}", stdout(&old));
}

// The invalid cases of the run record contract's links.json, and what only
// YAML can write.
#[test]
fn malformed_links_are_named_by_position() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let mock = Mock::start(|_: &Request, _| not_found());
    let check = |yaml: &str| {
        std::fs::write(
            dir.join("change.md"),
            with_links("add-login", "proposed", yaml),
        )
        .unwrap();
        validation(&p, &mock)
    };
    let fixture =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/workflow-runs/links.json");
    let fixture: Value = serde_json::from_slice(&std::fs::read(fixture).unwrap()).unwrap();
    for yaml in [
        fixture["record"]["links"].to_string(),
        format!(
            r#"{{tickets: [GOO-1, "291", "0", "+7", "{}"], threads: ["https://[::1]:8443/a,b"]}}"#,
            "G".repeat(64)
        ),
    ] {
        assert_eq!(check(&yaml), (0, vec![], vec![]), "{yaml}");
    }

    let mut cases: Vec<(String, String)> = fixture["invalid"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| (c["links"].to_string(), c["path"].as_str().unwrap().into()))
        .collect();
    assert!(!cases.is_empty());
    let long_ticket = format!("{{tickets: [{}]}}", "G".repeat(65));
    let long_thread = format!(r#"{{threads: ["https://h.example/{}"]}}"#, "a".repeat(2048));
    for (yaml, path) in [
        ("", "links"),
        ("[GOO-1]", "links"),
        ("{s3cret: [1]}", "links"),
        ("{tickets: null}", "links.tickets"),
        ("{tickets: []}", "links.tickets"),
        ("{threads: 7}", "links.threads"),
        ("{tickets: [GOO-1, 291]}", "links.tickets[1]"),
        ("{tickets: [0x1F]}", "links.tickets[0]"),
        ("{tickets: [True]}", "links.tickets[0]"),
        ("{tickets: [~]}", "links.tickets[0]"),
        ("{tickets: [-01]}", "links.tickets[0]"),
        (r#"{tickets: ["+00"]}"#, "links.tickets[0]"),
        ("{tickets: [1.5]}", "unsupported front matter:"),
        (&long_ticket, "links.tickets[0]"),
        (&long_thread, "links.threads[0]"),
        (
            r#"{threads: ["https://u:s3cret@h.example/x"]}"#,
            "links.threads[0]",
        ),
        (
            r#"{threads: ["https://h/s3cret", "https://h/s3cret"]}"#,
            "links.threads[1]",
        ),
        (
            "{tickets: [GOO-1, -99999999999999999999999]}",
            "the front matter is not valid YAML: links.tickets[1] holds a number too large",
        ),
        (
            "{tickets: [{99999999999999999999999: k}]}",
            "the front matter is not valid YAML: links.tickets[0] holds a number too large",
        ),
        (
            "{tickets: [[99999999999999999999999]]}",
            "the front matter is not valid YAML: links.tickets[0] cannot be",
        ),
    ] {
        cases.push((yaml.into(), path.into()));
    }
    for (yaml, path) in cases {
        let (status, errors, _) = check(&yaml);
        assert_eq!((status, errors.len()), (1, 1), "{yaml}: {errors:?}");
        assert!(
            errors[0].starts_with(&format!("change.md: {path} ")),
            "{yaml}: {errors:?}"
        );
        for hidden in ["s3cret", "99999"] {
            assert!(!errors[0].contains(hidden), "{yaml}: {errors:?}");
        }
    }

    // A summary's links follow the same rules.
    for (url, valid) in [
        (THREAD, true),
        ("https://AmpCode.com:443/threads/T-x", false),
    ] {
        std::fs::write(
            p.dir.join("summary.md"),
            format!("---\nformat: goodflows-change-summary/1\nid: add-login\ntitle: Sign in\nproject: goodcases\nversion: 3\narchived_at: 2026-01-02T10:00:00Z\ncapabilities: [auth]\nlinks: {{threads: [\"{url}\"]}}\n---\n\nRead it.\n"),
        )
        .unwrap();
        let output = p.run(&["--json", "cr", "validate", "summary.md"]);
        assert_eq!(code(&output), i32::from(!valid), "{}", stdout(&output));
        let errors = event(&output)["files"][0]["errors"].to_string();
        assert_eq!(errors.contains("links.threads[0]"), !valid, "{errors}");
    }
}

// sync-changes-with-server: change validate accepts only goodflows-change/2.

#[test]
fn validate_accepts_only_goodflows_change_2() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let mock = Mock::start(|_: &Request, _| Reply::Status(500, vec![], String::new()));
    let two = "---\nformat: goodflows-change/2\nid: add-login\nsize: small\ndoor: two_way\ncapabilities: [auth]\ndepends_on: []\ngoals: [{id: G1, text: Sign in}]\nnon_goals: []\nanti_goals: []\ndecisions: []\nleft_to_builder: [The form]\n---\n\n## Why\n\nPeople sign in.\n";
    std::fs::write(dir.join("change.md"), two).unwrap();
    assert_eq!(validation(&p, &mock), (0, vec![], vec![]));

    // A status key, a goodflows-change/1 file with or without status, and
    // any other format each fail with the same advice.
    let advice = "drop status and set format: goodflows-change/2";
    for text in [
        two.replace("size: small", "status: proposed\nsize: small"),
        two.replace("goodflows-change/2", "goodflows-change/1"),
        two.replace("goodflows-change/2", "goodflows-change/1")
            .replace("size: small", "status: approved\nsize: small"),
        two.replace("goodflows-change/2", "goodflows-change/3"),
    ] {
        std::fs::write(dir.join("change.md"), &text).unwrap();
        let (status, errors, _) = validation(&p, &mock);
        assert_eq!(status, 1, "{text}");
        assert!(errors.iter().any(|e| e.contains(advice)), "{errors:?}");
        let status_error = errors.iter().any(|e| e.contains("status"));
        assert!(status_error, "{errors:?}");
    }
    let output = run(&p, &mock, &["change", "validate", "add-login", "--local"]);
    assert_eq!(code(&output), 1);
    assert!(
        format!("{}{}", stdout(&output), stderr(&output)).contains(advice),
        "{}",
        stderr(&output)
    );
    assert!(mock.requests().is_empty());
}

/// D31: every change in flight in this repository is goodflows-change/2.
#[test]
fn every_active_change_in_this_repository_is_goodflows_change_2() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("goodflows/changes");
    let mut seen = 0;
    for entry in std::fs::read_dir(&root).unwrap() {
        let entry = entry.unwrap();
        if entry.file_name() == "archive" || !entry.path().is_dir() {
            continue;
        }
        let text = std::fs::read_to_string(entry.path().join("change.md")).unwrap();
        let front = text.split("\n---\n").next().unwrap();
        assert!(
            front.lines().any(|l| l == "format: goodflows-change/2"),
            "{:?} is not goodflows-change/2",
            entry.file_name()
        );
        assert!(
            !front.lines().any(|l| l.starts_with("status:")),
            "{:?} has a status key",
            entry.file_name()
        );
        seen += 1;
    }
    assert!(seen > 0);
}

// sync-changes-with-server: the stored-changes QA scenarios.

/// `change_md` with the goal's text replaced, so two writers can edit the
/// goals line.
fn with_goal(id: &str, note: &str, goal: &str) -> String {
    change_md(id, note).replace("text: Sign in}", &format!("text: {goal}}}"))
}

/// Holds the sync record lock of `id` the way another goodflows command
/// would, until the returned file is dropped.
fn hold_lock(p: &Project, id: &str) -> std::fs::File {
    use std::os::fd::AsRawFd;
    let dir = p.dir.join(".goodflows/changes");
    std::fs::create_dir_all(&dir).unwrap();
    let file = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join(format!("{id}.lock")))
        .unwrap();
    // SAFETY: flock takes a descriptor this file owns.
    assert_eq!(unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) }, 0);
    file
}

// QA scenario 1
#[test]
fn new_creates_a_change_and_push_sends_its_first_version_against_base_0() {
    let p = checkout();
    let state = Shared::default();
    let mock = store(state.clone(), 50);
    let dir = p.dir.join("goodflows/changes/add-login");

    let output = run(
        &p,
        &mock,
        &["change", "new", "add-login", "--title", "Sign in"],
    );
    success(&output);
    {
        let state = state.lock().unwrap();
        assert_eq!(state.meta["add-login"].state, "backlog");
        assert_eq!(state.meta["add-login"].title, "Sign in");
        assert!(state.changes["add-login"].is_empty());
    }
    let posted = posts(&mock);
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0].path, format!("{PREFIX}/changes"));
    assert_eq!(
        posted[0].json(),
        json!({"id": "add-login", "title": "Sign in"})
    );
    let draft = read_dir(&dir);
    assert_eq!(
        draft.keys().collect::<Vec<_>>(),
        ["change.md", "qa-scenarios.md"]
    );
    let front = draft["change.md"].split("---\n").nth(1).unwrap();
    assert!(front.contains("format: goodflows-change/2\n"), "{front}");
    assert!(front.contains("id: add-login\n"), "{front}");
    assert!(!front.contains("status"), "{front}");
    assert!(draft["qa-scenarios.md"].contains("add-login"));
    let record = read_record(&p, "add-login").unwrap();
    assert_eq!(record["version"], 0);
    assert_eq!(record["branch"], "plan");
    // The record holds the templates' SHA-256 (D29).
    assert_eq!(
        record["files"]["change.md"],
        sha(draft["change.md"].as_bytes())
    );

    // The id is taken: nothing is written.
    let output = run(
        &p,
        &mock,
        &["change", "new", "add-login", "--title", "Again"],
    );
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("change_exists")
            && stderr(&output).contains("goodflows change pull add-login"),
        "{}",
        stderr(&output)
    );
    assert_eq!(read_dir(&dir), draft);
    assert_eq!(read_record(&p, "add-login").unwrap(), record);

    // A status key fails validate and push; nothing is sent.
    write_files(&dir, &change_files("add-login", "proposed"));
    let valid = std::fs::read_to_string(dir.join("change.md")).unwrap();
    std::fs::write(
        dir.join("change.md"),
        valid.replace("size: small", "status: proposed\nsize: small"),
    )
    .unwrap();
    let validate = p.run(&["change", "validate", "add-login", "--local"]);
    assert_eq!(code(&validate), 1);
    assert!(
        stdout(&validate).contains("status"),
        "{}",
        stdout(&validate)
    );
    let before = mock.requests().len();
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("status"), "{}", stderr(&output));
    assert_eq!(mock.requests().len(), before);

    // A valid change pushes as version 1 against base 0.
    std::fs::write(dir.join("change.md"), &valid).unwrap();
    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    success(&output);
    let pushed = event(&output);
    assert_eq!(pushed["status"], "created");
    assert_eq!(pushed["version"], 1);
    assert_eq!(pushed["change"]["state"], "backlog");
    assert_eq!(pushes(&mock).last().unwrap().json()["base_version"], 0);
    assert_eq!(read_record(&p, "add-login").unwrap()["version"], 1);
    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    success(&output);
    assert_eq!(event(&output)["status"], "unchanged");
    assert_eq!(event(&output)["version"], 1);

    // Archived directories are not pushed.
    let old = p.dir.join("goodflows/changes/archive/2026-01-01-old-one");
    write_files(&old, &change_files("old-one", "proposed"));
    let before = mock.requests().len();
    let output = run(&p, &mock, &["change", "push", "old-one"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("does not exist"),
        "{}",
        stderr(&output)
    );
    assert_eq!(mock.requests().len(), before);

    // A directory written before its server change: push says to run change new.
    let legacy = p.dir.join("goodflows/changes/legacy");
    write_files(&legacy, &change_files("legacy", "proposed"));
    let files = read_dir(&legacy);
    let output = run(&p, &mock, &["change", "push", "legacy"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("legacy") && stderr(&output).contains("change new"),
        "{}",
        stderr(&output)
    );
    assert!(!state.lock().unwrap().meta.contains_key("legacy"));
    let output = run(
        &p,
        &mock,
        &["--json", "change", "new", "legacy", "--title", "Legacy"],
    );
    success(&output);
    assert_eq!(
        event(&output),
        json!({"type": "change_new", "schema_version": 2, "id": "legacy", "title": "Legacy",
               "change_type": "feature", "state": "backlog", "dir": "goodflows/changes/legacy"})
    );
    assert_eq!(read_dir(&legacy), files);
    let record = read_record(&p, "legacy").unwrap();
    assert_eq!(
        (record["version"].clone(), record["files"].clone()),
        (json!(0), json!({}))
    );
    let output = run(&p, &mock, &["--json", "change", "push", "legacy"]);
    success(&output);
    assert_eq!(event(&output)["status"], "created");
    assert_eq!(event(&output)["version"], 1);

    // Another command syncing the change holds its lock (D32).
    let held = hold_lock(&p, "add-login");
    let before = mock.requests().len();
    for args in [
        &["change", "push", "add-login"][..],
        &["change", "pull", "add-login"][..],
        &["change", "delete", "add-login", "--yes"][..],
        &["change", "new", "add-login", "--title", "Again"][..],
    ] {
        let output = run(&p, &mock, args);
        assert_eq!(code(&output), 1, "{args:?}");
        assert!(
            stderr(&output).contains("another goodflows command is syncing change add-login"),
            "{}",
            stderr(&output)
        );
    }
    assert_eq!(mock.requests().len(), before);
    drop(held);
}

// QA scenario 2
#[test]
fn a_concurrent_edit_merges_cleanly_and_is_pushed_after_review() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    success(&run(&p, &mock, &["change", "push", "add-login"]));

    let mut theirs = change_files("add-login", "proposed");
    theirs.insert(
        "change.md".into(),
        with_goal("add-login", "proposed", "Sign in fast"),
    );
    other_push(&state, "add-login", &theirs);
    std::fs::write(
        dir.join("change.md"),
        change_md("add-login", "local answer"),
    )
    .unwrap();

    let output = run(&p, &mock, &["--json", "change", "status", "add-login"]);
    success(&output);
    let entry = event(&output)["changes"][0].clone();
    assert_eq!(entry["sync"], "diverged");
    assert_eq!(entry["state"], "backlog");
    assert_eq!(entry["title"], "add-login");
    assert_eq!(entry["approved_version"], Value::Null);
    assert_eq!(
        (
            entry["local_version"].clone(),
            entry["latest_version"].clone()
        ),
        (json!(1), json!(2))
    );

    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    let merged = event(&output);
    assert_eq!(merged["type"], "change_push");
    assert_eq!(merged["status"], "merged");
    assert_eq!(merged["conflicted"], json!([]));
    assert_eq!(merged["version"], Value::Null);
    assert_eq!(merged["latest_version"], 2);
    assert_eq!(merged["change"], Value::Null);
    assert_eq!(merged["replaced_version"], Value::Null);
    let text = std::fs::read_to_string(dir.join("change.md")).unwrap();
    assert_eq!(text, with_goal("add-login", "local answer", "Sign in fast"));
    assert_eq!(read_record(&p, "add-login").unwrap()["version"], 2);
    assert_eq!(state.lock().unwrap().changes["add-login"].len(), 2);

    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    success(&output);
    assert_eq!(event(&output)["version"], 3);
    let stored = state.lock().unwrap().changes["add-login"][2].files["change.md"].clone();
    assert_eq!(stored, json!(text));
}

// QA scenario 3
#[test]
fn conflicting_edits_leave_markers_that_push_refuses() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    success(&run(&p, &mock, &["change", "push", "add-login"]));

    let mut theirs = change_files("add-login", "proposed");
    theirs.insert(
        "change.md".into(),
        with_goal("add-login", "proposed", "Theirs"),
    );
    other_push(&state, "add-login", &theirs);
    std::fs::write(
        dir.join("change.md"),
        with_goal("add-login", "proposed", "Mine"),
    )
    .unwrap();
    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    let conflicted = event(&output);
    assert_eq!(conflicted["type"], "change_push");
    assert_eq!(conflicted["schema_version"], 2);
    assert_eq!(conflicted["status"], "conflicted");
    assert_eq!(conflicted["conflicted"], json!(["change.md"]));
    assert_eq!(conflicted["version"], Value::Null);
    assert_eq!(conflicted["latest_version"], 2);
    assert_eq!(conflicted["change"], Value::Null);
    assert_eq!(conflicted["replaced_version"], Value::Null);
    let text = std::fs::read_to_string(dir.join("change.md")).unwrap();
    for marker in ["\n<<<<<<< ", "\n=======\n", "\n>>>>>>> "] {
        assert!(text.contains(marker), "{marker:?}: {text}");
    }

    // Pushing the markers is refused, naming the file.
    let before = mock.requests().len();
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("conflict markers") && stderr(&output).contains("change.md"),
        "{}",
        stderr(&output)
    );
    assert_eq!(mock.requests().len(), before);
    assert_eq!(state.lock().unwrap().changes["add-login"].len(), 2);

    // Resolved, it pushes.
    std::fs::write(
        dir.join("change.md"),
        with_goal("add-login", "proposed", "Both"),
    )
    .unwrap();
    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    success(&output);
    assert_eq!(event(&output)["version"], 3);

    // Deleted on the server, edited here: kept and named.
    let mut theirs = read_dir(&dir);
    theirs.remove("specs/auth/spec.md");
    other_push(&state, "add-login", &theirs);
    let edited = DELTA.replace("sign in.", "sign in quickly.");
    std::fs::write(dir.join("specs/auth/spec.md"), &edited).unwrap();
    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    assert_eq!(event(&output)["status"], "conflicted");
    assert_eq!(event(&output)["conflicted"], json!(["specs/auth/spec.md"]));
    assert_eq!(
        std::fs::read_to_string(dir.join("specs/auth/spec.md")).unwrap(),
        edited
    );
}

// QA scenario 4
#[test]
fn pull_merges_local_edits_and_force_takes_the_servers_copy() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    success(&run(&p, &mock, &["change", "push", "add-login"]));

    // A server edit to qa-scenarios.md and a local edit to change.md merge.
    let mut theirs = change_files("add-login", "proposed");
    let their_qa = qa("add-login").replace("- Expect: signed in.", "- Expect: signed in at once.");
    theirs.insert("qa-scenarios.md".into(), their_qa.clone());
    other_push(&state, "add-login", &theirs);
    std::fs::write(dir.join("change.md"), change_md("add-login", "local")).unwrap();
    let output = run(&p, &mock, &["--json", "change", "pull", "add-login"]);
    success(&output);
    assert_eq!(event(&output)["status"], "merged");
    assert_eq!(event(&output)["conflicted"], json!([]));
    assert_eq!(
        std::fs::read_to_string(dir.join("qa-scenarios.md")).unwrap(),
        their_qa
    );
    assert_eq!(
        std::fs::read_to_string(dir.join("change.md")).unwrap(),
        change_md("add-login", "local")
    );
    assert_eq!(read_record(&p, "add-login").unwrap()["version"], 2);

    // The same line edited on the server: conflicted, exit 1.
    theirs.insert("change.md".into(), change_md("add-login", "server"));
    other_push(&state, "add-login", &theirs);
    let output = run(&p, &mock, &["--json", "change", "pull", "add-login"]);
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    assert_eq!(event(&output)["type"], "change_pull");
    assert_eq!(event(&output)["status"], "conflicted");
    assert_eq!(event(&output)["conflicted"], json!(["change.md"]));
    assert!(std::fs::read_to_string(dir.join("change.md"))
        .unwrap()
        .contains("<<<<<<< "));

    // --force takes the server's version as it is.
    success(&run(&p, &mock, &["change", "pull", "add-login", "--force"]));
    assert_eq!(read_dir(&dir), theirs);
    assert_eq!(read_record(&p, "add-login").unwrap()["version"], 3);

    // A record naming a version the server does not have: pull --force.
    let mut record = read_record(&p, "add-login").unwrap();
    record["version"] = json!(99);
    let path = p.dir.join(".goodflows/changes/add-login.json");
    std::fs::write(&path, record.to_string()).unwrap();
    std::fs::write(dir.join("change.md"), change_md("add-login", "local again")).unwrap();
    let local = read_dir(&dir);
    for args in [
        &["change", "pull", "add-login"][..],
        &["change", "push", "add-login"][..],
    ] {
        let output = run(&p, &mock, args);
        assert_eq!(code(&output), 1, "{args:?}");
        assert!(
            stderr(&output).contains("change pull add-login --force"),
            "{}",
            stderr(&output)
        );
        assert_eq!(read_dir(&dir), local);
        assert_eq!(read_record(&p, "add-login").unwrap()["version"], 99);
    }
    assert_eq!(state.lock().unwrap().changes["add-login"].len(), 3);

    // Without a record, push finds the version the copy equals.
    success(&run(&p, &mock, &["change", "pull", "add-login", "--force"]));
    assert_eq!(read_record(&p, "add-login").unwrap()["version"], 3);
    std::fs::remove_file(&path).unwrap();
    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    success(&output);
    assert_eq!(event(&output)["status"], "unchanged");
    assert_eq!(read_record(&p, "add-login").unwrap()["version"], 3);

    // An older version over local edits is refused, listing them (D27).
    std::fs::write(dir.join("change.md"), change_md("add-login", "edit")).unwrap();
    let local = read_dir(&dir);
    let output = run(
        &p,
        &mock,
        &["change", "pull", "add-login", "--version", "2"],
    );
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("change.md"), "{}", stderr(&output));
    assert_eq!(read_dir(&dir), local);

    // Without a record, a copy that matches no version is refused (D19).
    std::fs::remove_file(&path).unwrap();
    let output = run(&p, &mock, &["change", "pull", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("change.md"), "{}", stderr(&output));
    assert_eq!(read_dir(&dir), local);
    success(&run(&p, &mock, &["change", "pull", "add-login", "--force"]));

    // A branch made before the pull holds an older copy and merges against
    // the version it came from, not the record's (D28).
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "version 3"]);
    git(&p, &["branch", "old"]);
    let mut newer = theirs.clone();
    newer.insert(
        "change.md".into(),
        with_goal("add-login", "server", "Sign in at last"),
    );
    other_push(&state, "add-login", &newer);
    success(&run(&p, &mock, &["change", "pull", "add-login"]));
    assert_eq!(read_record(&p, "add-login").unwrap()["version"], 4);
    git(&p, &["commit", "-q", "-am", "version 4"]);
    git(&p, &["checkout", "-q", "old"]);
    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    assert_eq!(pushes(&mock).last().unwrap().json()["base_version"], 3);
    assert_eq!(event(&output)["status"], "merged");
    assert_eq!(read_dir(&dir)["change.md"], newer["change.md"]);
    assert_eq!(state.lock().unwrap().changes["add-login"].len(), 4);
    git(&p, &["checkout", "-q", "--", "."]);
    git(&p, &["checkout", "-q", "plan"]);
    success(&run(&p, &mock, &["change", "pull", "add-login"]));
    let record = read_record(&p, "add-login").unwrap();
    assert_eq!(
        (record["version"].clone(), record["branch"].clone()),
        (json!(4), json!("plan"))
    );

    // pull --force on a change with no version drops the record (D25).
    create(&state, "add-empty");
    let empty = p.dir.join("goodflows/changes/add-empty");
    write_files(&empty, &change_files("add-empty", "proposed"));
    write_record(&p, "add-empty", 2);
    let output = run(&p, &mock, &["change", "pull", "add-empty"]);
    assert_eq!(code(&output), 1);
    let output = run(
        &p,
        &mock,
        &["--json", "change", "pull", "add-empty", "--force"],
    );
    success(&output);
    let pulled = event(&output);
    assert_eq!(pulled["type"], "change_pull");
    assert_eq!(pulled["version"], Value::Null);
    assert_eq!(pulled["status"], "written");
    assert_eq!(pulled["written"], false);
    assert!(read_record(&p, "add-empty").is_none());
    assert_eq!(read_dir(&empty), change_files("add-empty", "proposed"));
    // A push whose record names a version the server lost merges against
    // an empty base (D25).
    write_record(&p, "add-empty", 2);
    let output = run(&p, &mock, &["--json", "change", "push", "add-empty"]);
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    assert_eq!(pushes(&mock).last().unwrap().json()["base_version"], 2);
    assert_eq!(event(&output)["status"], "merged");
    assert_eq!(event(&output)["latest_version"], 0);
    assert_eq!(read_dir(&empty), change_files("add-empty", "proposed"));
    assert_eq!(read_record(&p, "add-empty").unwrap()["version"], 0);
    let output = run(&p, &mock, &["--json", "change", "push", "add-empty"]);
    success(&output);
    assert_eq!(event(&output)["version"], 1);
}

// QA scenario 5 (status) and 8 (no request per change)
#[test]
fn status_reports_each_changes_sync_state_from_the_list() {
    let p = checkout();
    let state = Shared::default();
    let ids = [
        "ahead",
        "behind",
        "diverged",
        "synced",
        "unknown",
        "untracked",
        "zero",
    ];
    for id in ids {
        if id != "zero" {
            seed(&state, id, &[("proposed", change_files(id, "proposed"))]);
        }
        write_files(
            &p.dir.join("goodflows/changes").join(id),
            &change_files(id, "proposed"),
        );
        if id != "untracked" {
            write_record(&p, id, if id == "unknown" { 7 } else { 1 });
        }
    }
    create(&state, "zero");
    write_record(&p, "zero", 0);
    for id in ["behind", "diverged"] {
        other_push(&state, id, &change_files(id, "newer"));
    }
    for id in ["ahead", "diverged"] {
        let file = p.dir.join("goodflows/changes").join(id).join("change.md");
        std::fs::write(file, change_md(id, "local")).unwrap();
    }
    // On the server but not in the list, as when it was pushed while the
    // list was read; and only local.
    seed(
        &state,
        "late",
        &[("proposed", change_files("late", "proposed"))],
    );
    write_files(
        &p.dir.join("goodflows/changes/late"),
        &change_files("late", "proposed"),
    );
    write_record(&p, "late", 1);
    state.lock().unwrap().unlisted.insert("late".into());
    std::fs::create_dir_all(p.dir.join("goodflows/changes/local-only")).unwrap();
    // A row from a server without assignee and validity.
    state.lock().unwrap().unlinked_rows.insert("synced".into());
    {
        let mut state = state.lock().unwrap();
        let meta = state.meta.get_mut("synced").unwrap();
        meta.state = "ready_for_agent".into();
        meta.title = "Synced".into();
        meta.approved_version = Some(1);
        state.meta.get_mut("ahead").unwrap().assignee =
            json!({"user_id": "u1", "email": "ana@example.com"});
    }
    // More changes than one page holds.
    for i in 0..250 {
        create(&state, &format!("other-{i:03}"));
    }
    let mock = store(state.clone(), 200);

    let output = run(&p, &mock, &["--json", "change", "status"]);
    success(&output);
    let status = event(&output);
    assert_eq!(status["type"], "change_status");
    assert_eq!(status["schema_version"], 2);
    let changes = status["changes"].as_array().unwrap();
    let sync: BTreeMap<&str, &str> = changes
        .iter()
        .map(|c| (c["id"].as_str().unwrap(), c["sync"].as_str().unwrap()))
        .collect();
    assert_eq!(
        sync,
        BTreeMap::from([
            ("ahead", "ahead"),
            ("behind", "behind"),
            ("diverged", "diverged"),
            ("late", "synced"),
            ("local-only", "not_on_server"),
            ("synced", "synced"),
            ("unknown", "unknown"),
            ("untracked", "untracked"),
            ("zero", "ahead"),
        ])
    );
    let entry = |id: &str| changes.iter().find(|c| c["id"] == id).unwrap().clone();
    let keys: Vec<String> = entry("ahead")
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    assert_eq!(
        keys,
        [
            "approved_version",
            "assignee",
            "id",
            "latest_version",
            "local_version",
            "state",
            "sync",
            "title",
            "valid"
        ]
    );
    assert_eq!(entry("ahead")["assignee"]["email"], "ana@example.com");
    assert_eq!(entry("ahead")["valid"], true);
    assert_eq!(entry("synced")["state"], "ready_for_agent");
    assert_eq!(entry("synced")["title"], "Synced");
    assert_eq!(entry("synced")["approved_version"], 1);
    assert_eq!(entry("behind")["local_version"], 1);
    assert_eq!(entry("behind")["latest_version"], 2);
    assert_eq!(entry("untracked")["local_version"], Value::Null);
    assert_eq!(entry("local-only")["latest_version"], Value::Null);
    // A change with no version has latest_version 0 (D22).
    assert_eq!(entry("zero")["latest_version"], 0);
    assert_eq!(entry("late")["valid"], true);
    // --json keeps every key, null when the server did not report it.
    for id in ["synced", "local-only"] {
        let keys: Vec<String> = entry(id).as_object().unwrap().keys().cloned().collect();
        assert_eq!(keys.len(), 9, "{id}: {keys:?}");
    }
    assert_eq!(entry("synced")["assignee"], Value::Null);
    assert_eq!(entry("local-only")["state"], Value::Null);
    // One list request per 200 changes, and one read per local id the
    // list lacks; no other read of a single change.
    let paths: Vec<String> = mock.requests().iter().map(|r| r.path.clone()).collect();
    assert_eq!(
        paths,
        [
            format!("{PREFIX}/changes?limit=200"),
            format!("{PREFIX}/changes?limit=200&cursor=200"),
            format!("{PREFIX}/changes/late"),
            format!("{PREFIX}/changes/local-only"),
        ]
    );

    // Text names each change's sync state and server state.
    let text = run(&p, &mock, &["change", "status"]);
    success(&text);
    let line = stdout(&text)
        .lines()
        .find(|l| l.starts_with("synced  synced"))
        .unwrap_or_else(|| panic!("{}", stdout(&text)))
        .to_owned();
    assert!(
        line.contains("state ready_for_agent") && line.contains("Synced"),
        "{line}"
    );
    assert!(line.contains("version 1 approved"), "{line}");
    // The row left out assignee and validity: not reported (D26).
    assert!(
        line.contains("Synced  not reported  validity not reported  version 1 approved"),
        "{line}"
    );
    let line = stdout(&text)
        .lines()
        .find(|l| l.starts_with("local-only  not_on_server"))
        .unwrap_or_else(|| panic!("{}", stdout(&text)))
        .to_owned();
    assert_eq!(
        line,
        "local-only  not_on_server  state not reported  not reported  not reported  validity not reported  not reported  local v- latest v-"
    );
    let line = stdout(&text)
        .lines()
        .find(|l| l.starts_with("untracked  untracked"))
        .unwrap()
        .to_owned();
    assert!(
        line.contains("unassigned  valid  no approval stands"),
        "{line}"
    );

    // One id reads that change only.
    let before = mock.requests().len();
    let one = run(&p, &mock, &["--json", "change", "status", "behind"]);
    success(&one);
    assert_eq!(event(&one)["changes"][0]["sync"], "behind");
    assert_eq!(mock.requests().len(), before + 2);
}

/// A valid change `id` whose capability is named `id`, so several can be
/// archived into one checkout.
fn write_own_change(p: &Project, id: &str) -> std::path::PathBuf {
    let dir = p.dir.join("goodflows/changes").join(id);
    for (path, text) in change_files(id, "proposed") {
        let path = path.replace("specs/auth/", &format!("specs/{id}/"));
        let text = text
            .replace("capabilities: [auth]", &format!("capabilities: [{id}]"))
            .replace("capability: auth", &format!("capability: {id}"));
        write_files(&dir, &BTreeMap::from([(path, text)]));
    }
    dir
}

// QA scenario 6
#[test]
fn archive_asks_the_server_and_delete_removes_the_record() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    success(&p.run(&["change", "verified", "add-login", "--base", "plan"]));
    let set_state = |to: &str| {
        state
            .lock()
            .unwrap()
            .meta
            .get_mut("add-login")
            .unwrap()
            .state = to.into()
    };

    // Ready for agent: refused, naming the state.
    set_state("ready_for_agent");
    let output = run(&p, &mock, &["change", "archive", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("ready_for_agent"),
        "{}",
        stderr(&output)
    );
    assert!(dir.join("change.md").is_file());

    // In progress: an ordinary push is locked.
    set_state("in_progress");
    std::fs::write(dir.join("change.md"), change_md("add-login", "build edit")).unwrap();
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("change_locked") && stderr(&output).contains("in_progress"),
        "{}",
        stderr(&output)
    );
    assert_eq!(state.lock().unwrap().changes["add-login"].len(), 1);

    // Archive does not check the sync state: the ahead copy archives.
    state
        .lock()
        .unwrap()
        .meta
        .get_mut("add-login")
        .unwrap()
        .approved_version = Some(1);
    std::fs::write(dir.join("change.md"), change_md("add-login", "built")).unwrap();
    success(&p.run(&["change", "verified", "add-login", "--base", "plan"]));
    let output = run(
        &p,
        &mock,
        &["--json", "change", "archive", "add-login", "--no-fetch"],
    );
    success(&output);
    assert_eq!(event(&output)["schema_version"], 2);
    assert!(!dir.exists());
    assert!(p.dir.join("goodflows/specs/auth/spec.md").is_file());
    assert!(event(&output)["path"]
        .as_str()
        .unwrap()
        .ends_with("-add-login.md"));

    let output = run(&p, &mock, &["change", "pull", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("archive"), "{}", stderr(&output));
    assert!(!dir.exists());

    // done: archives only with no archived version.
    for (archived_version, allowed) in [(false, true), (true, false)] {
        let id = if allowed {
            "merged-first"
        } else {
            "archived-before"
        };
        let change = write_own_change(&p, id);
        seed(&state, id, &[("proposed", read_dir(&change))]);
        {
            let mut state = state.lock().unwrap();
            let meta = state.meta.get_mut(id).unwrap();
            meta.state = "done".into();
            meta.approved_version = Some(1);
            state.changes.get_mut(id).unwrap()[0].archived = archived_version;
        }
        success(&p.run(&["change", "verified", id, "--base", "plan"]));
        let output = run(&p, &mock, &["change", "archive", id, "--no-fetch"]);
        assert_eq!(code(&output) == 0, allowed, "{id}: {}", stderr(&output));
        assert_eq!(change.exists(), !allowed, "{id}");
    }

    // --local sends nothing and needs no key or config.
    let offline = write_own_change(&p, "offline");
    std::fs::remove_file(p.dir.join("goodflows.toml")).unwrap();
    success(&p.run(&["change", "verified", "offline", "--base", "plan"]));
    let before = mock.requests().len();
    success(&p.run(&["change", "archive", "offline", "--local"]));
    assert_eq!(mock.requests().len(), before);
    assert!(!offline.exists());
    std::fs::write(p.dir.join("goodflows.toml"), CONFIG).unwrap();
    // Without --local, archive needs the key.
    let unkeyed = p.run(&["change", "archive", "merged-first"]);
    assert_eq!(code(&unkeyed), 1);
    assert!(
        stderr(&unkeyed).contains("GOODFLOWS_API_KEY"),
        "{}",
        stderr(&unkeyed)
    );

    // delete removes the sync record and keeps the local directory.
    success(&run(
        &p,
        &mock,
        &["change", "new", "drop-me", "--title", "Drop"],
    ));
    assert!(read_record(&p, "drop-me").is_some());
    let local = p.dir.join("goodflows/changes/drop-me");
    let kept = read_dir(&local);
    assert!(kept.contains_key("change.md"));
    success(&run(&p, &mock, &["change", "delete", "drop-me", "--yes"]));
    assert!(read_record(&p, "drop-me").is_none());
    assert_eq!(read_dir(&local), kept);
}

// QA scenario 5 step 5 and the change-requests requirements "Commands use
// the reporting project, URL and key" and "JSON output is one event":
// status, new and archive without --local read [reporting], and a missing
// key is an error event at schema_version 1 before any request.
#[test]
fn status_new_and_archive_use_the_reporting_project_url_and_key() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    state
        .lock()
        .unwrap()
        .meta
        .get_mut("add-login")
        .unwrap()
        .state = "in_progress".into();
    state
        .lock()
        .unwrap()
        .meta
        .get_mut("add-login")
        .unwrap()
        .approved_version = Some(1);
    std::fs::write(
        p.dir.join("custom.toml"),
        CONFIG.replace(
            "project = 'goodcases'",
            "project = 'goodcases'\nurl_env = 'STORE_URL'\ntoken_env = 'STORE_KEY'",
        ),
    )
    .unwrap();
    success(&p.run(&["change", "verified", "add-login", "--base", "plan"]));
    let custom = ["--config", "custom.toml", "--json"];
    let commands = [
        &["change", "status"][..],
        &["change", "new", "add-signup", "--title", "Sign up"][..],
        &["change", "archive", "add-login", "--no-fetch"][..],
    ];

    // The key variable token_env names is unset: the default one does not
    // stand in, nothing is sent and nothing is written.
    for args in commands {
        let before = mock.requests().len();
        let output = p
            .command()
            .args(custom)
            .args(args)
            .env("STORE_URL", &mock.url)
            .env("GOODFLOWS_URL", &mock.url)
            .env("GOODFLOWS_API_KEY", "sk_default")
            .output()
            .unwrap();
        assert_eq!(code(&output), 1, "{args:?}");
        let e = event(&output);
        assert_eq!(e["type"], "error", "{args:?}");
        assert_eq!(e["schema_version"], 1, "{args:?}");
        assert!(
            e["message"]
                .as_str()
                .unwrap()
                .contains("STORE_URL and STORE_KEY"),
            "{args:?}: {e}"
        );
        assert_eq!(mock.requests().len(), before, "{args:?}");
    }
    assert!(!p.dir.join("goodflows/changes/add-signup").exists());
    assert!(read_record(&p, "add-signup").is_none());
    assert!(dir.join("change.md").is_file());

    // With the key, every request goes to the [reporting] project with the
    // token_env key as a bearer token.
    for (args, kind) in commands
        .iter()
        .zip(["change_status", "change_new", "change_archive"])
    {
        let before = mock.requests().len();
        let output = p
            .command()
            .args(custom)
            .args(*args)
            .env("STORE_URL", &mock.url)
            .env("STORE_KEY", "sk_custom")
            .env("GOODFLOWS_URL", "http://127.0.0.1:1")
            .env("GOODFLOWS_API_KEY", "sk_default")
            .output()
            .unwrap();
        success(&output);
        let e = event(&output);
        assert_eq!(e["type"], kind);
        assert_eq!(e["schema_version"], 2, "{args:?}");
        let sent = &mock.requests()[before..];
        assert!(!sent.is_empty(), "{args:?} sent nothing");
        for r in sent {
            assert!(
                r.path.starts_with(&format!("{PREFIX}/")),
                "{args:?}: {}",
                r.path
            );
            assert_eq!(r.headers["authorization"], "Bearer sk_custom", "{args:?}");
        }
    }
    assert!(!dir.exists());

    // Result events of other capabilities stay at schema_version 1;
    // change_validation is at 2 in both modes (D22).
    for (args, kind, version) in [
        (&["--json", "cr", "path"][..], "change_request_path", 1),
        (
            &["--json", "change", "validate", "add-signup", "--local"][..],
            "change_validation",
            2,
        ),
    ] {
        let e = event(&p.run(args));
        assert_eq!(e["type"], kind, "{args:?}");
        assert_eq!(e["schema_version"], version, "{args:?}");
    }
}

// QA scenario 6 and the change-requests requirement "Commands use the
// reporting project, URL and key": move, set, tags, moves, specs push and
// validate without --local read [reporting]'s project and the variables
// url_env and token_env name, and send nothing without the key.
#[test]
fn the_board_commands_use_the_reporting_project_url_and_key() {
    let p = checkout();
    let _origin = with_origin(&p, &[]);
    write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    std::fs::write(
        p.dir.join("custom.toml"),
        CONFIG.replace(
            "project = 'goodcases'",
            "project = 'goodcases'\nurl_env = 'STORE_URL'\ntoken_env = 'STORE_KEY'",
        ),
    )
    .unwrap();
    let custom = ["--config", "custom.toml", "--json"];
    let commands = [
        (&["change", "specs", "push"][..], "change_specs_push"),
        (
            &["change", "validate", "add-login"][..],
            "change_validation",
        ),
        (
            &["change", "move", "add-login", "ready_for_human"][..],
            "change_move",
        ),
        (
            &["change", "set", "add-login", "--priority", "high"][..],
            "change_set",
        ),
        (&["change", "tags", "create", "ui"][..], "change_tag"),
        (&["change", "tags", "list"][..], "change_tags"),
        (&["change", "moves", "add-login"][..], "change_moves"),
    ];

    // Without the key token_env names, the default one does not stand in
    // and nothing is sent.
    for (args, _) in commands {
        let before = mock.requests().len();
        let output = p
            .command()
            .args(custom)
            .args(args)
            .env("STORE_URL", &mock.url)
            .env("GOODFLOWS_URL", &mock.url)
            .env("GOODFLOWS_API_KEY", "sk_default")
            .output()
            .unwrap();
        assert_eq!(code(&output), 1, "{args:?}");
        let message = event(&output)["message"].as_str().unwrap().to_owned();
        assert!(
            message.contains("STORE_URL and STORE_KEY"),
            "{args:?}: {message}"
        );
        assert_eq!(mock.requests().len(), before, "{args:?}");
    }

    // With it, every request goes to the [reporting] project with the
    // token_env key as a bearer token, and the default URL is ignored.
    for (args, kind) in commands {
        let before = mock.requests().len();
        let output = p
            .command()
            .args(custom)
            .args(args)
            .env("STORE_URL", &mock.url)
            .env("STORE_KEY", "sk_custom")
            .env("GOODFLOWS_URL", "http://127.0.0.1:1")
            .env("GOODFLOWS_API_KEY", "sk_default")
            .output()
            .unwrap();
        success(&output);
        assert_eq!(event(&output)["type"], kind, "{args:?}");
        let sent = &mock.requests()[before..];
        assert!(!sent.is_empty(), "{args:?} sent nothing");
        for r in sent {
            assert!(
                r.path == PREFIX || r.path.starts_with(&format!("{PREFIX}/")),
                "{args:?}: {}",
                r.path
            );
            assert_eq!(r.headers["authorization"], "Bearer sk_custom", "{args:?}");
        }
    }
    assert_eq!(meta_of(&state, "add-login").state, "ready_for_human");
}

// QA scenario 7
#[test]
fn artifact_conflicts_keep_the_local_file() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    write_artifact(&dir, "artifacts/a.png", b"a one");
    write_artifact(&dir, "artifacts/b.png", b"b one");
    let state = fresh();
    let (mock, objects) = stores(&state);
    success(&run(&p, &mock, &["change", "push", "add-login"]));

    let files = change_files("add-login", "proposed");
    other_push_with(
        &state,
        "add-login",
        &files,
        &[
            ("artifacts/a.png", b"a theirs"),
            ("artifacts/b.png", b"b theirs"),
        ],
    );
    write_artifact(&dir, "artifacts/b.png", b"b mine");
    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    assert_eq!(event(&output)["status"], "conflicted");
    assert_eq!(event(&output)["conflicted"], json!(["artifacts/b.png"]));
    let bytes = read_bytes(&dir);
    assert_eq!(bytes["artifacts/a.png"], b"a theirs");
    assert_eq!(bytes["artifacts/b.png"], b"b mine");

    // Keeping the local file pushes it.
    let before = puts(&objects).len();
    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    success(&output);
    assert_eq!(event(&output)["version"], 3);
    assert_eq!(event(&output)["artifacts"]["uploaded"], 1);
    assert_eq!(puts(&objects).len(), before + 1);
    let shown = p
        .command()
        .env("GOODFLOWS_URL", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .args(["change", "show", "add-login", "--file", "artifacts/b.png"])
        .stdout(std::process::Stdio::piped())
        .output()
        .unwrap();
    success(&shown);
    assert_eq!(shown.stdout, b"b mine");

    // A server-only artifact change pulls cleanly and leaves the rest.
    other_push_with(
        &state,
        "add-login",
        &files,
        &[
            ("artifacts/a.png", b"a four"),
            ("artifacts/b.png", b"b mine"),
        ],
    );
    let output = run(&p, &mock, &["--json", "change", "pull", "add-login"]);
    success(&output);
    let bytes = read_bytes(&dir);
    assert_eq!(bytes["artifacts/a.png"], b"a four");
    assert_eq!(bytes["artifacts/b.png"], b"b mine");
    assert_eq!(
        read_record(&p, "add-login").unwrap()["files"]["artifacts/a.png"],
        sha(b"a four")
    );

    // A version_conflict at commit merges as at push (D21), and
    // change_locked at commit names the state.
    write_artifact(&dir, "artifacts/c.png", b"c new");
    let latest = state.lock().unwrap().changes["add-login"]
        .last()
        .unwrap()
        .clone();
    let conflict = json!({"errors": {"error": "version_conflict", "latest_version": latest.number,
        "detail": "stale", "files": file_list(&latest), "artifacts": latest.artifacts}});
    state
        .lock()
        .unwrap()
        .commit_replies
        .push_back((409, conflict));
    // The commit's answer names the version this push was based on, so
    // the merge has nothing to bring in.
    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    assert_eq!(event(&output)["status"], "merged");
    // The upload that ran before the commit's conflict is reported.
    assert_eq!(
        event(&output)["artifacts"],
        json!({"count": 3, "uploaded": 1, "bytes_uploaded": 5})
    );
    assert_eq!(read_bytes(&dir)["artifacts/c.png"], b"c new");
    state.lock().unwrap().commit_replies.push_back((
        409,
        json!({"errors": {"error": "change_locked", "state": "in_review", "detail": "locked"}}),
    ));
    write_artifact(&dir, "artifacts/d.png", b"d new");
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("change_locked") && stderr(&output).contains("in_review"),
        "{}",
        stderr(&output)
    );
}

// QA scenario 9.
#[test]
fn an_interrupted_merge_changes_nothing() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    let mut theirs = change_files("add-login", "proposed");
    theirs.insert("change.md".into(), change_md("add-login", "theirs"));
    other_push(&state, "add-login", &theirs);
    std::fs::write(dir.join("change.md"), change_md("add-login", "mine")).unwrap();
    let local = read_dir(&dir);
    let record = read_record(&p, "add-login").unwrap();

    // The merge's read of the base version never answers.
    state.lock().unwrap().hang = Some("/changes/add-login/versions/1".into());
    let child = p
        .command()
        .env("GOODFLOWS_URL", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .args(["change", "pull", "add-login"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let start = std::time::Instant::now();
    while !mock
        .requests()
        .iter()
        .any(|r| r.path.ends_with("/versions/1"))
        && start.elapsed().as_secs() < 10
    {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    assert_eq!(unsafe { libc::kill(child.id() as i32, libc::SIGINT) }, 0);
    let output = child.wait_with_output().unwrap();
    assert_eq!(code(&output), 130, "{}", stderr(&output));
    assert_eq!(read_dir(&dir), local);
    assert_eq!(read_record(&p, "add-login").unwrap(), record);
    let left: Vec<String> = std::fs::read_dir(p.dir.join("goodflows"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != "changes")
        .collect();
    assert!(left.is_empty(), "staging left behind: {left:?}");
}

// A push between pull's read of the change and its versions list must not
// be recorded over the older files it wrote.
#[test]
fn pull_records_the_version_whose_files_it_wrote() {
    let p = checkout();
    let state = Shared::default();
    let first = change_files("add-login", "first");
    seed(&state, "add-login", &[("proposed", first.clone())]);
    state.lock().unwrap().push_after_read = Some(change_files("add-login", "second"));
    let mock = store(state.clone(), 50);
    let output = run(&p, &mock, &["--json", "change", "pull", "add-login"]);
    success(&output);
    assert_eq!(state.lock().unwrap().changes["add-login"].len(), 2);
    assert_eq!(event(&output)["version"], 1);
    let dir = p.dir.join("goodflows/changes/add-login");
    assert_eq!(read_dir(&dir), first);
    let record = read_record(&p, "add-login").unwrap();
    assert_eq!(record["version"], 1);
    assert_eq!(
        record["files"]["change.md"],
        sha(first["change.md"].as_bytes())
    );
    let output = run(&p, &mock, &["--json", "change", "status", "add-login"]);
    assert_eq!(event(&output)["changes"][0]["sync"], "behind");
}

#[cfg(unix)]
fn inode(path: &Path) -> (u64, std::time::SystemTime) {
    use std::os::unix::fs::MetadataExt;
    let meta = std::fs::metadata(path).unwrap();
    (meta.ino(), meta.modified().unwrap())
}

// A pull keeps each local file that already equals the version as it is.
#[test]
fn pull_keeps_files_that_already_equal_the_version() {
    let p = checkout();
    let state = Shared::default();
    seed_artifacts(
        &state,
        "add-login",
        &[("artifacts/login-mockup.png", MOCKUP.to_vec())],
    );
    let (mock, _objects) = stores(&state);
    success(&run(&p, &mock, &["change", "pull", "add-login"]));
    let dir = p.dir.join("goodflows/changes/add-login");
    let before = read_bytes(&dir);
    let kept: BTreeMap<String, _> = before
        .keys()
        .map(|k| (k.clone(), inode(&dir.join(k))))
        .collect();

    // Pulling the same version again writes nothing.
    let downloaded = downloads(&mock);
    let output = run(&p, &mock, &["--json", "change", "pull", "add-login"]);
    success(&output);
    assert_eq!(event(&output)["written"], false);
    assert_eq!(event(&output)["status"], "written");
    assert_eq!(read_bytes(&dir), before);
    for (path, was) in &kept {
        assert_eq!(&inode(&dir.join(path)), was, "{path}");
    }
    assert_eq!(downloads(&mock), downloaded);

    // A newer version that changes change.md only keeps the artifact and
    // the other files as they are.
    let mut files = change_files("add-login", "approved");
    files.insert("change.md".into(), change_md("add-login", "newer"));
    other_push_with(
        &state,
        "add-login",
        &files,
        &[("artifacts/login-mockup.png", MOCKUP)],
    );
    let output = run(&p, &mock, &["--json", "change", "pull", "add-login"]);
    success(&output);
    assert_eq!(event(&output)["written"], true);
    assert_eq!(
        std::fs::read_to_string(dir.join("change.md")).unwrap(),
        change_md("add-login", "newer")
    );
    for path in ["artifacts/login-mockup.png", "qa-scenarios.md"] {
        assert_eq!(inode(&dir.join(path)), kept[path], "{path}");
    }
    assert_eq!(downloads(&mock), downloaded);
}

// A version answer without a files list is refused, not read as empty.
#[test]
fn pull_refuses_a_version_without_a_files_list() {
    let p = checkout();
    let dir = p.dir.join("goodflows/changes/add-login");
    write_files(&dir, &change_files("add-login", "proposed"));
    let local = read_dir(&dir);
    let mut data = version_data();
    data.as_object_mut().unwrap().remove("files");
    let mock = one_version(data);
    for args in [
        &["change", "pull", "add-login"][..],
        &["change", "pull", "add-login", "--force"][..],
    ] {
        let output = run(&p, &mock, args);
        assert_eq!(code(&output), 1, "{args:?}: {}", stderr(&output));
        assert!(
            stderr(&output).contains("has no files list"),
            "{}",
            stderr(&output)
        );
        assert_eq!(read_dir(&dir), local);
        assert!(read_record(&p, "add-login").is_none());
    }
}

// A record naming a version below the latest that the server no longer
// has leaves no base to merge against (D15).
#[test]
fn a_lost_base_below_the_latest_needs_pull_force() {
    let p = checkout();
    let state = Shared::default();
    seed(
        &state,
        "add-login",
        &[
            ("proposed", change_files("add-login", "one")),
            ("proposed", change_files("add-login", "two")),
            ("proposed", change_files("add-login", "three")),
        ],
    );
    state
        .lock()
        .unwrap()
        .changes
        .get_mut("add-login")
        .unwrap()
        .remove(1);
    let mock = store(state.clone(), 50);
    let dir = p.dir.join("goodflows/changes/add-login");
    write_files(&dir, &change_files("add-login", "two"));
    write_record(&p, "add-login", 2);
    std::fs::write(dir.join("change.md"), change_md("add-login", "mine")).unwrap();
    let local = read_dir(&dir);
    let record = read_record(&p, "add-login").unwrap();
    for args in [
        &["change", "pull", "add-login"][..],
        &["change", "push", "add-login"][..],
    ] {
        let output = run(&p, &mock, args);
        assert_eq!(code(&output), 1, "{args:?}: {}", stderr(&output));
        assert!(
            stderr(&output).contains("version 2")
                && stderr(&output).contains("change pull add-login --force"),
            "{}",
            stderr(&output)
        );
        assert_eq!(read_dir(&dir), local, "{args:?}");
        assert_eq!(read_record(&p, "add-login").unwrap(), record, "{args:?}");
    }
    assert_eq!(state.lock().unwrap().changes["add-login"].len(), 2);
}

// Without a record, push looks no further back than the 20 newest
// versions; a copy matching none of them is refused (D19).
#[test]
fn push_without_a_record_refuses_a_copy_matching_none_of_the_20_newest() {
    let p = checkout();
    let state = Shared::default();
    let versions: Vec<(&str, BTreeMap<String, String>)> = (1..=21)
        .map(|i| ("proposed", change_files("add-login", &format!("v{i}"))))
        .collect();
    seed(&state, "add-login", &versions);
    let mock = store(state.clone(), 50);
    // The copy equals version 1, the 21st newest.
    let dir = p.dir.join("goodflows/changes/add-login");
    write_files(&dir, &change_files("add-login", "v1"));
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    assert!(
        stderr(&output).contains("goodflows change pull add-login"),
        "{}",
        stderr(&output)
    );
    assert!(pushes(&mock).is_empty());
    assert!(read_record(&p, "add-login").is_none());
    assert_eq!(state.lock().unwrap().changes["add-login"].len(), 21);
}

// On a branch other than the record's, pull finds its base by matching
// the copy with a version, not from the record (D28).
#[test]
fn pull_on_another_branch_finds_its_base_by_matching() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "version 1"]);
    git(&p, &["branch", "old"]);
    let newer = change_files("add-login", "two");
    other_push(&state, "add-login", &newer);
    success(&run(&p, &mock, &["change", "pull", "add-login"]));
    git(&p, &["commit", "-q", "-am", "version 2"]);
    git(&p, &["checkout", "-q", "old"]);
    // The record says version 2 on plan; the copy here is version 1, which
    // the record would read as local edits that a pull of version 2 refuses.
    assert_eq!(read_record(&p, "add-login").unwrap()["branch"], "plan");
    let output = run(&p, &mock, &["--json", "change", "pull", "add-login"]);
    success(&output);
    assert_eq!(event(&output)["status"], "written");
    assert_eq!(event(&output)["version"], 2);
    assert_eq!(read_dir(&dir), newer);
    let record = read_record(&p, "add-login").unwrap();
    assert_eq!(
        (record["version"].clone(), record["branch"].clone()),
        (json!(2), json!("old"))
    );
}

// The lock file goes once the command that held it ends.
#[test]
fn sync_commands_leave_no_lock_file() {
    let p = checkout();
    let state = Shared::default();
    let mock = store(state.clone(), 50);
    let lock = p.dir.join(".goodflows/changes/add-login.lock");
    for args in [
        &["change", "new", "add-login", "--title", "Sign in"][..],
        &["change", "push", "add-login"][..],
        &["change", "pull", "add-login"][..],
        &["change", "delete", "add-login", "--yes"][..],
    ] {
        if args[1] == "push" {
            write_change(&p, "add-login");
        }
        success(&run(&p, &mock, args));
        assert!(!lock.exists(), "{args:?} left {}", lock.display());
    }
    assert!(read_record(&p, "add-login").is_none());
}

/// Rewrites the sync record of `id` with `commit` in place of its own;
/// `None` drops the field, as a record written before it was added.
fn set_record_commit(p: &Project, id: &str, commit: Option<&str>) {
    let mut record = read_record(p, id).unwrap();
    match commit {
        Some(commit) => record["commit"] = json!(commit),
        None => {
            record.as_object_mut().unwrap().remove("commit");
        }
    }
    let path = p.dir.join(".goodflows/changes").join(format!("{id}.json"));
    std::fs::write(path, record.to_string()).unwrap();
}

fn status_entry(p: &Project, mock: &Mock, id: &str) -> Value {
    let output = run(p, mock, &["--json", "change", "status", id]);
    success(&output);
    event(&output)["changes"][0].clone()
}

/// `git` with the reflog and commit time set to `time`, in Unix seconds.
fn git_at(p: &Project, time: u64, args: &[&str]) {
    let output = std::process::Command::new("git")
        .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
        .args(args)
        .env("GIT_COMMITTER_DATE", format!("@{time} +0000"))
        .current_dir(&p.dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {}", stderr(&output));
}

fn written_at(p: &Project, id: &str) -> u64 {
    read_record(p, id).unwrap()["written_at"].as_u64().unwrap()
}

/// Edits a line of `change.md` in `dir` that no sync in these tests
/// changes, as a build adds to a change without touching what was synced.
fn edit_why(dir: &Path) {
    let path = dir.join("change.md");
    let text = std::fs::read_to_string(&path).unwrap();
    let edited = text.replace("People sign in.\n", "People sign in with a passkey.\n");
    assert_ne!(edited, text);
    std::fs::write(path, edited).unwrap();
}

// A branch made after a pull, from the pull's commit, keeps the record, so
// status and push use it (D28, D36). The branch is made a second after the
// record, since a creation in the same second falls back (D40).
#[test]
fn a_branch_made_after_a_sync_keeps_its_record() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "version 1"]);
    other_push(&state, "add-login", &change_files("add-login", "two"));
    success(&run(&p, &mock, &["change", "pull", "add-login"]));
    let head = git(&p, &["rev-parse", "HEAD"]);
    let record = read_record(&p, "add-login").unwrap();
    assert_eq!(
        (
            record["version"].clone(),
            record["branch"].clone(),
            record["commit"].clone()
        ),
        (json!(2), json!("plan"), json!(head))
    );
    let time = written_at(&p, "add-login");
    git_at(&p, time + 1, &["switch", "-q", "-c", "build"]);
    assert_eq!(status_entry(&p, &mock, "add-login")["sync"], "synced");
    // Below its creation commit the branch uses no record; a soft reset
    // back to that commit uses it again.
    for (commit, sync) in [("HEAD^", "untracked"), (head.as_str(), "synced")] {
        git(&p, &["reset", "-q", "--soft", commit]);
        assert_eq!(
            status_entry(&p, &mock, "add-login")["sync"],
            sync,
            "{commit}"
        );
    }
    // A record without its time, or without the synced text, counts as
    // none (D40, D41).
    let saved = read_record(&p, "add-login").unwrap();
    let path = p.dir.join(".goodflows/changes/add-login.json");
    for field in ["written_at", "texts"] {
        let mut partial = saved.clone();
        partial.as_object_mut().unwrap().remove(field);
        std::fs::write(&path, partial.to_string()).unwrap();
        assert_eq!(
            status_entry(&p, &mock, "add-login")["sync"],
            "untracked",
            "{field}"
        );
    }
    std::fs::write(&path, saved.to_string()).unwrap();
    edit_why(&dir);

    let entry = status_entry(&p, &mock, "add-login");
    assert_eq!(
        (entry["sync"].clone(), entry["local_version"].clone()),
        (json!("ahead"), json!(2))
    );
    // Committing the edit on the branch keeps the record: the copy is
    // compared with the commit the branch was made from, not HEAD (D41).
    git(&p, &["add", "-A"]);
    git(&p, &["commit", "-q", "-m", "build"]);
    let entry = status_entry(&p, &mock, "add-login");
    assert_eq!(
        (entry["sync"].clone(), entry["local_version"].clone()),
        (json!("ahead"), json!(2))
    );

    // Matching would find no version for the edited copy and refuse.
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    success(&output);
    assert!(
        !stderr(&output).contains("change pull"),
        "{}",
        stderr(&output)
    );
    assert_eq!(pushes(&mock).last().unwrap().json()["base_version"], 2);
    let record = read_record(&p, "add-login").unwrap();
    assert_eq!(
        (record["version"].clone(), record["branch"].clone()),
        (json!(3), json!("build"))
    );
}

/// Switches to `branch`, writes an edited `change.md` there, and asserts
/// that status says untracked and push refuses, sending nothing.
fn assert_no_record(p: &Project, mock: &Mock, dir: &Path, branch: &str) {
    git(p, &["switch", "-q", branch]);
    std::fs::write(dir.join("change.md"), change_md("add-login", "edited")).unwrap();
    let entry = status_entry(p, mock, "add-login");
    assert_eq!(
        (entry["sync"].clone(), entry["local_version"].clone()),
        (json!("untracked"), Value::Null),
        "{branch}"
    );
    let sent = pushes(mock).len();
    let output = run(p, mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1, "{branch}: {}", stderr(&output));
    assert!(
        stderr(&output).contains("run goodflows change pull add-login"),
        "{branch}: {}",
        stderr(&output)
    );
    assert_eq!(pushes(mock).len(), sent, "{branch}");
    git(p, &["checkout", "-q", "--", "."]);
}

// A branch whose reflog does not show it created after the record, from
// the record's commit or a descendant, uses no record: one created before
// it, one created in the same second, one created later from an older
// commit, and one whose reflog expired (D28, D40).
#[test]
fn a_branch_not_created_after_the_record_from_its_commit_falls_back() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    let parent = git(&p, &["rev-parse", "HEAD"]);
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "version 1"]);
    git_at(&p, 1_000_000_000, &["branch", "before"]);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    let time = written_at(&p, "add-login");
    git_at(&p, time, &["branch", "same"]);
    git_at(&p, time + 1, &["branch", "older", &parent]);
    git(&p, &["switch", "-q", "older"]);
    git(&p, &["reset", "-q", "--hard", "plan"]);
    git_at(&p, time + 1, &["branch", "expired", "plan"]);
    git(&p, &["switch", "-q", "plan"]);

    // A branch made a second after the record from its commit uses it,
    // until its creation entry expires and a later commit is the oldest.
    git(&p, &["switch", "-q", "expired"]);
    assert_eq!(status_entry(&p, &mock, "add-login")["sync"], "synced");
    git_at(
        &p,
        time + 2,
        &["commit", "-q", "--allow-empty", "-m", "later"],
    );
    let log = p.dir.join(".git/logs/refs/heads/expired");
    let entries = std::fs::read_to_string(&log).unwrap();
    let (created, rest) = entries.split_once('\n').unwrap();
    assert!(created.contains("branch: Created from"), "{created}");
    std::fs::write(&log, rest).unwrap();

    // A branch made a second after the record from a descendant of its
    // commit uses it, until it is reset below its creation commit (D41).
    let later = git(
        &p,
        &["commit-tree", "-p", "plan", "-m", "later", "plan^{tree}"],
    );
    git_at(&p, time + 1, &["branch", "reset", &later]);
    git(&p, &["switch", "-q", "reset"]);
    assert_eq!(status_entry(&p, &mock, "add-login")["sync"], "synced");
    git(&p, &["reset", "-q", "--hard", "plan"]);
    // A branch made with no reflog cannot show when it was made (D40).
    git_at(
        &p,
        time + 1,
        &[
            "-c",
            "core.logAllRefUpdates=false",
            "branch",
            "unlogged",
            "plan",
        ],
    );
    assert!(!p.dir.join(".git/logs/refs/heads/unlogged").exists());
    git(&p, &["switch", "-q", "plan"]);

    for branch in ["before", "same", "older", "expired", "reset", "unlogged"] {
        assert_no_record(&p, &mock, &dir, branch);
    }
    assert_eq!(pushes(&mock).len(), 1);
    assert_eq!(read_record(&p, "add-login").unwrap()["branch"], "plan");
}

// A branch made after a push from the record's commit holds the copy from
// before the push, not the pushed one, so it uses no record: status says
// untracked and push refuses instead of sending the older copy with the
// latest base_version. That holds whether the push changed a text file or
// an artifact, added a file or deleted one, or created the change. A
// branch that carries the pushed copy keeps the record (D28, D41).
#[test]
fn a_branch_holding_its_creation_commits_copy_falls_back() {
    let p = checkout();
    let dir = artifact_change(&p);
    let state = fresh();
    let (mock, _objects) = stores(&state);
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "version 1"]);
    success(&run(&p, &mock, &["change", "push", "add-login"]));

    // What each push changes on plan before a branch is made from the
    // commit it was written at.
    for case in ["text", "artifact", "added", "deleted"] {
        match case {
            "text" => std::fs::write(dir.join("change.md"), change_md("add-login", "two")).unwrap(),
            "artifact" => write_artifact(&dir, "artifacts/login-mockup.png", b"mockup two"),
            "added" => write_artifact(&dir, "artifacts/new.png", b"new"),
            _ => std::fs::remove_file(dir.join("artifacts/login-mockup.png")).unwrap(),
        }
        success(&run(&p, &mock, &["change", "push", "add-login"]));
        let record = read_record(&p, "add-login").unwrap();
        let commit = record["commit"].as_str().unwrap().to_owned();
        git(&p, &["add", "-A"]);
        git(&p, &["commit", "-q", "-m", case]);
        let branch = format!("from-{case}");
        git_at(
            &p,
            written_at(&p, "add-login") + 1,
            &["branch", &branch, &commit],
        );
        git(&p, &["switch", "-q", &branch]);
        write_artifact(&dir, "artifacts/bug/error.png", b"edited");
        let entry = status_entry(&p, &mock, "add-login");
        assert_eq!(
            (entry["sync"].clone(), entry["local_version"].clone()),
            (json!("untracked"), Value::Null),
            "{case}"
        );
        let sent = pushes(&mock).len();
        let output = run(&p, &mock, &["change", "push", "add-login"]);
        assert_eq!(code(&output), 1, "{case}: {}", stderr(&output));
        assert!(
            stderr(&output).contains("run goodflows change pull add-login"),
            "{case}: {}",
            stderr(&output)
        );
        assert_eq!(pushes(&mock).len(), sent, "{case}");
        git(&p, &["checkout", "-q", "--", "."]);
        git(&p, &["switch", "-q", "plan"]);
    }

    // A change created by the push is missing at the record's commit.
    let twin = p.dir.join("goodflows/changes/add-twin");
    write_files(&twin, &change_files("add-twin", "proposed"));
    success(&run(&p, &mock, &["change", "push", "add-twin"]));
    let commit = read_record(&p, "add-twin").unwrap()["commit"]
        .as_str()
        .unwrap()
        .to_owned();
    git(&p, &["add", "-A"]);
    git(&p, &["commit", "-q", "-m", "twin"]);
    git_at(
        &p,
        written_at(&p, "add-twin") + 1,
        &["branch", "from-missing", &commit],
    );
    git(&p, &["switch", "-q", "from-missing"]);
    assert!(!twin.exists());
    assert_eq!(status_entry(&p, &mock, "add-twin")["sync"], "untracked");
    git(&p, &["switch", "-q", "plan"]);

    // A branch made after the push, carrying the pushed copy uncommitted,
    // keeps the record whatever the push changed and the branch edits.
    std::fs::write(dir.join("change.md"), change_md("add-login", "three")).unwrap();
    write_artifact(&dir, "artifacts/login-mockup.png", b"mockup three");
    std::fs::remove_file(dir.join("artifacts/new.png")).unwrap();
    write_artifact(&dir, "artifacts/newer.png", b"newer");
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    let latest = read_record(&p, "add-login").unwrap()["version"].clone();
    git_at(
        &p,
        written_at(&p, "add-login") + 1,
        &["switch", "-q", "-c", "build"],
    );
    edit_why(&dir);
    write_artifact(&dir, "artifacts/bug/error.png", b"edited");
    let entry = status_entry(&p, &mock, "add-login");
    assert_eq!(
        (entry["sync"].clone(), entry["local_version"].clone()),
        (json!("ahead"), latest.clone())
    );
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    assert_eq!(pushes(&mock).last().unwrap().json()["base_version"], latest);
}

/// Runs `goodflows` from `lib/` under the checkout, naming its config.
fn run_in_lib(p: &Project, mock: &Mock, args: &[&str]) -> Output {
    std::fs::create_dir_all(p.dir.join("lib")).unwrap();
    let config = p.dir.join("goodflows.toml");
    p.command()
        .current_dir(p.dir.join("lib"))
        .env("GOODFLOWS_URL", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .arg("--config")
        .arg(config)
        .args(args)
        .output()
        .unwrap()
}

/// Asserts that status says `add-login` is untracked and push refuses,
/// sending nothing, from the top level and from `lib/`.
fn assert_untracked_everywhere(p: &Project, mock: &Mock, case: &str) {
    for in_lib in [false, true] {
        let runner = if in_lib { run_in_lib } else { run };
        let output = runner(p, mock, &["--json", "change", "status", "add-login"]);
        success(&output);
        let entry = event(&output)["changes"][0].clone();
        assert_eq!(
            (entry["sync"].clone(), entry["local_version"].clone()),
            (json!("untracked"), Value::Null),
            "{case}, in lib: {in_lib}"
        );
        let sent = pushes(mock).len();
        let output = runner(p, mock, &["change", "push", "add-login"]);
        assert_eq!(code(&output), 1, "{case}: {}", stderr(&output));
        assert!(
            stderr(&output).contains("run goodflows change pull add-login"),
            "{case}: {}",
            stderr(&output)
        );
        assert_eq!(pushes(mock).len(), sent, "{case}, in lib: {in_lib}");
    }
}

// A branch made after a sync that changed only change.md, from a commit
// without the synced copy, that edits change.md too, lacks the sync's
// lines: merging the synced text into it does not give it back, so it
// uses no record, from the top level and from a subdirectory. The same
// holds for a checkout whose files git wrote with CRLF line endings
// (`* text eol=crlf`), compared after git's filters (D41).
#[test]
fn a_stale_branch_editing_what_the_sync_changed_falls_back() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    write_artifact(&dir, "artifacts/login-mockup.png", b"mockup\none\n");
    let state = fresh();
    let (mock, _objects) = stores(&state);
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "version 1"]);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    let commit = git(&p, &["rev-parse", "HEAD"]);

    // The sync changes only change.md.
    std::fs::write(dir.join("change.md"), change_md("add-login", "two")).unwrap();
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    let latest = read_record(&p, "add-login").unwrap()["version"].clone();
    assert_eq!(latest, 2);
    git(&p, &["commit", "-q", "-am", "version 2"]);
    git_at(
        &p,
        written_at(&p, "add-login") + 1,
        &["branch", "stale", &commit],
    );
    git(&p, &["switch", "-q", "stale"]);
    assert_eq!(
        std::fs::read_to_string(dir.join("change.md")).unwrap(),
        change_md("add-login", "proposed")
    );
    // An edit to another line, and one to the line the sync changed.
    edit_why(&dir);
    assert_untracked_everywhere(&p, &mock, "another line");
    std::fs::write(dir.join("change.md"), change_md("add-login", "edited")).unwrap();
    assert_untracked_everywhere(&p, &mock, "the synced line");
    // A line added right after the line the sync changed.
    let next = change_md("add-login", "proposed") + "A later note.\n";
    std::fs::write(dir.join("change.md"), next).unwrap();
    assert_untracked_everywhere(&p, &mock, "next to the synced line");
    git(&p, &["checkout", "-q", "--", "."]);
    git(&p, &["switch", "-q", "plan"]);

    // Git writes every file with CRLF; the sync changes only an artifact.
    std::fs::write(p.dir.join(".gitattributes"), "* text eol=crlf\n").unwrap();
    git(&p, &["add", ".gitattributes"]);
    git(&p, &["commit", "-q", "-m", "crlf"]);
    let commit = git(&p, &["rev-parse", "HEAD"]);
    success(&run(&p, &mock, &["change", "pull", "add-login"]));
    write_artifact(&dir, "artifacts/login-mockup.png", b"mockup\nthree\n");
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    git(&p, &["commit", "-q", "-am", "version 3"]);
    git_at(
        &p,
        written_at(&p, "add-login") + 1,
        &["branch", "crlf", &commit],
    );
    git(&p, &["switch", "-q", "crlf"]);
    std::fs::remove_dir_all(&dir).unwrap();
    git(&p, &["checkout", "-q", "--", "goodflows"]);
    let written = std::fs::read(dir.join("artifacts/login-mockup.png")).unwrap();
    assert_eq!(written, b"mockup\r\none\r\n");
    assert!(std::fs::read_to_string(dir.join("change.md"))
        .unwrap()
        .contains("\r\n"));
    assert_untracked_everywhere(&p, &mock, "crlf");
}

// A branch made after a pull that adds a line right after the line the
// pull changed still holds that change, so it keeps the record: status
// says ahead and push sends the record's base (D28, D41).
#[test]
fn a_branch_editing_next_to_what_a_pull_changed_keeps_its_record() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "version 1"]);
    other_push(&state, "add-login", &change_files("add-login", "two"));
    success(&run(&p, &mock, &["change", "pull", "add-login"]));
    git_at(
        &p,
        written_at(&p, "add-login") + 1,
        &["switch", "-q", "-c", "build"],
    );
    let path = dir.join("change.md");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.ends_with("\n\ntwo\n"), "{text}");
    std::fs::write(&path, text + "A later note.\n").unwrap();

    let entry = status_entry(&p, &mock, "add-login");
    assert_eq!(
        (entry["sync"].clone(), entry["local_version"].clone()),
        (json!("ahead"), json!(2))
    );
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    assert_eq!(pushes(&mock).last().unwrap().json()["base_version"], 2);
}

/// As [`edit_why`], for a `change.md` with CRLF line endings.
fn edit_why_crlf(dir: &Path) {
    let path = dir.join("change.md");
    let text = std::fs::read_to_string(&path).unwrap();
    let edited = text.replace("People sign in.\r\n", "People sign in with a passkey.\r\n");
    assert_ne!(edited, text);
    std::fs::write(path, edited).unwrap();
}

// On a checkout where git writes CRLF (`* text eol=crlf`), a branch made
// after a sync that edits another line keeps the record, committed or
// not, while a stale branch made from the record's commit making the same
// edit falls back: line endings are compared as LF (D41).
#[test]
fn a_crlf_checkout_keeps_the_record_after_a_sync() {
    let p = checkout();
    std::fs::write(p.dir.join(".gitattributes"), "* text eol=crlf\n").unwrap();
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "version 1"]);
    std::fs::remove_dir_all(&dir).unwrap();
    git(&p, &["checkout", "-q", "--", "goodflows"]);
    let crlf = |note| change_md("add-login", note).replace('\n', "\r\n");
    assert_eq!(
        std::fs::read_to_string(dir.join("change.md")).unwrap(),
        crlf("proposed")
    );
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    let commit = git(&p, &["rev-parse", "HEAD"]);

    // The plan's sync changes one line and stays uncommitted.
    std::fs::write(dir.join("change.md"), crlf("two")).unwrap();
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    let time = written_at(&p, "add-login");
    git_at(&p, time + 1, &["branch", "stale", &commit]);
    git_at(&p, time + 1, &["switch", "-q", "-c", "build"]);
    edit_why_crlf(&dir);
    for committed in [false, true] {
        if committed {
            git(&p, &["commit", "-q", "-am", "build"]);
        }
        let entry = status_entry(&p, &mock, "add-login");
        assert_eq!(
            (entry["sync"].clone(), entry["local_version"].clone()),
            (json!("ahead"), json!(2)),
            "committed: {committed}"
        );
    }

    git(&p, &["switch", "-q", "stale"]);
    assert_eq!(
        std::fs::read_to_string(dir.join("change.md")).unwrap(),
        crlf("proposed")
    );
    edit_why_crlf(&dir);
    assert_untracked_everywhere(&p, &mock, "stale crlf");
    git(&p, &["checkout", "-q", "--", "."]);

    git(&p, &["switch", "-q", "build"]);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    assert_eq!(pushes(&mock).last().unwrap().json()["base_version"], 2);
}

// A branch made after a push whose commit lacks the change directory, as
// when the plan never committed it, keeps the record once it edits a text
// file: there is no older copy at that commit to hold (D28, D41).
#[test]
fn a_branch_from_a_commit_without_the_change_keeps_its_record() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    let commit = read_record(&p, "add-login").unwrap()["commit"].clone();
    assert_eq!(commit, json!(git(&p, &["rev-parse", "HEAD"])));
    let tree = git(&p, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert!(!tree.contains("goodflows/"), "{tree}");
    git_at(
        &p,
        written_at(&p, "add-login") + 1,
        &["switch", "-q", "-c", "build"],
    );
    edit_why(&dir);

    let entry = status_entry(&p, &mock, "add-login");
    assert_eq!(
        (entry["sync"].clone(), entry["local_version"].clone()),
        (json!("ahead"), json!(1))
    );
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    assert_eq!(pushes(&mock).last().unwrap().json()["base_version"], 1);
}

// A detached HEAD never uses the record, even one written detached (D28).
#[test]
fn a_detached_head_never_uses_the_record() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "version 1"]);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    git(&p, &["switch", "-q", "--detach"]);
    // Matching finds version 1 and writes a record on the detached HEAD.
    let output = run(&p, &mock, &["--json", "change", "push", "add-login"]);
    success(&output);
    assert_eq!(event(&output)["status"], "unchanged");
    assert_eq!(read_record(&p, "add-login").unwrap()["branch"], Value::Null);
    std::fs::write(dir.join("change.md"), change_md("add-login", "edited")).unwrap();
    let entry = status_entry(&p, &mock, "add-login");
    assert_eq!(
        (entry["sync"].clone(), entry["local_version"].clone()),
        (json!("untracked"), Value::Null)
    );
    let output = run(&p, &mock, &["change", "push", "add-login"]);
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    assert!(
        stderr(&output).contains("run goodflows change pull add-login"),
        "{}",
        stderr(&output)
    );
    assert_eq!(state.lock().unwrap().changes["add-login"].len(), 1);
}

// On a branch made a second after the record from its commit, a record
// with no commit, a commit the repository lacks or one that is not a SHA
// counts as no record: status says untracked and push matches (D28, D36,
// D39).
#[test]
fn a_record_head_does_not_descend_from_counts_as_none() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "version 1"]);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    let plan_head = git(&p, &["rev-parse", "HEAD"]);
    assert_eq!(read_record(&p, "add-login").unwrap()["commit"], plan_head);
    let time = written_at(&p, "add-login");
    git_at(&p, time + 1, &["branch", "other", &plan_head]);
    git(&p, &["switch", "-q", "other"]);
    // With its own commit the record serves this branch.
    assert_eq!(status_entry(&p, &mock, "add-login")["sync"], "synced");
    let edited = change_md("add-login", "edited");
    std::fs::write(dir.join("change.md"), &edited).unwrap();
    assert_eq!(status_entry(&p, &mock, "add-login")["sync"], "ahead");

    let missing = "0123456789abcdef0123456789abcdef01234567";
    for commit in [None, Some(missing), Some("--all")] {
        set_record_commit(&p, "add-login", commit);
        let entry = status_entry(&p, &mock, "add-login");
        assert_eq!(
            (entry["sync"].clone(), entry["local_version"].clone()),
            (json!("untracked"), Value::Null),
            "{commit:?}"
        );
        // With the record, base 1 would let this copy replace version 1.
        let output = run(&p, &mock, &["change", "push", "add-login"]);
        assert_eq!(code(&output), 1, "{commit:?}: {}", stderr(&output));
        assert!(
            stderr(&output).contains("run goodflows change pull add-login"),
            "{}",
            stderr(&output)
        );
    }
    assert_eq!(pushes(&mock).len(), 1);
    // On the branch that wrote it, a record without a commit still counts.
    set_record_commit(&p, "add-login", None);
    git(&p, &["checkout", "-q", "--", "."]);
    git(&p, &["switch", "-q", "plan"]);
    assert_eq!(status_entry(&p, &mock, "add-login")["sync"], "synced");
}

// Before the first commit the record has no commit and still serves the
// branch that wrote it.
#[test]
fn a_record_written_before_the_first_commit_serves_its_branch() {
    let p = Project::new(CONFIG);
    git(&p, &["init", "-q", "-b", "plan"]);
    let state = Shared::default();
    let mock = store(state.clone(), 50);
    success(&run(
        &p,
        &mock,
        &["change", "new", "add-login", "--title", "Sign in"],
    ));
    let dir = write_change(&p, "add-login");
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    let record = read_record(&p, "add-login").unwrap();
    assert_eq!(
        (record["branch"].clone(), record["commit"].clone()),
        (json!("plan"), Value::Null)
    );
    std::fs::write(dir.join("change.md"), change_md("add-login", "edited")).unwrap();
    assert_eq!(status_entry(&p, &mock, "add-login")["sync"], "ahead");
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    assert_eq!(pushes(&mock).last().unwrap().json()["base_version"], 1);
}

const SPEC: &str =
    "# auth Specification\n\n## Requirements\n\n### Requirement: Sign out\nPeople SHALL sign out.\n";

/// A bare origin whose `main` holds `goodflows/specs/auth/spec.md` and
/// `extra` (path and bytes), pushed from the checkout, which is back on
/// `plan` with `origin` pointing at it.
fn with_origin(p: &Project, extra: &[(&str, &[u8])]) -> tempfile::TempDir {
    let origin = tempfile::tempdir().unwrap();
    let path = origin.path().to_str().unwrap().to_owned();
    git(p, &["init", "-q", "--bare", &path]);
    git(p, &["checkout", "-q", "-b", "main"]);
    let spec = p.dir.join("goodflows/specs/auth/spec.md");
    std::fs::create_dir_all(spec.parent().unwrap()).unwrap();
    std::fs::write(spec, SPEC).unwrap();
    for (file, bytes) in extra {
        let file = p.dir.join(file);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
    }
    git(p, &["add", "."]);
    git(p, &["commit", "-q", "-m", "specs"]);
    git(p, &["remote", "add", "origin", &path]);
    git(p, &["push", "-q", "origin", "main"]);
    git(p, &["checkout", "-q", "plan"]);
    origin
}

/// The requests after the first `from` that are not reads, as `METHOD
/// path` without the project prefix and the query.
fn writes(mock: &Mock, from: usize) -> Vec<String> {
    mock.requests()[from..]
        .iter()
        .filter(|r| r.method != "GET")
        .map(|r| {
            let path = r.path.trim_start_matches(PREFIX);
            format!("{} {}", r.method, path.split('?').next().unwrap())
        })
        .collect()
}

/// The body of the last request sent to `path` under the project.
fn last_body(mock: &Mock, method: &str, path: &str) -> Value {
    let wanted = format!("{PREFIX}{path}");
    mock.requests()
        .into_iter()
        .rev()
        .find(|r| r.method == method && r.path == wanted)
        .unwrap_or_else(|| panic!("no {method} {path}"))
        .json()
}

fn meta_of(state: &Shared, id: &str) -> Meta {
    state.lock().unwrap().meta[id].clone()
}

// QA scenario 1
#[test]
fn move_uploads_the_specs_first_and_approves_the_synced_version() {
    let p = checkout();
    let _origin = with_origin(&p, &[]);
    let tip = git(&p, &["rev-parse", "origin/main"]);
    write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    success(&run(&p, &mock, &["change", "push", "add-login"]));

    let before = mock.requests().len();
    let args = ["--json", "change", "move", "add-login", "ready_for_human"];
    let output = run(&p, &mock, &args);
    success(&output);
    let moved = event(&output);
    assert_eq!(moved["type"], "change_move");
    assert_eq!(moved["schema_version"], 2);
    assert_eq!(moved["state"], "ready_for_human");
    assert_eq!(moved["title"], "add-login");
    assert_eq!(moved["approved_version"], Value::Null);
    // The snapshot goes up before the move, from main's tip.
    assert_eq!(
        writes(&mock, before),
        ["PUT /specs", "POST /changes/add-login/state"]
    );
    let snapshot = last_body(&mock, "PUT", "/specs");
    assert_eq!(snapshot["commit"], tip.as_str());
    assert_eq!(
        snapshot["files"],
        json!({"goodflows/specs/auth/spec.md": SPEC})
    );
    assert_eq!(snapshot["archived"], json!([]));
    assert_eq!(
        last_body(&mock, "POST", "/changes/add-login/state"),
        json!({"to": "ready_for_human"})
    );

    // The approving move names the synced version; the snapshot is current.
    let before = mock.requests().len();
    let args = [
        "--json",
        "change",
        "move",
        "add-login",
        "ready_for_agent",
        "--note",
        "Looks right",
    ];
    let output = run(&p, &mock, &args);
    success(&output);
    assert_eq!(event(&output)["state"], "ready_for_agent");
    assert_eq!(event(&output)["approved_version"], 1);
    assert_eq!(writes(&mock, before), ["POST /changes/add-login/state"]);
    assert_eq!(
        last_body(&mock, "POST", "/changes/add-login/state"),
        json!({"to": "ready_for_agent", "version": 1, "note": "Looks right"})
    );

    // The start move keeps the approval.
    let output = run(&p, &mock, &["change", "move", "add-login", "in_progress"]);
    success(&output);
    assert!(
        stdout(&output).contains("in_progress"),
        "{}",
        stdout(&output)
    );
    let meta = meta_of(&state, "add-login");
    assert_eq!(meta.state, "in_progress");
    assert_eq!(meta.approved_version, Some(1));
}

// QA scenario 2
#[test]
fn refused_moves_name_the_reason_and_the_next_step() {
    let p = checkout();
    let state = created(&["pics", "pics2", "broken"]);
    let mock = store(state.clone(), 50);
    let dir = write_change(&p, "pics");
    success(&run(&p, &mock, &["change", "push", "pics"]));
    let to_human = ["change", "move", "pics", "ready_for_human", "--no-fetch"];
    success(&run(&p, &mock, &to_human));
    let approve = ["change", "move", "pics", "ready_for_agent", "--no-fetch"];

    // A local copy ahead of its record: nothing is sent.
    std::fs::write(dir.join("change.md"), change_md("pics", "edited")).unwrap();
    let before = mock.requests().len();
    let output = run(&p, &mock, &approve);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("ahead"), "{}", stderr(&output));
    assert!(writes(&mock, before).is_empty());

    // No sync record counts as not synced, and sends nothing at all.
    std::fs::write(dir.join("change.md"), change_md("pics", "proposed")).unwrap();
    std::fs::remove_file(p.dir.join(".goodflows/changes/pics.json")).unwrap();
    let before = mock.requests().len();
    let output = run(&p, &mock, &approve);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("not synced"),
        "{}",
        stderr(&output)
    );
    assert!(stderr(&output).contains("--version"), "{}", stderr(&output));
    assert_eq!(mock.requests().len(), before);
    // --version names the version explicitly.
    let mut explicit = vec!["--json"];
    explicit.extend(approve);
    explicit.extend(["--version", "1"]);
    let output = run(&p, &mock, &explicit);
    success(&output);
    assert_eq!(event(&output)["approved_version"], 1);
    let output = run(&p, &mock, &[&approve[..], &["--version", "0"]].concat());
    assert_eq!(code(&output), 2);

    // A move no one makes names the reason, the states and a next step.
    success(&run(&p, &mock, &["change", "move", "pics", "in_progress"]));
    let output = run(&p, &mock, &["change", "move", "pics", "backlog"]);
    assert_eq!(code(&output), 1);
    let message = stderr(&output);
    for part in [
        "transition_not_allowed",
        "in_progress",
        "backlog",
        "abandoned",
    ] {
        assert!(message.contains(part), "{part}: {message}");
    }
    assert_eq!(meta_of(&state, "pics").state, "in_progress");
    let output = run(
        &p,
        &mock,
        &["change", "move", "pics", "ready_for_agent", "--no-fetch"],
    );
    assert_eq!(code(&output), 1);

    // A move the change requests make: state_derived names who makes it.
    state.lock().unwrap().meta.get_mut("pics").unwrap().state = "in_review".into();
    let before = mock.requests().len();
    let output = run(&p, &mock, &["change", "move", "pics", "in_progress"]);
    assert_eq!(code(&output), 1);
    let message = stderr(&output);
    for part in [
        "state_derived",
        "from in_review to in_progress",
        "not a person",
        "nothing moved",
        "goodflows cr",
    ] {
        assert!(message.contains(part), "{part}: {message}");
    }
    assert_eq!(writes(&mock, before), ["POST /changes/pics/state"]);
    assert_eq!(meta_of(&state, "pics").state, "in_review");

    // Abandoning a linked change: change_request_active lists its change requests.
    state
        .lock()
        .unwrap()
        .links
        .insert("pics".into(), vec![3, 5]);
    let output = run(&p, &mock, &["change", "move", "pics", "abandoned"]);
    assert_eq!(code(&output), 1);
    let message = stderr(&output);
    for part in [
        "change_request_active",
        "#3 (open), #5 (open)",
        "link pics",
        "not moved to abandoned",
        "goodflows cr close -n <number>",
    ] {
        assert!(message.contains(part), "{part}: {message}");
    }
    assert_eq!(meta_of(&state, "pics").state, "in_review");
    state.lock().unwrap().links.remove("pics");

    // change_invalid lists each error with its file, escaped.
    let broken = write_change(&p, "broken");
    let qa_text = qa("broken").replace("Sign in.\n\n- Expect", "BROKEN.\n\n- Expect");
    std::fs::write(broken.join("qa-scenarios.md"), qa_text).unwrap();
    success(&run(&p, &mock, &["change", "push", "broken"]));
    let output = run(
        &p,
        &mock,
        &["change", "move", "broken", "ready_for_human", "--no-fetch"],
    );
    assert_eq!(code(&output), 1);
    let message = stderr(&output);
    assert!(message.contains("change_invalid"), "{message}");
    assert!(
        message.contains("qa-scenarios.md: covers requirement Nope"),
        "{message}"
    );
    assert!(
        !message.chars().any(|c| c.is_control() && c != '\n'),
        "{message:?}"
    );
    assert_eq!(meta_of(&state, "broken").state, "backlog");

    // The approver policy refuses the approving move.
    write_change(&p, "pics2");
    success(&run(&p, &mock, &["change", "push", "pics2"]));
    let pics2 = ["change", "move", "pics2", "ready_for_agent", "--no-fetch"];
    success(&run(
        &p,
        &mock,
        &["change", "move", "pics2", "ready_for_human", "--no-fetch"],
    ));
    state.lock().unwrap().approver_other = true;
    let output = run(&p, &mock, &pics2);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("approver_forbidden"),
        "{}",
        stderr(&output)
    );
    assert!(
        stderr(&output).contains("ready_for_agent"),
        "{}",
        stderr(&output)
    );
    assert_eq!(meta_of(&state, "pics2").state, "ready_for_human");
    state.lock().unwrap().approver_other = false;

    // A newer version on the server: version_conflict names it.
    other_push(&state, "pics2", &change_files("pics2", "theirs"));
    let output = run(&p, &mock, &[&pics2[..], &["--version", "1"]].concat());
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("version 2"), "{}", stderr(&output));
    // Behind its record, the copy is not approved either.
    let before = mock.requests().len();
    let output = run(&p, &mock, &pics2);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("behind"), "{}", stderr(&output));
    assert!(writes(&mock, before).is_empty());

    // Usage errors send nothing.
    let before = mock.requests().len();
    let long = "e\u{301}".repeat(4001);
    for args in [
        vec!["change", "move", "pics2", "shipped"],
        vec!["change", "move", "pics2", "in_review"],
        vec!["change", "move", "pics2", "backlog", "--note", &long],
        vec!["change", "move", "pics2", "backlog", "--note"],
    ] {
        let output = run(&p, &mock, &args);
        assert_eq!(code(&output), 2, "{args:?}: {}", stderr(&output));
    }
    assert_eq!(mock.requests().len(), before);
    // 4,000 grapheme clusters of two code points each are a note the server takes.
    let note = "e\u{301}".repeat(4000);
    success(&run(
        &p,
        &mock,
        &["change", "move", "pics2", "backlog", "--note", &note],
    ));
    assert_eq!(
        last_body(&mock, "POST", "/changes/pics2/state")["note"],
        note.as_str()
    );

    // A 503 with retry-after is sent again, up to 3 times.
    let busy = || {
        (
            503,
            Some("0".to_owned()),
            json!({"errors": {"detail": "busy"}}),
        )
    };
    let moves = |mock: &Mock, from: usize| {
        writes(mock, from)
            .iter()
            .filter(|w| w.ends_with("/state"))
            .count()
    };
    state.lock().unwrap().move_replies = VecDeque::from([busy(), busy(), busy()]);
    let before = mock.requests().len();
    let to_human = ["change", "move", "pics2", "ready_for_human", "--no-fetch"];
    success(&run(&p, &mock, &to_human));
    assert_eq!(moves(&mock, before), 4);
    state.lock().unwrap().move_replies = VecDeque::from([busy(), busy(), busy(), busy()]);
    let before = mock.requests().len();
    let output = run(&p, &mock, &["change", "move", "pics2", "backlog"]);
    assert_eq!(code(&output), 1);
    assert_eq!(moves(&mock, before), 4);
    state.lock().unwrap().move_replies.clear();
    // Without retry-after, or for any other answer, it is not sent again.
    state.lock().unwrap().move_replies =
        VecDeque::from([(503, None, json!({"errors": {"detail": "busy"}}))]);
    let before = mock.requests().len();
    assert_eq!(
        code(&run(&p, &mock, &["change", "move", "pics2", "backlog"])),
        1
    );
    assert_eq!(moves(&mock, before), 1);
}

// QA scenario 3
#[test]
fn set_edits_work_fields_and_tags_label_changes_the_list_filters() {
    let p = checkout();
    let state = Shared::default();
    for id in ["add-login", "pics"] {
        seed(&state, id, &[("proposed", change_files(id, "proposed"))]);
    }
    let mock = store(state.clone(), 50);

    let output = run(
        &p,
        &mock,
        &[
            "--json", "change", "tags", "create", "ui", "--color", "blue",
        ],
    );
    success(&output);
    assert_eq!(event(&output)["type"], "change_tag");
    assert_eq!(event(&output)["schema_version"], 2);
    assert_eq!(
        event(&output)["tag"],
        json!({"name": "ui", "color": "blue"})
    );
    assert_eq!(
        last_body(&mock, "POST", "/tags"),
        json!({"name": "ui", "color": "blue"})
    );
    success(&run(&p, &mock, &["change", "tags", "create", "backend"]));
    assert_eq!(
        last_body(&mock, "POST", "/tags"),
        json!({"name": "backend"})
    );
    let output = run(&p, &mock, &["change", "tags", "create", "UI"]);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("ui (blue)"), "{}", stderr(&output));

    // Every field given goes in one PATCH; no version is stored.
    let before = mock.requests().len();
    let output = run(
        &p,
        &mock,
        &[
            "--json",
            "change",
            "set",
            "add-login",
            "--title",
            "Sign in with a link",
            "--assignee",
            "t@example.com",
            "--priority",
            "high",
            "--tags",
            "ui,backend",
        ],
    );
    success(&output);
    let set = event(&output);
    assert_eq!(set["type"], "change_set");
    assert_eq!(set["schema_version"], 2);
    assert_eq!(set["change"]["title"], "Sign in with a link");
    assert_eq!(set["change"]["assignee"]["email"], "t@example.com");
    assert_eq!(set["change"]["priority"], "high");
    assert_eq!(
        set["change"]["tags"],
        json!([{"name": "ui", "color": "blue"}, {"name": "backend", "color": "gray"}])
    );
    assert_eq!(writes(&mock, before), ["PATCH /changes/add-login"]);
    assert_eq!(
        last_body(&mock, "PATCH", "/changes/add-login"),
        json!({"title": "Sign in with a link", "assignee": "t@example.com",
               "priority": "high", "tags": ["ui", "backend"]})
    );
    assert_eq!(state.lock().unwrap().changes["add-login"].len(), 1);

    // Names in --tags are trimmed and empty ones dropped.
    success(&run(
        &p,
        &mock,
        &[
            "change",
            "set",
            "pics",
            "--tags",
            "ui, , backend",
            "--priority=high",
        ],
    ));
    assert_eq!(
        last_body(&mock, "PATCH", "/changes/pics"),
        json!({"tags": ["ui", "backend"], "priority": "high"})
    );

    // Rank, none and an empty tag list.
    success(&run(
        &p,
        &mock,
        &["change", "set", "pics", "--before", "add-login"],
    ));
    assert_eq!(
        last_body(&mock, "PATCH", "/changes/pics"),
        json!({"rank": {"before": "add-login"}})
    );
    let output = run(&p, &mock, &["--json", "change", "list", "--sort", "rank"]);
    success(&output);
    let ids: Vec<Value> = event(&output)["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["change_id"].clone())
        .collect();
    assert_eq!(ids, [json!("pics"), json!("add-login")]);
    assert!(mock.requests().last().unwrap().path.contains("sort=rank"));
    success(&run(
        &p,
        &mock,
        &[
            "change",
            "set",
            "pics",
            "--assignee",
            "none",
            "--tags",
            "",
            "--after",
            "add-login",
        ],
    ));
    assert_eq!(
        last_body(&mock, "PATCH", "/changes/pics"),
        json!({"assignee": null, "tags": [], "rank": {"after": "add-login"}})
    );

    // An unknown value is named; usage errors send nothing.
    let output = run(&p, &mock, &["change", "set", "add-login", "--tags", "nope"]);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("nope"), "{}", stderr(&output));
    let output = run(
        &p,
        &mock,
        &["change", "set", "add-login", "--assignee", "x@example.com"],
    );
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("x@example.com"),
        "{}",
        stderr(&output)
    );
    let output = run(
        &p,
        &mock,
        &["change", "set", "add-login", "--after", "ghost"],
    );
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("ghost"), "{}", stderr(&output));
    let before = mock.requests().len();
    for args in [
        vec![
            "change",
            "set",
            "add-login",
            "--before",
            "pics",
            "--after",
            "pics",
        ],
        vec!["change", "set", "add-login"],
        vec!["change", "set", "add-login", "--priority", "highest"],
    ] {
        let output = run(&p, &mock, &args);
        assert_eq!(code(&output), 2, "{args:?}: {}", stderr(&output));
    }
    assert_eq!(mock.requests().len(), before);

    // The list's filters, and its rows' work fields.
    let output = run(
        &p,
        &mock,
        &[
            "--json",
            "change",
            "list",
            "--tag",
            "ui",
            "--priority",
            "high,urgent",
        ],
    );
    success(&output);
    let rows = event(&output)["changes"].clone();
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["change_id"], "add-login");
    let path = mock.requests().last().unwrap().path.clone();
    assert!(path.contains("tag=ui"), "{path}");
    assert!(path.contains("priority=high%2Curgent"), "{path}");
    assert!(path.contains("sort=updated"), "{path}");
    let output = run(&p, &mock, &["change", "list", "--tag", "ui"]);
    success(&output);
    assert_eq!(
        stdout(&output).trim_end(),
        "add-login  backlog  feature  Sign in with a link  t@example.com  high  ui, backend  v1  2026-11-21T10:00:00Z  -"
    );
    let output = run(
        &p,
        &mock,
        &["--json", "change", "list", "--assignee", "none"],
    );
    success(&output);
    let ids: Vec<Value> = event(&output)["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["change_id"].clone())
        .collect();
    assert_eq!(ids, [json!("pics")]);
    success(&run(
        &p,
        &mock,
        &["change", "list", "--assignee", "t@example.com"],
    ));
    assert!(mock
        .requests()
        .last()
        .unwrap()
        .path
        .contains("assignee=t%40example.com"));
    let output = run(&p, &mock, &["change", "list", "--tag", "nope"]);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("HTTP 422"), "{}", stderr(&output));
    assert_eq!(
        code(&run(&p, &mock, &["change", "list", "--sort", "nope"])),
        2
    );

    // Rename and recolor, list, and delete only with --yes.
    success(&run(
        &p,
        &mock,
        &[
            "change", "tags", "edit", "ui", "--name", "frontend", "--color", "teal",
        ],
    ));
    assert_eq!(
        last_body(&mock, "PATCH", "/tags/ui"),
        json!({"name": "frontend", "color": "teal"})
    );
    // A slash in a name stays inside its path segment; no such tag exists.
    let output = run(
        &p,
        &mock,
        &["change", "tags", "edit", "a/b", "--color", "red"],
    );
    assert_eq!(code(&output), 1);
    assert_eq!(
        last_body(&mock, "PATCH", "/tags/a%2Fb"),
        json!({"color": "red"})
    );
    let before = mock.requests().len();
    assert_eq!(
        code(&run(&p, &mock, &["change", "tags", "edit", "frontend"])),
        2
    );
    assert_eq!(
        code(&run(&p, &mock, &["change", "tags", "delete", "backend"])),
        2
    );
    assert_eq!(mock.requests().len(), before);
    let output = run(&p, &mock, &["--json", "change", "tags", "list"]);
    success(&output);
    assert_eq!(event(&output)["type"], "change_tags");
    assert_eq!(event(&output)["schema_version"], 2);
    assert_eq!(
        event(&output)["tags"],
        json!([{"name": "backend", "color": "gray"}, {"name": "frontend", "color": "teal"}])
    );
    let output = run(&p, &mock, &["change", "tags", "list"]);
    assert!(
        stdout(&output).contains("frontend  teal"),
        "{}",
        stdout(&output)
    );

    // A tag name holding control characters is escaped in the list and in change set.
    let odd = "odd\u{1b}[2J\u{9b}2J\u{85}tag";
    {
        let mut state = state.lock().unwrap();
        state.tags.push((odd.into(), "red\u{1b}[31m".into()));
        state
            .meta
            .get_mut("add-login")
            .unwrap()
            .tags
            .push(odd.into());
    }
    let no_raw_controls = |text: &str| !text.chars().any(|c| c.is_control() && c != '\n');
    let output = run(&p, &mock, &["change", "tags", "list"]);
    success(&output);
    let text = stdout(&output);
    assert!(no_raw_controls(&text), "{text:?}");
    assert!(
        text.contains("odd\\u{1b}[2J\\u{9b}2J\\u{85}tag  red\\u{1b}[31m"),
        "{text}"
    );
    let output = run(
        &p,
        &mock,
        &["change", "set", "add-login", "--priority", "low"],
    );
    success(&output);
    let text = stdout(&output);
    assert!(no_raw_controls(&text), "{text:?}");
    assert!(text.contains("odd\\u{1b}[2J\\u{9b}2J\\u{85}tag"), "{text}");
    {
        let mut state = state.lock().unwrap();
        state.tags.retain(|(name, _)| name != odd);
        state
            .meta
            .get_mut("add-login")
            .unwrap()
            .tags
            .retain(|name| name != odd);
    }
    let output = run(
        &p,
        &mock,
        &["--json", "change", "tags", "delete", "backend", "--yes"],
    );
    success(&output);
    assert_eq!(event(&output)["type"], "change_tag_delete");
    assert_eq!(event(&output)["schema_version"], 2);
    assert_eq!(event(&output)["name"], "backend");
    assert_eq!(meta_of(&state, "add-login").tags, ["frontend"]);
    assert_eq!(
        code(&run(
            &p,
            &mock,
            &["change", "tags", "delete", "ghost", "--yes"]
        )),
        1
    );
    assert_eq!(
        code(&run(
            &p,
            &mock,
            &["change", "tags", "edit", "ghost", "--color", "red"]
        )),
        1
    );
}

// QA scenario 4
#[test]
fn moves_lists_every_recorded_move_newest_first() {
    let p = checkout();
    let state = Shared::default();
    seed(
        &state,
        "add-login",
        &[("proposed", change_files("add-login", "proposed"))],
    );
    let moved = |from: Value, to: &str, cause: &str, version: Value, note: Value, cr: Value| {
        json!({"from": from, "to": to, "cause": cause, "version": version, "note": note,
               "change_request_number": cr, "verdict_state": null,
               "member": if cr.is_null() { json!({"user_id": "u1"}) } else { Value::Null },
               "key_id": "k1", "moved_at": "2026-11-21T10:00:00Z"})
    };
    let recorded = vec![
        moved(
            Value::Null,
            "backlog",
            "person",
            Value::Null,
            Value::Null,
            Value::Null,
        ),
        moved(
            json!("backlog"),
            "ready_for_human",
            "person",
            Value::Null,
            Value::Null,
            Value::Null,
        ),
        moved(
            json!("ready_for_human"),
            "ready_for_agent",
            "person",
            json!(1),
            json!("Looks right\u{1b}[2J\u{9b}2J\u{85}"),
            Value::Null,
        ),
        moved(
            json!("ready_for_agent"),
            "in_progress",
            "person",
            Value::Null,
            Value::Null,
            Value::Null,
        ),
        moved(
            json!("in_progress"),
            "in_review",
            "change_request",
            Value::Null,
            Value::Null,
            json!(12),
        ),
    ];
    state
        .lock()
        .unwrap()
        .transitions
        .insert("add-login".into(), recorded.clone());
    let mock = store(state.clone(), 2);

    let output = run(&p, &mock, &["--json", "change", "moves", "add-login"]);
    success(&output);
    let listed = event(&output);
    assert_eq!(listed["type"], "change_moves");
    assert_eq!(listed["schema_version"], 2);
    assert_eq!(listed["id"], "add-login");
    let newest_first: Vec<Value> = recorded.iter().rev().cloned().collect();
    assert_eq!(listed["moves"], json!(newest_first));
    let paths: Vec<String> = mock.requests().iter().map(|r| r.path.clone()).collect();
    assert_eq!(
        paths,
        [
            format!("{PREFIX}/changes/add-login/transitions?limit=200"),
            format!("{PREFIX}/changes/add-login/transitions?limit=200&cursor=2"),
            format!("{PREFIX}/changes/add-login/transitions?limit=200&cursor=4"),
        ]
    );

    let output = run(&p, &mock, &["change", "moves", "add-login"]);
    success(&output);
    let text = stdout(&output);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 5, "{text}");
    assert!(lines[0].contains("in_progress → in_review"), "{text}");
    assert!(lines[0].contains("change request #12"), "{text}");
    assert!(
        lines[2].contains("ready_for_human → ready_for_agent"),
        "{text}"
    );
    assert!(lines[2].contains("v1"), "{text}");
    assert!(lines[2].contains("Looks right"), "{text}");
    assert!(lines[2].contains("u1"), "{text}");
    assert!(lines[2].contains("2026-11-21T10:00:00Z"), "{text}");
    assert!(lines[4].contains("created → backlog"), "{text}");
    assert!(
        !text.chars().any(|c| c.is_control() && c != '\n'),
        "{text:?}"
    );

    assert_eq!(code(&run(&p, &mock, &["change", "moves", "ghost"])), 1);
}

// QA scenario 5
#[test]
fn specs_push_uploads_the_default_branchs_specs() {
    let p = checkout();
    let nested =
        "# sub Specification\n\n## Requirements\n\n### Requirement: Nested\nIt SHALL nest.\n";
    let _origin = with_origin(
        &p,
        &[
            (
                "goodflows/changes/archive/2026-01-01-old-one/change.md",
                b"old\n",
            ),
            ("goodflows/changes/archive/notes.txt", b"stray\n"),
            (
                "goodflows/changes/archive/2026-02-02-summary-one.md",
                b"summary\n",
            ),
            (
                "goodflows/changes/archive/2026-03-03-old-one.md",
                b"again\n",
            ),
            (
                "goodflows/changes/archive/2026-04-04-Bad_Id/change.md",
                b"bad\n",
            ),
            ("goodflows/changes/archive/2026-05-05-notes.txt", b"stray\n"),
            ("goodflows/specs/README.md", b"not a spec\n"),
            ("goodflows/specs/Invalid/spec.md", b"bad name\n"),
            ("goodflows/specs/area/sub/spec.md", nested.as_bytes()),
        ],
    );
    let first = git(&p, &["rev-parse", "origin/main"]);
    // main moves on; this checkout's origin/main is left behind.
    git(&p, &["checkout", "-q", "main"]);
    std::fs::write(
        p.dir.join("goodflows/specs/auth/spec.md"),
        format!("{SPEC}\nNewer.\n"),
    )
    .unwrap();
    git(&p, &["commit", "-q", "-am", "newer"]);
    git(&p, &["push", "-q", "origin", "main"]);
    let tip = git(&p, &["rev-parse", "HEAD"]);
    git(&p, &["checkout", "-q", "plan"]);
    git(&p, &["update-ref", "refs/remotes/origin/main", &first]);
    // The feature branch's own specs are never uploaded.
    let billing = p.dir.join("goodflows/specs/billing/spec.md");
    std::fs::create_dir_all(billing.parent().unwrap()).unwrap();
    std::fs::write(&billing, SPEC.replace("auth", "billing")).unwrap();
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "billing"]);
    let state = Shared::default();
    seed(
        &state,
        "add-login",
        &[("proposed", change_files("add-login", "proposed"))],
    );
    let mock = store(state.clone(), 50);

    let output = run(&p, &mock, &["--json", "change", "specs", "push"]);
    success(&output);
    let pushed = event(&output);
    assert_eq!(pushed["type"], "change_specs_push");
    assert_eq!(pushed["schema_version"], 2);
    assert_eq!(pushed["commit"], tip.as_str());
    assert_eq!(pushed["files"], 2);
    assert_eq!(pushed["unchanged"], false);
    let body = last_body(&mock, "PUT", "/specs");
    assert_eq!(
        body,
        json!({"commit": tip, "files": {
                   "goodflows/specs/area/sub/spec.md": nested,
                   "goodflows/specs/auth/spec.md": format!("{SPEC}\nNewer.\n")},
               "archived": ["old-one", "summary-one"]})
    );

    let output = run(&p, &mock, &["--json", "change", "specs", "push"]);
    success(&output);
    assert_eq!(event(&output)["unchanged"], true);

    // A fetch that fails stops the move before anything is sent.
    git(&p, &["update-ref", "refs/remotes/origin/main", &first]);
    let url = git(&p, &["remote", "get-url", "origin"]);
    git(&p, &["remote", "set-url", "origin", "/nonexistent"]);
    let before = mock.requests().len();
    let output = run(
        &p,
        &mock,
        &["change", "move", "add-login", "ready_for_human"],
    );
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("--no-fetch"),
        "{}",
        stderr(&output)
    );
    assert!(stderr(&output).contains("fetch"), "{}", stderr(&output));
    assert!(writes(&mock, before).is_empty());
    let output = run(&p, &mock, &["change", "specs", "push"]);
    assert_eq!(code(&output), 1);
    assert!(writes(&mock, before).is_empty());

    // --no-fetch reads origin/main as this checkout has it.
    let output = run(
        &p,
        &mock,
        &["--json", "change", "specs", "push", "--no-fetch"],
    );
    success(&output);
    assert_eq!(event(&output)["commit"], first.as_str());
    git(&p, &["remote", "set-url", "origin", &url]);

    // A default branch origin does not have: named, nothing sent.
    state.lock().unwrap().default_branch = Some("trunk".into());
    let before = mock.requests().len();
    for args in [
        vec!["change", "specs", "push"],
        vec!["change", "specs", "push", "--no-fetch"],
    ] {
        let output = run(&p, &mock, &args);
        assert_eq!(code(&output), 1, "{args:?}");
        assert!(stderr(&output).contains("trunk"), "{}", stderr(&output));
        assert!(stderr(&output).contains("server"), "{}", stderr(&output));
    }
    assert!(writes(&mock, before).is_empty());
    state.lock().unwrap().default_branch = None;

    // A spec file the server cannot store as text: named, nothing sent.
    for (name, bytes) in [
        ("latin", &b"## Requirements\n\xff\n"[..]),
        ("nul", &b"## Requirements\n\0\n"[..]),
    ] {
        git(&p, &["checkout", "-q", "main"]);
        let file = p.dir.join(format!("goodflows/specs/{name}/spec.md"));
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, bytes).unwrap();
        git(&p, &["add", "."]);
        git(&p, &["commit", "-q", "-m", name]);
        git(&p, &["push", "-q", "origin", "main"]);
        git(
            &p,
            &["rm", "-q", &format!("goodflows/specs/{name}/spec.md")],
        );
        git(&p, &["commit", "-q", "-m", "drop"]);
        git(&p, &["checkout", "-q", "plan"]);
        let before = mock.requests().len();
        let output = run(&p, &mock, &["change", "specs", "push"]);
        assert_eq!(code(&output), 1, "{name}");
        assert!(
            stderr(&output).contains(&format!("goodflows/specs/{name}/spec.md")),
            "{}",
            stderr(&output)
        );
        assert!(
            stderr(&output).contains("fix the file on the default branch"),
            "{}",
            stderr(&output)
        );
        assert!(
            !stderr(&output).contains("--no-fetch"),
            "{}",
            stderr(&output)
        );
        // The automatic upload still points past the block with --no-fetch.
        let output = run(&p, &mock, &["change", "validate", "ghost"]);
        assert_eq!(code(&output), 1, "{name}");
        assert!(
            stderr(&output).contains(&format!("goodflows/specs/{name}/spec.md")),
            "{}",
            stderr(&output)
        );
        assert!(
            stderr(&output).contains("--no-fetch"),
            "{}",
            stderr(&output)
        );
        assert!(writes(&mock, before).is_empty());
        git(&p, &["checkout", "-q", "main"]);
        git(&p, &["push", "-q", "origin", "main"]);
        git(&p, &["checkout", "-q", "plan"]);
    }

    // Without an origin remote nothing is sent.
    git(&p, &["remote", "remove", "origin"]);
    let before = mock.requests().len();
    for args in [
        vec!["change", "specs", "push"],
        vec!["change", "specs", "push", "--no-fetch"],
    ] {
        let output = run(&p, &mock, &args);
        assert_eq!(code(&output), 1, "{args:?}");
        assert!(stderr(&output).contains("origin"), "{}", stderr(&output));
    }
    assert!(writes(&mock, before).is_empty());
}

// QA scenario 10, as archive-changes-to-summary D18 changes it: the
// archive push's own gate validates, and no validation request is sent.
#[test]
fn archive_is_validated_by_its_push_before_it_changes_the_checkout() {
    let p = checkout();
    let _origin = with_origin(&p, &[]);
    let dir = write_change(&p, "add-login");
    let state = fresh();
    let mock = store(state.clone(), 50);
    success(&run(&p, &mock, &["change", "push", "add-login"]));
    {
        let mut state = state.lock().unwrap();
        let meta = state.meta.get_mut("add-login").unwrap();
        meta.state = "in_progress".into();
        meta.approved_version = Some(1);
    }
    success(&p.run(&["change", "verified", "add-login", "--base", "plan"]));

    // The gate's errors refuse the archive, escaped, changing nothing.
    let change = dir.join("change.md");
    let good = std::fs::read_to_string(&change).unwrap();
    std::fs::write(&change, format!("{good}\nBROKEN\n")).unwrap();
    let before = mock.requests().len();
    let output = run(&p, &mock, &["change", "archive", "add-login"]);
    assert_eq!(code(&output), 1);
    let message = stderr(&output);
    assert!(
        message.contains("change.md: covers requirement Nope"),
        "{message}"
    );
    assert!(
        !message.chars().any(|c| c.is_control() && c != '\n'),
        "{message:?}"
    );
    assert!(dir.is_dir());
    assert!(!p.dir.join("goodflows/specs/auth/spec.md").exists());
    assert_eq!(
        writes(&mock, before),
        ["PUT /specs", "POST /changes/add-login/versions"]
    );
    std::fs::write(&change, &good).unwrap();

    // A 503 with retry-after is retried; then the change archives.
    state.lock().unwrap().archive_busy = 1;
    let files = read_dir(&dir);
    let before = mock.requests().len();
    let output = run(&p, &mock, &["--json", "change", "archive", "add-login"]);
    success(&output);
    assert_eq!(event(&output)["type"], "change_archive");
    assert_eq!(
        writes(&mock, before),
        [
            "POST /changes/add-login/versions",
            "POST /changes/add-login/versions"
        ]
    );
    let sent = last_body(&mock, "POST", "/changes/add-login/versions");
    assert_eq!(sent["files"], files_value(&files));
    assert!(!dir.exists());
    assert!(p.dir.join("goodflows/specs/auth/spec.md").is_file());

    // Valid on the server, yet a dependency is not archived here.
    let needs = write_own_change(&p, "needs-dep");
    write_own_change(&p, "other-active");
    let text = std::fs::read_to_string(needs.join("change.md"))
        .unwrap()
        .replace("depends_on: []", "depends_on: [other-active]");
    std::fs::write(needs.join("change.md"), text).unwrap();
    // And a delta that cannot merge into goodflows/specs/.
    let unmerged = write_own_change(&p, "unmerged");
    std::fs::write(
        unmerged.join("specs/unmerged/spec.md"),
        "## MODIFIED Requirements\n\n### Requirement: Missing\nRefs: G1\nIt SHALL be.\n",
    )
    .unwrap();
    for id in ["needs-dep", "unmerged"] {
        seed(&state, id, &[("proposed", change_files(id, "proposed"))]);
        state.lock().unwrap().meta.get_mut(id).unwrap().state = "in_progress".into();
        success(&p.run(&["change", "verified", id, "--base", "plan"]));
        let output = run(&p, &mock, &["change", "archive", id, "--no-fetch"]);
        assert_eq!(code(&output), 1, "{id}");
        let message = stderr(&output);
        let named = if id == "needs-dep" {
            "other-active"
        } else {
            "Missing"
        };
        assert!(message.contains(named), "{id}: {message}");
        assert!(p.dir.join("goodflows/changes").join(id).is_dir());
    }
    assert!(!p.dir.join("goodflows/specs/unmerged").exists());

    // A failed upload stops the archive before it validates.
    seed(
        &state,
        "other-active",
        &[("proposed", change_files("other-active", "proposed"))],
    );
    state
        .lock()
        .unwrap()
        .meta
        .get_mut("other-active")
        .unwrap()
        .state = "in_progress".into();
    let url = git(&p, &["remote", "get-url", "origin"]);
    git(&p, &["remote", "set-url", "origin", "/nonexistent"]);
    let before = mock.requests().len();
    let output = run(&p, &mock, &["change", "archive", "other-active"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("--no-fetch"),
        "{}",
        stderr(&output)
    );
    assert!(writes(&mock, before).is_empty());
    assert!(p.dir.join("goodflows/changes/other-active").is_dir());
    git(&p, &["remote", "set-url", "origin", &url]);
}

/// The `POST .../changes/validate` requests after the first `from`.
fn validations(mock: &Mock, from: usize) -> Vec<Request> {
    mock.requests()[from..]
        .iter()
        .filter(|r| r.method == "POST" && r.path == format!("{PREFIX}/changes/validate"))
        .cloned()
        .collect()
}

// add-change-state-commands QA scenario 6
#[test]
fn validate_asks_the_server_and_local_works_offline() {
    let p = checkout();
    let _origin = with_origin(&p, &[]);
    let login = write_change(&p, "add-login");
    let broken = write_change(&p, "broken");
    std::fs::write(broken.join("qa-scenarios.md"), qa("broken") + "\nBROKEN\n").unwrap();
    let state = fresh();
    let mock = store(state.clone(), 50);

    // The specs go up first, then one validation per change; the server's
    // error is that change's, with its file.
    let before = mock.requests().len();
    let output = run(
        &p,
        &mock,
        &["--json", "change", "validate", "add-login", "broken"],
    );
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    let e = event(&output);
    assert_eq!(e["type"], "change_validation");
    assert_eq!(e["schema_version"], 2);
    assert_eq!(e["ok"], false);
    let files = e["files"].as_array().unwrap();
    assert_eq!(files[0]["file"], "goodflows/changes/add-login");
    assert_eq!(files[0]["ok"], true);
    assert_eq!(files[0]["errors"], json!([]));
    assert_eq!(
        (
            files[0]["errors_total"].clone(),
            files[0]["warnings_total"].clone()
        ),
        (json!(0), json!(0))
    );
    assert_eq!(files[1]["file"], "goodflows/changes/broken");
    assert_eq!(files[1]["errors"][0]["path"], "qa-scenarios.md");
    assert!(files[1]["errors"][0]["message"]
        .as_str()
        .unwrap()
        .contains("covers requirement Nope"));
    assert_eq!(files[1]["errors_total"], 1);
    assert_eq!(
        writes(&mock, before),
        [
            "PUT /specs",
            "POST /changes/validate",
            "POST /changes/validate"
        ]
    );
    let bodies: Vec<Value> = validations(&mock, before)
        .iter()
        .map(|r| r.json())
        .collect();
    for dir in [&login, &broken] {
        assert!(bodies.contains(&json!({"files": files_value(&read_dir(dir))})));
    }

    // The text names each error's file, escaped; the snapshot is not sent again.
    let before = mock.requests().len();
    let output = run(&p, &mock, &["change", "validate", "add-login", "broken"]);
    assert_eq!(code(&output), 1);
    let text = stdout(&output);
    assert!(
        text.contains("goodflows/changes/broken/qa-scenarios.md: covers requirement Nope"),
        "{text}"
    );
    assert!(
        !text.chars().any(|c| c.is_control() && c != '\n'),
        "{text:?}"
    );
    assert_eq!(
        writes(&mock, before),
        ["POST /changes/validate", "POST /changes/validate"]
    );

    // Warnings never fail it; a capped list says how many it left out.
    let warned = json!({"data": {"valid": true, "errors": [], "errors_total": 0,
        "warnings": [{"path": null, "message": "goal G1 is cited by no requirement"}],
        "warnings_total": 3, "specs_commit": null, "validated_at": "2026-11-20T10:00:00Z"}});
    state
        .lock()
        .unwrap()
        .validate_replies
        .push_back((200, None, warned));
    let output = run(&p, &mock, &["change", "validate", "add-login"]);
    success(&output);
    let text = stdout(&output);
    assert!(
        text.contains("goal G1 is cited by no requirement"),
        "{text}"
    );
    assert!(text.contains("2 more"), "{text}");

    // A 503 with retry-after is sent again; one still busy after 3 retries
    // is reported as not validated, naming --local, and the others are kept.
    state.lock().unwrap().validate_replies.push_back((
        503,
        Some("0".into()),
        json!({"errors": {"detail": "busy"}}),
    ));
    let before = mock.requests().len();
    success(&run(&p, &mock, &["change", "validate", "add-login"]));
    assert_eq!(validations(&mock, before).len(), 2);
    state
        .lock()
        .unwrap()
        .validate_busy
        .insert("add-login".into());
    let before = mock.requests().len();
    let output = run(
        &p,
        &mock,
        &["--json", "change", "validate", "add-login", "broken"],
    );
    assert_eq!(code(&output), 1);
    let e = event(&output);
    let error = &e["files"][0]["errors"];
    assert_eq!(error.as_array().unwrap().len(), 1, "{e}");
    assert_eq!(error[0]["path"], Value::Null);
    let message = error[0]["message"].as_str().unwrap();
    assert!(message.contains("could not validate"), "{message}");
    assert!(message.contains("--local"), "{message}");
    assert_eq!(e["files"][1]["errors"][0]["path"], "qa-scenarios.md");
    assert_eq!(validations(&mock, before).len(), 5);
    state.lock().unwrap().validate_busy.clear();

    // A 422 or 413 from the route is that change's error, not retried.
    let declared = format!(
        "cites artifacts/a.png#sha256={}, but this push declares no artifact artifacts/a.png",
        "a".repeat(64)
    );
    state.lock().unwrap().validate_replies.push_back((
        422,
        None,
        json!({"errors": {"files.qa-scenarios.md": [declared], "body": ["is odd"]}}),
    ));
    let before = mock.requests().len();
    let output = run(&p, &mock, &["--json", "change", "validate", "add-login"]);
    assert_eq!(code(&output), 1);
    let errors = event(&output)["files"][0]["errors"].clone();
    assert!(
        errors
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["path"] == "qa-scenarios.md"
                && e["message"].as_str().unwrap().contains(&declared)),
        "{errors}"
    );
    assert!(
        errors
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["path"].is_null() && e["message"].as_str().unwrap().contains("is odd")),
        "{errors}"
    );
    assert_eq!(validations(&mock, before).len(), 1);
    // A key past a file's path names that file, with the rest in the message;
    // a key naming no file that was sent has no path.
    state.lock().unwrap().validate_replies.push_back((
        422,
        None,
        json!({"errors": {
            "files.qa-scenarios.md.change": ["must equal the id in change.md"],
            "files.qa-scenarios.md.scenarios[0].id": ["is not an integer"],
            "files.qa-scenarios.mdx": ["is unknown"],
        }}),
    ));
    let output = run(&p, &mock, &["--json", "change", "validate", "add-login"]);
    assert_eq!(code(&output), 1);
    let errors = event(&output)["files"][0]["errors"].clone();
    let found = |path: Value, part: &str| {
        errors
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["path"] == path && e["message"].as_str().unwrap().contains(part))
    };
    assert!(
        found(
            json!("qa-scenarios.md"),
            "change: must equal the id in change.md"
        ),
        "{errors}"
    );
    assert!(
        found(
            json!("qa-scenarios.md"),
            "scenarios[0].id: is not an integer"
        ),
        "{errors}"
    );
    assert!(
        found(Value::Null, "files.qa-scenarios.mdx: is unknown"),
        "{errors}"
    );
    assert_eq!(errors.as_array().unwrap().len(), 3, "{errors}");
    state.lock().unwrap().validate_replies.push_back((
        413,
        None,
        json!({"errors": {"detail": "Body exceeds the size limit"}}),
    ));
    let output = run(&p, &mock, &["--json", "change", "validate", "add-login"]);
    assert_eq!(code(&output), 1);
    let error = &event(&output)["files"][0]["errors"][0];
    assert_eq!(error["path"], Value::Null);
    assert!(error["message"].as_str().unwrap().contains("size limit"));

    // An id with no directory, a stray file and a status key are found
    // locally; nothing is sent for those changes.
    let before = mock.requests().len();
    let output = run(
        &p,
        &mock,
        &["--json", "change", "validate", "add-login", "ghost"],
    );
    assert_eq!(code(&output), 1);
    let e = event(&output);
    assert_eq!(e["files"][1]["file"], "goodflows/changes/ghost");
    assert_eq!(e["files"][1]["errors"][0]["path"], Value::Null);
    assert_eq!(validations(&mock, before).len(), 1);
    std::fs::write(broken.join("notes.txt"), "stray\n").unwrap();
    let before = mock.requests().len();
    let output = run(&p, &mock, &["change", "validate", "broken"]);
    assert_eq!(code(&output), 1);
    assert!(stdout(&output).contains("notes.txt"), "{}", stdout(&output));
    assert!(validations(&mock, before).is_empty());
    std::fs::remove_file(broken.join("notes.txt")).unwrap();
    let text =
        change_md("broken", "proposed").replace("size: small", "status: proposed\nsize: small");
    std::fs::write(broken.join("change.md"), &text).unwrap();
    let before = mock.requests().len();
    let output = run(&p, &mock, &["change", "validate", "broken"]);
    assert_eq!(code(&output), 1);
    assert!(
        stdout(&output).contains("drop status and set format: goodflows-change/2"),
        "{}",
        stdout(&output)
    );
    assert!(validations(&mock, before).is_empty());

    // Conflict markers are that change's error and send nothing for it;
    // the other change is still validated and its result kept.
    let marked = change_md("broken", "proposed").replace(
        "size: small",
        "<<<<<<< ours\nsize: small\n=======\nsize: medium\n>>>>>>> theirs",
    );
    std::fs::write(broken.join("change.md"), &marked).unwrap();
    let before = mock.requests().len();
    let output = run(
        &p,
        &mock,
        &["--json", "change", "validate", "add-login", "broken"],
    );
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    let e = event(&output);
    assert_eq!(e["type"], "change_validation");
    assert_eq!(e["files"][0]["file"], "goodflows/changes/add-login");
    assert_eq!(e["files"][0]["ok"], true, "{e}");
    assert_eq!(e["files"][1]["file"], "goodflows/changes/broken");
    assert_eq!(e["files"][1]["ok"], false, "{e}");
    let errors = e["files"][1]["errors"].as_array().unwrap();
    assert!(
        errors.iter().any(|error| {
            let message = error["message"].as_str().unwrap();
            message.contains("conflict markers") && message.contains("change.md")
        }),
        "{e}"
    );
    let sent = validations(&mock, before);
    assert_eq!(sent.len(), 1, "only the clean change is sent");
    assert_eq!(
        sent[0].json(),
        json!({"files": files_value(&read_dir(&login))})
    );
    std::fs::write(broken.join("change.md"), change_md("broken", "proposed")).unwrap();

    // Push stores a change the server finds invalid.
    create(&state, "broken");
    success(&run(&p, &mock, &["change", "push", "broken"]));

    // A failed fetch stops validate before any validation is sent.
    let url = git(&p, &["remote", "get-url", "origin"]);
    git(&p, &["remote", "set-url", "origin", "/nonexistent"]);
    state.lock().unwrap().snapshot = None;
    let before = mock.requests().len();
    let output = run(&p, &mock, &["change", "validate", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("fetch"), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("--no-fetch"),
        "{}",
        stderr(&output)
    );
    assert!(writes(&mock, before).is_empty());
    git(&p, &["remote", "set-url", "origin", &url]);

    // A wrong citation: --local prints the file's current SHA-256, the
    // server's error comes back as {path, message}.
    let shot = b"\x89PNG shot".as_slice();
    write_artifact(&login, "artifacts/a.png", shot);
    let wrong = format!("artifacts/a.png#sha256={}", "a".repeat(64));
    cite(&login, &format!("See `{wrong}`."));
    let output = run(
        &p,
        &mock,
        &["--json", "change", "validate", "add-login", "--local"],
    );
    assert_eq!(code(&output), 1);
    let error = &event(&output)["files"][0]["errors"][0];
    assert_eq!(error["path"], "qa-scenarios.md");
    let message = error["message"].as_str().unwrap();
    assert!(message.starts_with("line "), "{message}");
    assert!(
        message.contains(&format!("artifacts/a.png#sha256={}", sha(shot))),
        "{message}"
    );
    std::fs::remove_dir_all(login.join("artifacts")).unwrap();
    std::fs::write(login.join("qa-scenarios.md"), qa("add-login")).unwrap();

    // An unreachable server: exit 1 saying so and naming --local, with no
    // offline result.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let dead = |args: &[&str]| {
        p.command()
            .env("GOODFLOWS_URL", format!("http://127.0.0.1:{port}"))
            .env("GOODFLOWS_API_KEY", "sk_test")
            .args(args)
            .output()
            .unwrap()
    };
    let output = dead(&["change", "validate", "add-login"]);
    assert_eq!(code(&output), 1);
    let all = format!("{}{}", stdout(&output), stderr(&output));
    assert!(all.contains("could not validate"), "{all}");
    assert!(all.contains("--local"), "{all}");
    assert!(!stdout(&output).contains("ok "), "{all}");
    let output = dead(&["--json", "change", "validate", "add-login", "--no-fetch"]);
    assert_eq!(code(&output), 1);
    let error = &event(&output)["files"][0]["errors"][0];
    assert_eq!(error["path"], Value::Null);
    assert!(error["message"].as_str().unwrap().contains("--local"));

    // Offline: an error about a file outside the change has path null.
    let outside = write_change(&p, "outside");
    let durable = p.dir.join("goodflows/specs/auth/spec.md");
    std::fs::create_dir_all(durable.parent().unwrap()).unwrap();
    std::fs::write(&durable, "# auth\n\nNo requirements heading.\n").unwrap();
    let output = p.run(&["--json", "change", "validate", "outside", "--local"]);
    assert_eq!(code(&output), 1);
    let errors = event(&output)["files"][0]["errors"].clone();
    assert!(
        errors
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["path"].is_null()
                && e["message"]
                    .as_str()
                    .unwrap()
                    .contains("goodflows/specs/auth/spec.md")),
        "{errors}"
    );
    std::fs::remove_dir_all(&outside).unwrap();
    std::fs::remove_dir_all(p.dir.join("goodflows/specs")).unwrap();

    // Without [reporting]: --local needs nothing, the server mode names --local.
    let config = p.read("goodflows.toml");
    std::fs::write(
        p.dir.join("goodflows.toml"),
        "[[jobs]]\nname = 'test'\ncommand = 'true'\n",
    )
    .unwrap();
    let before = mock.requests().len();
    let output = run(
        &p,
        &mock,
        &["--json", "change", "validate", "add-login", "--local"],
    );
    success(&output);
    let e = event(&output);
    assert_eq!(
        (e["type"].clone(), e["schema_version"].clone()),
        (json!("change_validation"), json!(2))
    );
    assert_eq!(e["files"][0]["errors"], json!([]));
    let output = run(&p, &mock, &["change", "validate", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("[reporting]"),
        "{}",
        stderr(&output)
    );
    assert!(stderr(&output).contains("--local"), "{}", stderr(&output));
    std::fs::write(p.dir.join("goodflows.toml"), &config).unwrap();
    // Without the key, and without any config.
    let output = p.run(&["change", "validate", "add-login"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("GOODFLOWS_API_KEY"),
        "{}",
        stderr(&output)
    );
    assert!(stderr(&output).contains("--local"), "{}", stderr(&output));
    std::fs::remove_file(p.dir.join("goodflows.toml")).unwrap();
    let output = run(&p, &mock, &["change", "validate", "add-login"]);
    assert_eq!(code(&output), 2);
    assert!(stderr(&output).contains("--local"), "{}", stderr(&output));
    success(&p.run(&["change", "validate", "add-login", "--local"]));
    assert_eq!(mock.requests().len(), before);
    std::fs::write(p.dir.join("goodflows.toml"), &config).unwrap();

    // --local refuses --config and --no-fetch.
    for args in [
        &[
            "--config",
            "goodflows.toml",
            "change",
            "validate",
            "--local",
        ][..],
        &["change", "validate", "--local", "--no-fetch"],
        &["change", "archive", "add-login", "--local", "--no-fetch"],
    ] {
        assert_eq!(code(&p.run(args)), 2, "{args:?}");
    }
}

#[test]
fn validate_reports_a_5xx_change_as_not_validated_and_stops_on_401() {
    let p = checkout();
    let _origin = with_origin(&p, &[]);
    for id in ["add-login", "broken", "pics"] {
        write_change(&p, id);
    }
    let state = fresh();
    let mock = store(state.clone(), 50);

    // A 502 for one change reports it as not validated, naming --local,
    // without retrying it, and keeps the others' results.
    state
        .lock()
        .unwrap()
        .validate_status
        .insert("broken".into(), 502);
    let before = mock.requests().len();
    let output = run(
        &p,
        &mock,
        &[
            "--json",
            "change",
            "validate",
            "add-login",
            "broken",
            "pics",
        ],
    );
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    let e = event(&output);
    assert_eq!(e["type"], "change_validation", "{e}");
    let files = e["files"].as_array().unwrap();
    assert_eq!(files.len(), 3, "{e}");
    assert_eq!(files[0]["ok"], true, "{e}");
    assert_eq!(files[2]["ok"], true, "{e}");
    let errors = files[1]["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1, "{e}");
    assert_eq!(errors[0]["path"], Value::Null);
    let message = errors[0]["message"].as_str().unwrap();
    assert!(message.contains("could not validate"), "{message}");
    assert!(message.contains("--local"), "{message}");
    assert_eq!(validations(&mock, before).len(), 3);

    // A 401, 403 or 404 stops the command with exit 1 and no
    // change_validation event.
    for status in [401, 403, 404] {
        state.lock().unwrap().validate_status = BTreeMap::from([("broken".into(), status)]);
        let output = run(
            &p,
            &mock,
            &[
                "--json",
                "change",
                "validate",
                "add-login",
                "broken",
                "pics",
            ],
        );
        assert_eq!(code(&output), 1, "{status}: {}", stderr(&output));
        let e = event(&output);
        assert_eq!(e["type"], "error", "{status}: {e}");
    }
}

// add-change-state-commands QA scenario 9
#[test]
fn validating_fifty_changes_sends_at_most_four_at_once_in_id_order() {
    let p = checkout();
    let ids: Vec<String> = (0..50).map(|i| format!("c{i:02}")).collect();
    for id in &ids {
        write_change(&p, id);
    }
    let flight = Arc::new(Mutex::new((0usize, 0usize)));
    let shared = flight.clone();
    let mock = Mock::start(move |r: &Request, _| {
        if r.method != "POST" || r.path != format!("{PREFIX}/changes/validate") {
            return not_found();
        }
        let files = r.json()["files"].clone();
        let text = files["change.md"].as_str().unwrap().to_owned();
        let n: u64 = text.split("\nid: c").nth(1).unwrap()[..2].parse().unwrap();
        {
            let mut f = shared.lock().unwrap();
            f.0 += 1;
            f.1 = f.1.max(f.0);
        }
        // Earlier ids answer later, so the answers arrive out of order.
        std::thread::sleep(std::time::Duration::from_millis((50 - n) * 4 + 20));
        shared.lock().unwrap().0 -= 1;
        reply(200, json!({"data": validate_files(&files)}))
    });
    let started = std::time::Instant::now();
    let output = run(&p, &mock, &["--json", "change", "validate", "--no-fetch"]);
    let elapsed = started.elapsed();
    success(&output);
    let listed: Vec<String> = event(&output)["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            f["file"]
                .as_str()
                .unwrap()
                .trim_start_matches("goodflows/changes/")
                .to_owned()
        })
        .collect();
    assert_eq!(listed, ids);
    assert_eq!(mock.requests().len(), 50);
    assert_eq!(flight.lock().unwrap().1, 4);
    assert!(elapsed < std::time::Duration::from_secs(15), "{elapsed:?}");
}

// archive-changes-to-summary: change archive pushes the archived version
// and leaves a summary.

/// Starts `id` on the server: pushed as version 1, approved and moved to
/// `in_progress`, then verified.
fn start(p: &Project, state: &Shared, mock: &Mock, id: &str) {
    success(&run(p, mock, &["change", "push", id]));
    {
        let mut state = state.lock().unwrap();
        let meta = state.meta.get_mut(id).unwrap();
        meta.state = "in_progress".into();
        meta.approved_version = Some(1);
    }
    success(&p.run(&["change", "verified", id, "--base", "plan"]));
}

/// Stores the files of `goodflows/changes/<id>/` as on disk as an archive
/// push, as `api` sends one; returns the archived version.
fn archive_push(p: &Project, state: &Shared, id: &str) -> u64 {
    let files = read_dir(&p.dir.join("goodflows/changes").join(id));
    let mut state = state.lock().unwrap();
    let latest = state.changes[id].last().map_or(0, |v| v.number);
    let body = json!({"files": files_value(&files), "base_version": latest, "archive": true,
                      "source": {"commit": null, "branch": null, "dirty": true}});
    let answer = store_version(&mut state, id, body);
    assert!(
        matches!(answer, Reply::Status(201, ..)),
        "the archive push was not stored"
    );
    state.changes[id].last().unwrap().number
}

/// The summaries of `id` under `goodflows/changes/archive/`, by path
/// relative to the checkout.
fn summaries(p: &Project, id: &str) -> BTreeMap<String, String> {
    let archive = p.dir.join("goodflows/changes/archive");
    std::fs::read_dir(&archive)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(&format!("-{id}.md")))
        .map(|name| {
            let text = std::fs::read_to_string(archive.join(&name)).unwrap();
            (format!("goodflows/changes/archive/{name}"), text)
        })
        .collect()
}

fn archived_versions(state: &Shared, id: &str) -> Vec<u64> {
    state.lock().unwrap().changes[id]
        .iter()
        .filter(|v| v.archived)
        .map(|v| v.number)
        .collect()
}

fn archive_pushes(mock: &Mock, from: usize, id: &str) -> usize {
    writes(mock, from)
        .iter()
        .filter(|w| *w == &format!("POST /changes/{id}/versions"))
        .count()
}

// archive-changes-to-summary QA scenario 1
#[test]
fn archive_pushes_the_archived_version_and_leaves_a_summary() {
    let p = checkout();
    let state = created(&["add-login"]);
    let (mock, objects) = stores(&state);
    let dir = write_own_change(&p, "add-login");
    let text = std::fs::read_to_string(dir.join("change.md"))
        .unwrap()
        .replace(
            "left_to_builder: [The form]\n",
            "left_to_builder: [The form]\nlinks: {tickets: [\"GOO-1\"]}\n",
        );
    std::fs::write(dir.join("change.md"), text).unwrap();
    write_artifact(&dir, "artifacts/shot.png", MOCKUP);
    let spec = "goodflows/specs/add-login/spec.md";
    write_files(
        &p.dir,
        &BTreeMap::from([(spec.to_owned(), SPEC.to_owned())]),
    );
    start(&p, &state, &mock, "add-login");
    // An artifact the server does not hold yet: the archive push uploads
    // it (202), then sends the archive push again to commit.
    let fresh = b"\x89PNG\r\n\x1a\n archived shot".to_vec();
    write_artifact(&dir, "artifacts/new.png", &fresh);
    success(&p.run(&["change", "verified", "add-login", "--base", "plan"]));
    let verification = dir.join("verification.md");
    let edited = std::fs::read_to_string(&verification).unwrap() + "\nVerified by hand.\n";
    std::fs::write(&verification, &edited).unwrap();
    // The archive gate cannot finish twice; the push is sent again.
    state.lock().unwrap().archive_busy = 2;

    let uploaded = puts(&objects).len();
    let before = mock.requests().len();
    let output = run(
        &p,
        &mock,
        &["--json", "change", "archive", "add-login", "--no-fetch"],
    );
    success(&output);
    let e = event(&output);
    let summary = "goodflows/changes/archive/2026-11-22-add-login.md";
    assert_eq!(e["type"], "change_archive");
    assert_eq!(e["id"], "add-login");
    assert_eq!(e["version"], 2);
    assert_eq!(e["path"], summary);
    assert!(e.get("archived_to").is_none(), "{e}");
    assert_eq!(
        e["specs"],
        json!([{"capability": "add-login", "path": spec, "created": false,
                "added": 1, "modified": 0, "removed": 0, "renamed": 0}])
    );
    // Two 503s, then the push answered 202 and committed after the upload.
    assert_eq!(archive_pushes(&mock, before, "add-login"), 3);
    let commits = writes(&mock, before)
        .iter()
        .filter(|w| w.starts_with("POST /changes/pushes/") && w.ends_with("/commit"))
        .count();
    assert_eq!(commits, 1, "{:?}", writes(&mock, before));
    let sent = last_body(&mock, "POST", "/changes/add-login/versions");
    assert_eq!(sent["archive"], true);
    assert_eq!(sent["base_version"], 1);
    assert_eq!(sent["source"]["branch"], "plan");
    let new_puts: Vec<String> = puts(&objects)[uploaded..]
        .iter()
        .map(|r| r.path.clone())
        .collect();
    assert_eq!(new_puts.len(), 1, "{new_puts:?}");
    assert!(new_puts[0].contains(&sha(&fresh)), "{new_puts:?}");
    {
        let state = state.lock().unwrap();
        let latest = state.changes["add-login"].last().unwrap();
        assert!(latest.archived);
        assert_eq!(latest.number, 2);
        let archived: Vec<u64> = state.changes["add-login"]
            .iter()
            .filter(|v| v.archived)
            .map(|v| v.number)
            .collect();
        assert_eq!(archived, [2]);
        assert_eq!(latest.files["verification.md"], json!(edited));
        let mut paths: Vec<&str> = latest
            .artifacts
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a["path"].as_str().unwrap())
            .collect();
        paths.sort();
        assert_eq!(paths, ["artifacts/new.png", "artifacts/shot.png"]);
    }

    assert!(!dir.exists());
    assert!(read_record(&p, "add-login").is_none());
    assert_eq!(
        p.read(spec),
        format!("{SPEC}\n### Requirement: Sign in\nPeople SHALL sign in.\n")
    );
    let text = p.read(summary);
    for line in [
        "format: goodflows-change-summary/1",
        "id: \"add-login\"",
        "title: \"add-login\"",
        "project: \"goodcases\"",
        "version: 2",
        "archived_at: 2026-11-22T10:00:00Z",
        "capabilities: [\"add-login\"]",
        "GOO-1",
        "goodflows change show add-login --version 2",
    ] {
        assert!(text.contains(line), "{line}: {text}");
    }
    let validated = p.run(&["--json", "cr", "validate", summary]);
    success(&validated);
    assert_eq!(event(&validated)["files"][0]["kind"], "change_summary");

    let entry = status_entry(&p, &mock, "add-login");
    assert_eq!(entry["sync"], "archived");
    assert_eq!(entry["local_version"], Value::Null);
    let shown = run(
        &p,
        &mock,
        &[
            "change",
            "show",
            "add-login",
            "--version",
            "2",
            "--file",
            "change.md",
        ],
    );
    success(&shown);
    assert!(stdout(&shown).contains("id: add-login"));
}

// add-covering-scenarios-during-build QA scenario 3: archive sends
// `qa-scenarios.md` as it is on disk and leaves the only-adds check to the
// server; a set that edits an approved scenario is refused and the
// checkout stays as it was.
#[test]
fn archive_sends_a_set_that_only_adds_scenarios_and_leaves_the_check_to_the_server() {
    let p = checkout();
    let state = created(&["add-login", "add-retry"]);
    let (mock, _objects) = stores(&state);

    let dir = write_own_change(&p, "add-login");
    start(&p, &state, &mock, "add-login");
    let added = format!(
        "{}\n### 2. Retry (Must)\n\nRetry.\n\n- Expect: signed in.\n",
        std::fs::read_to_string(dir.join("qa-scenarios.md"))
            .unwrap()
            .replace(
                "\n---\n\n# QA",
                "\n  - id: 2\n    name: Retry\n    priority: must\n    covers:\n      - {capability: add-login, requirement: Sign in, implied: true}\n---\n\n# QA",
            )
    );
    assert!(added.contains("  - id: 2\n"), "{added}");
    std::fs::write(dir.join("qa-scenarios.md"), &added).unwrap();
    success(&p.run(&["change", "verified", "add-login", "--base", "plan"]));
    let output = run(
        &p,
        &mock,
        &["--json", "change", "archive", "add-login", "--no-fetch"],
    );
    success(&output);
    let version = event(&output)["version"].as_u64().unwrap();
    assert_eq!(
        last_body(&mock, "POST", "/changes/add-login/versions")["files"]["qa-scenarios.md"],
        json!(added),
        "sent as on disk"
    );
    assert!(!dir.exists());
    assert_eq!(summaries(&p, "add-login").len(), 1);
    let shown = run(
        &p,
        &mock,
        &[
            "change",
            "show",
            "add-login",
            "--version",
            &version.to_string(),
            "--file",
            "qa-scenarios.md",
        ],
    );
    success(&shown);
    assert!(stdout(&shown).contains("### 2. Retry (Must)"));

    // An edit to the approved scenario: the server refuses it.
    let dir = write_own_change(&p, "add-retry");
    start(&p, &state, &mock, "add-retry");
    let edited = std::fs::read_to_string(dir.join("qa-scenarios.md"))
        .unwrap()
        .replace("Sign in.\n", "Sign in twice.\n");
    assert!(edited.contains("Sign in twice."), "{edited}");
    std::fs::write(dir.join("qa-scenarios.md"), &edited).unwrap();
    success(&p.run(&["change", "verified", "add-retry", "--base", "plan"]));
    let before = read_dir(&dir);
    let output = run(&p, &mock, &["change", "archive", "add-retry", "--no-fetch"]);
    assert_eq!(code(&output), 1);
    // A refusal without an error code names no empty reason, and the
    // server's per-file problems follow on the same line.
    assert!(
        stderr(&output).contains(
            "add-retry (HTTP 422); checkout unchanged; error: qa-scenarios.md: the server refused the change's files (HTTP 422): must only add scenarios"
        ),
        "{}",
        stderr(&output)
    );
    assert!(!stderr(&output).contains("\\n"), "{}", stderr(&output));
    assert_eq!(read_dir(&dir), before, "the checkout is unchanged");
    assert!(summaries(&p, "add-retry").is_empty());
}

/// The summary's archived_at is whole UTC seconds of a pushed_at with
/// fractional seconds and an offset, and a title over 200 characters is
/// cut to its first 200 characters, never inside a multibyte character.
#[test]
fn archive_writes_whole_utc_seconds_and_cuts_a_long_title() {
    let p = checkout();
    let state = created(&["add-login"]);
    let (mock, _objects) = stores(&state);
    write_own_change(&p, "add-login");
    let long = format!("{}{}", "ä".repeat(199), "日本語".repeat(20));
    {
        let mut state = state.lock().unwrap();
        state.meta.get_mut("add-login").unwrap().title = long.clone();
        state.pushed_at = Some("2026-11-22T01:30:05.987654+02:00".into());
    }
    start(&p, &state, &mock, "add-login");

    let output = run(
        &p,
        &mock,
        &["--json", "change", "archive", "add-login", "--no-fetch"],
    );
    success(&output);
    let summary = "goodflows/changes/archive/2026-11-21-add-login.md";
    assert_eq!(event(&output)["path"], summary);
    let text = p.read(summary);
    assert!(
        text.contains("archived_at: 2026-11-21T23:30:05Z\n"),
        "{text}"
    );
    let cut: String = long.chars().take(200).collect();
    assert!(cut.ends_with("ä日"), "{cut}");
    assert!(
        text.contains(&format!("title: {}\n", Value::from(cut.as_str()))),
        "{text}"
    );
    let validated = p.run(&["--json", "cr", "validate", summary]);
    success(&validated);
    assert_eq!(event(&validated)["files"][0]["ok"], true);
}

// archive-changes-to-summary QA scenario 2
#[test]
fn a_refused_archive_push_changes_nothing() {
    let p = checkout();
    let state = created(&["edit-me"]);
    let (mock, _objects) = stores(&state);
    let dir = write_own_change(&p, "edit-me");
    start(&p, &state, &mock, "edit-me");
    let unchanged = |p: &Project| {
        assert!(dir.join("change.md").is_file());
        assert!(!p.dir.join("goodflows/specs").exists());
        assert!(summaries(p, "edit-me").is_empty());
        assert!(archived_versions(&state, "edit-me").is_empty());
    };

    // A qa-scenarios.md other than the approved version's.
    let qa_file = dir.join("qa-scenarios.md");
    let approved = std::fs::read_to_string(&qa_file).unwrap();
    std::fs::write(&qa_file, approved.replace("Sign in.", "Sign in twice.")).unwrap();
    success(&p.run(&["change", "verified", "edit-me", "--base", "plan"]));
    let before = read_dir(&dir);
    let output = run(&p, &mock, &["change", "archive", "edit-me", "--no-fetch"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("qa-scenarios.md") && stderr(&output).contains("approved"),
        "{}",
        stderr(&output)
    );
    assert_eq!(read_dir(&dir), before);
    unchanged(&p);
    std::fs::write(&qa_file, &approved).unwrap();

    // change_invalid lists the server's errors with their files.
    let change = dir.join("change.md");
    let good = std::fs::read_to_string(&change).unwrap();
    std::fs::write(&change, format!("{good}\nBROKEN\n")).unwrap();
    success(&p.run(&["change", "verified", "edit-me", "--base", "plan"]));
    let output = run(&p, &mock, &["change", "archive", "edit-me", "--no-fetch"]);
    assert_eq!(code(&output), 1);
    let message = stderr(&output);
    assert!(message.contains("change_invalid"), "{message}");
    assert!(
        message.contains("change.md: covers requirement Nope"),
        "{message}"
    );
    unchanged(&p);
    std::fs::write(&change, &good).unwrap();
    success(&p.run(&["change", "verified", "edit-me", "--base", "plan"]));

    // A version_conflict and archive_not_allowed name the reason.
    for (errors, named) in [
        (
            json!({"error": "version_conflict", "latest_version": 3, "detail": "The latest version is 3"}),
            "version_conflict",
        ),
        (
            json!({"error": "archive_not_allowed", "state": "abandoned", "detail": "no"}),
            "abandoned",
        ),
    ] {
        state.lock().unwrap().push_reply = Some((409, json!({ "errors": errors })));
        let output = run(&p, &mock, &["change", "archive", "edit-me", "--no-fetch"]);
        assert_eq!(code(&output), 1);
        assert!(stderr(&output).contains(named), "{}", stderr(&output));
        unchanged(&p);
    }
    // A full artifact store names the cause and the next step, as push does.
    state.lock().unwrap().push_reply =
        Some((507, json!({"errors": {"detail": "Insufficient Storage"}})));
    let output = run(&p, &mock, &["change", "archive", "edit-me", "--no-fetch"]);
    assert_eq!(code(&output), 1);
    let message = stderr(&output);
    assert!(
        message.contains("change archive failed")
            && message.contains("artifact storage is full")
            && !message.contains("HTTP 507"),
        "{message}"
    );
    unchanged(&p);
    state.lock().unwrap().push_reply = None;

    // A 503 answered more than 3 times stops after 4 sends.
    state.lock().unwrap().archive_busy = 4;
    let before = mock.requests().len();
    let output = run(&p, &mock, &["change", "archive", "edit-me", "--no-fetch"]);
    assert_eq!(code(&output), 1);
    assert_eq!(archive_pushes(&mock, before, "edit-me"), 4);
    unchanged(&p);

    // A failed artifact upload.
    let fresh = b"\x89PNG\r\n\x1a\n fresh shot".to_vec();
    write_artifact(&dir, "artifacts/new.png", &fresh);
    state.lock().unwrap().fail_put.insert(sha(&fresh));
    let output = run(&p, &mock, &["change", "archive", "edit-me", "--no-fetch"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("artifacts/new.png"),
        "{}",
        stderr(&output)
    );
    unchanged(&p);

    // The local step fails after the server stored the archived version:
    // the checkout is as it was, and the error says a rerun finishes it.
    state.lock().unwrap().fail_put.clear();
    let record = p.dir.join(".goodflows/changes/edit-me.json");
    let kept = std::fs::read(&record).unwrap();
    std::fs::remove_file(&record).unwrap();
    std::fs::create_dir_all(record.join("in-the-way")).unwrap();
    let output = run(&p, &mock, &["change", "archive", "edit-me", "--no-fetch"]);
    assert_eq!(code(&output), 1);
    let message = stderr(&output);
    assert!(
        message.contains("the GoodFlows server holds archived version 2 of edit-me")
            && message.contains("run goodflows change archive edit-me again to finish it")
            && !message.contains("nothing was archived"),
        "{message}"
    );
    assert!(dir.join("change.md").is_file());
    assert!(!p.dir.join("goodflows/specs").exists());
    assert!(summaries(&p, "edit-me").is_empty());
    assert_eq!(archived_versions(&state, "edit-me"), [2]);
    std::fs::remove_dir_all(&record).unwrap();
    std::fs::write(&record, kept).unwrap();
    let before = mock.requests().len();
    success(&run(
        &p,
        &mock,
        &["change", "archive", "edit-me", "--no-fetch"],
    ));
    assert!(
        writes(&mock, before).is_empty(),
        "{:?}",
        writes(&mock, before)
    );
    assert!(!dir.exists());
    assert_eq!(summaries(&p, "edit-me").len(), 1);
}

/// Staging directories an archive left under `goodflows/`.
fn staging(p: &Project) -> Vec<String> {
    std::fs::read_dir(p.dir.join("goodflows"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.starts_with('.'))
        .collect()
}

#[test]
fn archive_keeps_an_edit_made_while_the_server_stores_the_push() {
    for path in ["specs/add-login/spec.md", "changes/add-login/change.md"] {
        let p = checkout();
        let state = created(&["add-login"]);
        let mock = store(state.clone(), 50);
        write_own_change(&p, "add-login");
        let goodflows = p.dir.join("goodflows");
        write_files(
            &goodflows,
            &BTreeMap::from([("specs/add-login/spec.md".to_owned(), SPEC.to_owned())]),
        );
        start(&p, &state, &mock, "add-login");
        let record = read_record(&p, "add-login");
        assert!(record.is_some());
        let mut expected = read_dir(&goodflows);
        let edited = format!("{}\nEdited meanwhile.\n", expected[path]);
        expected.insert(path.to_owned(), edited.clone());
        state.lock().unwrap().rewrite = Some((goodflows.join(path), edited.into_bytes()));

        let output = run(&p, &mock, &["change", "archive", "add-login", "--no-fetch"]);
        assert_eq!(code(&output), 1, "{path}: {}", stdout(&output));
        assert!(
            stderr(&output).contains("local files changed during archive"),
            "{path}: {}",
            stderr(&output)
        );
        assert_eq!(archived_versions(&state, "add-login"), [2], "{path}");
        // The edit is the only difference: no summary and no merged spec.
        assert_eq!(read_dir(&goodflows), expected, "{path}");
        assert_eq!(staging(&p), Vec::<String>::new(), "{path}");
        assert_eq!(read_record(&p, "add-login"), record, "{path}");
    }
}

// archive-changes-to-summary QA scenario 3
#[test]
fn a_rerun_finishes_an_archive_the_server_already_stored() {
    let p = checkout();
    let ids = [
        "half-done",
        "specs-done",
        "reshaped",
        "drifted",
        "dropped",
        "given-up",
        "frozen",
    ];
    let state = created(&ids);
    let mock = store(state.clone(), 50);

    // The server holds the archived version; the checkout still has the
    // directory.
    let half = write_own_change(&p, "half-done");
    start(&p, &state, &mock, "half-done");
    assert_eq!(archive_push(&p, &state, "half-done"), 2);
    let before = mock.requests().len();
    let output = run(
        &p,
        &mock,
        &["--json", "change", "archive", "half-done", "--no-fetch"],
    );
    success(&output);
    assert_eq!(event(&output)["version"], 2);
    assert!(
        writes(&mock, before).is_empty(),
        "{:?}",
        writes(&mock, before)
    );
    assert_eq!(archived_versions(&state, "half-done"), [2]);
    assert!(!half.exists());
    assert!(p
        .read("goodflows/specs/half-done/spec.md")
        .contains("Sign in"));
    let (summary, text) = summaries(&p, "half-done").into_iter().next().unwrap();
    assert!(text.contains("--version 2"), "{text}");

    // Killed after the summary: what is left of the directory equals the
    // archived version, so it is deleted and nothing is sent.
    let version = state.lock().unwrap().changes["half-done"][1].files.clone();
    std::fs::create_dir_all(&half).unwrap();
    std::fs::write(
        half.join("change.md"),
        version["change.md"].as_str().unwrap(),
    )
    .unwrap();
    let before = mock.requests().len();
    let output = run(
        &p,
        &mock,
        &["--json", "change", "archive", "half-done", "--no-fetch"],
    );
    success(&output);
    assert_eq!(event(&output)["specs"], json!([]));
    assert!(writes(&mock, before).is_empty());
    assert!(!half.exists());
    assert_eq!(p.read(&summary), text);

    // Killed after the specs were written: the merged delta counts as
    // merged and goodflows/specs/ is not checked against verification.md.
    let specs_done = write_own_change(&p, "specs-done");
    start(&p, &state, &mock, "specs-done");
    archive_push(&p, &state, "specs-done");
    let spec = p.dir.join("goodflows/specs/specs-done/spec.md");
    std::fs::create_dir_all(spec.parent().unwrap()).unwrap();
    std::fs::write(
        &spec,
        "# specs-done Specification\n\n## Requirements\n\n### Requirement: Sign in\nPeople SHALL sign in.\n",
    )
    .unwrap();
    success(&run(
        &p,
        &mock,
        &["change", "archive", "specs-done", "--no-fetch"],
    ));
    assert!(!specs_done.exists());
    assert_eq!(
        std::fs::read_to_string(&spec)
            .unwrap()
            .matches("Sign in")
            .count(),
        1
    );

    // REMOVED and RENAMED requirements already merged count as merged too.
    let reshaped = write_own_change(&p, "reshaped");
    std::fs::write(
        reshaped.join("specs/reshaped/spec.md"),
        "## ADDED Requirements\n\n### Requirement: Sign in\nRefs: G1\nPeople SHALL sign in.\n\n## REMOVED Requirements\n\n### Requirement: Remember me\nRefs: G1\n\n## RENAMED Requirements\n\n- FROM: `### Requirement: Login`\n- TO: `### Requirement: Log in`\n",
    )
    .unwrap();
    let spec = p.dir.join("goodflows/specs/reshaped/spec.md");
    std::fs::create_dir_all(spec.parent().unwrap()).unwrap();
    std::fs::write(
        &spec,
        "# reshaped Specification\n\n## Requirements\n\n### Requirement: Login\nPeople log in.\n\n### Requirement: Remember me\nA checkbox.\n",
    )
    .unwrap();
    start(&p, &state, &mock, "reshaped");
    archive_push(&p, &state, "reshaped");
    let merged = "# reshaped Specification\n\n## Requirements\n\n### Requirement: Log in\nPeople log in.\n\n### Requirement: Sign in\nPeople SHALL sign in.\n";
    std::fs::write(&spec, merged).unwrap();
    let before = mock.requests().len();
    let output = run(
        &p,
        &mock,
        &["--json", "change", "archive", "reshaped", "--no-fetch"],
    );
    success(&output);
    assert_eq!(event(&output)["version"], 2);
    assert!(
        writes(&mock, before).is_empty(),
        "{:?}",
        writes(&mock, before)
    );
    assert!(!reshaped.exists());
    assert_eq!(std::fs::read_to_string(&spec).unwrap(), merged);
    assert_eq!(summaries(&p, "reshaped").len(), 1);

    // Edited after the archive push while in progress: a new archived version.
    let drifted = write_own_change(&p, "drifted");
    start(&p, &state, &mock, "drifted");
    archive_push(&p, &state, "drifted");
    let change = drifted.join("change.md");
    let text = std::fs::read_to_string(&change).unwrap();
    std::fs::write(
        &change,
        text.replace("People sign in.", "People sign in fast."),
    )
    .unwrap();
    success(&p.run(&["change", "verified", "drifted", "--base", "plan"]));
    let output = run(
        &p,
        &mock,
        &["--json", "change", "archive", "drifted", "--no-fetch"],
    );
    success(&output);
    assert_eq!(event(&output)["version"], 3);
    assert_eq!(archived_versions(&state, "drifted"), [2, 3]);
    let stored = state.lock().unwrap().changes["drifted"][2].files["change.md"].clone();
    assert!(stored.as_str().unwrap().contains("sign in fast"));
    let (_, text) = summaries(&p, "drifted").into_iter().next().unwrap();
    assert!(text.contains("version: 3"), "{text}");

    // Abandoned: refused even when the files match.
    let dropped = write_own_change(&p, "dropped");
    start(&p, &state, &mock, "dropped");
    archive_push(&p, &state, "dropped");
    state.lock().unwrap().meta.get_mut("dropped").unwrap().state = "abandoned".into();
    let before = mock.requests().len();
    let output = run(&p, &mock, &["change", "archive", "dropped", "--no-fetch"]);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("abandoned"), "{}", stderr(&output));
    assert!(writes(&mock, before).is_empty());
    assert!(dropped.join("change.md").is_file());
    assert!(!p.dir.join("goodflows/specs/dropped").exists());
    assert!(summaries(&p, "dropped").is_empty());

    // Abandoned after the summary was written: refused too, and what is
    // left of the directory stays.
    let given_up = write_own_change(&p, "given-up");
    start(&p, &state, &mock, "given-up");
    success(&run(
        &p,
        &mock,
        &["change", "archive", "given-up", "--no-fetch"],
    ));
    let (summary, text) = summaries(&p, "given-up").into_iter().next().unwrap();
    let version = state.lock().unwrap().changes["given-up"][1].files.clone();
    std::fs::create_dir_all(&given_up).unwrap();
    std::fs::write(
        given_up.join("change.md"),
        version["change.md"].as_str().unwrap(),
    )
    .unwrap();
    state
        .lock()
        .unwrap()
        .meta
        .get_mut("given-up")
        .unwrap()
        .state = "abandoned".into();
    let before = mock.requests().len();
    let output = run(&p, &mock, &["change", "archive", "given-up", "--no-fetch"]);
    assert_eq!(code(&output), 1);
    assert!(stderr(&output).contains("abandoned"), "{}", stderr(&output));
    assert!(writes(&mock, before).is_empty());
    assert!(given_up.join("change.md").is_file());
    assert_eq!(p.read(&summary), text);

    // Done with differing files: refused, naming the files.
    let frozen = write_own_change(&p, "frozen");
    start(&p, &state, &mock, "frozen");
    archive_push(&p, &state, "frozen");
    state.lock().unwrap().meta.get_mut("frozen").unwrap().state = "done".into();
    let change = frozen.join("change.md");
    let text = std::fs::read_to_string(&change).unwrap();
    std::fs::write(
        &change,
        text.replace("People sign in.", "People sign in late."),
    )
    .unwrap();
    success(&p.run(&["change", "verified", "frozen", "--base", "plan"]));
    let output = run(&p, &mock, &["change", "archive", "frozen", "--no-fetch"]);
    assert_eq!(code(&output), 1);
    assert!(
        stderr(&output).contains("change.md") && stderr(&output).contains("done"),
        "{}",
        stderr(&output)
    );
    // The step it names works: pull refuses --force while the directory
    // exists, so the error says to move it out first.
    assert!(
        stderr(&output).contains("move goodflows/changes/frozen/ out of the checkout and run goodflows change pull frozen --version 2")
            && !stderr(&output).contains("--force"),
        "{}",
        stderr(&output)
    );
    assert!(frozen.join("change.md").is_file());
    assert_eq!(archived_versions(&state, "frozen"), [2]);
    // Moved out of the checkout.
    std::fs::remove_dir_all(&frozen).unwrap();
    success(&run(
        &p,
        &mock,
        &["change", "pull", "frozen", "--version", "2"],
    ));
    let output = run(
        &p,
        &mock,
        &["--json", "change", "archive", "frozen", "--no-fetch"],
    );
    success(&output);
    assert_eq!(event(&output)["version"], 2);
    assert!(!frozen.exists());
}

// archive-changes-to-summary QA scenario 4
#[test]
fn an_id_already_archived_is_refused_everywhere() {
    let p = checkout();
    let state = created(&["add-login", "other"]);
    let mock = store(state.clone(), 50);
    let dir = write_own_change(&p, "add-login");
    start(&p, &state, &mock, "add-login");
    success(&run(
        &p,
        &mock,
        &["change", "archive", "add-login", "--no-fetch"],
    ));
    let (summary, text) = summaries(&p, "add-login").into_iter().next().unwrap();

    for args in [
        &["change", "archive", "add-login", "--no-fetch"][..],
        &["change", "pull", "add-login", "--force"],
        &["change", "pull", "add-login", "--version", "1"],
        &["change", "new", "add-login", "--title", "Again"],
        &["change", "delete", "add-login", "--yes"],
    ] {
        let before = mock.requests().len();
        let output = run(&p, &mock, args);
        assert_eq!(code(&output), 1, "{args:?}");
        assert!(
            stderr(&output).contains(&summary),
            "{args:?}: {}",
            stderr(&output)
        );
        assert_eq!(mock.requests().len(), before, "{args:?}");
        assert!(!dir.exists(), "{args:?}");
    }
    assert!(state.lock().unwrap().meta.contains_key("add-login"));
    let output = run(&p, &mock, &["change", "delete", "add-login", "--yes"]);
    assert!(
        stderr(&output).contains("read it with goodflows change show add-login --version <N>"),
        "{}",
        stderr(&output)
    );

    // A directory made by hand beside the summary.
    write_own_change(&p, "add-login");
    let change = dir.join("change.md");
    let edited = std::fs::read_to_string(&change)
        .unwrap()
        .replace("People sign in.", "People sign in again.");
    std::fs::write(&change, &edited).unwrap();
    success(&p.run(&["change", "verified", "add-login", "--base", "plan"]));
    let made = read_dir(&dir);
    for args in [
        &["change", "archive", "add-login", "--no-fetch"][..],
        &["change", "archive", "add-login", "--local"],
    ] {
        let before = mock.requests().len();
        let output = run(&p, &mock, args);
        assert_eq!(code(&output), 1, "{args:?}");
        assert!(
            stderr(&output).contains(&summary),
            "{args:?}: {}",
            stderr(&output)
        );
        assert!(writes(&mock, before).is_empty(), "{args:?}");
        assert_eq!(read_dir(&dir), made);
        assert_eq!(p.read(&summary), text);
    }

    // The change's sync lock, and the checkout's archive lock.
    let other = write_own_change(&p, "other");
    start(&p, &state, &mock, "other");
    for held in ["other", ".archive"] {
        let lock = hold_lock(&p, held);
        let before = mock.requests().len();
        let output = run(&p, &mock, &["change", "archive", "other", "--no-fetch"]);
        assert_eq!(code(&output), 1, "{held}");
        assert!(
            stderr(&output).contains("another goodflows"),
            "{held}: {}",
            stderr(&output)
        );
        assert_eq!(mock.requests().len(), before, "{held}");
        assert!(other.join("change.md").is_file());
        drop(lock);
    }
}

fn utc_today() -> String {
    let output = std::process::Command::new("date")
        .args(["-u", "+%F"])
        .output()
        .unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

// archive-changes-to-summary QA scenario 5
#[test]
fn local_archive_keeps_the_full_directory() {
    let p = checkout();
    let dir = write_own_change(&p, "offline");
    std::fs::remove_file(p.dir.join("goodflows.toml")).unwrap();
    success(&p.run(&["change", "verified", "offline", "--base", "plan"]));
    let files = read_dir(&dir);
    let output = p.run(&["--json", "change", "archive", "offline", "--local"]);
    success(&output);
    let e = event(&output);
    let path = format!("goodflows/changes/archive/{}-offline", utc_today());
    assert_eq!(e["version"], Value::Null);
    assert_eq!(e["path"], path.as_str());
    assert!(e.get("archived_to").is_none(), "{e}");
    assert_eq!(read_dir(&p.dir.join(&path)), files);
    assert!(summaries(&p, "offline").is_empty());
    assert!(!dir.exists());
}

#[test]
fn local_archive_merges_into_an_existing_spec_or_restores_it() {
    let p = checkout();
    let dir = write_change(&p, "add-login");
    write_files(
        &p.dir,
        &BTreeMap::from([(
            "goodflows/specs/auth/spec.md".to_owned(),
            "# Auth\n\n## Requirements\n\n### Requirement: Login\nSign in.\n\n### Requirement: Sign out\nEnd one session.\n\n### Requirement: Remember me\nA checkbox.\n\n## Notes\n\nKeep this.\n".to_owned(),
        )]),
    );
    std::fs::write(
        dir.join("specs/auth/spec.md"),
        "## ADDED Requirements\n\n### Requirement: Expiry\nRefs: G1\nExpire after 30 days.\n\n#### Scenario: Day 31\nSign in again.\n\n## MODIFIED Requirements\n\n### Requirement: Sign out\nRefs: G1\nEnd all sessions.\n\n## REMOVED Requirements\n\n### Requirement: Remember me\nRefs: G1\n\n## RENAMED Requirements\n\n- FROM: `### Requirement: Login`\n- TO: `### Requirement: Sign in`\n",
    )
    .unwrap();
    let covers = "- {capability: auth, requirement: Expiry, scenario: Day 31}\n      - {capability: auth, requirement: Sign out, implied: true}";
    std::fs::write(
        dir.join("qa-scenarios.md"),
        qa("add-login").replace(
            "- {capability: auth, requirement: Sign in, implied: true}",
            covers,
        ),
    )
    .unwrap();
    success(&p.run(&["change", "verified", "add-login", "--base", "plan"]));

    // A dangling link holds the destination, which is found after the spec
    // is written.
    let goodflows = p.dir.join("goodflows");
    let before = read_dir(&goodflows);
    let taken = goodflows.join(format!("changes/archive/{}-add-login", utc_today()));
    std::fs::create_dir_all(taken.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink("missing", &taken).unwrap();
    let output = p.run(&["change", "archive", "add-login", "--local"]);
    assert_eq!(code(&output), 1, "{}", stdout(&output));
    assert!(
        stderr(&output).contains("nothing was archived"),
        "{}",
        stderr(&output)
    );
    assert_eq!(std::fs::read_link(&taken).unwrap(), Path::new("missing"));
    std::fs::remove_file(&taken).unwrap();
    assert_eq!(read_dir(&goodflows), before);
    assert_eq!(staging(&p), Vec::<String>::new());

    let output = p.run(&["--json", "change", "archive", "add-login", "--local"]);
    success(&output);
    assert_eq!(
        event(&output)["specs"],
        json!([{"capability": "auth", "path": "goodflows/specs/auth/spec.md", "created": false,
                "added": 1, "modified": 1, "removed": 1, "renamed": 1}])
    );
    assert_eq!(
        p.read("goodflows/specs/auth/spec.md"),
        "# Auth\n\n## Requirements\n\n### Requirement: Sign in\nSign in.\n\n### Requirement: Sign out\nEnd all sessions.\n\n### Requirement: Expiry\nExpire after 30 days.\n\n#### Scenario: Day 31\nSign in again.\n\n## Notes\n\nKeep this.\n"
    );
    assert!(!dir.exists());
    assert_eq!(staging(&p), Vec::<String>::new());
}

#[test]
fn local_archive_refuses_open_findings_and_a_missing_or_stale_verification() {
    let p = checkout();
    let gone = p.dir.join("gone.txt");
    std::fs::write(&gone, "old\n").unwrap();
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "gone"]);
    std::fs::remove_file(&gone).unwrap();
    let built = p.dir.join("login.txt");
    std::fs::write(&built, "built\n").unwrap();
    let dir = write_change(&p, "add-login");
    let refused = |says: &str| {
        let before = read_dir(&dir);
        let output = p.run(&["change", "archive", "add-login", "--local"]);
        assert_eq!(code(&output), 1, "{says}: {}", stdout(&output));
        assert!(
            stderr(&output).contains(says),
            "{says}: {}",
            stderr(&output)
        );
        assert_eq!(read_dir(&dir), before, "{says}");
        assert!(!p.dir.join("goodflows/specs").exists(), "{says}");
    };
    let verified = [
        "--json",
        "change",
        "verified",
        "add-login",
        "--base",
        "plan",
    ];
    refused("change has no verification.md");

    // An open finding and the notes outlive another verification.
    success(&p.run(&verified));
    let stamp = dir.join("verification.md");
    let clean = std::fs::read_to_string(&stamp).unwrap();
    let open = clean.replace("open: []", "open: [unresolved]") + "Keep my notes.\n";
    assert!(open.contains("open: [unresolved]"), "{open}");
    std::fs::write(&stamp, &open).unwrap();
    let output = p.run(&verified);
    success(&output);
    assert_eq!(event(&output)["open"], json!(["unresolved"]));
    let text = std::fs::read_to_string(&stamp).unwrap();
    assert!(text.ends_with("---\nKeep my notes.\n"), "{text}");
    refused("open: unresolved");

    // A file verified cannot read in full is not replaced.
    let unknown = open.replace("open: [", "extra: 1\nopen: [");
    std::fs::write(&stamp, &unknown).unwrap();
    let output = p.run(&verified);
    assert_eq!(code(&output), 1, "{}", stdout(&output));
    assert!(stdout(&output).contains("extra"), "{}", stdout(&output));
    assert_eq!(std::fs::read_to_string(&stamp).unwrap(), unknown);
    std::fs::write(&stamp, &clean).unwrap();

    for (path, label) in [
        (&built, "login.txt"),
        (&dir.join("specs/auth/spec.md"), "the auth delta"),
    ] {
        let text = std::fs::read_to_string(path).unwrap();
        std::fs::write(path, format!("{text}\n")).unwrap();
        refused(&format!("{label} changed after it was verified"));
        std::fs::write(path, text).unwrap();
    }
    std::fs::write(&gone, "old\n").unwrap();
    refused("gone.txt changed after it was verified");
    std::fs::remove_file(&gone).unwrap();

    success(&p.run(&["change", "archive", "add-login", "--local"]));
    assert!(!dir.exists());
}

// archive-changes-to-summary QA scenario 6, step 2
#[test]
fn validate_and_archive_local_count_a_dependency_archived_as_a_summary() {
    let p = checkout();
    let dir = write_own_change(&p, "add-logout");
    let change = dir.join("change.md");
    let text = std::fs::read_to_string(&change)
        .unwrap()
        .replace("depends_on: []", "depends_on: [add-login]");
    std::fs::write(&change, text).unwrap();
    std::fs::remove_file(p.dir.join("goodflows.toml")).unwrap();

    let output = p.run(&["change", "validate", "add-logout", "--local"]);
    assert_eq!(code(&output), 1, "{}", stdout(&output));
    assert!(stdout(&output).contains("depends_on names add-login"));

    let summary = "goodflows/changes/archive/2026-01-02-add-login.md";
    write_files(
        &p.dir,
        &BTreeMap::from([(
            summary.to_owned(),
            "---\nformat: goodflows-change-summary/1\nid: add-login\ntitle: \"Sign in\"\nproject: goodcases\nversion: 3\narchived_at: 2026-01-02T10:00:00Z\ncapabilities: [\"auth\"]\n---\n\nRead it with goodflows change show add-login --version 3.\n".to_owned(),
        )]),
    );
    success(&p.run(&["cr", "validate", summary]));
    let output = p.run(&["--json", "change", "validate", "add-logout", "--local"]);
    success(&output);
    assert!(
        !stdout(&output).contains("add-login"),
        "{}",
        stdout(&output)
    );

    // archive --local counts it too, and leaves the summary alone.
    success(&p.run(&["change", "verified", "add-logout", "--base", "plan"]));
    let output = p.run(&["--json", "change", "archive", "add-logout", "--local"]);
    success(&output);
    assert!(!dir.exists());
    assert!(p.read(summary).contains("id: add-login"));
}

/// `tests/fixtures/change_types`: the change type cases GoodFlows Web owns,
/// copied byte for byte. Never edit them here.
fn change_type_cases() -> Vec<Value> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/change_types");
    let manifest: Value =
        serde_json::from_slice(&std::fs::read(dir.join("manifest.json")).unwrap()).unwrap();
    let entries = manifest["cases"].as_array().unwrap();
    let listed: BTreeSet<String> = entries
        .iter()
        .map(|e| e["file"].as_str().unwrap().to_owned())
        .collect();
    let present: BTreeSet<String> = read_dir(&dir.join("cases"))
        .into_keys()
        .map(|name| format!("cases/{name}"))
        .collect();
    assert_eq!(listed, present);
    entries
        .iter()
        .map(|e| {
            let bytes = std::fs::read(dir.join(e["file"].as_str().unwrap())).unwrap();
            assert_eq!(sha(&bytes), e["sha256"].as_str().unwrap(), "{}", e["id"]);
            serde_json::from_slice(&bytes).unwrap()
        })
        .collect()
}

/// Writes the change of the shared case `id`.
fn write_change_type_case(p: &Project, cases: &[Value], id: &str) -> std::path::PathBuf {
    let case = cases.iter().find(|c| c["id"] == id).unwrap();
    let dir = p.dir.join("goodflows/changes/try-types");
    let files: BTreeMap<String, String> = serde_json::from_value(case["files"].clone()).unwrap();
    write_files(&dir, &files);
    dir
}

// support-change-types QA scenario 2
#[test]
fn offline_checks_agree_with_the_server_on_every_shared_change_type_case() {
    let cases = change_type_cases();
    let mut wrong = Vec::new();
    for case in &cases {
        let id = case["id"].as_str().unwrap();
        let p = checkout();
        let dir = write_change_type_case(&p, &cases, id);
        let output = p.run(&["--json", "change", "validate", "try-types", "--local"]);
        let file = event(&output)["files"][0].clone();
        let paths = |key: &str| -> Value {
            let set: BTreeSet<&str> = file[key]
                .as_array()
                .unwrap()
                .iter()
                .map(|e| e["path"].as_str().unwrap_or("null"))
                .collect();
            json!(set)
        };
        let valid = case["valid"].as_bool().unwrap();
        if code(&output) != i32::from(!valid)
            || paths("errors") != case["error_paths"]
            || paths("warnings") != case["warning_paths"]
        {
            wrong.push(format!("{id} validate ({}): {file}", case["title"]));
        }

        success(&p.run(&["change", "verified", "try-types", "--base", "plan"]));
        let output = p.run(&["--json", "change", "archive", "try-types", "--local"]);
        if (code(&output) == 0) != valid || dir.exists() == valid {
            wrong.push(format!(
                "{id} archive ({}): {}",
                case["title"],
                stdout(&output)
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn local_validate_names_each_broken_reference() {
    let depends = ("change.md", "depends_on: []", "depends_on: [required]");
    let modified = ("specs/auth/spec.md", "## ADDED", "## MODIFIED");
    // `required` is another active change, which adds Sign in too.
    for (edits, error) in [
        (
            &[("change.md", "depends_on: []", "depends_on: [add-login]")][..],
            "change.md: depends_on makes a cycle: add-login → add-login",
        ),
        (
            &[("specs/auth/spec.md", "Refs: G1", "Refs: G9")],
            "specs/auth/spec.md: requirement \"Sign in\" cites unknown id G9",
        ),
        (
            &[
                modified,
                ("specs/auth/spec.md", "Sign in", "Sign up"),
                ("qa-scenarios.md", "requirement: Sign in", "requirement: Sign up"),
            ],
            "specs/auth/spec.md: MODIFIED requirement \"Sign up\" is not in goodflows/specs/auth/spec.md",
        ),
        (
            &[("qa-scenarios.md", "priority: must", "priority: should")],
            "specs/auth/spec.md: requirement \"Sign in\" is covered by no Must scenario in qa-scenarios.md",
        ),
        (
            &[("qa-scenarios.md", "implied: true", "scenario: Nope")],
            "qa-scenarios.md: scenarios[0]: covers scenario \"Nope\", which requirement \"Sign in\" does not have; use implied: true",
        ),
        (
            &[depends],
            "specs/auth/spec.md: ADDED requirement \"Sign in\" is already in goodflows/specs/auth/spec.md (or added twice); use MODIFIED",
        ),
        (
            &[modified],
            "specs/auth/spec.md: MODIFIED requirement \"Sign in\" is not in goodflows/specs/auth/spec.md; active change required adds this requirement; add required to depends_on",
        ),
        (&[depends, modified], ""),
        (&[], ""),
    ] {
        let p = checkout();
        let mock = Mock::start(|_: &Request, _| not_found());
        write_change(&p, "required");
        let dir = write_change(&p, "add-login");
        for (file, from, to) in edits {
            let path = dir.join(file);
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(text.contains(from), "{file}: {from}");
            std::fs::write(path, text.replace(from, to)).unwrap();
        }
        let (status, errors, _) = validation(&p, &mock);
        if error.is_empty() {
            assert_eq!((status, errors), (0, vec![]), "{edits:?}");
        } else {
            assert_eq!(status, 1, "{edits:?}");
            assert!(errors.iter().any(|e| e == error), "{edits:?}: {errors:?}");
        }
    }
}

// support-change-types QA scenario 2, step 2
#[test]
fn a_broken_type_rule_names_the_file_the_type_and_the_next_step() {
    let cases = change_type_cases();
    for (id, path, says) in [
        (
            "T04",
            "qa-scenarios.md",
            ["a feature needs", "add qa-scenarios.md"],
        ),
        (
            "T09",
            "qa-scenarios.md",
            ["a fix needs", "add qa-scenarios.md"],
        ),
        (
            "T10",
            "qa-scenarios.md",
            ["a fix needs", "priority to must"],
        ),
        (
            "T15",
            "specs/try-area/spec.md",
            ["a chore", "delete this file"],
        ),
        ("T16", "qa-scenarios.md", ["a chore", "delete this file"]),
        ("T17", "change.md", ["a chore", "set door to two_way"]),
        (
            "T19",
            "change.md",
            ["not \"docs\"", "feature, fix or chore"],
        ),
    ] {
        let p = checkout();
        write_change_type_case(&p, &cases, id);
        let output = p.run(&["change", "validate", "try-types", "--local"]);
        assert_eq!(code(&output), 1, "{id}");
        let text = stdout(&output);
        let line = text
            .lines()
            .find(|l| {
                l.contains(&format!("error: goodflows/changes/try-types/{path}: "))
                    && l.contains(says[0])
            })
            .unwrap_or_else(|| panic!("{id}: {text}"));
        assert!(line.contains(says[1]), "{id}: {line}");

        success(&p.run(&["change", "verified", "try-types", "--base", "plan"]));
        let output = p.run(&["change", "archive", "try-types", "--local"]);
        assert_eq!(code(&output), 1, "{id}");
        let text = stderr(&output);
        for part in [path, says[0], says[1]] {
            assert!(text.contains(part), "{id}: {text}");
        }
    }
}

#[test]
fn an_unreadable_scenario_set_names_the_file_and_the_next_step() {
    let cases = change_type_cases();
    let p = checkout();
    let dir = write_change_type_case(&p, &cases, "T05");
    std::fs::write(dir.join("qa-scenarios.md"), b"---\n\xff\n---\n").unwrap();
    let output = p.run(&["change", "validate", "try-types", "--local"]);
    assert_eq!(code(&output), 1);
    let text = stdout(&output);
    assert!(
        text.contains("error: goodflows/changes/try-types/qa-scenarios.md: cannot be read; save it as a regular UTF-8 text file of at most 16 MiB"),
        "{text}"
    );
    assert!(!text.contains("missing"), "{text}");
}

/// gf-change-write plans a change that has no version in a checkout without
/// its draft: there is nothing to pull, so it writes the files and pushes.
#[test]
fn push_without_a_record_sends_the_first_version_of_a_change_that_has_none() {
    let cases = change_type_cases();
    let p = checkout();
    let state = Shared::default();
    let mock = store(state.clone(), 50);
    let new = [
        "change",
        "new",
        "try-types",
        "--title",
        "T",
        "--type",
        "chore",
    ];
    success(&run(&p, &mock, &new));
    std::fs::remove_dir_all(p.dir.join("goodflows/changes/try-types")).unwrap();
    std::fs::remove_file(p.dir.join(".goodflows/changes/try-types.json")).unwrap();
    write_change_type_case(&p, &cases, "T13");
    success(&run(&p, &mock, &["change", "push", "try-types"]));
    assert_eq!(state.lock().unwrap().changes["try-types"].len(), 1);
}

/// The gf-* skills run this help to learn whether goodflows has change types.
#[test]
fn change_new_help_lists_the_types() {
    let p = checkout();
    let output = p.run(&["change", "new", "--help"]);
    success(&output);
    let text = stdout(&output);
    let line = text
        .lines()
        .find(|l| l.trim_start().starts_with("--type <TYPE>"))
        .unwrap_or_else(|| panic!("{text}"));
    assert!(line.contains("feature, fix, chore"), "{line}");
}

// support-change-types QA scenario 2, step 1
#[test]
fn validate_sends_the_server_only_the_files_a_typed_change_has() {
    let cases = change_type_cases();
    for id in ["T05", "T13"] {
        let p = checkout();
        let _origin = with_origin(&p, &[]);
        let dir = write_change_type_case(&p, &cases, id);
        let mock = store(fresh(), 50);
        success(&run(&p, &mock, &["change", "validate", "try-types"]));
        let sent = validations(&mock, 0);
        assert_eq!(sent.len(), 1, "{id}");
        assert_eq!(
            sent[0].json(),
            json!({"files": files_value(&read_dir(&dir))})
        );
    }
}

// support-change-types QA scenarios 3 and 5: a fix with no spec delta and a
// chore with only change.md are recorded as verified and archived, offline
// and through the server, and nothing is added to them.
#[test]
fn a_chore_and_a_fix_without_a_delta_are_verified_and_archived() {
    let cases = change_type_cases();
    for (id, expected) in [
        (
            "T05",
            &["change.md", "qa-scenarios.md", "verification.md"][..],
        ),
        ("T13", &["change.md", "verification.md"][..]),
    ] {
        let p = checkout();
        let dir = write_change_type_case(&p, &cases, id);
        success(&p.run(&["change", "verified", "try-types", "--base", "plan"]));
        success(&p.run(&["change", "archive", "try-types", "--local"]));
        assert!(!dir.exists(), "{id}");
        let archived = format!("goodflows/changes/archive/{}-try-types", utc_today());
        let files = read_dir(&p.dir.join(archived));
        assert_eq!(files.keys().collect::<Vec<_>>(), expected, "{id}, offline");
        assert!(!p.dir.join("goodflows/specs").exists(), "{id}, offline");

        let p = checkout();
        let state = created(&["try-types"]);
        let mock = store(state.clone(), 50);
        write_change_type_case(&p, &cases, id);
        start(&p, &state, &mock, "try-types");
        success(&run(
            &p,
            &mock,
            &["change", "archive", "try-types", "--no-fetch"],
        ));
        let state = state.lock().unwrap();
        let latest = state.changes["try-types"].last().unwrap();
        assert!(latest.archived, "{id}");
        assert_eq!(
            latest.files.as_object().unwrap().keys().collect::<Vec<_>>(),
            expected,
            "{id}"
        );
        assert_eq!(summaries(&p, "try-types").len(), 1, "{id}");
        assert!(!p.dir.join("goodflows/specs").exists(), "{id}");
    }
}

// support-change-types QA scenario 1, step 1
#[test]
fn new_creates_a_change_of_the_given_type_and_writes_its_template() {
    let p = checkout();
    let state = Shared::default();
    let mock = store(state.clone(), 50);
    for (id, kind, sent, files) in [
        ("a-chore", Some("chore"), "chore", &["change.md"][..]),
        (
            "a-fix",
            Some("fix"),
            "fix",
            &["change.md", "qa-scenarios.md"][..],
        ),
        (
            "a-feature",
            Some("feature"),
            "feature",
            &["change.md", "qa-scenarios.md"][..],
        ),
        (
            "a-plain",
            None,
            "feature",
            &["change.md", "qa-scenarios.md"][..],
        ),
    ] {
        let mut args = vec!["--json", "change", "new", id, "--title", "A title"];
        let mut body = json!({"id": id, "title": "A title"});
        if let Some(kind) = kind {
            args.extend(["--type", kind]);
            body["type"] = json!(kind);
        }
        let output = run(&p, &mock, &args);
        success(&output);
        assert_eq!(
            event(&output),
            json!({"type": "change_new", "schema_version": 2, "id": id, "title": "A title",
                   "change_type": sent, "state": "backlog", "dir": format!("goodflows/changes/{id}")})
        );
        assert_eq!(posts(&mock).last().unwrap().json(), body);

        let draft = read_dir(&p.dir.join("goodflows/changes").join(id));
        assert_eq!(draft.keys().collect::<Vec<_>>(), files, "{id}");
        let text = &draft["change.md"];
        let front: Value = serde_yaml_ng::from_str(text.split("---\n").nth(1).unwrap()).unwrap();
        let named = kind.filter(|k| *k != "feature");
        assert_eq!(front.get("type").and_then(Value::as_str), named, "{id}");
        assert_eq!(front["door"], "two_way", "{id}");
        for heading in ["## Symptom\n", "## Cause\n", "## Expected behavior\n"] {
            assert_eq!(
                text.contains(heading),
                kind == Some("fix"),
                "{id}: {heading}"
            );
        }
        assert_eq!(read_record(&p, id).unwrap()["version"], 0);
    }
    // A chore's template has every file a chore needs: with its TODOs
    // filled in, it is valid.
    let path = p.dir.join("goodflows/changes/a-chore/change.md");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("TODO: ", "")).unwrap();
    success(&p.run(&["change", "validate", "a-chore", "--local"]));
}

// support-change-types QA scenario 1, step 3
#[test]
fn new_refuses_an_unknown_type_and_sends_nothing() {
    let p = checkout();
    let mock = store(Shared::default(), 50);
    for (args, says) in [
        (
            &["change", "new", "b", "--title", "B", "--type", "docs"][..],
            "docs",
        ),
        (
            &["change", "new", "b", "--title", "B", "--type="][..],
            "feature, fix or chore",
        ),
        (
            &[
                "change", "new", "b", "--title", "B", "--type", "fix", "--type", "chore",
            ][..],
            "--type",
        ),
        (&["change", "push", "b", "--type", "fix"][..], "--type"),
    ] {
        let output = run(&p, &mock, args);
        assert_eq!(code(&output), 2, "{args:?}: {}", stderr(&output));
        assert!(
            stderr(&output).contains(says),
            "{args:?}: {}",
            stderr(&output)
        );
    }
    assert!(mock.requests().is_empty());
    assert!(!p.dir.join("goodflows/changes/b").exists());
}

// support-change-types QA scenario 1, step 2
#[test]
fn list_and_show_name_each_changes_type() {
    let p = checkout();
    let state = Shared::default();
    let typed = |id: &str, kind: &str| {
        let mut files = change_files(id, "proposed");
        let text = files["change.md"].replace("size: small", &format!("type: {kind}\nsize: small"));
        files.insert("change.md".into(), text);
        files
    };
    let chore = BTreeMap::from([(
        "change.md".to_owned(),
        typed("a-chore", "chore")["change.md"].clone(),
    )]);
    seed(&state, "a-chore", &[("proposed", chore)]);
    seed(
        &state,
        "a-fix",
        &[
            ("proposed", change_files("a-fix", "proposed")),
            ("proposed", typed("a-fix", "fix")),
        ],
    );
    create(&state, "a-plain");
    create(&state, "an-empty-fix");
    state
        .lock()
        .unwrap()
        .meta
        .get_mut("an-empty-fix")
        .unwrap()
        .kind = "fix".into();
    let mock = store(state.clone(), 50);

    let listed = run(&p, &mock, &["--json", "change", "list"]);
    success(&listed);
    let types: Vec<Value> = event(&listed)["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| json!([row["change_id"], row["type"]]))
        .collect();
    assert_eq!(
        json!(types),
        json!([
            ["a-chore", "chore"],
            ["a-fix", "fix"],
            ["a-plain", "feature"],
            ["an-empty-fix", "fix"]
        ])
    );
    let text = stdout(&run(&p, &mock, &["change", "list"]));
    for start in [
        "a-chore  backlog  chore  a-chore  ",
        "a-fix  backlog  fix  a-fix  ",
        "a-plain  backlog  feature  a-plain  ",
        "an-empty-fix  backlog  fix  an-empty-fix  ",
    ] {
        assert!(
            text.lines().any(|l| l.starts_with(start)),
            "{start}: {text}"
        );
    }

    // An older version is shown with its own type, not the latest's.
    for (args, kind, line) in [
        (
            &["a-chore"][..],
            "chore",
            "Version 1 (latest): type chore, ",
        ),
        (&["a-fix"][..], "fix", "Version 2 (latest): type fix, "),
        (
            &["a-fix", "--version", "1"][..],
            "feature",
            "Version 1: type feature, ",
        ),
        (
            &["an-empty-fix"][..],
            "fix",
            "an-empty-fix  an-empty-fix  type fix  state backlog",
        ),
    ] {
        let shown = run(
            &p,
            &mock,
            &[&["--json", "change", "show"][..], args].concat(),
        );
        success(&shown);
        assert_eq!(event(&shown)["type"], "change_show", "{args:?}");
        assert_eq!(event(&shown)["change_type"], kind, "{args:?}");
        let text = stdout(&run(&p, &mock, &[&["change", "show"][..], args].concat()));
        assert!(text.contains(line), "{args:?}: {text}");
    }
}

// support-change-types, against a server that has no change types
#[test]
fn an_older_server_refuses_a_type_and_reads_without_one() {
    let p = checkout();
    let state = Shared::default();
    state.lock().unwrap().untyped = true;
    let mock = store(state.clone(), 50);

    for kind in ["feature", "fix", "chore"] {
        let output = run(
            &p,
            &mock,
            &["change", "new", "a-fix", "--title", "A fix", "--type", kind],
        );
        assert_eq!(code(&output), 1, "{}", stderr(&output));
        assert!(
            stderr(&output).contains("the server is older than change types"),
            "{}",
            stderr(&output)
        );
        assert!(!p.dir.join("goodflows/changes/a-fix").exists());
        assert!(read_record(&p, "a-fix").is_none());
    }
    assert!(state.lock().unwrap().meta.is_empty());

    // Without --type it works as before, and the type is not reported.
    let output = run(
        &p,
        &mock,
        &["--json", "change", "new", "a-plain", "--title", "Plain"],
    );
    success(&output);
    assert_eq!(event(&output).get("change_type"), Some(&Value::Null));
    seed(
        &state,
        "add-login",
        &[("proposed", change_files("add-login", "proposed"))],
    );
    let listed = run(&p, &mock, &["change", "list"]);
    success(&listed);
    assert!(
        stdout(&listed).contains("add-login  backlog  not reported  add-login  "),
        "{}",
        stdout(&listed)
    );
    for (id, line) in [
        (
            "a-plain",
            "a-plain  Plain  type not reported  state backlog",
        ),
        (
            "add-login",
            "Version 1 (latest): type not reported, not approved",
        ),
    ] {
        let shown = run(&p, &mock, &["--json", "change", "show", id]);
        success(&shown);
        assert_eq!(event(&shown).get("change_type"), Some(&Value::Null), "{id}");
        let text = run(&p, &mock, &["change", "show", id]);
        success(&text);
        assert!(stdout(&text).contains(line), "{}", stdout(&text));
    }

    // Any other refusal of a typed create keeps the server's own reason.
    let other = Mock::start(|_: &Request, _| {
        reply(
            422,
            json!({"errors": {"title": ["must be at most 200 characters"]}}),
        )
    });
    let output = run(
        &p,
        &other,
        &[
            "change", "new", "a-fix", "--title", "A fix", "--type", "fix",
        ],
    );
    assert_eq!(code(&output), 1);
    assert!(!stderr(&output).contains("older"), "{}", stderr(&output));
    assert!(stderr(&output).contains("HTTP 422"), "{}", stderr(&output));
}

const FIVE_SCENARIOS: [(&str, &str); 5] = [
    ("Wrong password", "- **THEN** sign-in is refused"),
    ("Locked account", "- **THEN** the lock is named"),
    ("Expired link", "- **THEN** a new link is sent"),
    ("Second device", "- **THEN** both stay signed in"),
    ("Empty form", "- **THEN** nothing is sent"),
];

/// A requirement block with `refs` (a whole line or nothing) and `scenarios`.
fn requirement(name: &str, refs: &str, text: &str, scenarios: &[(&str, &str)]) -> String {
    let mut block = format!("### Requirement: {name}\n{refs}{text}\n");
    for (name, text) in scenarios {
        block += &format!("\n#### Scenario: {name}\n{text}\n");
    }
    block
}

/// Validates `id` offline, which must pass, and returns its warnings.
fn local_warnings(p: &Project, id: &str) -> Vec<Value> {
    let output = p.run(&["--json", "change", "validate", id, "--local"]);
    assert_eq!(code(&output), 0, "{}", stdout(&output));
    event(&output)["files"][0]["warnings"]
        .as_array()
        .unwrap()
        .clone()
}

/// Asserts the one warning is on the delta and names `name` and `count`.
fn assert_scenario_warning(warnings: &[Value], name: &str, count: &str) {
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0]["path"], "specs/auth/spec.md");
    let message = warnings[0]["message"].as_str().unwrap();
    assert!(message.contains(&format!("\"{name}\"")), "{message}");
    assert!(
        message.contains(&format!(" {count} scenarios")),
        "{message}"
    );
}

/// A checkout whose durable Sign in has the five scenarios, and add-login,
/// which modifies it. Returns the project and the change's delta path.
fn modified_sign_in() -> (Project, std::path::PathBuf) {
    let p = checkout();
    let durable = requirement("Sign in", "", "People SHALL sign in.", &FIVE_SCENARIOS);
    write_files(
        &p.dir,
        &BTreeMap::from([(
            "goodflows/specs/auth/spec.md".to_owned(),
            format!("# auth\n\n## Requirements\n\n{durable}"),
        )]),
    );
    let delta = write_change(&p, "add-login").join("specs/auth/spec.md");
    (p, delta)
}

fn write_modified(delta: &Path, name: &str, scenarios: &[(&str, &str)]) {
    let block = requirement(name, "Refs: G1\n", "People SHALL sign in fast.", scenarios);
    std::fs::write(delta, format!("## MODIFIED Requirements\n\n{block}")).unwrap();
}

const THREE_NEW: [(&str, &str); 3] = [
    ("New one", "- **THEN** one"),
    ("New two", "- **THEN** two"),
    ("New three", "- **THEN** three"),
];

// refine-over-specification-checks QA scenario 4
#[test]
fn local_validate_does_not_count_copied_scenarios() {
    let (p, delta) = modified_sign_in();
    write_modified(&delta, "Sign in", &FIVE_SCENARIOS);
    assert_eq!(local_warnings(&p, "add-login"), Vec::<Value>::new());

    // Other whitespace in a name and in a text. Three new scenarios below put
    // a warning one miscounted copy away.
    let mut scenarios = FIVE_SCENARIOS.to_vec();
    scenarios[1].0 = "Locked  account";
    scenarios[2].1 = "-  **THEN** a new link\n  is\tsent";
    write_modified(&delta, "Sign in", &scenarios);
    assert_eq!(local_warnings(&p, "add-login"), Vec::<Value>::new());

    // Renamed in the same change, and modified under the new name.
    let qa_path = p.dir.join("goodflows/changes/add-login/qa-scenarios.md");
    std::fs::write(
        &qa_path,
        qa("add-login").replace("requirement: Sign in", "requirement: Log in"),
    )
    .unwrap();
    let renamed = "\n## RENAMED Requirements\n- FROM: `### Requirement: Sign in`\n- TO: `### Requirement: Log in`\n";
    let write_renamed = |scenarios: &[(&str, &str)]| {
        write_modified(&delta, "Log in", scenarios);
        let text = std::fs::read_to_string(&delta).unwrap();
        std::fs::write(&delta, text + renamed).unwrap();
    };
    write_renamed(&scenarios);
    assert_eq!(local_warnings(&p, "add-login"), Vec::<Value>::new());

    scenarios.extend(THREE_NEW);
    write_renamed(&scenarios);
    assert_eq!(local_warnings(&p, "add-login"), Vec::<Value>::new());
}

// refine-over-specification-checks QA scenario 5
#[test]
fn local_validate_counts_added_and_rewritten_scenarios() {
    let (p, delta) = modified_sign_in();
    let mut kept = FIVE_SCENARIOS.to_vec();
    kept.extend(THREE_NEW);

    let mut edited = kept.clone();
    edited[1].1 = "- **THEN** the lock is hidden";
    write_modified(&delta, "Sign in", &edited);
    assert_scenario_warning(&local_warnings(&p, "add-login"), "Sign in", "4");

    let mut renamed = kept;
    renamed[1].0 = "Blocked account";
    write_modified(&delta, "Sign in", &renamed);
    assert_scenario_warning(&local_warnings(&p, "add-login"), "Sign in", "4");

    let block = requirement(
        "Sign up",
        "Refs: G1\n",
        "People SHALL sign up.",
        &FIVE_SCENARIOS[..4],
    );
    let dir = write_change(&p, "add-signup");
    std::fs::write(
        dir.join("specs/auth/spec.md"),
        format!("## ADDED Requirements\n\n{block}"),
    )
    .unwrap();
    std::fs::write(
        dir.join("qa-scenarios.md"),
        qa("add-signup").replace("requirement: Sign in", "requirement: Sign up"),
    )
    .unwrap();
    assert_scenario_warning(&local_warnings(&p, "add-signup"), "Sign up", "4");
}

// refine-over-specification-checks QA scenario 6
#[test]
fn local_validate_does_not_count_scenarios_copied_from_a_dependency() {
    let p = checkout();
    let block = requirement(
        "Sign in",
        "Refs: G1\n",
        "People SHALL sign in.",
        &FIVE_SCENARIOS,
    );
    let first = write_change(&p, "add-login");
    std::fs::write(
        first.join("specs/auth/spec.md"),
        format!("## ADDED Requirements\n\n{block}"),
    )
    .unwrap();
    let second = write_change(&p, "speed-login");
    let change = second.join("change.md");
    let text = std::fs::read_to_string(&change)
        .unwrap()
        .replace("depends_on: []", "depends_on: [add-login]");
    std::fs::write(&change, text).unwrap();
    write_modified(
        &second.join("specs/auth/spec.md"),
        "Sign in",
        &FIVE_SCENARIOS,
    );
    assert_eq!(local_warnings(&p, "speed-login"), Vec::<Value>::new());
}

#[test]
fn an_unset_project_env_fails_before_any_request() {
    let p =
        Project::new(&CONFIG.replace("project = 'goodcases'", "project_env = 'GOODFLOWS_PROJECT'"));
    let mock = Mock::start(|_, _| reply(200, json!({"data": []})));
    let output = run(&p, &mock, &["change", "list"]);
    assert_eq!(code(&output), 1, "{}", stderr(&output));
    assert!(
        stderr(&output).contains("change list requires a project: set GOODFLOWS_PROJECT (reporting project_env) or write [reporting] project = \"<slug>\""),
        "{}",
        stderr(&output)
    );
    assert!(mock.requests().is_empty());

    let output = p
        .command()
        .env("GOODFLOWS_URL", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .env("GOODFLOWS_PROJECT", "from-env")
        .args(["change", "list"])
        .output()
        .unwrap();
    success(&output);
    let path = &mock.requests()[0].path;
    assert!(
        path.starts_with("/api/v1/projects/from-env/changes"),
        "{path}"
    );
}
