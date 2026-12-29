//! Stored changes: `goodflows change push`, `pull`, `status`, `new`,
//! `list`, `show`, `versions` and `delete`, which sync a local working
//! copy of `goodflows/changes/<id>/` with the GoodFlows server, and the
//! server check of `change archive`.
//!
//! The server holds the authoritative copy and every version. The sync
//! record (`.goodflows/changes/<id>.json`, see [`super::sync`]) names the
//! version the local copy came from; push sends it as `base_version`, and
//! a newer version someone else pushed is merged into the local files
//! three ways, never pushed over. Push sends the directory's text files as
//! they are on disk with the commit, branch and dirty flag they came from,
//! and declares the files under `artifacts/`, uploading the bytes the
//! server does not have yet. Pull and a merge write their whole result or
//! nothing, check every downloaded artifact against the version's listing,
//! and never write outside the change directory or through a symlink.
//! Presigned links are bearer credentials, so no message or event ever
//! holds one.

use super::api::{data, explain_conflict, presigned, quoted, Api, Body, HttpError};
use super::changes::{archived_id, capability_name, structure, ChangeCommand, CHANGES};
use super::git::Git;
use super::sync::{self, Record};
use super::{board, markdown, merge, verify_run, COMMIT_RETRIES};
use crate::config::Reporting;
use crate::output::{visible, Output};
use anyhow::{anyhow, bail, Context, Result};
use reqwest::Method;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tokio::sync::watch;

const ARCHIVE: &str = "goodflows/changes/archive";
/// The folder of a change that holds its artifacts, with its slash.
const ARTIFACTS: &str = "artifacts/";
/// The longest artifact path, `artifacts/` included.
const MAX_ARTIFACT_PATH: usize = 512;
/// Each artifact upload or download, as for verify run uploads.
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(600);
const TRANSFER_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// How many of the newest versions push and pull compare a local copy
/// with when there is no sync record to name its version.
const MATCHED_VERSIONS: usize = 20;

pub async fn command(
    reporting: Option<&Reporting>,
    command: &ChangeCommand,
    output: &Output,
    cancel: watch::Receiver<Option<i32>>,
) -> Result<u8> {
    let name = match command {
        ChangeCommand::Push { .. } => "change push",
        ChangeCommand::List { .. } => "change list",
        ChangeCommand::Show { .. } => "change show",
        ChangeCommand::Pull { .. } => "change pull",
        ChangeCommand::Versions { .. } => "change versions",
        ChangeCommand::Delete { .. } => "change delete",
        ChangeCommand::Status { .. } => "change status",
        ChangeCommand::New { .. } => "change new",
        ChangeCommand::Archive { .. } => "change archive",
        ChangeCommand::Move { .. } => "change move",
        ChangeCommand::Set { .. } => "change set",
        ChangeCommand::Tags { .. } => "change tags",
        ChangeCommand::Moves { .. } => "change moves",
        ChangeCommand::Specs { .. } => "change specs push",
        ChangeCommand::Validate { .. } => "change validate",
        _ => unreachable!("offline change commands run in changes::change"),
    };
    board::usage(command)?;
    if let ChangeCommand::Show {
        file: Some(path), ..
    } = command
    {
        if path.starts_with(ARTIFACTS) {
            if output.json {
                return Err(crate::config::ConfigError::new(
                    "usage",
                    format!("change show --file {} writes the artifact's bytes to stdout, which --json cannot carry; run it without --json and redirect stdout to a file", visible(path)),
                )
                .into());
            }
            use std::io::IsTerminal;
            if std::io::stdout().is_terminal() {
                bail!(
                    "change show --file {} writes the artifact's bytes to stdout, which is a terminal, so nothing was downloaded; redirect stdout to a file, such as > out.png",
                    visible(path)
                );
            }
        }
    }
    let api = Api::new(reporting, name, cancel).map_err(|error| match command {
        ChangeCommand::Validate { .. } => {
            anyhow!("{error:#}; or pass --local to check the changes offline without the server")
        }
        _ => error,
    })?;
    let git = Git::new(api.token_env());
    let (event, code) = match command {
        ChangeCommand::Push { id } => push(&api, &git, id).await?,
        ChangeCommand::List {
            state,
            assignee,
            tag,
            priority,
            sort,
        } => {
            let filters = [
                ("state", state),
                ("assignee", assignee),
                ("tag", tag),
                ("priority", priority),
            ];
            (Some(list(&api, &filters, sort).await?), 0)
        }
        ChangeCommand::Show { id, version, file } => {
            (show(&api, id, *version, file.as_deref()).await?, 0)
        }
        ChangeCommand::Pull { id, version, force } => {
            pull(&api, &git, id, *version, *force).await?
        }
        ChangeCommand::Versions { id } => (Some(versions(&api, id).await?), 0),
        ChangeCommand::Delete { id, .. } => (Some(delete(&api, &git, id).await?), 0),
        ChangeCommand::Status { id } => {
            let mut event = status(&api, &git, id.as_deref()).await?;
            if output.json {
                for entry in event["changes"].as_array_mut().into_iter().flatten() {
                    for name in STATUS_FIELDS {
                        entry[name] = entry.get(name).cloned().unwrap_or(Value::Null);
                    }
                }
            }
            (Some(event), 0)
        }
        ChangeCommand::New { id, title } => (Some(new(&api, &git, id, title).await?), 0),
        ChangeCommand::Archive { id, no_fetch, .. } => {
            (Some(archive(&api, &git, id, *no_fetch).await?), 0)
        }
        ChangeCommand::Move {
            id,
            state,
            note,
            version,
            no_fetch,
        } => {
            let event = board::r#move(&api, &git, id, state, note.as_deref(), *version, *no_fetch);
            (Some(event.await?), 0)
        }
        ChangeCommand::Set { id, .. } => (Some(board::set(&api, id, command).await?), 0),
        ChangeCommand::Tags { command } => (Some(board::tags(&api, command).await?), 0),
        ChangeCommand::Moves { id } => (Some(board::moves(&api, id).await?), 0),
        ChangeCommand::Specs {
            command: super::changes::SpecsCommand::Push { no_fetch },
        } => (Some(board::specs_push(&api, &git, *no_fetch).await?), 0),
        ChangeCommand::Validate { ids, no_fetch, .. } => {
            let (event, code) = board::validate(&api, &git, ids, *no_fetch).await?;
            (Some(event), code)
        }
        _ => unreachable!(),
    };
    if let Some(event) = event {
        output.emit(event).await?;
    }
    Ok(code)
}

/// Whether `path`, relative to a change directory, is a text file a change
/// may hold: `change.md`, `qa-scenarios.md`, `verification.md` or
/// `specs/<capability>/spec.md` under `change validate`'s capability rule.
/// The same rule for push and pull.
fn change_file(path: &str) -> bool {
    match path {
        "change.md" | "qa-scenarios.md" | "verification.md" => true,
        _ => path
            .strip_prefix("specs/")
            .and_then(|rest| rest.strip_suffix("/spec.md"))
            .is_some_and(capability_name),
    }
}

/// Whether `path` is an artifact path push and pull accept: under
/// `artifacts/`, at most 512 bytes, each segment matching
/// `[A-Za-z0-9][A-Za-z0-9._-]*`. The same rule as the server's.
pub(super) fn artifact_path(path: &str) -> bool {
    path.len() <= MAX_ARTIFACT_PATH
        && path.strip_prefix(ARTIFACTS).is_some_and(|rest| {
            rest.split('/').all(|segment| {
                segment.starts_with(|c: char| c.is_ascii_alphanumeric())
                    && segment
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
            })
        })
}

/// The artifact paths that clash on a case-insensitive file system: two
/// whole paths, or two of their leading folders, equal ignoring ASCII case
/// but not equal. Sorted.
pub(super) fn case_clashes<'a>(paths: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    // Each folder or whole path, by its lowercase form, with the paths under it.
    let mut spellings: BTreeMap<String, BTreeMap<&str, Vec<&str>>> = BTreeMap::new();
    for path in paths {
        let ends = path
            .match_indices('/')
            .map(|(i, _)| i)
            .filter(|i| *i >= ARTIFACTS.len())
            .chain([path.len()]);
        for end in ends {
            let prefix = &path[..end];
            spellings
                .entry(prefix.to_ascii_lowercase())
                .or_default()
                .entry(prefix)
                .or_default()
                .push(path);
        }
    }
    let clashing: BTreeSet<&str> = spellings
        .values()
        .filter(|forms| forms.len() > 1)
        .flat_map(|forms| forms.values().flatten().copied())
        .collect();
    clashing.into_iter().map(str::to_owned).collect()
}

const CHANGE_FILES: &str =
    "a change holds only change.md, specs/<capability>/spec.md, qa-scenarios.md, verification.md and files under artifacts/";
const ARTIFACT_PATHS: &str = "each segment of an artifact path must match [A-Za-z0-9][A-Za-z0-9._-]*, and a path must be at most 512 bytes with artifacts/";

fn listed<'a>(items: impl IntoIterator<Item = &'a String>) -> String {
    items
        .into_iter()
        .map(|item| visible(item).into_owned())
        .collect::<Vec<_>>()
        .join(", ")
}

fn sha256_hex(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The size and SHA-256 of a file, read in pieces.
pub(super) fn hash_file(path: &Path) -> std::io::Result<(u64, String)> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    let mut size = 0;
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        size += n as u64;
    }
    Ok((size, hex(hasher)))
}

fn hex(hasher: Sha256) -> String {
    hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Fails when `relative`, under the checkout's top level, is a symlink.
pub(super) fn no_symlink(top: &Path, relative: &str) -> Result<()> {
    let is_link = top
        .join(relative)
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink());
    if is_link {
        bail!("{relative} is a symlink; stored change commands do not follow symlinks, so nothing was sent or written. Replace it with the real directory or file and run the command again");
    }
    Ok(())
}

/// The archive entries of `id`: directories `goodflows/changes/archive/<date>-<id>`
/// and summaries `goodflows/changes/archive/<date>-<id>.md`.
pub(super) fn archived_entries(top: &Path, id: &str) -> Result<Vec<String>> {
    for relative in ["goodflows", CHANGES, ARCHIVE] {
        no_symlink(top, relative)?;
    }
    let mut found = Vec::new();
    for entry in std::fs::read_dir(top.join(ARCHIVE)).into_iter().flatten() {
        let entry = entry.context("could not read goodflows/changes/archive")?;
        let name = entry.file_name().to_string_lossy().into_owned();
        let relative = format!("{ARCHIVE}/{name}");
        let dir = entry.file_type().is_ok_and(|t| t.is_dir());
        let named = match dir {
            true => archived_id(&name),
            false => name.strip_suffix(".md").and_then(archived_id),
        };
        if named.as_deref() != Some(id) {
            continue;
        }
        no_symlink(top, &relative)?;
        found.push(relative);
    }
    found.sort();
    Ok(found)
}

/// The refusal of a command that would bring back or archive again the
/// change archived in `entries`.
pub(super) fn already_archived(id: &str, entries: &[String]) -> anyhow::Error {
    anyhow!(
        "change {id} is already archived in this checkout as {}, so nothing was sent or changed; read it there or with goodflows change show {id} --version <N>, and pick a new id for new work",
        listed(entries)
    )
}

/// The directory push reads for `id`, relative to the top level.
pub(super) fn locate(top: &Path, id: &str) -> Result<String> {
    for relative in ["goodflows", CHANGES] {
        no_symlink(top, relative)?;
    }
    let active = format!("{CHANGES}/{id}");
    no_symlink(top, &active)?;
    match top.join(&active).symlink_metadata() {
        Err(_) => bail!("{active}/ does not exist, so nothing was sent; push reads only goodflows/changes/<id>/, never goodflows/changes/archive/. Check the id, or run goodflows change pull {id} to fetch a stored change"),
        Ok(meta) if !meta.is_dir() => bail!("{active} is not a directory, so nothing was sent; move the file away and put change {id} in a directory there"),
        Ok(_) => Ok(active),
    }
}

/// A file of a change directory as read from disk.
#[derive(Debug, PartialEq)]
pub(super) enum Local {
    /// A file outside `artifacts/`, with its bytes.
    Text(Vec<u8>),
    /// A file under `artifacts/`, hashed without keeping its bytes.
    Artifact { size: u64, sha256: String },
}

impl Local {
    fn sha256(&self) -> String {
        match self {
            Local::Text(bytes) => markdown::sha256_hex(bytes),
            Local::Artifact { sha256, .. } => sha256.clone(),
        }
    }
}

/// The SHA-256 of every file of a local copy, by path.
pub(super) fn hashes(tree: &BTreeMap<String, Local>) -> BTreeMap<String, String> {
    tree.iter()
        .map(|(path, local)| (path.clone(), local.sha256()))
        .collect()
}

/// Every file under `dir`, by path relative to it. Fails naming every
/// symlink.
pub(super) fn read_tree(dir: &Path, shown: &str) -> Result<BTreeMap<String, Local>> {
    fn walk(
        dir: &Path,
        prefix: &str,
        files: &mut BTreeMap<String, Local>,
        links: &mut Vec<String>,
    ) -> Result<()> {
        let entries =
            std::fs::read_dir(dir).with_context(|| format!("could not read {}", dir.display()))?;
        for entry in entries {
            let entry = entry.with_context(|| format!("could not read {}", dir.display()))?;
            let name = format!("{prefix}{}", entry.file_name().to_string_lossy());
            let kind = entry
                .file_type()
                .with_context(|| format!("could not read {}", entry.path().display()))?;
            let unreadable = || format!("could not read {}", entry.path().display());
            if kind.is_symlink() {
                links.push(name);
            } else if kind.is_dir() {
                walk(&entry.path(), &format!("{name}/"), files, links)?;
            } else if name.starts_with(ARTIFACTS) {
                let (size, sha256) = hash_file(&entry.path()).with_context(unreadable)?;
                files.insert(name, Local::Artifact { size, sha256 });
            } else {
                let bytes = std::fs::read(entry.path()).with_context(unreadable)?;
                files.insert(name, Local::Text(bytes));
            }
        }
        Ok(())
    }
    let (mut files, mut links) = (BTreeMap::new(), Vec::new());
    walk(dir, "", &mut files, &mut links)?;
    if !links.is_empty() {
        links.sort();
        bail!(
            "{shown} holds symlinks: {}; stored change commands do not follow symlinks, so nothing was sent or written. Replace each with the file itself and run the command again",
            listed(&links)
        );
    }
    Ok(files)
}

/// An artifact push declares.
pub(super) struct Declared {
    path: String,
    size: u64,
    sha256: String,
    content_type: &'static str,
}

/// What push sends of a change directory.
pub(super) struct ChangeDir {
    /// The text files, by path.
    files: BTreeMap<String, String>,
    /// The artifacts, by path.
    artifacts: Vec<Declared>,
}

impl ChangeDir {
    /// The files and, when there are any, the artifact listings, as push
    /// declares them and the validate route takes them.
    pub(super) fn listing(&self) -> Value {
        let mut body = json!({"files": self.files});
        if !self.artifacts.is_empty() {
            let artifacts: Vec<Value> = self
                .artifacts
                .iter()
                .map(|a| json!({"path": a.path, "size": a.size, "content_type": a.content_type, "sha256": a.sha256}))
                .collect();
            body["artifacts"] = json!(artifacts);
        }
        body
    }

    /// Every path of the directory, sorted.
    fn paths(&self) -> Vec<String> {
        let all = self
            .files
            .keys()
            .cloned()
            .chain(self.artifacts.iter().map(|a| a.path.clone()));
        all.collect::<BTreeSet<_>>().into_iter().collect()
    }

    /// The SHA-256 of every file, by path, as a sync record holds them.
    fn hashes(&self) -> BTreeMap<String, String> {
        self.local()
            .iter()
            .map(|(path, local)| (path.clone(), local.sha256()))
            .collect()
    }

    /// The files as read from disk.
    fn local(&self) -> BTreeMap<String, Local> {
        let texts = self
            .files
            .iter()
            .map(|(path, text)| (path.clone(), Local::Text(text.clone().into_bytes())));
        let artifacts = self.artifacts.iter().map(|a| {
            let local = Local::Artifact {
                size: a.size,
                sha256: a.sha256.clone(),
            };
            (a.path.clone(), local)
        });
        texts.chain(artifacts).collect()
    }

    /// The local artifacts whose bytes have this SHA-256.
    fn holding(&self, sha256: &str) -> Vec<&Declared> {
        self.artifacts
            .iter()
            .filter(|a| a.sha256 == sha256)
            .collect()
    }
}

/// The change files of `dir`, refusing any other file and any artifact
/// path push refuses.
pub(super) fn read_change(top: &Path, dir: &str, id: &str) -> Result<ChangeDir> {
    let tree = read_tree(&top.join(dir), dir)?;
    let others: Vec<&String> = tree
        .keys()
        .filter(|path| !change_file(path) && !path.starts_with(ARTIFACTS))
        .collect();
    if !others.is_empty() {
        bail!(
            "{dir} holds files a change cannot have: {}; {CHANGE_FILES}, so move them out and push again",
            listed(others)
        );
    }
    let artifact_paths: Vec<&String> = tree.keys().filter(|p| p.starts_with(ARTIFACTS)).collect();
    let bad: Vec<&String> = artifact_paths
        .iter()
        .copied()
        .filter(|p| !artifact_path(p))
        .collect();
    if !bad.is_empty() {
        bail!(
            "{dir} has artifact paths push refuses: {}; {ARTIFACT_PATHS}. Nothing was sent; rename or remove them and push again",
            listed(bad)
        );
    }
    let clashes = case_clashes(artifact_paths.iter().map(|p| p.as_str()));
    if !clashes.is_empty() {
        bail!(
            "{dir} has artifact paths, or folders in them, that are equal ignoring ASCII case: {}; a macOS or Windows checkout cannot hold both, so nothing was sent. Rename them apart and push again",
            listed(&clashes)
        );
    }
    let marked: Vec<&String> = tree
        .iter()
        .filter(|(_, local)| {
            matches!(local, Local::Text(bytes) if merge::has_markers(&String::from_utf8_lossy(bytes)))
        })
        .map(|(path, _)| path)
        .collect();
    if !marked.is_empty() {
        bail!(
            "{dir} has files with conflict markers: {}; a line starting <<<<<<< or >>>>>>> and a space, or a line that is exactly =======, is left from a merge, so nothing was sent. Resolve each conflict, delete the marker lines and push again",
            listed(marked)
        );
    }
    {
        let errors = structure(top, id);
        if !errors.is_empty() {
            bail!(
                "change {id} has errors, so nothing was sent; fix them and try again:\n  {}",
                errors.join("\n  ")
            );
        }
    }
    let mut files = BTreeMap::new();
    let mut artifacts = Vec::new();
    // One content type per SHA-256: the first path's, in path order.
    let mut types: BTreeMap<String, &'static str> = BTreeMap::new();
    for (path, local) in tree {
        match local {
            Local::Text(bytes) => {
                let text = String::from_utf8(bytes).map_err(|_| {
                    anyhow!(
                        "{dir}/{} is not UTF-8 text, so it cannot be stored; nothing was sent. Save it as UTF-8 and push again",
                        visible(&path)
                    )
                })?;
                files.insert(path, text);
            }
            Local::Artifact { size, sha256 } => {
                let content_type = *types
                    .entry(sha256.clone())
                    .or_insert_with(|| verify_run::content_type(Path::new(&path)));
                artifacts.push(Declared {
                    path,
                    size,
                    sha256,
                    content_type,
                });
            }
        }
    }
    Ok(ChangeDir { files, artifacts })
}

/// HEAD's commit (null before the first commit), the current branch (null
/// when detached), and whether the files at `paths` differ from what HEAD
/// tracks under `dir` in any way.
async fn source(git: &Git, top: &Path, dir: &str, paths: &[String]) -> Result<Value> {
    let commit = head_commit(git).await;
    let branch = git.branch().await;
    if branch.as_deref().is_some_and(|b| !super::valid_text(b)) {
        bail!("the branch name must be 1-256 bytes without control characters; push from another branch or a detached HEAD");
    }
    let dirty = match &commit {
        None => true,
        Some(commit) => differs_from(git, top, commit, dir, paths).await?,
    };
    Ok(json!({"commit": commit, "branch": branch, "dirty": dirty}))
}

/// Whether the files at `paths` (sorted, relative to `dir`) are anything
/// but exactly the regular files `commit` tracks under `dir`, with the same
/// content.
async fn differs_from(
    git: &Git,
    top: &Path,
    commit: &str,
    dir: &str,
    paths: &[String],
) -> Result<bool> {
    let top = top.to_string_lossy();
    let tree = git
        .output(&["-C", &top, "ls-tree", "-r", "-z", commit, "--", dir])
        .await?;
    let mut tracked = BTreeMap::new();
    for line in tree.split('\0').filter(|l| !l.is_empty()) {
        let Some((meta, path)) = line.split_once('\t') else {
            return Ok(true);
        };
        let mut parts = meta.split(' ');
        let (mode, sha) = (parts.next(), parts.nth(1));
        let relative = path.strip_prefix(dir).and_then(|p| p.strip_prefix('/'));
        match (mode, sha, relative) {
            (Some("100644" | "100755"), Some(sha), Some(relative)) => {
                tracked.insert(relative.to_owned(), sha.to_owned());
            }
            _ => return Ok(true),
        }
    }
    if !tracked.keys().eq(paths.iter()) {
        return Ok(true);
    }
    if paths.is_empty() {
        return Ok(false);
    }
    let paths: Vec<String> = paths.iter().map(|p| format!("{dir}/{p}")).collect();
    let mut args = vec!["-C", &top, "hash-object", "--no-filters", "--"];
    args.extend(paths.iter().map(String::as_str));
    let hashes = git.output(&args).await?;
    Ok(!hashes.lines().eq(tracked.values().map(String::as_str)))
}

/// A 404 from the `/changes` collection, explained when the project's
/// change requests answer: then the server has no stored changes routes.
async fn without_routes(api: &Api, error: anyhow::Error) -> anyhow::Error {
    if HttpError::of(&error, 404).is_none() {
        return error;
    }
    match api.get(&["change-requests"], &[("limit", "1".to_owned())]).await {
        Ok(_) => anyhow!(
            "{} failed: the GoodFlows server does not store changes yet; update the server, or keep the change in the repository for now",
            api.command()
        ),
        Err(_) => error,
    }
}

fn archived_refusal(id: &str) -> anyhow::Error {
    anyhow!("change push failed: stored change {id} is archived; pick a new id for new work")
}

/// Replaces the server's refusal of a push with what it means for this
/// change; any other failure stays as it is.
fn refusal(error: anyhow::Error, id: &str, read: &ChangeDir) -> anyhow::Error {
    let Some(http) = error.downcast_ref::<HttpError>() else {
        return error;
    };
    if let Some(refused) = storage_refusal(http, id, read, "push") {
        return refused;
    }
    let errors = &http.body["errors"];
    let declared = !read.artifacts.is_empty();
    match http.status {
        409 if errors["error"] == "change_archived"
            || errors["detail"]
                .as_str()
                .is_some_and(|d| d.contains("is archived")) =>
        {
            archived_refusal(id)
        }
        422 if declared
            && errors["body"]
                .as_array()
                .is_some_and(|b| b.iter().any(|m| m.as_str().is_some_and(|m| m.contains("has an unknown field")))) =>
        {
            cannot_store(id)
        }
        503 if declared && http.retry_after.is_some() => anyhow!(
            "change push failed: the GoodFlows server's object store is unavailable for a moment, so nothing was stored; push {id} again"
        ),
        503 if declared => cannot_store(id),
        _ => error,
    }
}

/// The refusal of a push or an archive push (`command`) for full artifact
/// storage (`507`) or an artifact whose size the server holds otherwise,
/// naming the cause and the next step; `None` for any other refusal.
fn storage_refusal(
    http: &HttpError,
    id: &str,
    read: &ChangeDir,
    command: &str,
) -> Option<anyhow::Error> {
    let errors = &http.body["errors"];
    match http.status {
        507 => Some(anyhow!(
            "change {command} failed: the project's artifact storage is full on the GoodFlows server, so nothing was stored; delete stored changes the project no longer needs, or ask an admin to raise the cap, then {command} {id} again"
        )),
        422 if errors["error"] == "artifact_size_mismatch" => {
            let digest = errors["sha256"].as_str().unwrap_or_default();
            let paths: Vec<String> = read
                .holding(digest)
                .iter()
                .map(|a| format!("{} ({} bytes)", a.path, a.size))
                .collect();
            Some(anyhow!(
                "change {command} failed: the server stores SHA-256 {} with a size of {} bytes, which differs from {}; nothing was stored. Check those files and {command} {id} again",
                quoted(&errors["sha256"]),
                quoted(&errors["size"]),
                if paths.is_empty() { "the declared size".to_owned() } else { listed(&paths) }
            ))
        }
        _ => None,
    }
}

fn cannot_store(id: &str) -> anyhow::Error {
    anyhow!(
        "change push failed: the GoodFlows server cannot store artifacts, so nothing was stored; update the server or set up its object store, or move the files out of the artifacts/ folder of change {id} to push without them"
    )
}

/// The client for presigned uploads and downloads: no redirects, no key.
fn transfer_client() -> Result<reqwest::Client> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(TRANSFER_CONNECT_TIMEOUT)
        .timeout(TRANSFER_TIMEOUT)
        .build()
        .map_err(|_| anyhow!("could not create an HTTP client"))
}

/// Explains a `404` from push's first request: the server has the change
/// (the original error stands), has the change list but not the change
/// (run `change new`), or has no stored changes routes at all.
async fn missing_change(api: &Api, id: &str, error: anyhow::Error) -> anyhow::Error {
    if HttpError::of(&error, 404).is_none() {
        return error;
    }
    match api.get(&["changes", id], &[]).await {
        Ok(_) => return error,
        Err(read) if HttpError::of(&read, 404).is_none() => return error,
        Err(_) => {}
    }
    match api.get(&["changes"], &[("limit", "1".to_owned())]).await {
        Ok(_) => anyhow!(
            "change push failed: the GoodFlows server has no change {id}, so nothing was sent; create it with goodflows change new {id} --title <title>, which keeps the local files, then push again"
        ),
        Err(list) if HttpError::of(&list, 404).is_some() => without_routes(api, error).await,
        Err(_) => error,
    }
}

/// A version's text files and artifacts, from a version read or a
/// `version_conflict` answer.
struct Contents {
    number: u64,
    files: BTreeMap<String, String>,
    artifacts: BTreeMap<String, Listed>,
}

impl Contents {
    fn new(number: u64, files: &Value, artifacts: &Value, command: &str, id: &str) -> Result<Self> {
        let shown = json!(number);
        let files = match files {
            Value::Null if number == 0 => BTreeMap::new(),
            files => version_files(files, id, &shown)?,
        };
        let artifacts = version_artifacts(artifacts, command, id, &shown)?;
        Ok(Self {
            number,
            files,
            artifacts,
        })
    }

    /// The SHA-256 of every file, by path, as a sync record holds them.
    fn hashes(&self) -> BTreeMap<String, String> {
        let texts = self
            .files
            .iter()
            .map(|(path, text)| (path.clone(), markdown::sha256_hex(text.as_bytes())));
        let artifacts = self
            .artifacts
            .iter()
            .map(|(path, a)| (path.clone(), a.sha256.clone()));
        texts.chain(artifacts).collect()
    }
}

/// Version `n` of `id` with its files.
async fn fetch(api: &Api, id: &str, n: u64) -> Result<Contents> {
    let v = version(api, id, Some(n)).await?;
    Contents::new(n, &v["files"], &v["artifacts"], api.command(), id)
}

/// The version a local copy came from, with each of its files' SHA-256.
struct Base {
    version: u64,
    hashes: BTreeMap<String, String>,
}

/// The base without a sync record on this branch: the newest of the 20
/// newest versions whose files and artifacts equal `local` exactly, or
/// version 0 when the change has no version. `numbers` are the version
/// numbers, newest first; `known` is a version already read.
async fn matched_base(
    api: &Api,
    id: &str,
    numbers: &[u64],
    local: &BTreeMap<String, Local>,
    known: Option<&Contents>,
) -> Result<Option<Base>> {
    if numbers.is_empty() {
        return Ok(Some(Base {
            version: 0,
            hashes: BTreeMap::new(),
        }));
    }
    let wanted = hashes(local);
    for &n in numbers.iter().take(MATCHED_VERSIONS) {
        let hashes = match known.filter(|k| k.number == n) {
            Some(known) => known.hashes(),
            None => fetch(api, id, n).await?.hashes(),
        };
        if hashes == wanted {
            return Ok(Some(Base { version: n, hashes }));
        }
    }
    Ok(None)
}

/// The version numbers of `id`, newest first, from the first `limit`
/// rows of its versions list or every page.
async fn version_numbers(api: &Api, id: &str, every: bool) -> Result<Vec<Value>> {
    if every {
        return every_page(api, &["changes", id, "versions"], Vec::new()).await;
    }
    let page = api
        .get(
            &["changes", id, "versions"],
            &[("limit", MATCHED_VERSIONS.to_string())],
        )
        .await?;
    Ok(page["data"].as_array().cloned().unwrap_or_default())
}

fn numbers(rows: &[Value]) -> Vec<u64> {
    let mut numbers: Vec<u64> = rows.iter().filter_map(|v| v["version"].as_u64()).collect();
    numbers.sort_by(|a, b| b.cmp(a));
    numbers
}

fn needs_force(command: &str, id: &str, version: u64, latest: u64) -> anyhow::Error {
    anyhow!(
        "{command} failed: the sync record of change {id} names version {version}, which the server does not have (its latest is version {latest}), so there is no base to merge against and nothing was written; run goodflows change pull {id} --force to take the server's latest version"
    )
}

/// The text files of `base`, for a merge with version `latest`: none for
/// version 0, or when the server has no version (D25). Fails saying to
/// run `pull --force` when the server does not have the base.
async fn base_texts(
    api: &Api,
    id: &str,
    base: &Base,
    latest: u64,
) -> Result<BTreeMap<String, String>> {
    if base.version == 0 || latest == 0 {
        return Ok(BTreeMap::new());
    }
    if base.version > latest {
        return Err(needs_force(api.command(), id, base.version, latest));
    }
    match fetch(api, id, base.version).await {
        Ok(contents) => Ok(contents.files),
        Err(error) if HttpError::of(&error, 404).is_some() => {
            Err(needs_force(api.command(), id, base.version, latest))
        }
        Err(error) => Err(error),
    }
}

/// What a merge or a pull writes at one path.
enum Planned {
    /// This text.
    Text(String),
    /// The local file as it is.
    Keep,
    /// The latest version's artifact, downloaded.
    Remote(Listed),
}

/// Merges the local copy with `latest`, both from `base`: a file only one
/// side changed takes that side; a text file both changed is merged three
/// ways (against an empty base when the base did not have it); a file
/// deleted on one side and changed on the other, and an artifact both
/// changed differently, keep the local or changed file. Returns what to
/// write at each path and the conflicted paths.
fn plan_merge(
    base: &Base,
    base_texts: &BTreeMap<String, String>,
    local: &BTreeMap<String, Local>,
    latest: &Contents,
) -> (BTreeMap<String, Planned>, Vec<String>) {
    let label = format!("version {}", latest.number);
    let latest_hashes = latest.hashes();
    let paths: BTreeSet<&String> = local.keys().chain(latest_hashes.keys()).collect();
    let mut plan = BTreeMap::new();
    let mut conflicted = Vec::new();
    for path in paths {
        let lh = local.get(path).map(Local::sha256);
        let th = latest_hashes.get(path).cloned();
        let bh = base.hashes.get(path).cloned();
        let take_latest = || -> Option<Planned> {
            if let Some(text) = latest.files.get(path) {
                return Some(Planned::Text(text.clone()));
            }
            let artifact = latest.artifacts.get(path)?;
            Some(if lh.as_deref() == Some(artifact.sha256.as_str()) {
                Planned::Keep
            } else {
                Planned::Remote(artifact.clone())
            })
        };
        let planned = if lh == th {
            lh.as_ref().map(|_| Planned::Keep)
        } else if lh == bh {
            take_latest()
        } else if th == bh {
            lh.as_ref().map(|_| Planned::Keep)
        } else {
            conflicted.push(path.clone());
            match (local.get(path), latest.files.get(path)) {
                (Some(Local::Text(bytes)), Some(theirs)) => {
                    let base = base_texts.get(path).map_or("", String::as_str);
                    let ours = String::from_utf8_lossy(bytes);
                    let merged = merge::merge(base, &ours, theirs, &label);
                    if !merged.conflicted {
                        conflicted.pop();
                    }
                    Some(Planned::Text(merged.text))
                }
                (Some(_), _) => Some(Planned::Keep),
                (None, _) => take_latest(),
            }
        };
        if let Some(planned) = planned {
            plan.insert(path.clone(), planned);
        }
    }
    (plan, conflicted)
}

/// Writes `plan` as the whole of `goodflows/changes/<id>/` and `record` as
/// its sync record, both or neither. Downloads each planned artifact of
/// version `number` first. Returns whether the directory changed.
async fn write_plan(
    api: &Api,
    top: &Path,
    id: &str,
    local: &BTreeMap<String, Local>,
    plan: &BTreeMap<String, Planned>,
    number: u64,
    record: &Record,
) -> Result<bool> {
    let unchanged = plan.values().all(|p| matches!(p, Planned::Keep)) && plan.len() == local.len();
    if unchanged {
        sync::write(top, record)?;
        return Ok(false);
    }
    let target = top.join(CHANGES).join(id);
    std::fs::create_dir_all(top.join(CHANGES))
        .with_context(|| format!("could not create {CHANGES}"))?;
    let pid = std::process::id();
    // Outside goodflows/changes/, so nothing reads it as a change.
    let scratch = Scratch(top.join(format!("goodflows/.pull-{id}-{pid}-artifacts")));
    let _ = std::fs::remove_dir_all(&scratch.0);
    std::fs::create_dir(&scratch.0)
        .with_context(|| format!("could not create {}", scratch.0.display()))?;
    let client = transfer_client()?;
    let mut entries = BTreeMap::new();
    for (i, (path, planned)) in plan.iter().enumerate() {
        let entry = match planned {
            Planned::Text(text) => Entry::Text(text.clone()),
            Planned::Keep => Entry::Link(target.join(path)),
            Planned::Remote(artifact) => {
                let file = scratch.0.join(i.to_string());
                let mut sink = std::fs::File::create(&file)
                    .with_context(|| format!("could not create {}", file.display()))?;
                download(api, &client, id, number, artifact, &mut sink).await?;
                Entry::Copy(file)
            }
        };
        entries.insert(path.clone(), entry);
    }
    let staged = Scratch(sync::stage(top, record)?);
    let staging = top.join(format!("goodflows/.pull-{id}-{pid}"));
    let cancel = api.cancel();
    let interrupted = || cancel.borrow().is_some();
    install(
        &target,
        &staging,
        &entries,
        &interrupted,
        &put,
        &|| sync::commit(top, id, &staged.0),
        api.command(),
    )?;
    Ok(true)
}

/// HEAD's commit, or `None` before the first commit.
async fn head_commit(git: &Git) -> Option<String> {
    git.try_output(&["rev-parse", "--verify", "-q", "HEAD^{commit}"])
        .await
        .map(|sha| sha.trim().to_owned())
}

/// A record of `version` with these hashes and text files at the current
/// branch and HEAD.
async fn record(
    git: &Git,
    id: &str,
    version: u64,
    files: BTreeMap<String, String>,
    texts: BTreeMap<String, String>,
) -> Record {
    Record {
        id: id.to_owned(),
        version,
        branch: git.branch().await,
        commit: head_commit(git).await,
        written_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs()),
        files,
        texts: Some(texts),
    }
}

fn is_sha(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Whether the copy on disk, `local` by path, lacks the synced copy of
/// `record` and holds the commit `from`'s instead (D41). Looking only at
/// paths where the copy differs from the record, it does when a file is
/// missing both locally and at `from`, when a file, artifacts included,
/// equals `from`'s file once git's filters for its path have run, or when
/// a text file lacks some of the sync's changes: merging the record's text
/// into the local text from `from`'s file does not cleanly give the local
/// text back, and the local text does not hold each change from `from`'s
/// text to the record's (`merge::holds_changes`). Texts are compared with
/// LF line endings. A text file `from` lacks is the synced copy carried
/// over.
/// `None` when git cannot tell or the record holds no text. Every git call
/// runs at the top level, so the answer is the same from a subdirectory.
async fn holds_commit_copy(
    git: &Git,
    top: &Path,
    from: &str,
    record: &Record,
    local: &BTreeMap<String, Local>,
) -> Option<bool> {
    let texts = record.texts.as_ref()?;
    let top = top.to_string_lossy();
    let dir = format!("{CHANGES}/{}", record.id);
    // A commit without the directory lists nothing.
    let tree = format!("{from}:{dir}");
    let listed = git
        .try_output(&["-C", &top, "ls-tree", "-r", "-z", "--end-of-options", &tree])
        .await
        .unwrap_or_default();
    let mut old = BTreeMap::new();
    for entry in listed.split('\0').filter(|e| !e.is_empty()) {
        let (meta, path) = entry.split_once('\t')?;
        let mut meta = meta.split(' ');
        if let (Some(_), Some("blob"), Some(oid)) = (meta.next(), meta.next(), meta.next()) {
            old.insert(path.to_owned(), oid.to_owned());
        }
    }
    let paths: BTreeSet<&String> = local.keys().chain(record.files.keys()).collect();
    let mut asked = Vec::new();
    for path in paths {
        if local.get(path).map(Local::sha256).as_ref() == record.files.get(path) {
            continue;
        }
        match (local.get(path), old.get(path)) {
            (None, None) => return Some(true),
            (Some(file), Some(oid)) => asked.push((path, file, oid)),
            _ => {}
        }
    }
    if asked.is_empty() {
        return Some(false);
    }
    let files: Vec<String> = asked
        .iter()
        .map(|(path, ..)| format!("{dir}/{path}"))
        .collect();
    let mut args = vec!["-C", &top, "hash-object", "--"];
    args.extend(files.iter().map(String::as_str));
    let oids = git.try_output(&args).await?;
    let oids: Vec<&str> = oids.lines().collect();
    if oids.len() != asked.len() {
        return None;
    }
    if asked.iter().zip(oids).any(|((.., old), new)| *old == new) {
        return Some(true);
    }
    for (path, file, oid) in asked {
        let Local::Text(bytes) = file else {
            continue;
        };
        let base = git
            .try_output(&["-C", &top, "cat-file", "blob", oid])
            .await?;
        // Line endings differ by checkout (autocrlf, eol), not by version.
        let lf = |text: &str| text.replace("\r\n", "\n");
        let base = lf(&base);
        let ours = lf(&String::from_utf8_lossy(bytes));
        let synced = lf(texts.get(path).map_or("", String::as_str));
        let merged = merge::merge(&base, &ours, &synced, "");
        let clean = !merged.conflicted && merged.text == ours;
        if !clean && !merge::holds_changes(&base, &ours, &synced) {
            return Some(true);
        }
    }
    Some(false)
}

/// Whether push, pull and status use `record` on `branch` (D28): one
/// written on this branch, or one from another branch when this branch's
/// reflog shows it was created after the record was written, from the
/// record's commit or a descendant of it. A detached HEAD uses no record.
/// Anything the rule cannot check counts as no record (D39, D40), and so
/// does a branch that no longer holds its creation commit or whose copy,
/// `local` by path, is the creation commit's rather than the synced one
/// (D41).
async fn usable(
    git: &Git,
    top: &Path,
    branch: &Option<String>,
    record: &Record,
    local: &BTreeMap<String, Local>,
) -> bool {
    let Some(branch) = branch else {
        return false;
    };
    if record.branch.as_ref() == Some(branch) {
        return true;
    }
    let (Some(commit), Some(written_at)) = (
        record.commit.as_deref().filter(|c| is_sha(c)),
        record.written_at,
    ) else {
        return false;
    };
    let reference = format!("refs/heads/{branch}");
    if git
        .try_output(&["check-ref-format", &reference])
        .await
        .is_none()
    {
        return false;
    }
    let Some(log) = git
        .try_output(&[
            "log",
            "-g",
            "--date=unix",
            "--format=%H%x09%gD%x09%gs",
            "--end-of-options",
            &reference,
            "--",
        ])
        .await
    else {
        return false;
    };
    // The oldest entry; once expired, it is no longer the creation.
    let Some(created) = log.lines().last() else {
        return false;
    };
    let mut fields = created.splitn(3, '\t');
    let (Some(from), Some(selector), Some(subject)) = (fields.next(), fields.next(), fields.next())
    else {
        return false;
    };
    let time = selector
        .rsplit_once("@{")
        .and_then(|(_, rest)| rest.strip_suffix('}'))
        .and_then(|t| t.parse::<u64>().ok());
    if !subject.starts_with("branch: Created from")
        || !is_sha(from)
        || time.is_none_or(|t| t <= written_at)
    {
        return false;
    }
    for (older, newer) in [(commit, from), (from, "HEAD")] {
        if git
            .try_output(&["merge-base", "--is-ancestor", older, newer])
            .await
            .is_none()
        {
            return false;
        }
    }
    holds_commit_copy(git, top, from, record, local).await == Some(false)
}

/// The sync record of `id` that push and pull use, under [`usable`], for
/// the copy `local`.
pub(super) async fn usable_record(
    git: &Git,
    top: &Path,
    id: &str,
    local: &BTreeMap<String, Local>,
) -> Result<Option<Record>> {
    let Some(record) = sync::read(top, id)? else {
        return Ok(None);
    };
    let branch = git.branch().await;
    Ok(usable(git, top, &branch, &record, local)
        .await
        .then_some(record))
}

async fn push(api: &Api, git: &Git, id: &str) -> Result<(Option<Value>, u8)> {
    let top = git.toplevel().await?;
    let _lock = sync::lock(&top, id)?;
    let dir = locate(&top, id)?;
    let read = read_change(&top, &dir, id)?;
    let local = read.local();
    let source = source(git, &top, &dir, &read.paths()).await?;
    let base = match usable_record(git, &top, id, &local).await? {
        Some(record) => Base {
            version: record.version,
            hashes: record.files,
        },
        None => {
            let rows = match version_numbers(api, id, false).await {
                Ok(rows) => rows,
                Err(error) => return Err(missing_change(api, id, error).await),
            };
            matched_base(api, id, &numbers(&rows), &local, None)
                .await?
                .ok_or_else(|| {
                    anyhow!(
                        "change push failed: {dir} has no sync record on this branch and matches none of the {MATCHED_VERSIONS} newest stored versions of {id}, so push cannot tell which version it was written against and sent nothing; run goodflows change pull {id}, which lists the files that differ"
                    )
                })?
        }
    };
    let mut body = read.listing();
    body["source"] = source.clone();
    body["base_version"] = json!(base.version);
    let mut uploads = Uploads::default();
    let sent = async {
        let (status, response) = api
            .send(
                Method::POST,
                &["changes", id, "versions"],
                &[],
                Body::Json(body.clone()),
            )
            .await
            .map_err(|error| refusal(error, id, &read))?;
        if status == 202 {
            upload(
                api,
                &top.join(&dir),
                id,
                &body,
                &read,
                response,
                &mut uploads,
            )
            .await
        } else {
            Ok((status, response))
        }
    };
    let (status, response) = match sent.await {
        Ok(sent) => sent,
        Err(error) => {
            let errors = error
                .downcast_ref::<HttpError>()
                .filter(|e| e.status == 409)
                .map(|e| e.body["errors"].clone());
            return match errors {
                Some(errors) if errors["error"] == "version_conflict" => {
                    let event =
                        merge_push(api, git, &top, id, &dir, &read, &base, &errors, &uploads)
                            .await?;
                    Ok((Some(event), 1))
                }
                Some(errors) if errors["error"] == "change_locked" => bail!(
                    "change push failed: stored change {id} is {} and takes no ordinary push (change_locked), so nothing was stored; the server stores the build's final version when the change is archived",
                    quoted(&errors["state"])
                ),
                _ => Err(missing_change(api, id, error).await),
            };
        }
    };
    let mut stored = data(response, api.command())?;
    let version = stored["version"].as_u64().ok_or_else(|| {
        anyhow!("change push failed: the server's response has no version number; run goodflows change versions {id} to see what the server stored")
    })?;
    let synced = record(git, id, version, read.hashes(), read.files.clone()).await;
    sync::write(&top, &synced)?;
    let replaced = stored["replaced_version"].take();
    if let Some(fields) = stored.as_object_mut() {
        fields.remove("duplicate");
        fields.remove("replaced_version");
    }
    let event = json!({
        "type": "change_push",
        "id": id,
        "dir": dir,
        "files": read.files.keys().collect::<Vec<_>>(),
        "version": version,
        "status": if status == 201 { "created" } else { "unchanged" },
        "replaced_version": replaced,
        "latest_version": version,
        "conflicted": [],
        "change": stored,
        "source": source,
        "artifacts": {
            "count": read.artifacts.len(),
            "uploaded": uploads.paths,
            "bytes_uploaded": uploads.bytes,
        },
    });
    Ok((Some(event), 0))
}

/// Merges the latest version a `version_conflict` answer carries into the
/// local copy, moves the sync record to it, and reports `merged` or
/// `conflicted`. Pushes nothing.
#[allow(clippy::too_many_arguments)]
async fn merge_push(
    api: &Api,
    git: &Git,
    top: &Path,
    id: &str,
    dir: &str,
    read: &ChangeDir,
    base: &Base,
    errors: &Value,
    uploads: &Uploads,
) -> Result<Value> {
    let number = errors["latest_version"].as_u64().ok_or_else(|| {
        anyhow!("change push failed: the server answered version_conflict without the latest version's number, so nothing was merged; run goodflows change pull {id}")
    })?;
    let latest = Contents::new(
        number,
        &errors["files"],
        &errors["artifacts"],
        api.command(),
        id,
    )?;
    let texts = base_texts(api, id, base, number).await?;
    // A server that lost every version the record knew: an empty base (D25).
    let lost = Base {
        version: 0,
        hashes: BTreeMap::new(),
    };
    let base = if number == 0 { &lost } else { base };
    let local = read.local();
    let (plan, conflicted) = plan_merge(base, &texts, &local, &latest);
    let record = record(git, id, number, latest.hashes(), latest.files.clone()).await;
    write_plan(api, top, id, &local, &plan, number, &record).await?;
    Ok(json!({
        "type": "change_push",
        "id": id,
        "dir": dir,
        "files": plan.keys().collect::<Vec<_>>(),
        "version": null,
        "status": if conflicted.is_empty() { "merged" } else { "conflicted" },
        "replaced_version": null,
        "latest_version": number,
        "conflicted": conflicted,
        "change": null,
        "artifacts": {
            "count": read.artifacts.len(),
            "uploaded": uploads.paths,
            "bytes_uploaded": uploads.bytes,
        },
    }))
}

/// What one push PUT to the object store.
#[derive(Default)]
struct Uploads {
    /// Artifacts uploaded, counting an uploaded SHA-256 once per path.
    paths: usize,
    /// Bytes PUT, each SHA-256's once.
    bytes: u64,
}

/// How long push PUTs with the upload links of one answer before it asks
/// for fresh ones. The server signs each link for 900 seconds.
const LINK_LIFETIME: Duration = Duration::from_secs(600);

/// Whether push sends its body again for fresh upload links before the
/// next PUT: the links it holds are [`LINK_LIFETIME`] old, or the pending
/// push's `expires_at` has passed by a local clock not known to run ahead
/// of the server's.
fn needs_fresh_links(age: Duration, expires_at: &Value, clock_ahead: bool) -> bool {
    age >= LINK_LIFETIME || (!clock_ahead && expired(expires_at))
}

/// Whether an RFC 3339 `expires_at` has passed.
fn expired(expires_at: &Value) -> bool {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    expires_at
        .as_str()
        .and_then(unix_seconds)
        .is_some_and(|t| t <= now)
}

/// Seconds since the Unix epoch of an RFC 3339 time such as
/// `2026-11-30T10:00:00.5Z` or `2026-11-30T12:00:00+02:00`.
pub(super) fn unix_seconds(t: &str) -> Option<i64> {
    let number = |range: std::ops::Range<usize>| -> Option<i64> {
        let part = t.get(range)?;
        part.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())?
    };
    let b = t.as_bytes();
    if b.len() < 20
        || b[4] != b'-'
        || b[7] != b'-'
        || !matches!(b[10], b'T' | b't' | b' ')
        || b[13] != b':'
        || b[16] != b':'
    {
        return None;
    }
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    let mut rest = &t[19..];
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.bytes().take_while(u8::is_ascii_digit).count();
        rest = &fraction[digits..];
    }
    let offset = match rest.as_bytes() {
        [b'Z' | b'z'] => 0,
        [sign @ (b'+' | b'-'), _, _, b':', _, _] => {
            let hours: i64 = rest[1..3].parse().ok()?;
            let minutes: i64 = rest[4..6].parse().ok()?;
            let seconds = hours * 3600 + minutes * 60;
            if *sign == b'+' {
                seconds
            } else {
                -seconds
            }
        }
        _ => return None,
    };
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Days from 1970-01-01, after Howard Hinnant's days_from_civil.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some(days * 86_400 + hour * 3600 + minute * 60 + second - offset)
}

/// Nanoseconds since the Unix epoch of an RFC 3339 time, keeping the
/// fraction of a second that [`unix_seconds`] drops.
pub(super) fn unix_nanos(t: &str) -> Option<i128> {
    let seconds = unix_seconds(t)?;
    let fraction = t[19..].strip_prefix('.').unwrap_or_default();
    let digits: String = fraction
        .bytes()
        .take_while(u8::is_ascii_digit)
        .take(9)
        .map(char::from)
        .collect();
    let nanos: i128 = format!("{digits:0<9}").parse().ok()?;
    Some(i128::from(seconds) * 1_000_000_000 + nanos)
}

/// PUTs each upload of a pending push, one at a time, then commits it.
/// Returns the commit's answer, or the answer of a resent push that found
/// every digest stored.
async fn upload(
    api: &Api,
    dir: &Path,
    id: &str,
    body: &Value,
    read: &ChangeDir,
    response: Value,
    sent: &mut Uploads,
) -> Result<(u16, Value)> {
    const INVALID: &str = "change push failed: the server's pending push is not valid, so nothing was stored; check that GOODFLOWS_URL points at a GoodFlows server with artifact support and try again";
    let client = transfer_client()?;
    let mut cancel = api.cancel();
    let mut pending = data(response, api.command())?;
    let mut queue: VecDeque<Value> = pending["uploads"]
        .as_array()
        .cloned()
        .ok_or_else(|| anyhow!(INVALID))?
        .into();
    let mut tried = BTreeSet::new();
    let mut failed: Vec<String> = Vec::new();
    let mut fetched = std::time::Instant::now();
    // Set when a fresh answer already looks expired: the local clock runs
    // ahead of the server's, so from then on only the links' age counts.
    let mut clock_ahead = false;
    while let Some(next) = queue.pop_front() {
        if needs_fresh_links(fetched.elapsed(), &pending["expires_at"], clock_ahead) {
            // Sending the same body again while the push is pending gives
            // fresh links for the digests still missing.
            let (status, response) = api
                .send(
                    Method::POST,
                    &["changes", id, "versions"],
                    &[],
                    Body::Json(body.clone()),
                )
                .await
                .map_err(|error| refusal(error, id, read))?;
            if status != 202 {
                return Ok((status, response));
            }
            pending = data(response, api.command())?;
            fetched = std::time::Instant::now();
            clock_ahead |= expired(&pending["expires_at"]);
            queue = pending["uploads"]
                .as_array()
                .ok_or_else(|| anyhow!(INVALID))?
                .iter()
                .filter(|u| u["sha256"].as_str().is_some_and(|s| !tried.contains(s)))
                .cloned()
                .collect();
            continue;
        }
        let digest = next["sha256"].as_str().ok_or_else(|| anyhow!(INVALID))?;
        let holding = read.holding(digest);
        let Some(first) = holding.first() else {
            bail!(INVALID);
        };
        tried.insert(digest.to_owned());
        let paths: Vec<String> = holding.iter().map(|a| a.path.clone()).collect();
        let url = next["url"]
            .as_str()
            .and_then(|u| reqwest::Url::parse(u).ok())
            .filter(presigned)
            .ok_or_else(|| {
                anyhow!(
                    "change push failed: the server's upload link for {} is not https or http on a loopback host, so it was not used and nothing more was uploaded; nothing was stored. Check the GoodFlows server's object store settings and push {id} again",
                    listed(&paths)
                )
            })?;
        let mut request = client.put(url);
        for (name, value) in next["headers"]
            .as_object()
            .ok_or_else(|| anyhow!(INVALID))?
        {
            let value = value.as_str().ok_or_else(|| anyhow!(INVALID))?;
            request = request.header(name.as_str(), value);
        }
        // Hash again as it is sent: the bytes must still be the declared ones.
        let bytes = std::fs::read(dir.join(&first.path))
            .with_context(|| format!("could not read {}", first.path))?;
        let mut changed: Vec<String> = Vec::new();
        if markdown::sha256_hex(&bytes) != digest {
            changed.push(first.path.clone());
        }
        for other in &holding[1..] {
            let now = hash_file(&dir.join(&other.path))
                .with_context(|| format!("could not read {}", other.path))?;
            if now.1 != digest {
                changed.push(other.path.clone());
            }
        }
        if !changed.is_empty() {
            bail!(
                "change push failed: {} changed while change {id} was pushed, so nothing was stored; push it again",
                listed(&changed)
            );
        }
        let size = bytes.len() as u64;
        let response = tokio::select! {
            biased;
            _ = cancel.wait_for(Option::is_some) => bail!("change push interrupted"),
            response = request.body(bytes).send() => response,
        };
        match response {
            Ok(response) if response.status().is_success() => {
                sent.paths += paths.len();
                sent.bytes += size;
            }
            _ => failed.extend(paths),
        }
    }
    if !failed.is_empty() {
        bail!(
            "change push failed: the object store refused the upload of {}, could not be reached, or the link expired, so nothing was stored; push {id} again, which uploads only what the server still lacks",
            listed(&failed)
        );
    }
    let push_id = pending["push_id"]
        .as_str()
        .ok_or_else(|| anyhow!(INVALID))?;
    commit(api, id, push_id).await
}

/// `POST changes/pushes/:push_id/commit`, retried up to [`COMMIT_RETRIES`]
/// times while the object store is unavailable (`503`), `retry-after`
/// seconds apart (default 1, at most 10), as `cr runs upload` retries.
async fn commit(api: &Api, id: &str, push_id: &str) -> Result<(u16, Value)> {
    let mut cancel = api.cancel();
    let mut retries = 0;
    let segments = ["changes", "pushes", push_id, "commit"];
    loop {
        let error = match api.send(Method::POST, &segments, &[], Body::None).await {
            Ok(answer) => return Ok(answer),
            Err(error) => error,
        };
        if let Some(unavailable) = HttpError::of(&error, 503) {
            if retries < COMMIT_RETRIES {
                let pause = Duration::from_secs(unavailable.retry_after.unwrap_or(1).min(10));
                retries += 1;
                tokio::select! {
                    biased;
                    _ = cancel.wait_for(Option::is_some) => bail!("change push interrupted"),
                    _ = tokio::time::sleep(pause) => {}
                }
                continue;
            }
        }
        if HttpError::of(&error, 404).is_some() {
            bail!("change push failed: the pending push of change {id} expired or ended before it was committed, so nothing was stored; run goodflows change push {id} again, which uploads only what the server still lacks");
        }
        return Err(explain_conflict(error, |errors| {
            match errors["error"].as_str() {
                Some("change_archived") => Some(archived_refusal(id).to_string()),
                Some("uploads_missing") => {
                    let paths: Vec<String> = errors["paths"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(quoted)
                        .collect();
                    Some(format!(
                    "change push failed: the object store does not have {} yet, so nothing was stored; run goodflows change push {id} again, which uploads only what the server still lacks",
                    paths.join(", ")
                ))
                }
                _ => None,
            }
        }));
    }
}

/// Every row of a paged list, following `next_cursor` until it is null.
pub(super) async fn every_page(
    api: &Api,
    segments: &[&str],
    mut query: Vec<(&str, String)>,
) -> Result<Vec<Value>> {
    query.push(("limit", "200".to_owned()));
    let mut rows = Vec::new();
    loop {
        let page = api.get(segments, &query).await?;
        let items = page["data"].as_array().ok_or_else(|| {
            anyhow!(
                "{} failed: the server's response is not a list; check that GOODFLOWS_URL points at a GoodFlows server and try again",
                api.command()
            )
        })?;
        rows.extend(items.iter().cloned());
        match page["next_cursor"].as_str() {
            Some(next) => {
                query.retain(|(key, _)| *key != "cursor");
                query.push(("cursor", next.to_owned()));
            }
            None => return Ok(rows),
        }
    }
}

/// The latest version of `id`, or version `n`, with its files.
async fn version(api: &Api, id: &str, n: Option<u64>) -> Result<Value> {
    let body = match n {
        None => api.get(&["changes", id], &[]).await?,
        Some(n) => {
            api.get(&["changes", id, "versions", &n.to_string()], &[])
                .await?
        }
    };
    data(body, api.command())
}

/// An artifact as a version lists it.
#[derive(Clone)]
struct Listed {
    path: String,
    size: u64,
    sha256: String,
}

/// A version's artifacts by path, refusing the whole version when any
/// path is not one push accepts or appears twice, two paths clash ignoring
/// ASCII case, or a listing has no valid size or SHA-256. A version from a
/// server without artifacts lists none.
fn version_artifacts(
    artifacts: &Value,
    command: &str,
    id: &str,
    number: &Value,
) -> Result<BTreeMap<String, Listed>> {
    let list = match artifacts {
        Value::Null => return Ok(BTreeMap::new()),
        Value::Array(list) => list,
        _ => bail!(
            "{command} failed: version {} of stored change {id} has an artifact list that is not a list, so nothing was written; list its versions with goodflows change versions {id} and pass another with --version, or push the change again from a checkout that has it",
            quoted(number)
        ),
    };
    let (mut bad, mut twice) = (Vec::new(), Vec::new());
    let mut out = BTreeMap::new();
    for artifact in list {
        let Some(path) = artifact["path"].as_str().map(str::to_owned) else {
            bad.push(quoted(&artifact["path"]));
            continue;
        };
        let size = artifact["size"].as_u64();
        let sha256 = artifact["sha256"].as_str().filter(|s| sha256_hex(s));
        match (artifact_path(&path), size, sha256) {
            (true, Some(size), Some(sha256)) => {
                if out.contains_key(&path) {
                    twice.push(path);
                } else {
                    let sha256 = sha256.to_owned();
                    out.insert(path.clone(), Listed { path, size, sha256 });
                }
            }
            _ => bad.push(path),
        }
    }
    if !twice.is_empty() {
        bail!(
            "version {} of stored change {id} lists artifacts more than once: {}; nothing was written. Push the change again from a checkout that has it, or pull another version with --version",
            quoted(number),
            listed(&twice)
        );
    }
    if !bad.is_empty() {
        bail!(
            "version {} of stored change {id} has artifacts whose path push does not accept or whose size or SHA-256 is not valid: {}; {ARTIFACT_PATHS}, so nothing was written. Push the change again from a checkout that has it, or pull another version with --version",
            quoted(number),
            listed(&bad)
        );
    }
    let clashes = case_clashes(out.keys().map(String::as_str));
    if !clashes.is_empty() {
        bail!(
            "version {} of stored change {id} has artifact paths, or folders in them, that are equal ignoring ASCII case: {}; a macOS or Windows checkout cannot hold both, so nothing was written. Pull another version with --version",
            quoted(number),
            listed(&clashes)
        );
    }
    Ok(out)
}

/// Downloads one artifact of version `number` into `sink`: one redirect
/// from the download route, without the key, then the bytes, checked
/// against the listing's size and SHA-256. At most `size` bytes are read.
async fn download(
    api: &Api,
    client: &reqwest::Client,
    id: &str,
    number: u64,
    artifact: &Listed,
    sink: &mut dyn Write,
) -> Result<()> {
    let command = api.command();
    let path = &artifact.path;
    let n = number.to_string();
    let mut segments = vec!["changes", id, "versions", &n, "artifacts"];
    segments.extend(path[ARTIFACTS.len()..].split('/'));
    let url = api
        .redirect(
            &segments,
            &format!("{path} of version {number} of stored change {id}"),
        )
        .await?;
    let fetch = async {
        let mut response = client.get(url).send().await.map_err(|error| {
            if error.is_timeout() {
                anyhow!("{command} failed: downloading {path} from the object store timed out; nothing was written. Run the command again")
            } else {
                anyhow!("{command} failed: could not reach the object store to download {path}; nothing was written. Run the command again")
            }
        })?;
        let status = response.status();
        if status.is_redirection() {
            bail!(
                "{command} failed: redirect not followed (HTTP {}) downloading {path} of version {number} of stored change {id}; artifact downloads follow one redirect only, so nothing was written. Check the GoodFlows server's object store settings and run the command again",
                status.as_u16()
            );
        }
        if !status.is_success() {
            bail!(
                "{command} failed: the object store refused the download of {path} (HTTP {}) or its link expired; nothing was written. Run the command again",
                status.as_u16()
            );
        }
        let mut hasher = Sha256::new();
        let mut size = 0u64;
        loop {
            let chunk = response.chunk().await.map_err(|_| {
                anyhow!("{command} failed: the download of {path} from the object store broke off or timed out; nothing was written. Run the command again")
            })?;
            let Some(chunk) = chunk else { break };
            size += chunk.len() as u64;
            if size > artifact.size {
                break;
            }
            hasher.update(&chunk);
            sink.write_all(&chunk)
                .with_context(|| format!("could not write {path}"))?;
        }
        let digest = hex(hasher);
        if size != artifact.size || digest != artifact.sha256 {
            bail!(
                "{command} failed: the downloaded {path} does not match version {number} of stored change {id}, which lists {} bytes with SHA-256 {}; nothing was written. Run the command again, and if it fails again, push the change again from a checkout that has it",
                artifact.size,
                artifact.sha256
            );
        }
        Ok(())
    };
    let mut cancel = api.cancel();
    tokio::select! {
        biased;
        _ = cancel.wait_for(Option::is_some) => bail!("{command} interrupted"),
        result = fetch => result,
    }
}

async fn show(api: &Api, id: &str, n: Option<u64>, file: Option<&str>) -> Result<Option<Value>> {
    let mut stored = version(api, id, n).await?;
    let Some(path) = file else {
        if n.is_some() {
            // A version read carries no links; the change read does.
            // A version read carries none of the change's own fields either.
            let latest = version(api, id, None).await?;
            for field in ["change_requests", "title", "approved_version", "assignee"] {
                if let Some(value) = latest.get(field) {
                    stored[field] = value.clone();
                }
            }
            stored["latest"] = json!(latest["version"] == stored["version"]);
        }
        if n.is_none() && !stored["version"].is_null() {
            stored["latest"] = json!(true);
        }
        stored["type"] = json!("change_show");
        stored["id"] = json!(id);
        return Ok(Some(stored));
    };
    let number = stored["version"].clone();
    if path.starts_with(ARTIFACTS) {
        let artifacts = version_artifacts(&stored["artifacts"], api.command(), id, &number)?;
        if let (Some(artifact), Some(n)) = (artifacts.get(path), number.as_u64()) {
            let mut bytes = Vec::with_capacity(artifact.size.min(64 * 1024 * 1024) as usize);
            download(api, &transfer_client()?, id, n, artifact, &mut bytes).await?;
            let mut stdout = std::io::stdout().lock();
            stdout
                .write_all(&bytes)
                .and_then(|()| stdout.flush())
                .context("could not write the artifact to stdout")?;
            return Ok(None);
        }
    }
    let entries = stored["files"].as_array().cloned().unwrap_or_default();
    let found = entries.iter().find(|f| f["path"] == path);
    match found.and_then(|f| f["text"].as_str()) {
        Some(text) => Ok(Some(json!({
            "type": "change_show",
            "id": id,
            "version": number,
            "file": path,
            "text": text,
        }))),
        None => {
            let paths: Vec<String> = entries
                .iter()
                .chain(stored["artifacts"].as_array().into_iter().flatten())
                .filter_map(|f| f["path"].as_str().map(str::to_owned))
                .collect();
            bail!(
                "version {} of stored change {id} has no file {}; its files are {}",
                quoted(&number),
                visible(path),
                listed(&paths)
            )
        }
    }
}

async fn versions(api: &Api, id: &str) -> Result<Value> {
    let mut versions = every_page(api, &["changes", id, "versions"], Vec::new()).await?;
    versions.sort_by_key(|v| std::cmp::Reverse(v["version"].as_u64()));
    Ok(json!({"type": "change_versions", "id": id, "versions": versions}))
}

async fn delete(api: &Api, git: &Git, id: &str) -> Result<Value> {
    // Outside a checkout there is no sync record to keep in step.
    let top = git.toplevel().await.ok();
    let _lock = top.as_deref().map(|top| sync::lock(top, id)).transpose()?;
    if let Some(top) = &top {
        let summaries: Vec<String> = archived_entries(top, id)?
            .into_iter()
            .filter(|entry| entry.ends_with(".md"))
            .collect();
        if !summaries.is_empty() {
            bail!(
                "change delete failed: {} summarizes the archived change {id} and names its version on the server, so nothing was sent; deleting the change would leave the summary pointing at nothing. The archived change stays on the server; read it with goodflows change show {id} --version <N>, the version the summary names",
                listed(&summaries)
            );
        }
    }
    api.send(Method::DELETE, &["changes", id], &[], Body::None)
        .await
        .map_err(|error| {
            explain_conflict(error, |errors| {
                let crs = errors["change_requests"].as_array()?;
                let numbers: Vec<String> = crs
                    .iter()
                    .map(|cr| format!("#{} ({})", quoted(&cr["number"]), quoted(&cr["state"])))
                    .collect();
                Some(format!(
                    "change delete failed: change requests {} link stored change {id}, so it was not deleted; a linked change cannot be deleted, so keep it, or delete those change requests on the server first",
                    numbers.join(", ")
                ))
            })
        })?;
    if let Some(top) = &top {
        sync::remove(top, id)?;
    }
    Ok(json!({"type": "change_delete", "id": id, "deleted": true}))
}

/// A version's `[{path, text}]` files, refusing the whole version when
/// any path is not a change file or appears twice, or any file has no text.
fn version_files(files: &Value, id: &str, number: &Value) -> Result<BTreeMap<String, String>> {
    let files = files.as_array().ok_or_else(|| {
        anyhow!("version {} of stored change {id} has no files list, so nothing was written; check it with goodflows change show {id}", quoted(number))
    })?;
    let mut bad = Vec::new();
    let mut in_artifacts = Vec::new();
    let mut empty = Vec::new();
    let mut twice = Vec::new();
    let mut out = BTreeMap::new();
    for file in files {
        let Some(path) = file["path"].as_str().map(str::to_owned) else {
            bad.push(quoted(&file["path"]));
            continue;
        };
        if path.starts_with(ARTIFACTS) {
            in_artifacts.push(path);
        } else if !change_file(&path) {
            bad.push(path);
        } else if out.contains_key(&path) || twice.contains(&path) {
            twice.push(path);
        } else if let Some(text) = file["text"].as_str() {
            out.insert(path, text.to_owned());
        } else {
            empty.push(path);
        }
    }
    if !twice.is_empty() {
        bail!(
            "version {} of stored change {id} lists files more than once: {}; nothing was written. Push the change again from a checkout that has it, or pull another version with --version",
            quoted(number),
            listed(&twice)
        );
    }
    if !in_artifacts.is_empty() {
        bail!(
            "version {} of stored change {id} lists text files under artifacts/: {}; a file under artifacts/ must be listed as an artifact, with its size and SHA-256, so nothing was written. Push the change again from a checkout that has it, or pull another version with --version",
            quoted(number),
            listed(&in_artifacts)
        );
    }
    if !bad.is_empty() {
        bail!(
            "version {} of stored change {id} has paths that are not change files: {}; {CHANGE_FILES}, so nothing was written. Push the change again from a checkout that has it, or pull another version with --version",
            quoted(number),
            listed(&bad)
        );
    }
    if !empty.is_empty() {
        bail!(
            "version {} of stored change {id} has files without text: {}; nothing was written. Pull with a private key (sk_), which can read file contents",
            quoted(number),
            listed(&empty)
        );
    }
    Ok(out)
}

/// Removes a directory when dropped, so a failed or interrupted pull
/// leaves no downloads behind.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Whether the stored change is finished: `done`, or with an archived
/// version, from its state and its versions list.
fn finished(state: &Value, rows: &[Value]) -> bool {
    state == "done" || rows.iter().any(|v| v["archived"] == true)
}

async fn pull(
    api: &Api,
    git: &Git,
    id: &str,
    n: Option<u64>,
    force: bool,
) -> Result<(Option<Value>, u8)> {
    let top = git.toplevel().await?;
    let _lock = sync::lock(&top, id)?;
    let archived = archived_entries(&top, id)?;
    if !archived.is_empty() {
        bail!(
            "{} is the archived change {id}; pulling it would make it active again, so nothing was written. Read it there or with goodflows change show {id} --version <N>, or pick a new id for new work",
            listed(&archived)
        );
    }
    let dir = format!("{CHANGES}/{id}");
    no_symlink(&top, &dir)?;
    let target = top.join(&dir);
    let exists = target.symlink_metadata().is_ok();
    let local = match target.symlink_metadata() {
        Err(_) => BTreeMap::new(),
        Ok(meta) if meta.is_dir() => read_tree(&target, &dir)?,
        Ok(_) => bail!(
            "{dir} is not a directory; nothing was written. Move the file away and pull again"
        ),
    };
    let change = version(api, id, None).await?;
    let rows = version_numbers(api, id, true).await?;
    if (exists || n.is_none()) && finished(&change["state"], &rows) {
        bail!(
            "stored change {id} is {} or has an archived version, so pull will not bring it back as an active change and nothing was written; read it with goodflows change show {id}, or pass --version to write one version into a checkout without {dir}/",
            quoted(&change["state"])
        );
    }
    let numbers = numbers(&rows);
    // The number of the files the change read carries, not the newest in
    // the list read after it: a push between the two reads must not be
    // recorded over the older files.
    let latest = change["version"].as_u64().unwrap_or(0);
    if latest == 0 {
        if !force {
            bail!("stored change {id} has no version yet, so nothing was written; push the local copy with goodflows change push {id}, or pass --force to drop the sync record");
        }
        sync::remove(&top, id)?;
        let event = json!({
            "type": "change_pull", "id": id, "version": null, "dir": dir, "files": [],
            "deleted": [], "written": false, "status": "written", "conflicted": [],
        });
        return Ok((Some(event), 0));
    }
    let wanted = match n {
        Some(n) => fetch(api, id, n).await?,
        None => Contents::new(
            latest,
            &change["files"],
            &change["artifacts"],
            api.command(),
            id,
        )?,
    };
    let differ = |hashes: &BTreeMap<String, String>| -> Vec<String> {
        let mine = self::hashes(&local);
        let paths: BTreeSet<&String> = mine.keys().chain(hashes.keys()).collect();
        paths
            .into_iter()
            .filter(|p| mine.get(*p) != hashes.get(*p))
            .cloned()
            .collect()
    };
    let mut status = "written";
    let mut conflicted = Vec::new();
    let plan = if force || local.is_empty() {
        take(&local, &wanted)
    } else {
        let base = match usable_record(git, &top, id, &local).await? {
            Some(record) => {
                if record.version != 0 && !numbers.contains(&record.version) {
                    return Err(needs_force(api.command(), id, record.version, latest));
                }
                Base {
                    version: record.version,
                    hashes: record.files,
                }
            }
            None => match matched_base(api, id, &numbers, &local, Some(&wanted)).await? {
                Some(base) => base,
                None => bail!(
                    "{dir} has no sync record on this branch and matches none of the {MATCHED_VERSIONS} newest stored versions of {id}, so nothing was written; these files differ from version {}: {}. Push or move your edits, or pass --force to take the server's version",
                    wanted.number,
                    listed(&differ(&wanted.hashes()))
                ),
            },
        };
        let edited = differ(&base.hashes);
        if edited.is_empty() {
            take(&local, &wanted)
        } else if wanted.number > base.version {
            let texts = base_texts(api, id, &base, wanted.number).await?;
            let (plan, found) = plan_merge(&base, &texts, &local, &wanted);
            status = if found.is_empty() {
                "merged"
            } else {
                "conflicted"
            };
            conflicted = found;
            plan
        } else {
            bail!(
                "{dir} has local edits since version {}: {}; version {} is not newer, so merging it would undo newer work and nothing was written. Push the edits, or pass --force to replace them with version {}",
                base.version,
                listed(&edited),
                wanted.number,
                wanted.number
            );
        }
    };
    let record = record(
        git,
        id,
        wanted.number,
        wanted.hashes(),
        wanted.files.clone(),
    )
    .await;
    let written = write_plan(api, &top, id, &local, &plan, wanted.number, &record).await?;
    let deleted: Vec<&String> = local.keys().filter(|p| !plan.contains_key(*p)).collect();
    let code = if conflicted.is_empty() { 0 } else { 1 };
    let event = json!({
        "type": "change_pull",
        "id": id,
        "version": wanted.number,
        "dir": dir,
        "files": plan.keys().collect::<Vec<_>>(),
        "deleted": deleted,
        "written": written,
        "status": status,
        "conflicted": conflicted,
    });
    Ok((Some(event), code))
}

/// A plan that writes `wanted` as it is, keeping each local text file
/// that already equals it and each local artifact that already matches
/// its listing.
fn take(local: &BTreeMap<String, Local>, wanted: &Contents) -> BTreeMap<String, Planned> {
    let texts = wanted.files.iter().map(|(path, text)| {
        let same = matches!(local.get(path), Some(Local::Text(bytes)) if bytes == text.as_bytes());
        let planned = if same {
            Planned::Keep
        } else {
            Planned::Text(text.clone())
        };
        (path.clone(), planned)
    });
    let artifacts = wanted.artifacts.iter().map(|(path, a)| {
        let same = matches!(local.get(path), Some(Local::Artifact { size, sha256 }) if *size == a.size && *sha256 == a.sha256);
        let planned = if same {
            Planned::Keep
        } else {
            Planned::Remote(a.clone())
        };
        (path.clone(), planned)
    });
    texts.chain(artifacts).collect()
}

async fn list(api: &Api, filters: &[(&str, &Option<String>)], sort: &str) -> Result<Value> {
    let mut query: Vec<(&str, String)> = filters
        .iter()
        .filter_map(|(key, value)| value.as_ref().map(|v| (*key, v.clone())))
        .collect();
    query.push(("sort", sort.to_owned()));
    let state = filters[0].1;
    let changes = match every_page(api, &["changes"], query).await {
        Ok(changes) => changes,
        Err(error) => return Err(without_routes(api, error).await),
    };
    Ok(json!({"type": "change_list", "state": state, "changes": changes}))
}

/// Every change directory under `goodflows/changes/` except `archive/`.
fn local_ids(top: &Path) -> Result<Vec<String>> {
    no_symlink(top, "goodflows")?;
    no_symlink(top, CHANGES)?;
    let mut ids = Vec::new();
    for entry in std::fs::read_dir(top.join(CHANGES)).into_iter().flatten() {
        let entry = entry.with_context(|| format!("could not read {CHANGES}"))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name != "archive" && entry.file_type().is_ok_and(|t| t.is_dir()) {
            ids.push(name);
        }
    }
    ids.sort();
    Ok(ids)
}

/// The sync state of a local copy against the server's latest version.
pub(super) fn sync_state(
    record: Option<&Record>,
    local: &BTreeMap<String, String>,
    latest: u64,
) -> &'static str {
    let Some(record) = record else {
        return "untracked";
    };
    if record.version > latest {
        return "unknown";
    }
    let edited = *local != record.files || (record.version == 0 && !local.is_empty());
    match (edited, record.version < latest) {
        (false, false) => "synced",
        (true, false) => "ahead",
        (false, true) => "behind",
        (true, true) => "diverged",
    }
}

/// The server's fields a `change_status` entry carries.
const STATUS_FIELDS: [&str; 5] = ["state", "title", "assignee", "valid", "approved_version"];

async fn status(api: &Api, git: &Git, id: Option<&str>) -> Result<Value> {
    let top = git.toplevel().await?;
    let ids = match id {
        Some(id) => vec![id.to_owned()],
        None => local_ids(&top)?,
    };
    let mut rows: BTreeMap<String, Value> = BTreeMap::new();
    if !ids.is_empty() {
        let listed = match every_page(api, &["changes"], Vec::new()).await {
            Ok(listed) => listed,
            Err(error) => return Err(without_routes(api, error).await),
        };
        for row in listed {
            if let Some(change) = row["change_id"].as_str() {
                rows.insert(change.to_owned(), row);
            }
        }
    }
    let branch = git.branch().await;
    let mut changes = Vec::new();
    for id in &ids {
        let dir = format!("{CHANGES}/{id}");
        no_symlink(&top, &dir)?;
        let tree = match top.join(&dir).is_dir() {
            true => read_tree(&top.join(&dir), &dir)?,
            false => BTreeMap::new(),
        };
        let local = hashes(&tree);
        // An id with no directory and an archive entry is archived (D17).
        let archived = !top.join(&dir).exists() && !archived_entries(&top, id)?.is_empty();
        // A record push and pull would ignore counts as none (D36).
        let record = match sync::read(&top, id)? {
            Some(_) if archived => None,
            Some(record) if usable(git, &top, &branch, &record, &tree).await => Some(record),
            _ => None,
        };
        let row = match rows.remove(id) {
            Some(row) => Some(row),
            // The list is sorted by last update, so a change pushed while
            // it was read can be missing from it; one read settles it.
            None => match api.get(&["changes", id], &[]).await {
                Ok(read) => {
                    let mut row = data(read, api.command())?;
                    if let Some(validation) = row.get("validation") {
                        row["valid"] = validation["valid"].clone();
                    }
                    Some(row)
                }
                Err(error) if HttpError::of(&error, 404).is_some() => None,
                Err(error) => return Err(error),
            },
        };
        let latest = row
            .as_ref()
            .map_or(0, |r| r["version"].as_u64().unwrap_or(0));
        let sync = match &row {
            _ if archived => "archived",
            None => "not_on_server",
            Some(_) => sync_state(record.as_ref(), &local, latest),
        };
        let mut entry = json!({
            "id": id,
            "sync": sync,
            "local_version": record.as_ref().map(|r| r.version),
            "latest_version": row.as_ref().map(|_| latest),
        });
        // A field the server did not send stays out here, so the text
        // output can say it was not reported; --json shows it as null.
        for name in STATUS_FIELDS {
            if let Some(value) = row.as_ref().and_then(|r| r.get(name)) {
                entry[name] = value.clone();
            }
        }
        changes.push(entry);
    }
    Ok(json!({"type": "change_status", "changes": changes}))
}

fn change_template(id: &str, title: &str) -> String {
    format!(
        "---\nformat: goodflows-change/2\nid: {id}\nsize: small\ndoor: two_way\ncapabilities: []\ndepends_on: []\ngoals:\n  - {{id: G1, text: \"TODO: what this change achieves\"}}\nnon_goals: []\nanti_goals: []\ndecisions: []\nleft_to_builder: []\n---\n\n## Why\n\nTODO: why {} is needed.\n",
        title.trim()
    )
}

fn qa_template(id: &str) -> String {
    format!(
        "---\nformat: qa-scenarios/2\nsource: intent\nchange: \"{id}\"\nspecs: uncommitted\nreview: null\nscenarios: []\n---\n\n# QA: {id}\n\n## Scenarios\n\nTODO: one scenario per behavior a person can check.\n"
    )
}

async fn new(api: &Api, git: &Git, id: &str, title: &str) -> Result<Value> {
    let top = git.toplevel().await?;
    let _lock = sync::lock(&top, id)?;
    for relative in ["goodflows", CHANGES] {
        no_symlink(&top, relative)?;
    }
    let dir = format!("{CHANGES}/{id}");
    no_symlink(&top, &dir)?;
    let target = top.join(&dir);
    let exists = match target.symlink_metadata() {
        Err(_) => false,
        Ok(meta) if meta.is_dir() => true,
        Ok(_) => bail!("{dir} is not a directory, so nothing was created; move the file away and run change new again"),
    };
    let archived = archived_entries(&top, id)?;
    if !archived.is_empty() {
        bail!(
            "{} is the archived change {id}, so change new sent nothing and wrote nothing; pick a new id for new work",
            listed(&archived)
        );
    }
    let created = api
        .post(&["changes"], Body::Json(json!({"id": id, "title": title})))
        .await
        .map_err(|error| {
            explain_conflict(error, |errors| {
                (errors["error"] == "change_exists").then(|| {
                    format!(
                        "change new failed: the GoodFlows server already has change {id} ({}, titled {}) (change_exists), so nothing was written; pull it with goodflows change pull {id}, or pick another id",
                        quoted(&errors["state"]),
                        quoted(&errors["title"])
                    )
                })
            })
        })?;
    let created = data(created, api.command())?;
    if exists {
        let empty = record(git, id, 0, BTreeMap::new(), BTreeMap::new()).await;
        sync::write(&top, &empty)?;
    } else {
        let files = BTreeMap::from([
            ("change.md".to_owned(), change_template(id, title)),
            ("qa-scenarios.md".to_owned(), qa_template(id)),
        ]);
        let hashes = files
            .iter()
            .map(|(path, text)| (path.clone(), markdown::sha256_hex(text.as_bytes())))
            .collect();
        let entries = files
            .iter()
            .map(|(path, text)| (path.clone(), Entry::Text(text.clone())))
            .collect();
        let staged = Scratch(sync::stage(&top, &record(git, id, 0, hashes, files).await)?);
        std::fs::create_dir_all(top.join(CHANGES))
            .with_context(|| format!("could not create {CHANGES}"))?;
        let staging = top.join(format!("goodflows/.new-{id}-{}", std::process::id()));
        let cancel = api.cancel();
        let interrupted = || cancel.borrow().is_some();
        install(
            &target,
            &staging,
            &entries,
            &interrupted,
            &put,
            &|| sync::commit(&top, id, &staged.0),
            api.command(),
        )?;
    }
    Ok(json!({
        "type": "change_new",
        "id": id,
        "title": created["title"].clone(),
        "state": created["state"].clone(),
        "dir": dir,
    }))
}

/// How many times an archive push answered `503` with `retry-after` is
/// sent again (D28).
const ARCHIVE_RETRIES: u32 = 3;

/// `change archive <id>` without `--local`: pushes the change directory as
/// the archived version, then writes the merged specs and the summary and
/// deletes the directory and its sync record. A rerun after the server
/// stored the archived version finishes the local step without pushing.
async fn archive(api: &Api, git: &Git, id: &str, no_fetch: bool) -> Result<Value> {
    let top = git.toplevel().await?;
    let _archiving = sync::archive_lock(&top)?;
    let _lock = sync::lock(&top, id)?;
    let entries = archived_entries(&top, id)?;
    let dir = format!("{CHANGES}/{id}");
    no_symlink(&top, &dir)?;
    if !entries.is_empty() {
        // Only a summary beside the directory it summarizes can be a
        // rerun killed after it wrote the summary (D20, D22).
        let summary = match entries.as_slice() {
            [entry] if entry.ends_with(".md") && top.join(&dir).is_dir() => {
                std::fs::read_to_string(top.join(entry))
                    .ok()
                    .and_then(|text| super::summary::read(&text, entry).ok())
                    .filter(|summary| summary.id == id)
                    .map(|summary| (entry.clone(), summary.version))
            }
            _ => None,
        };
        let Some((entry, named)) = summary else {
            return Err(already_archived(id, &entries));
        };
        return finish_summarized(api, &top, id, &dir, &entry, named)
            .await?
            .ok_or_else(|| already_archived(id, &entries));
    }
    let dir = locate(&top, id)?;
    let change = match api.get(&["changes", id], &[]).await {
        Ok(change) => data(change, api.command())?,
        Err(error) if HttpError::of(&error, 404).is_some() => bail!(
            "change archive failed: the GoodFlows server has no change {id}, so nothing was archived; create it with goodflows change new {id} --title <title>, or archive without the server with --local"
        ),
        Err(error) => return Err(error),
    };
    let rows = every_page(api, &["changes", id, "versions"], Vec::new()).await?;
    let state = &change["state"];
    let building = matches!(state.as_str(), Some("in_progress" | "in_review"));
    if let Some(row) = latest_archived(&rows) {
        let number = row["version"].as_u64().unwrap_or_default();
        let stored = fetch(api, id, number).await?;
        let local = hashes(&read_tree(&top.join(&dir), &dir)?);
        let wanted = stored.hashes();
        if local == wanted {
            if state == "abandoned" {
                bail!(
                    "change archive failed: the GoodFlows server says change {id} is abandoned, so nothing was archived; {dir}/ equals its archived version {number}, but an abandoned change is not archived. Move it back on the server first"
                );
            }
            let changed = super::changes::changed_since_stamp(git, &top, id).await?;
            let checked = super::changes::ready(&top, id, false, true, &changed)?;
            let read = read_change(&top, &dir, id)?;
            return leave_summary(api, &top, id, &dir, &read, &checked, number, row, &change);
        }
        if !building {
            let differ: Vec<String> = local
                .keys()
                .chain(wanted.keys())
                .filter(|path| local.get(*path) != wanted.get(*path))
                .cloned()
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect();
            bail!(
                "change archive failed: the GoodFlows server says change {id} is {} with archived version {number}, and {dir}/ differs from it in {}, so nothing was archived; a new archived version is stored only while the change is in_progress or in_review. To keep the archived version, move {dir}/ out of the checkout and run goodflows change pull {id} --version {number}, then goodflows change archive {id} again; to archive the local files, move the change back to in_progress on the server and archive again",
                quoted(state),
                listed(&differ)
            );
        }
    } else if !(building || state == "done") {
        bail!(
            "change archive failed: the GoodFlows server says change {id} is {}, so nothing was archived; a change is archived once it is in_progress or in_review, or done with no archived version. Start it on the server, or archive without the server with --local",
            quoted(state)
        );
    }
    board::specs_first(api, git, no_fetch).await?;
    let changed = super::changes::changed_since_stamp(git, &top, id).await?;
    let checked = super::changes::ready(&top, id, false, false, &changed)?;
    let read = read_change(&top, &dir, id)?;
    let source = source(git, &top, &dir, &read.paths()).await?;
    // The server's latest version, read just before sending (D3).
    let latest = data(api.get(&["changes", id], &[]).await?, api.command())?;
    let mut body = read.listing();
    body["source"] = source;
    body["base_version"] = json!(latest["version"].as_u64().unwrap_or(0));
    body["archive"] = json!(true);
    let stored = archive_push(api, &top, id, &dir, &body, &read)
        .await
        .map_err(|error| archive_refusal(error, id, &read))?;
    let stored = data(stored, api.command())?;
    let number = stored["version"].as_u64().ok_or_else(|| {
        anyhow!("change archive failed: the server's response has no version number, so nothing was changed here; run goodflows change archive {id} again, which finishes once the server holds the archived version")
    })?;
    leave_summary(
        api, &top, id, &dir, &read, &checked, number, &stored, &change,
    )
}

/// The newest archived version's row, if any.
fn latest_archived(rows: &[Value]) -> Option<&Value> {
    rows.iter()
        .filter(|row| row["archived"] == true)
        .max_by_key(|row| row["version"].as_u64())
}

/// Sends the archive push, again up to [`ARCHIVE_RETRIES`] times while the
/// server answers `503` with `retry-after`, that many seconds apart and at
/// most 10, then uploads the artifacts the server asks for and commits.
async fn archive_push(
    api: &Api,
    top: &Path,
    id: &str,
    dir: &str,
    body: &Value,
    read: &ChangeDir,
) -> Result<Value> {
    let mut cancel = api.cancel();
    let mut retries = 0;
    let (status, response) = loop {
        let sent = api
            .send(
                Method::POST,
                &["changes", id, "versions"],
                &[],
                Body::Json(body.clone()),
            )
            .await;
        let error = match sent {
            Ok(answer) => break answer,
            Err(error) => error,
        };
        match HttpError::of(&error, 503).and_then(|e| e.retry_after) {
            Some(seconds) if retries < ARCHIVE_RETRIES => {
                retries += 1;
                tokio::select! {
                    biased;
                    _ = cancel.wait_for(Option::is_some) => bail!("change archive interrupted; nothing was archived"),
                    _ = tokio::time::sleep(Duration::from_secs(seconds.min(10))) => {}
                }
            }
            _ => return Err(error),
        }
    };
    if status != 202 {
        return Ok(response);
    }
    let mut uploads = Uploads::default();
    let (_, response) = upload(api, &top.join(dir), id, body, read, response, &mut uploads).await?;
    Ok(response)
}

/// The server's refusal of an archive push, naming its reason.
fn archive_refusal(error: anyhow::Error, id: &str, read: &ChangeDir) -> anyhow::Error {
    let nothing = "so nothing was archived and the checkout is unchanged";
    let Some(http) = error.downcast_ref::<HttpError>() else {
        return anyhow!("{error:#}; nothing was archived and the checkout is unchanged");
    };
    if let Some(refused) = storage_refusal(http, id, read, "archive") {
        return anyhow!("{refused}; the checkout is unchanged");
    }
    let errors = &http.body["errors"];
    let message = match (http.status, errors["error"].as_str()) {
        (409, Some("version_conflict")) => format!(
            "change archive failed: version {} of {id} was stored after archive read the latest version (version_conflict), {nothing}; run goodflows change archive {id} again",
            quoted(&errors["latest_version"])
        ),
        (409, Some("archive_not_allowed")) => format!(
            "change archive failed: the GoodFlows server takes no archive push while change {id} is {} (archive_not_allowed), {nothing}; a change is archived while it is in_progress or in_review",
            quoted(&errors["state"])
        ),
        (409, Some("change_invalid")) => format!(
            "change archive failed: the GoodFlows server found errors in {id} against the project's specs (change_invalid), {nothing}; fix them, verify again and archive again:\n{}",
            board::problems(&errors["validation"])
        ),
        (409, Some("change_locked")) => format!(
            "change archive failed: the GoodFlows server says change {id} is {} and takes no push (change_locked), {nothing}",
            quoted(&errors["state"])
        ),
        (409, Some("change_archived")) => format!(
            "change archive failed: stored change {id} is done and archived (change_archived), {nothing}; pick a new id for new work"
        ),
        (422, _) if errors.get("files.qa-scenarios.md").is_some() => format!(
            "change archive failed: {CHANGES}/{id}/qa-scenarios.md differs from the approved version's, and the server archives only the approved scenarios unchanged, {nothing}; restore the approved qa-scenarios.md (goodflows change show {id} --version <approved> --file qa-scenarios.md), or get the change approved again"
        ),
        (422, _) if errors.get("files.verification.md").is_some() => format!(
            "change archive failed: {CHANGES}/{id}/verification.md is missing, {nothing}; run goodflows change verified {id}"
        ),
        _ => return anyhow!("{error:#}; nothing was archived and the checkout is unchanged"),
    };
    anyhow!(message)
}

/// An RFC 3339 time as UTC with whole seconds, `YYYY-MM-DDTHH:MM:SSZ`.
fn utc(time: &Value) -> Option<String> {
    let seconds = time.as_str().and_then(unix_seconds)?;
    let (year, month, day) = crate::retention::civil_from_days(seconds.div_euclid(86_400));
    let rest = seconds.rem_euclid(86_400);
    Some(format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    ))
}

/// The local step of a server archive for archived version `number`
/// (`row` carrying its `pushed_at`): checks the directory still holds
/// exactly `read` (D27), then writes the merged specs and the summary and
/// deletes the directory and the sync record.
#[allow(clippy::too_many_arguments)]
fn leave_summary(
    api: &Api,
    top: &Path,
    id: &str,
    dir: &str,
    read: &ChangeDir,
    checked: &super::changes::Checked,
    number: u64,
    row: &Value,
    change: &Value,
) -> Result<Value> {
    let archived_at = utc(&row["pushed_at"]).ok_or_else(|| {
        anyhow!("change archive failed: the server's archived version {number} of {id} has no readable pushed_at, so the summary cannot be named and the checkout is unchanged; run goodflows change archive {id} again")
    })?;
    let text = std::fs::read_to_string(top.join(dir).join("change.md")).unwrap_or_default();
    let links = super::changes::front_matter(&text, "", &mut Vec::new())
        .and_then(|fields| fields.get("links").cloned())
        .filter(|links| !links.is_null());
    let title: String = change["title"]
        .as_str()
        .unwrap_or(id)
        .chars()
        .take(super::summary::MAX_TITLE_CHARS)
        .collect();
    let summary = super::summary::render(
        id,
        &title,
        api.project(),
        number,
        &archived_at,
        &checked.capabilities(),
        links.as_ref(),
    );
    let path = format!("{ARCHIVE}/{}-{id}.md", &archived_at[..10]);
    super::summary::read(&summary, &path).map_err(|error| {
        anyhow!("change archive failed: the summary of {id} would not be valid ({error:#}), so the checkout is unchanged; archived version {number} is on the server")
    })?;
    let now = hashes(&read_tree(&top.join(dir), dir)?);
    if now != read.hashes() {
        bail!(
            "change archive failed: {dir}/ changed after archive read it, so the checkout is unchanged; run goodflows change archive {id} again, which stores the files as they are now while the change is in_progress or in_review"
        );
    }
    let cancel = api.cancel();
    let specs = super::changes::land(
        top,
        checked,
        &[(path.clone(), summary)],
        &|| cancel.borrow().is_some(),
        || remove_change(top, id, dir),
        &format!(
            "the GoodFlows server holds archived version {number} of {id} and the checkout is as it was; run goodflows change archive {id} again to finish it"
        ),
    )?;
    Ok(json!({
        "type": "change_archive",
        "id": id,
        "version": number,
        "path": path,
        "specs": specs,
    }))
}

/// Deletes the change directory and its sync record, both or neither.
fn remove_change(top: &Path, id: &str, dir: &str) -> Result<()> {
    let staging = top.join(format!("goodflows/.archive-{id}-{}", std::process::id()));
    std::fs::rename(top.join(dir), &staging).with_context(|| format!("could not remove {dir}"))?;
    if let Err(error) = sync::remove(top, id) {
        let _ = std::fs::rename(&staging, top.join(dir));
        return Err(error);
    }
    let _ = std::fs::remove_dir_all(&staging);
    Ok(())
}

/// A rerun killed after it wrote the summary `entry` naming version
/// `named`: when that is the server's newest archived version and each
/// file left in `dir` equals that version's, deletes them and the sync
/// record. `None` when that does not hold, so the caller refuses.
async fn finish_summarized(
    api: &Api,
    top: &Path,
    id: &str,
    dir: &str,
    entry: &str,
    named: u64,
) -> Result<Option<Value>> {
    let rows = every_page(api, &["changes", id, "versions"], Vec::new()).await?;
    if latest_archived(&rows).and_then(|row| row["version"].as_u64()) != Some(named) {
        return Ok(None);
    }
    let wanted = fetch(api, id, named).await?.hashes();
    let left = hashes(&read_tree(&top.join(dir), dir)?);
    if left
        .iter()
        .any(|(path, hash)| wanted.get(path) != Some(hash))
    {
        return Ok(None);
    }
    let change = data(api.get(&["changes", id], &[]).await?, api.command())?;
    if change["state"] == "abandoned" {
        bail!(
            "change archive failed: the GoodFlows server says change {id} is abandoned, so nothing was archived; {dir}/ and {entry} name its archived version {named}, but an abandoned change is not archived. Move it back on the server first"
        );
    }
    remove_change(top, id, dir)?;
    Ok(Some(json!({
        "type": "change_archive",
        "id": id,
        "version": named,
        "path": entry,
        "specs": [],
    })))
}

/// A file pull writes: text from the version, the bytes of a checked
/// download, or a local file kept as it is.
enum Entry {
    Text(String),
    Copy(PathBuf),
    /// A hard link to the local file, so it keeps its inode and times;
    /// a copy where the file system cannot link.
    Link(PathBuf),
}

fn put(path: &Path, entry: &Entry) -> std::io::Result<()> {
    match entry {
        Entry::Text(text) => std::fs::write(path, text),
        Entry::Copy(source) => std::fs::copy(source, path).map(|_| ()),
        Entry::Link(source) => {
            std::fs::hard_link(source, path).or_else(|_| std::fs::copy(source, path).map(|_| ()))
        }
    }
}

/// Replaces `target` with a directory of exactly `files`, or leaves it as
/// it was. The new directory is written in `staging`, outside
/// `goodflows/changes/`, and swapped in with two renames; a failure or an
/// interruption at any step puts the old directory back.
fn install(
    target: &Path,
    staging: &Path,
    files: &BTreeMap<String, Entry>,
    interrupted: &dyn Fn() -> bool,
    write: &dyn Fn(&Path, &Entry) -> std::io::Result<()>,
    finish: &dyn Fn() -> Result<()>,
    command: &str,
) -> Result<()> {
    let shown = staging.display();
    let new = staging.join("new");
    let old = staging.join("old");
    let had = target.symlink_metadata().is_ok();
    let stop = || anyhow!("{command} interrupted; nothing was written");
    let written = (|| -> Result<()> {
        if staging.symlink_metadata().is_ok() {
            std::fs::remove_dir_all(staging)?;
        }
        std::fs::create_dir(staging)?;
        std::fs::create_dir(&new)?;
        for (path, entry) in files {
            if interrupted() {
                return Err(stop());
            }
            let file = new.join(path);
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent)?;
            }
            write(&file, entry)?;
        }
        if interrupted() {
            return Err(stop());
        }
        if had {
            std::fs::rename(target, &old)?;
        }
        Ok(())
    })();
    if let Err(error) = written {
        let _ = std::fs::remove_dir_all(staging);
        return Err(error.context(format!("{command} failed; nothing was written")));
    }
    let restore = |error: anyhow::Error| -> anyhow::Error {
        if had {
            if let Err(undo) = std::fs::rename(&old, target) {
                return anyhow!(
                    "{command} failed ({error:#}) and could not put the local files back ({undo}); they are in {}",
                    old.display()
                );
            }
        }
        let _ = std::fs::remove_dir_all(staging);
        error.context(format!("{command} failed; nothing was written"))
    };
    if let Err(error) = std::fs::rename(&new, target) {
        return Err(restore(anyhow!(
            "could not move the new files into place: {error}"
        )));
    }
    // The sync record moves into place last, with one rename.
    let finished = if interrupted() { Err(stop()) } else { finish() };
    if let Err(cause) = finished {
        if let Err(error) = std::fs::rename(target, staging.join("undone")) {
            return Err(anyhow!(
                "{command} stopped after writing ({cause:#}) and could not undo it ({error}); the local files are in {shown}/old"
            ));
        }
        return Err(restore(cause));
    }
    let _ = std::fs::remove_dir_all(staging);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn tree(dir: &Path) -> BTreeMap<String, Vec<u8>> {
        read_tree(dir, "dir")
            .unwrap()
            .into_iter()
            .map(|(path, local)| match local {
                Local::Text(bytes) => (path, bytes),
                Local::Artifact { .. } => unreachable!("no artifacts here"),
            })
            .collect()
    }

    fn setup() -> (tempfile::TempDir, BTreeMap<String, Entry>) {
        let top = tempfile::tempdir().unwrap();
        let target = top.path().join("goodflows/changes/add-login");
        std::fs::create_dir_all(target.join("specs/auth")).unwrap();
        std::fs::write(target.join("change.md"), "old change\n").unwrap();
        std::fs::write(target.join("specs/auth/spec.md"), "old delta\n").unwrap();
        std::fs::write(target.join("verification.md"), "local only\n").unwrap();
        let files = BTreeMap::from([
            ("change.md".to_owned(), "new change\n".to_owned()),
            ("qa-scenarios.md".to_owned(), "new qa\n".to_owned()),
            ("specs/auth/spec.md".to_owned(), "new delta\n".to_owned()),
            ("specs/roles/spec.md".to_owned(), "new roles\n".to_owned()),
        ]);
        let files = files
            .into_iter()
            .map(|(path, text)| (path, Entry::Text(text)))
            .collect();
        (top, files)
    }

    #[test]
    fn a_write_failure_after_the_first_file_leaves_the_directory_as_it_was() {
        let (top, files) = setup();
        let target = top.path().join("goodflows/changes/add-login");
        let staging = top.path().join("goodflows/.pull-add-login-1");
        let before = tree(&target);
        for fail_at in 1..files.len() {
            let calls = Cell::new(0);
            let error = install(
                &target,
                &staging,
                &files,
                &|| false,
                &|path, entry| {
                    calls.set(calls.get() + 1);
                    if calls.get() > fail_at {
                        return Err(std::io::Error::other("disk full"));
                    }
                    put(path, entry)
                },
                &|| Ok(()),
                "change pull",
            )
            .unwrap_err();
            assert!(format!("{error:#}").contains("disk full"), "{error:#}");
            assert_eq!(tree(&target), before, "failing write {}", fail_at + 1);
            assert!(!staging.exists());
        }
    }

    #[test]
    fn an_interruption_at_any_step_leaves_the_directory_as_it_was() {
        let (top, files) = setup();
        let target = top.path().join("goodflows/changes/add-login");
        let staging = top.path().join("goodflows/.pull-add-login-1");
        let before = tree(&target);
        // One check before each file, one before the swap, one after it.
        for at in 0..files.len() + 2 {
            let checks = Cell::new(0);
            let interrupted = || {
                checks.set(checks.get() + 1);
                checks.get() > at
            };
            let error = install(
                &target,
                &staging,
                &files,
                &interrupted,
                &put,
                &|| Ok(()),
                "change pull",
            )
            .unwrap_err();
            assert!(format!("{error:#}").contains("interrupted"), "{error:#}");
            assert_eq!(tree(&target), before, "interrupted at check {at}");
            assert!(!staging.exists());
        }
    }

    #[test]
    fn a_sync_record_that_cannot_be_written_leaves_the_directory_as_it_was() {
        let (top, files) = setup();
        let target = top.path().join("goodflows/changes/add-login");
        let staging = top.path().join("goodflows/.pull-add-login-1");
        let before = tree(&target);
        let error = install(
            &target,
            &staging,
            &files,
            &|| false,
            &put,
            &|| Err(anyhow!("record disk full")),
            "change pull",
        )
        .unwrap_err();
        assert!(
            format!("{error:#}").contains("record disk full"),
            "{error:#}"
        );
        assert_eq!(tree(&target), before);
        assert!(!staging.exists());
    }

    #[test]
    fn install_writes_exactly_the_version() {
        let (top, files) = setup();
        let target = top.path().join("goodflows/changes/add-login");
        let staging = top.path().join("goodflows/.pull-add-login-1");
        install(
            &target,
            &staging,
            &files,
            &|| false,
            &put,
            &|| Ok(()),
            "change pull",
        )
        .unwrap();
        let expected: BTreeMap<String, Vec<u8>> = files
            .iter()
            .map(|(p, e)| match e {
                Entry::Text(t) => (p.clone(), t.clone().into_bytes()),
                Entry::Copy(_) | Entry::Link(_) => unreachable!(),
            })
            .collect();
        assert_eq!(tree(&target), expected);
        assert!(!staging.exists());
        let fresh = top.path().join("goodflows/changes/add-new");
        install(
            &fresh,
            &staging,
            &files,
            &|| false,
            &put,
            &|| Ok(()),
            "change pull",
        )
        .unwrap();
        assert_eq!(tree(&fresh), expected);
    }

    #[test]
    fn push_and_pull_accept_the_same_change_files() {
        for path in [
            "change.md",
            "qa-scenarios.md",
            "verification.md",
            "specs/auth/spec.md",
            "specs/area/name/spec.md",
        ] {
            assert!(change_file(path), "{path}");
        }
        for path in [
            "notes.txt",
            "/change.md",
            "specs/spec.md",
            "specs//spec.md",
            "specs/./spec.md",
            "specs/../spec.md",
            "specs/auth/../../x/spec.md",
            "specs/Auth/spec.md",
            "specs/auth/other.md",
            "./change.md",
            "specs/auth/spec.md/",
        ] {
            assert!(!change_file(path), "{path}");
        }
    }

    #[test]
    fn push_and_pull_accept_the_same_artifact_paths() {
        for path in [
            "artifacts/a.png",
            "artifacts/bug/Error_1.png",
            "artifacts/v1.0-final.webm",
        ] {
            assert!(artifact_path(path), "{path}");
        }
        let long = format!(
            "artifacts/{}",
            "a".repeat(MAX_ARTIFACT_PATH - ARTIFACTS.len() + 1)
        );
        for path in [
            "artifacts/",
            "artifacts",
            "artifacts/.DS_Store",
            "artifacts/bad name.png",
            "artifacts//a.png",
            "artifacts/./a.png",
            "artifacts/../a.png",
            "artifacts/a/",
            "/artifacts/a.png",
            "artifacts/é.png",
            long.as_str(),
        ] {
            assert!(!artifact_path(path), "{path}");
        }
        assert!(artifact_path(&long[..MAX_ARTIFACT_PATH]));
    }

    #[test]
    fn paths_and_folders_equal_ignoring_case_clash() {
        assert_eq!(
            case_clashes([
                "artifacts/Login.png",
                "artifacts/login.png",
                "artifacts/x.png"
            ]),
            ["artifacts/Login.png", "artifacts/login.png"]
        );
        assert_eq!(
            case_clashes([
                "artifacts/Bug/a.png",
                "artifacts/bug/b.png",
                "artifacts/bug/c.png"
            ]),
            [
                "artifacts/Bug/a.png",
                "artifacts/bug/b.png",
                "artifacts/bug/c.png"
            ]
        );
        assert!(case_clashes([
            "artifacts/bug/a.png",
            "artifacts/bug/b.png",
            "artifacts/BUGS.png"
        ])
        .is_empty());
    }

    #[test]
    fn expiry_times_read_as_rfc_3339() {
        assert_eq!(unix_seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(unix_seconds("2026-11-30T10:00:00Z"), Some(1_796_032_800));
        assert_eq!(
            unix_seconds("2026-11-30T12:00:00.123+02:00"),
            Some(1_796_032_800)
        );
        assert_eq!(unix_seconds("2026-11-30"), None);
        assert!(expired(&json!("2000-01-01T00:00:00Z")));
        assert!(!expired(&json!("2999-01-01T00:00:00Z")));
        assert!(!expired(&Value::Null));
    }

    #[test]
    fn push_asks_for_fresh_links_after_ten_minutes_or_once_the_push_expires() {
        let later = json!("2999-01-01T00:00:00Z");
        let past = json!("2000-01-01T00:00:00Z");
        assert!(!needs_fresh_links(Duration::ZERO, &later, false));
        assert!(!needs_fresh_links(Duration::from_secs(599), &later, false));
        // Links are signed for 900 seconds; push renews them well before.
        assert!(needs_fresh_links(Duration::from_secs(600), &later, false));
        assert!(needs_fresh_links(Duration::from_secs(600), &later, true));
        assert!(needs_fresh_links(Duration::ZERO, &past, false));
        // With the local clock ahead of the server's, expires_at no longer
        // counts, so push PUTs instead of asking again and again.
        assert!(!needs_fresh_links(Duration::ZERO, &past, true));
    }

    fn sha(bytes: &[u8]) -> String {
        markdown::sha256_hex(bytes)
    }

    fn text(t: &str) -> Local {
        Local::Text(t.as_bytes().to_vec())
    }

    fn artifact(bytes: &[u8]) -> Local {
        Local::Artifact {
            size: bytes.len() as u64,
            sha256: sha(bytes),
        }
    }

    fn base_of(version: u64, files: &[(&str, &[u8])]) -> Base {
        Base {
            version,
            hashes: files.iter().map(|(p, b)| (p.to_string(), sha(b))).collect(),
        }
    }

    fn contents(number: u64, files: &[(&str, &str)], artifacts: &[(&str, &[u8])]) -> Contents {
        Contents {
            number,
            files: files
                .iter()
                .map(|(p, t)| (p.to_string(), t.to_string()))
                .collect(),
            artifacts: artifacts
                .iter()
                .map(|(p, b)| {
                    let listed = Listed {
                        path: p.to_string(),
                        size: b.len() as u64,
                        sha256: sha(b),
                    };
                    (p.to_string(), listed)
                })
                .collect(),
        }
    }

    /// What `plan_merge` writes at each path, as `keep`, `text:<text>` or
    /// `download:<sha256>`, and the conflicted paths.
    fn merged(
        base: &Base,
        base_texts: &[(&str, &str)],
        local: Vec<(&str, Local)>,
        latest: &Contents,
    ) -> (BTreeMap<String, String>, Vec<String>) {
        let texts = base_texts
            .iter()
            .map(|(p, t)| (p.to_string(), t.to_string()))
            .collect();
        let local = local.into_iter().map(|(p, l)| (p.to_string(), l)).collect();
        let (plan, conflicted) = plan_merge(base, &texts, &local, latest);
        let plan = plan
            .into_iter()
            .map(|(path, planned)| {
                let shown = match planned {
                    Planned::Keep => "keep".to_owned(),
                    Planned::Text(t) => format!("text:{t}"),
                    Planned::Remote(a) => format!("download:{}", a.sha256),
                };
                (path, shown)
            })
            .collect();
        (plan, conflicted)
    }

    fn plan(entries: &[(&str, &str)]) -> BTreeMap<String, String> {
        entries
            .iter()
            .map(|(p, s)| (p.to_string(), s.to_string()))
            .collect()
    }

    #[test]
    fn a_text_file_deleted_locally_and_edited_on_the_server_is_kept_edited_and_conflicted() {
        let base = base_of(1, &[("change.md", b"a\n"), ("verification.md", b"v\n")]);
        let latest = contents(2, &[("change.md", "a\n"), ("verification.md", "v2\n")], &[]);
        let (plan_, conflicted) = merged(
            &base,
            &[("change.md", "a\n"), ("verification.md", "v\n")],
            vec![("change.md", text("a\n"))],
            &latest,
        );
        assert_eq!(
            plan_,
            plan(&[("change.md", "keep"), ("verification.md", "text:v2\n")])
        );
        assert_eq!(conflicted, ["verification.md"]);
    }

    #[test]
    fn a_file_deleted_on_both_sides_stays_deleted() {
        let base = base_of(1, &[("change.md", b"a\n"), ("verification.md", b"v\n")]);
        let latest = contents(2, &[("change.md", "a\n")], &[]);
        let (plan_, conflicted) = merged(
            &base,
            &[("change.md", "a\n"), ("verification.md", "v\n")],
            vec![("change.md", text("a\n"))],
            &latest,
        );
        assert_eq!(plan_, plan(&[("change.md", "keep")]));
        assert!(conflicted.is_empty());
    }

    #[test]
    fn a_text_file_added_on_both_sides_merges_against_an_empty_base() {
        let base = base_of(1, &[("change.md", b"a\n")]);
        // The same text on both sides is clean.
        let latest = contents(
            2,
            &[("change.md", "a\n"), ("verification.md", "same\n")],
            &[],
        );
        let (plan_, conflicted) = merged(
            &base,
            &[("change.md", "a\n")],
            vec![
                ("change.md", text("a\n")),
                ("verification.md", text("same\n")),
            ],
            &latest,
        );
        assert_eq!(
            plan_,
            plan(&[("change.md", "keep"), ("verification.md", "keep")])
        );
        assert!(conflicted.is_empty());

        // Different text on both sides conflicts, with both sides kept.
        let latest = contents(
            2,
            &[("change.md", "a\n"), ("verification.md", "theirs\n")],
            &[],
        );
        let (plan_, conflicted) = merged(
            &base,
            &[("change.md", "a\n")],
            vec![
                ("change.md", text("a\n")),
                ("verification.md", text("mine\n")),
            ],
            &latest,
        );
        assert_eq!(conflicted, ["verification.md"]);
        let written = &plan_["verification.md"];
        assert!(
            written.contains("mine\n")
                && written.contains("theirs\n")
                && merge::has_markers(written),
            "{written}"
        );
    }

    #[test]
    fn a_first_push_meeting_another_version_1_merges_against_an_empty_base() {
        let base = base_of(0, &[]);
        let latest = contents(
            1,
            &[("change.md", "theirs\n"), ("qa-scenarios.md", "qa\n")],
            &[],
        );
        let (plan_, conflicted) = merged(
            &base,
            &[],
            vec![
                ("change.md", text("mine\n")),
                ("qa-scenarios.md", text("qa\n")),
            ],
            &latest,
        );
        assert_eq!(conflicted, ["change.md"]);
        assert!(plan_["change.md"].contains("mine\n") && plan_["change.md"].contains("theirs\n"));
        assert_eq!(plan_["qa-scenarios.md"], "keep");
    }

    #[test]
    fn an_artifact_deleted_on_one_side_and_changed_on_the_other_keeps_the_changed_file() {
        let base = base_of(1, &[("artifacts/a.png", b"a"), ("artifacts/b.png", b"b")]);
        // a.png: deleted locally, changed on the server. b.png: changed
        // locally, deleted on the server.
        let latest = contents(2, &[], &[("artifacts/a.png", b"a2")]);
        let (plan_, conflicted) = merged(
            &base,
            &[],
            vec![("artifacts/b.png", artifact(b"b2"))],
            &latest,
        );
        assert_eq!(
            plan_,
            plan(&[
                ("artifacts/a.png", &format!("download:{}", sha(b"a2"))),
                ("artifacts/b.png", "keep"),
            ])
        );
        assert_eq!(conflicted, ["artifacts/a.png", "artifacts/b.png"]);
    }
}
