//! The board commands of stored changes: `change move`, `set`, `tags`,
//! `moves` and `specs push`, and the specs upload and server validation
//! that `change archive` and the gated moves run first.
//!
//! The server holds each change's state, work fields and moves; these
//! commands send one request each, except that a move or a validation
//! answered `503` with `retry-after` is sent again up to 3 times. The specs
//! snapshot always comes from the project's default branch as `origin` has
//! it, never from the current branch, so a feature branch's specs never
//! become the one snapshot every change of the project is checked against.

use super::api::{data, quoted, Api, Body, HttpError};
use super::changes::{self, archived_id, capability_name, ChangeCommand, TagsCommand, CHANGES};
use super::git::Git;
use super::stored::every_page;
use super::stored::{hashes, locate, read_change, read_tree, sync_state, usable_record};
use super::sync;
use crate::config::ConfigError;
use crate::output::visible;
use anyhow::{anyhow, bail, Result};
use reqwest::Method;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;
use unicode_segmentation::UnicodeSegmentation;

/// The longest move note, in extended grapheme clusters, as the server counts.
const MAX_NOTE: usize = 4000;
/// How many times a move or a validation answered `503` is sent again.
const RETRIES: u32 = 3;
const SPECS: &str = "goodflows/specs";
const ARCHIVE: &str = "goodflows/changes/archive";

/// Usage errors found before any request: exit 2, nothing sent.
pub fn usage(command: &ChangeCommand) -> Result<()> {
    let refuse = |message: String| Err(ConfigError::new("usage", message).into());
    match command {
        ChangeCommand::Move {
            note: Some(note), ..
        } => {
            if note.contains('\0') {
                return refuse("change move --note holds a NUL character (U+0000), which the server cannot store; nothing was sent. Remove it and run the move again".to_owned());
            }
            let length = note.graphemes(true).count();
            if length > MAX_NOTE {
                return refuse(format!("change move --note is {length} characters, more than the {MAX_NOTE} the server keeps; nothing was sent. Shorten it and run the move again"));
            }
            Ok(())
        }
        ChangeCommand::Tags {
            command: TagsCommand::Delete { name, yes: false },
        } => refuse(format!(
            "change tags delete removes tag {} from every change; pass --yes to confirm",
            visible(name)
        )),
        _ => Ok(()),
    }
}

/// Sends `body` to `segments` with `POST`, again up to [`RETRIES`] times
/// while the server answers `503` with `retry-after`, that many seconds
/// apart, at most 10. Any other answer is final.
async fn retried(api: &Api, segments: &[&str], body: &Value) -> Result<Value> {
    let mut cancel = api.cancel();
    let mut retries = 0;
    loop {
        let error = match api
            .send(Method::POST, segments, &[], Body::Json(body.clone()))
            .await
        {
            Ok((_, answer)) => return Ok(answer),
            Err(error) => error,
        };
        match HttpError::of(&error, 503).and_then(|e| e.retry_after) {
            Some(seconds) if retries < RETRIES => {
                retries += 1;
                tokio::select! {
                    biased;
                    _ = cancel.wait_for(Option::is_some) => bail!("{} interrupted", api.command()),
                    _ = tokio::time::sleep(Duration::from_secs(seconds.min(10))) => {}
                }
            }
            _ => return Err(error),
        }
    }
}

/// Each validation problem as `path: message`, escaped, one per line.
fn problems(validation: &Value) -> String {
    let lines: Vec<String> = validation["errors"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|e| {
            let path = e["path"].as_str().map_or("(change)".into(), visible);
            format!(
                "  {path}: {}",
                visible(e["message"].as_str().unwrap_or_default())
            )
        })
        .collect();
    let listed = lines.len() as u64;
    let mut text = lines.join("\n");
    if let Some(total) = validation["errors_total"].as_u64().filter(|t| *t > listed) {
        text.push_str(&format!("\n  … and {} more", total - listed));
    }
    text
}

/// The version an approving move names: the sync record's, when the local
/// copy is synced. Sends no request when there is no usable record.
async fn synced_version(api: &Api, git: &Git, id: &str) -> Result<u64> {
    let top = git.toplevel().await?;
    let dir = format!("{CHANGES}/{id}");
    let tree = match top.join(&dir).is_dir() {
        true => read_tree(&top.join(&dir), &dir)?,
        false => BTreeMap::new(),
    };
    let not_synced = || {
        anyhow!(
            "change move failed: {dir}/ has no sync record on this branch, so the local copy counts as not synced and nothing was sent; an approval names the version its approver read. Run goodflows change pull {id} and read it, or name the version you read with --version N"
        )
    };
    if sync::read(&top, id)?.is_none() {
        return Err(not_synced());
    }
    let Some(record) = usable_record(git, &top, id, &tree).await? else {
        return Err(not_synced());
    };
    let change = data(api.get(&["changes", id], &[]).await?, api.command())?;
    let latest = change["version"].as_u64().unwrap_or(0);
    let state = sync_state(Some(&record), &hashes(&tree), latest);
    if state != "synced" {
        bail!(
            "change move failed: the local copy of {id} is {state} (goodflows change status {id} shows it), so nothing was sent; an approval names the version its approver read. Push or pull until it is synced and read it, or name the version you read with --version N"
        );
    }
    Ok(record.version)
}

/// What to do after a move no one may make from `from`.
fn next_step(id: &str, from: &str) -> String {
    match from {
        "in_progress" | "in_review" => format!("from {from} only an abandon (goodflows change move {id} abandoned) or its change requests move it"),
        "abandoned" => format!("move it to backlog first with goodflows change move {id} backlog"),
        "done" => "a done change stays done".to_owned(),
        "backlog" => format!("from backlog it moves to ready_for_human once it has a version (goodflows change push {id}), to ready_for_agent, or to abandoned"),
        _ => format!("goodflows change moves {id} shows how it got to {from}, and goodflows change move --help lists the moves a person makes"),
    }
}

/// Replaces the server's refusal of a move with its reason, the states
/// and a next step; any other failure stays as it is.
fn refused_move(error: anyhow::Error, id: &str, to: &str) -> anyhow::Error {
    let Some(http) = error.downcast_ref::<HttpError>() else {
        return error;
    };
    let errors = &http.body["errors"];
    let from = errors["from"].as_str().map(|s| visible(s).into_owned());
    let to_state = errors["to"]
        .as_str()
        .map_or(to.to_owned(), |s| visible(s).into_owned());
    let reason = errors["error"].as_str().unwrap_or_default();
    let message = match (http.status, reason) {
        (409, "transition_not_allowed") => {
            let from = from.unwrap_or_else(|| "its state".into());
            format!(
                "change move failed: no one moves change {id} from {from} to {to_state} (transition_not_allowed), so nothing moved; {}",
                next_step(id, &from)
            )
        }
        (409, "state_derived") => format!(
            "change move failed: the change requests of {id} make the move from {} to {to_state} (state_derived), not a person, so nothing moved; open, ready, merge or close its change request with goodflows cr instead",
            from.unwrap_or_else(|| "its state".into())
        ),
        (409, "change_request_active") => {
            let crs: Vec<String> = errors["change_requests"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|cr| format!("#{} ({})", quoted(&cr["number"]), quoted(&cr["state"])))
                .collect();
            format!(
                "change move failed: change requests {} link {id} and are draft or open (change_request_active), so it was not moved to {to_state}; close them with goodflows cr close -n <number> first",
                crs.join(", ")
            )
        }
        (409, "change_invalid") => format!(
            "change move failed: the server validated {id}'s latest version against the project's specs snapshot and found errors (change_invalid), so it stays {} and was not moved to {to_state}; fix them, push, and move it again:\n{}",
            from.unwrap_or_else(|| "where it was".into()),
            problems(&errors["validation"])
        ),
        (409, "version_conflict") => format!(
            "change move failed: a newer version of {id} exists, version {}, so nothing was approved; read it with goodflows change pull {id}, then approve it",
            quoted(&errors["latest_version"])
        ),
        (403, "approver_forbidden") => format!(
            "change move failed: the project's scenarios.approver does not let this key's member approve {id} (approver_forbidden), so it was not moved to {to_state}; ask a member the policy allows to run goodflows change move {id} ready_for_agent"
        ),
        _ => return error,
    };
    anyhow!(message)
}

/// `change move`: one of a person's moves, the approving one naming the
/// synced version.
pub async fn r#move(
    api: &Api,
    git: &Git,
    id: &str,
    to: &str,
    note: Option<&str>,
    version: Option<u64>,
    no_fetch: bool,
) -> Result<Value> {
    let version = match (to, version) {
        ("ready_for_agent", None) => Some(synced_version(api, git, id).await?),
        (_, version) => version,
    };
    if matches!(to, "ready_for_human" | "ready_for_agent") {
        specs_first(api, git, no_fetch).await?;
    }
    let mut body = json!({"to": to});
    if let Some(version) = version {
        body["version"] = json!(version);
    }
    if let Some(note) = note {
        body["note"] = json!(note);
    }
    let answer = retried(api, &["changes", id, "state"], &body)
        .await
        .map_err(|error| refused_move(error, id, to))?;
    let moved = data(answer, api.command())?;
    Ok(json!({
        "type": "change_move",
        "id": id,
        "state": moved["state"],
        "title": moved["title"],
        "approved_version": moved["approved_version"],
    }))
}

/// `change set`: the fields given, in one `PATCH`.
pub async fn set(api: &Api, id: &str, command: &ChangeCommand) -> Result<Value> {
    let ChangeCommand::Set {
        title,
        assignee,
        priority,
        tags,
        before,
        after,
        ..
    } = command
    else {
        unreachable!("set takes change set's arguments")
    };
    let mut body = Map::new();
    if let Some(title) = title {
        body.insert("title".into(), json!(title));
    }
    if let Some(assignee) = assignee {
        let value = if assignee == "none" {
            Value::Null
        } else {
            json!(assignee)
        };
        body.insert("assignee".into(), value);
    }
    if let Some(priority) = priority {
        body.insert("priority".into(), json!(priority));
    }
    if let Some(tags) = tags {
        let names: Vec<&str> = tags
            .split(',')
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .collect();
        body.insert("tags".into(), json!(names));
    }
    if let Some(neighbor) = before {
        body.insert("rank".into(), json!({"before": neighbor}));
    }
    if let Some(neighbor) = after {
        body.insert("rank".into(), json!({"after": neighbor}));
    }
    let neighbor = before.as_deref().or(after.as_deref()).unwrap_or_default();
    let answer = api
        .send(Method::PATCH, &["changes", id], &[], Body::Json(Value::Object(body)))
        .await
        .map_err(|error| {
            let Some(http) = HttpError::of(&error, 422) else {
                return error;
            };
            let errors = &http.body["errors"];
            match errors["error"].as_str() {
                Some("unknown_assignee") => anyhow!(
                    "change set failed: {} is not the email of a member of the project's account (unknown_assignee), so nothing changed; give a member's email, or --assignee none",
                    visible(assignee.as_deref().unwrap_or_default())
                ),
                Some("unknown_tag") => {
                    let names: Vec<String> = errors["names"].as_array().into_iter().flatten().map(quoted).collect();
                    anyhow!(
                        "change set failed: the project has no tag {} (unknown_tag), so nothing changed; create it with goodflows change tags create <name>, or fix the name",
                        names.join(", ")
                    )
                }
                Some("unknown_neighbor") => anyhow!(
                    "change set failed: {} is not another change of the project (unknown_neighbor), so nothing changed; goodflows change list --sort rank lists them in board order",
                    visible(neighbor)
                ),
                _ => error,
            }
        })?;
    Ok(json!({"type": "change_set", "id": id, "change": data(answer.1, api.command())?}))
}

/// A tag create or rename refused because another tag has the name.
fn tag_exists(error: anyhow::Error, command: &str) -> anyhow::Error {
    match HttpError::of(&error, 409).map(|e| &e.body["errors"]) {
        Some(errors) if errors["error"] == "tag_exists" => anyhow!(
            "{command} failed: the project already has tag {} ({}), matched ignoring case (tag_exists), so nothing changed; use that tag, or pick another name",
            quoted(&errors["name"]),
            quoted(&errors["color"])
        ),
        _ => error,
    }
}

/// A tag route answered `404` for a tag name.
fn no_tag(error: anyhow::Error, command: &str, name: &str) -> anyhow::Error {
    match HttpError::of(&error, 404) {
        Some(_) => anyhow!(
            "{command} failed: the project has no tag {}, so nothing changed; goodflows change tags list lists them",
            visible(name)
        ),
        None => error,
    }
}

/// `change tags list|create|edit|delete`.
pub async fn tags(api: &Api, command: &TagsCommand) -> Result<Value> {
    match command {
        TagsCommand::List => {
            let tags = data(api.get(&["tags"], &[]).await?, api.command())?;
            Ok(json!({"type": "change_tags", "tags": tags}))
        }
        TagsCommand::Create { name, color } => {
            let mut body = json!({"name": name});
            if let Some(color) = color {
                body["color"] = json!(color);
            }
            let answer = api
                .post(&["tags"], Body::Json(body))
                .await
                .map_err(|e| tag_exists(e, "change tags create"))?;
            Ok(json!({"type": "change_tag", "tag": data(answer, api.command())?}))
        }
        TagsCommand::Edit {
            name,
            new_name,
            color,
        } => {
            let mut body = Map::new();
            if let Some(new) = new_name {
                body.insert("name".into(), json!(new));
            }
            if let Some(color) = color {
                body.insert("color".into(), json!(color));
            }
            let command = "change tags edit";
            let answer = api
                .send(
                    Method::PATCH,
                    &["tags", name],
                    &[],
                    Body::Json(Value::Object(body)),
                )
                .await
                .map_err(|e| tag_exists(no_tag(e, command, name), command))?;
            Ok(json!({"type": "change_tag", "tag": data(answer.1, api.command())?}))
        }
        TagsCommand::Delete { name, .. } => {
            api.send(Method::DELETE, &["tags", name], &[], Body::None)
                .await
                .map_err(|e| no_tag(e, "change tags delete", name))?;
            Ok(json!({"type": "change_tag_delete", "name": name}))
        }
    }
}

/// `change moves`: every recorded move, newest first, as the server lists them.
pub async fn moves(api: &Api, id: &str) -> Result<Value> {
    let moves = every_page(api, &["changes", id, "transitions"], Vec::new()).await?;
    Ok(json!({"type": "change_moves", "id": id, "moves": moves}))
}

/// The tip of the project's default branch as `refs/remotes/origin/<branch>`
/// has it, after fetching it unless `no_fetch`.
async fn default_tip(api: &Api, git: &Git, no_fetch: bool) -> Result<String> {
    let command = api.command();
    let project = data(api.get(&[], &[]).await?, command)?;
    let Some(branch) = project["default_branch"].as_str() else {
        bail!("{command} failed: the GoodFlows server names no default_branch for the project, so nothing was sent; set the project's default branch on the server");
    };
    let shown = visible(branch);
    let reference = format!("refs/remotes/origin/{branch}");
    if git
        .try_output(&["check-ref-format", &reference])
        .await
        .is_none()
    {
        bail!("{command} failed: the project's default_branch on the GoodFlows server, {shown}, is not a branch name git accepts, so nothing was sent; correct it on the server");
    }
    if git
        .try_output(&["remote", "get-url", "origin"])
        .await
        .is_none()
    {
        bail!("{command} failed: this checkout has no origin remote, so the default branch {shown} cannot be read and nothing was sent; add the remote the project pushes to as origin");
    }
    if !no_fetch {
        if let Err(stderr) = git.fetch_origin(branch).await? {
            if stderr.contains("couldn't find remote ref") {
                bail!("{command} failed: origin has no branch {shown}, the project's default_branch on the GoodFlows server, so nothing was sent; correct the default branch on the server, or push {shown} to origin");
            }
            bail!(
                "{command} failed: git fetch origin {shown} failed: {}; nothing was sent. Fix the remote, or pass --no-fetch to use {reference} as this checkout has it",
                visible(&stderr)
            );
        }
    }
    let spec = format!("{reference}^{{commit}}");
    match git
        .try_output(&["rev-parse", "--verify", "-q", "--end-of-options", &spec])
        .await
    {
        Some(sha) => Ok(sha.trim().to_owned()),
        None => bail!("{command} failed: this checkout has no {reference} for {shown}, the project's default_branch on the GoodFlows server, so nothing was sent; fetch it from origin, or correct the default branch on the server if origin has no such branch"),
    }
}

/// The snapshot of `commit`: every `goodflows/specs/<capability>/spec.md`
/// by path, and the id of every change archived there.
async fn snapshot(api: &Api, git: &Git, commit: &str) -> Result<Value> {
    let command = api.command();
    let tree = git
        .output(&["ls-tree", "-r", "-z", "--full-tree", commit, "--", SPECS])
        .await?;
    let mut files = BTreeMap::new();
    for line in tree.split('\0').filter(|l| !l.is_empty()) {
        let Some((meta, path)) = line.split_once('\t') else {
            continue;
        };
        let mut parts = meta.split(' ');
        let (kind, sha) = (parts.nth(1), parts.next());
        let spec = path
            .strip_prefix("goodflows/specs/")
            .and_then(|rest| rest.strip_suffix("/spec.md"))
            .is_some_and(capability_name);
        let (Some("blob"), Some(sha), true) = (kind, sha, spec) else {
            continue;
        };
        let bytes = git.bytes(&["cat-file", "blob", sha]).await?;
        let text = String::from_utf8(bytes).ok().filter(|t| !t.contains('\0'));
        let Some(text) = text else {
            bail!(
                "{command} failed: {} at {} is not UTF-8 text or holds U+0000, which the server cannot store, so nothing was sent; fix the file on the default branch, or pass --no-fetch to use the server's current snapshot",
                visible(path),
                &commit[..commit.len().min(12)]
            );
        };
        files.insert(path.to_owned(), text);
    }
    let listing = git
        .output(&[
            "ls-tree",
            "-z",
            "--full-tree",
            commit,
            "--",
            &format!("{ARCHIVE}/"),
        ])
        .await?;
    let mut archived = BTreeSet::new();
    for line in listing.split('\0').filter(|l| !l.is_empty()) {
        let Some((meta, path)) = line.split_once('\t') else {
            continue;
        };
        let Some(name) = path.strip_prefix(&format!("{ARCHIVE}/")) else {
            continue;
        };
        let name = match meta.split(' ').nth(1) {
            Some("tree") => Some(name),
            Some("blob") => name.strip_suffix(".md"),
            _ => None,
        };
        if let Some(id) = name
            .and_then(archived_id)
            .filter(|id| super::change_id(id).is_ok())
        {
            archived.insert(id);
        }
    }
    Ok(json!({"commit": commit, "files": files, "archived": archived}))
}

/// `PUT .../specs` with the default branch's specs at `commit`.
async fn upload(api: &Api, git: &Git, commit: &str) -> Result<Value> {
    let body = snapshot(api, git, commit).await?;
    let (_, answer) = api
        .send(Method::PUT, &["specs"], &[], Body::Json(body))
        .await?;
    data(answer, api.command())
}

/// `change specs push`.
pub async fn specs_push(api: &Api, git: &Git, no_fetch: bool) -> Result<Value> {
    let commit = default_tip(api, git, no_fetch).await?;
    let stored = upload(api, git, &commit).await?;
    Ok(json!({
        "type": "change_specs_push",
        "commit": commit,
        "files": stored["file_count"],
        "unchanged": stored["unchanged"],
    }))
}

/// Uploads the default branch's specs before a command the server checks
/// against them, unless `no_fetch` or the server's current snapshot
/// already has that commit. Keeps no record of uploads.
pub async fn specs_first(api: &Api, git: &Git, no_fetch: bool) -> Result<()> {
    if no_fetch {
        return Ok(());
    }
    let result = async {
        let commit = default_tip(api, git, false).await?;
        match api.get(&["specs"], &[]).await {
            Ok(current) if current["data"]["commit"] == commit.as_str() => return Ok(()),
            Ok(_) => {}
            Err(error) if HttpError::of(&error, 404).is_some() => {}
            Err(error) => return Err(error),
        }
        upload(api, git, &commit).await.map(|_| ())
    };
    result.await.map_err(|error| {
        anyhow!(
            "{error:#}\nThe specs snapshot was not uploaded, so {} sent nothing else; fix that, or pass --no-fetch to use the server's current snapshot",
            api.command()
        )
    })
}

/// How many validations `change validate` sends at once.
const VALIDATIONS_AT_ONCE: usize = 4;

/// The file a refusal's key names, and the rest of the key: `files.` or
/// `artifacts.` then the longest path of `sent` the key equals or
/// continues with `.` or `[`, as `files.qa-scenarios.md.change` does.
fn refused_file<'a>(key: &'a str, sent: &Value) -> Option<(&'a str, &'a str)> {
    let files = sent["files"].as_object().into_iter().flatten();
    let artifacts = sent["artifacts"].as_array().into_iter().flatten();
    let paths = files
        .map(|(path, _)| ("files.", path.as_str()))
        .chain(artifacts.filter_map(|a| Some(("artifacts.", a["path"].as_str()?))));
    paths
        .filter_map(|(prefix, path)| {
            let rest = key.strip_prefix(prefix)?.strip_prefix(path)?;
            let named = &key[prefix.len()..key.len() - rest.len()];
            match rest.chars().next() {
                None => Some((named, "")),
                Some('.') => Some((named, &rest[1..])),
                Some('[') => Some((named, rest)),
                Some(_) => None,
            }
        })
        .max_by_key(|(path, _)| path.len())
}

/// A route refusal's `{"errors": {key: message or [messages]}}` as
/// problems: a key naming one of the `sent` files gives that file as the
/// path, with the rest of the key in the message; any other key is about
/// no single file.
fn refused_files(http: &HttpError, sent: &Value) -> Vec<Value> {
    let lead = format!(
        "the server refused the change's files (HTTP {})",
        http.status
    );
    let mut problems = Vec::new();
    let errors = http.body["errors"].as_object().into_iter().flatten();
    for (key, messages) in errors {
        let messages: Vec<String> = match messages {
            Value::Array(items) => items
                .iter()
                .map(|m| m.as_str().map_or_else(|| m.to_string(), str::to_owned))
                .collect(),
            Value::String(message) => vec![message.clone()],
            other => vec![other.to_string()],
        };
        let named = refused_file(key, sent);
        for message in messages {
            problems.push(match named {
                Some((path, "")) => json!({"path": path, "message": format!("{lead}: {message}")}),
                Some((path, rest)) => {
                    json!({"path": path, "message": format!("{lead}: {rest}: {message}")})
                }
                None if key == "detail" => {
                    json!({"path": null, "message": format!("{lead}: {message}")})
                }
                None => json!({"path": null, "message": format!("{lead}: {key}: {message}")}),
            });
        }
    }
    if problems.is_empty() {
        problems.push(json!({"path": null, "message": format!("{lead}: {}", quoted(&http.body))}));
    }
    problems
}

/// One change's result as the server gives it, after push's own checks:
/// its `change_validation` entry, and whether the server validated it.
/// Fails only for an answer that stops the whole command, such as a `401`.
async fn validate_one(api: &Api, top: &std::path::Path, id: &str) -> Result<(Value, bool)> {
    let only = |message: String| {
        changes::validation(
            id,
            vec![json!({"path": null, "message": message})],
            Vec::new(),
        )
    };
    if top.join(CHANGES).join(id).symlink_metadata().is_err() {
        return Ok((
            only(format!(
                "{CHANGES}/{id}/ does not exist, so nothing was sent for it; check the id"
            )),
            true,
        ));
    }
    let dir = match locate(top, id) {
        Ok(dir) => dir,
        Err(error) => return Ok((only(format!("{error:#}")), true)),
    };
    let read = match read_change(top, &dir, id) {
        Ok(read) => read,
        Err(error) => {
            let mut problems = changes::structure(top, id);
            let message = format!("{error:#}");
            if problems.is_empty() || !message.starts_with(&format!("change {id} has errors")) {
                problems.insert(0, message);
            }
            let errors = changes::located(id, &problems);
            return Ok((changes::validation(id, errors, Vec::new()), true));
        }
    };
    let sent = read.listing();
    let answer = match retried(api, &["changes", "validate"], &sent).await {
        Ok(answer) => answer,
        Err(error) => {
            return match error.downcast_ref::<HttpError>() {
                Some(http) if matches!(http.status, 400 | 413 | 415 | 422) => Ok((
                    changes::validation(id, refused_files(http, &sent), Vec::new()),
                    true,
                )),
                Some(http) if http.status != 503 => Err(error),
                _ if api.cancel().borrow().is_some() => Err(error),
                _ => Ok((
                    only(format!(
                        "the server could not validate {id}, so it was not validated: {}. Try again, or pass --local to check it offline",
                        visible(&format!("{error:#}"))
                    )),
                    false,
                )),
            };
        }
    };
    let result = data(answer, api.command())?;
    let list = |key: &str| result[key].as_array().cloned().unwrap_or_default();
    let (errors, warnings) = (list("errors"), list("warnings"));
    let total = |key: &str, listed: usize| result[key].as_u64().unwrap_or(0).max(listed as u64);
    Ok((
        json!({
            "file": format!("{CHANGES}/{id}"),
            "kind": "change",
            "ok": errors.is_empty() && result["valid"] != false,
            "errors_total": total("errors_total", errors.len()),
            "warnings_total": total("warnings_total", warnings.len()),
            "errors": errors,
            "warnings": warnings,
        }),
        true,
    ))
}

/// `change validate` without `--local`: the specs first, then each
/// change through the server, at most [`VALIDATIONS_AT_ONCE`] at once,
/// reported in the order of `ids` (every change, sorted, when empty).
pub async fn validate(api: &Api, git: &Git, ids: &[String], no_fetch: bool) -> Result<(Value, u8)> {
    use futures_util::stream::{self, StreamExt};
    let top = git.toplevel().await?;
    let ids = match ids {
        [] => changes::discover(&top)?,
        ids => ids.to_vec(),
    };
    specs_first(api, git, no_fetch).await.map_err(|error| {
        anyhow!("{error:#}\nSo the server could not validate the changes; pass --local to check them offline without the server")
    })?;
    let results: Vec<Result<(Value, bool)>> = stream::iter(ids.iter())
        .map(|id| validate_one(api, &top, id))
        .buffered(VALIDATIONS_AT_ONCE)
        .collect()
        .await;
    let mut files = Vec::new();
    for result in results {
        files.push(result?.0);
    }
    let ok = files.iter().all(|file| file["ok"] == true);
    let event = json!({"type": "change_validation", "ok": ok, "files": files});
    Ok((event, if ok { 0 } else { 1 }))
}

/// Validates the change's files through the server, as `change archive`
/// without `--local` needs: push's local checks first, then the validate
/// route. Refuses on any error, naming each with its file.
pub async fn validated(api: &Api, git: &Git, id: &str) -> Result<()> {
    let top = git.toplevel().await?;
    let (validation, checked) = validate_one(api, &top, id).await?;
    if !checked {
        bail!(
            "{} failed: {}\nNothing was archived; try again, or pass --local to archive with the offline checks",
            api.command(),
            problems(&validation).trim_start()
        );
    }
    if validation["ok"] != true {
        bail!(
            "{} failed: {id} has errors against the project's specs snapshot, so nothing was archived; fix them and archive again:\n{}",
            api.command(),
            problems(&validation)
        );
    }
    Ok(())
}
