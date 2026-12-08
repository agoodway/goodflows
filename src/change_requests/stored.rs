//! Stored changes: `goodflows change push`, `list`, `show`, `pull`,
//! `versions` and `delete`, which mirror a `goodflows/changes/<id>/`
//! directory on the GoodFlows server and bring a stored version back.
//!
//! The repository owns a change; the server keeps every pushed version.
//! Push sends the directory's text files as they are on disk with the
//! commit, branch and dirty flag they came from, and declares the files
//! under `artifacts/`, uploading the bytes the server does not have yet.
//! Pull writes a whole version or nothing, checks every downloaded
//! artifact against the version's listing, and never writes outside the
//! change directory or through a symlink. Presigned links are bearer
//! credentials, so no message or event ever holds one.

use super::api::{data, explain_conflict, presigned, quoted, Api, Body, HttpError};
use super::changes::{
    archived_id, capability_name, check, front_matter, links, ChangeCommand, StoredStatus, CHANGES,
};
use super::git::Git;
use super::{markdown, verify_run, COMMIT_RETRIES};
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
        _ => unreachable!("offline change commands run in changes::change"),
    };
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
    let api = Api::new(reporting, name, cancel)?;
    let git = Git::new(api.token_env());
    let event = match command {
        ChangeCommand::Push { id } => Some(push(&api, &git, id).await?),
        ChangeCommand::List { status } => Some(list(&api, *status).await?),
        ChangeCommand::Show { id, version, file } => {
            show(&api, id, *version, file.as_deref()).await?
        }
        ChangeCommand::Pull { id, version, force } => {
            Some(pull(&api, &git, id, *version, *force).await?)
        }
        ChangeCommand::Versions { id } => Some(versions(&api, id).await?),
        ChangeCommand::Delete { id, .. } => Some(delete(&api, id).await?),
        _ => unreachable!(),
    };
    if let Some(event) = event {
        output.emit(event).await?;
    }
    Ok(0)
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
fn no_symlink(top: &Path, relative: &str) -> Result<()> {
    let is_link = top
        .join(relative)
        .symlink_metadata()
        .is_ok_and(|m| m.file_type().is_symlink());
    if is_link {
        bail!("{relative} is a symlink; stored change commands do not follow symlinks, so nothing was sent or written. Replace it with the real directory or file and run the command again");
    }
    Ok(())
}

/// The archive directories of `id`, `goodflows/changes/archive/<date>-<id>`.
fn archived_dirs(top: &Path, id: &str) -> Result<Vec<String>> {
    for relative in ["goodflows", CHANGES, ARCHIVE] {
        no_symlink(top, relative)?;
    }
    let mut found = Vec::new();
    for entry in std::fs::read_dir(top.join(ARCHIVE)).into_iter().flatten() {
        let entry = entry.context("could not read goodflows/changes/archive")?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if archived_id(&name).as_deref() != Some(id) {
            continue;
        }
        let relative = format!("{ARCHIVE}/{name}");
        no_symlink(top, &relative)?;
        if entry.path().is_dir() {
            found.push(relative);
        }
    }
    found.sort();
    Ok(found)
}

/// The directory push reads for `id`, relative to the top level, and
/// whether it is archived.
pub(super) fn locate(top: &Path, id: &str) -> Result<(String, bool)> {
    let archived = archived_dirs(top, id)?;
    let active = format!("{CHANGES}/{id}");
    no_symlink(top, &active)?;
    if top.join(&active).symlink_metadata().is_ok() {
        if !archived.is_empty() {
            bail!(
                "{active} is a new change, but {} already archived change {id}; each stored id is one change, so pick a new id for the new change",
                listed(&archived)
            );
        }
        if !top.join(&active).is_dir() {
            bail!("{active} is not a directory, so nothing was sent; move the file away and put change {id} in a directory there");
        }
        return Ok((active, false));
    }
    match archived.as_slice() {
        [] => bail!("there is no change {id}: neither {active}/ nor {ARCHIVE}/<date>-{id}/ exists; check the id, or run goodflows change pull {id} to fetch a stored change"),
        [one] => Ok((one.clone(), true)),
        several => bail!(
            "several archived directories are change {id}: {}; keep only one to push it",
            listed(several)
        ),
    }
}

/// A file of a change directory as read from disk.
#[derive(Debug, PartialEq)]
enum Local {
    /// A file outside `artifacts/`, with its bytes.
    Text(Vec<u8>),
    /// A file under `artifacts/`, hashed without keeping its bytes.
    Artifact { size: u64, sha256: String },
}

/// Every file under `dir`, by path relative to it. Fails naming every
/// symlink.
fn read_tree(dir: &Path, shown: &str) -> Result<BTreeMap<String, Local>> {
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
struct Declared {
    path: String,
    size: u64,
    sha256: String,
    content_type: &'static str,
}

/// What push sends of a change directory.
struct ChangeDir {
    /// The text files, by path.
    files: BTreeMap<String, String>,
    /// The artifacts, by path.
    artifacts: Vec<Declared>,
}

impl ChangeDir {
    /// Every path of the directory, sorted.
    fn paths(&self) -> Vec<String> {
        let all = self
            .files
            .keys()
            .cloned()
            .chain(self.artifacts.iter().map(|a| a.path.clone()));
        all.collect::<BTreeSet<_>>().into_iter().collect()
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
fn read_change(top: &Path, dir: &str, id: &str, archived: bool) -> Result<ChangeDir> {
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
    if !archived {
        let (report, _) = check(top, id);
        if !report.errors.is_empty() {
            bail!(
                "change {id} has errors, so nothing was sent; fix them and push again (goodflows change validate {id} lists them):\n  {}",
                report.errors.join("\n  ")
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
    if archived {
        let shown = format!("{dir}/change.md");
        let text = files
            .get("change.md")
            .ok_or_else(|| {
                anyhow!("{dir} has no change.md; every change needs one, so nothing was sent. Restore it from git and push again")
            })?;
        let fields = front_matter(text, &shown, &mut Vec::new()).ok_or_else(|| {
            anyhow!("{shown} has no readable front matter; fix it and push again")
        })?;
        if fields["id"] != id {
            bail!(
                "{shown} is change {}, not {id}; fix its id and push again",
                quoted(&fields["id"])
            );
        }
        if let Some(problem) = links(&fields, &shown) {
            bail!("change {id} has errors, so nothing was sent; fix them and push again:\n  {problem}");
        }
    }
    Ok(ChangeDir { files, artifacts })
}

/// HEAD's commit (null before the first commit), the current branch (null
/// when detached), and whether the files at `paths` differ from what HEAD
/// tracks under `dir` in any way.
async fn source(git: &Git, top: &Path, dir: &str, paths: &[String]) -> Result<Value> {
    let commit = git
        .try_output(&["rev-parse", "--verify", "-q", "HEAD^{commit}"])
        .await
        .map(|sha| sha.trim().to_owned());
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
        507 => anyhow!(
            "change push failed: the project's artifact storage is full on the GoodFlows server, so nothing was stored; delete stored changes the project no longer needs, or ask an admin to raise the cap, then push {id} again"
        ),
        422 if errors["error"] == "artifact_size_mismatch" => {
            let digest = errors["sha256"].as_str().unwrap_or_default();
            let paths: Vec<String> = read
                .holding(digest)
                .iter()
                .map(|a| format!("{} ({} bytes)", a.path, a.size))
                .collect();
            anyhow!(
                "change push failed: the server stores SHA-256 {} with a size of {} bytes, which differs from {}; nothing was stored. Check those files and push {id} again",
                quoted(&errors["sha256"]),
                quoted(&errors["size"]),
                if paths.is_empty() { "the declared size".to_owned() } else { listed(&paths) }
            )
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

pub(super) async fn push(api: &Api, git: &Git, id: &str) -> Result<Value> {
    let top = git.toplevel().await?;
    let (dir, archived) = locate(&top, id)?;
    let read = read_change(&top, &dir, id, archived)?;
    let source = source(git, &top, &dir, &read.paths()).await?;
    let mut body = json!({"files": read.files, "source": source});
    if !read.artifacts.is_empty() {
        let artifacts: Vec<Value> = read
            .artifacts
            .iter()
            .map(|a| json!({"path": a.path, "size": a.size, "content_type": a.content_type, "sha256": a.sha256}))
            .collect();
        body["artifacts"] = json!(artifacts);
    }
    let sent = api
        .send(Method::POST, &["changes"], &[], Body::Json(body.clone()))
        .await
        .map_err(|error| refusal(error, id, &read));
    let (status, response) = match sent {
        Ok(sent) => sent,
        Err(error) => return Err(without_routes(api, error).await),
    };
    let (status, response, uploads) = if status == 202 {
        upload(api, &top.join(&dir), id, &body, &read, response).await?
    } else {
        (status, response, Uploads::default())
    };
    let mut stored = data(response, api.command())?;
    let version = stored["version"].as_u64().ok_or_else(|| {
        anyhow!("change push failed: the server's response has no version number; run goodflows change versions {id} to see what the server stored")
    })?;
    let replaced = stored["replaced_version"].take();
    if let Some(fields) = stored.as_object_mut() {
        fields.remove("duplicate");
        fields.remove("replaced_version");
    }
    Ok(json!({
        "type": "change_push",
        "id": id,
        "dir": dir,
        "files": read.files.keys().collect::<Vec<_>>(),
        "version": version,
        "status": if status == 201 { "created" } else { "unchanged" },
        "replaced_version": replaced,
        "change": stored,
        "source": source,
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
fn unix_seconds(t: &str) -> Option<i64> {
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
) -> Result<(u16, Value, Uploads)> {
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
    let mut sent = Uploads::default();
    let mut fetched = std::time::Instant::now();
    // Set when a fresh answer already looks expired: the local clock runs
    // ahead of the server's, so from then on only the links' age counts.
    let mut clock_ahead = false;
    while let Some(next) = queue.pop_front() {
        if needs_fresh_links(fetched.elapsed(), &pending["expires_at"], clock_ahead) {
            // Sending the same body again while the push is pending gives
            // fresh links for the digests still missing.
            let (status, response) = api
                .send(Method::POST, &["changes"], &[], Body::Json(body.clone()))
                .await
                .map_err(|error| refusal(error, id, read))?;
            if status != 202 {
                return Ok((status, response, sent));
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
    let (status, response) = commit(api, id, push_id).await?;
    Ok((status, response, sent))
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
async fn every_page(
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

async fn list(api: &Api, status: Option<StoredStatus>) -> Result<Value> {
    let status = status.map(super::name);
    let query = status.iter().map(|s| ("status", s.clone())).collect();
    let changes = match every_page(api, &["changes"], query).await {
        Ok(changes) => changes,
        Err(error) => return Err(without_routes(api, error).await),
    };
    Ok(json!({"type": "change_list", "status": status, "changes": changes}))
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
            let latest = version(api, id, None).await?;
            stored["change_requests"] = latest["change_requests"].clone();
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

async fn delete(api: &Api, id: &str) -> Result<Value> {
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
    Ok(json!({"type": "change_delete", "id": id, "deleted": true}))
}

/// A version's `[{path, text}]` files, refusing the whole version when
/// any path is not a change file or appears twice, or any file has no text.
fn version_files(files: &Value, id: &str, number: &Value) -> Result<BTreeMap<String, String>> {
    let files = files.as_array().ok_or_else(|| {
        anyhow!("change pull failed: the server's version of stored change {id} has no files, so nothing was written; check it with goodflows change show {id}")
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

async fn pull(api: &Api, git: &Git, id: &str, n: Option<u64>, force: bool) -> Result<Value> {
    let top = git.toplevel().await?;
    let archived = archived_dirs(&top, id)?;
    if !archived.is_empty() {
        bail!(
            "{} is the archived change {id}; pulling it would make it active again, so nothing was written. Read it there, or pick a new id for new work",
            listed(&archived)
        );
    }
    let dir = format!("{CHANGES}/{id}");
    no_symlink(&top, &dir)?;
    let target = top.join(&dir);
    let local = match target.symlink_metadata() {
        Err(_) => BTreeMap::new(),
        Ok(meta) if meta.is_dir() => read_tree(&target, &dir)?,
        Ok(_) => bail!(
            "{dir} is not a directory; nothing was written. Move the file away and pull again"
        ),
    };
    let stored = version(api, id, n).await?;
    let latest_status = if n.is_some() {
        &stored["latest_status"]
    } else {
        &stored["status"]
    };
    match latest_status.as_str() {
        Some("archived") => bail!(
            "stored change {id} is archived; pull refuses every version of an archived change, so nothing was written. Read it with goodflows change show {id}, or pick a new id for new work"
        ),
        Some(_) => {}
        None => bail!(
            "change pull failed: the server's response does not say whether stored change {id} is archived, so nothing was written; update the GoodFlows server, or read the change with goodflows change show {id}"
        ),
    }
    let number = &stored["version"];
    let files = version_files(&stored["files"], id, number)?;
    let artifacts = version_artifacts(&stored["artifacts"], api.command(), id, number)?;
    let matches = |path: &str, local: &Local| match local {
        Local::Text(bytes) => files.get(path).map(String::as_bytes) == Some(bytes.as_slice()),
        Local::Artifact { size, sha256 } => artifacts
            .get(path)
            .is_some_and(|a| a.size == *size && a.sha256 == *sha256),
    };
    let differ: Vec<&String> = local
        .iter()
        .filter(|(path, l)| !matches(path, l))
        .map(|(path, _)| path)
        .collect();
    if !differ.is_empty() && !force {
        bail!(
            "{dir} has files that differ from version {} or that it does not have: {}; nothing was written. Commit or move them, or pass --force to replace them",
            quoted(number),
            listed(differ)
        );
    }
    let deleted: Vec<&String> = local
        .keys()
        .filter(|p| !files.contains_key(*p) && !artifacts.contains_key(*p))
        .collect();
    let same = differ.is_empty() && local.len() == files.len() + artifacts.len();
    if !same {
        std::fs::create_dir_all(top.join(CHANGES))
            .with_context(|| format!("could not create {CHANGES}"))?;
        let pid = std::process::id();
        // Outside goodflows/changes/, so nothing reads it as a change.
        let scratch = Scratch(top.join(format!("goodflows/.pull-{id}-{pid}-artifacts")));
        let _ = std::fs::remove_dir_all(&scratch.0);
        std::fs::create_dir(&scratch.0)
            .with_context(|| format!("could not create {}", scratch.0.display()))?;
        let mut entries: BTreeMap<String, Entry> = files
            .iter()
            .map(|(path, text)| (path.clone(), Entry::Text(text.clone())))
            .collect();
        let client = transfer_client()?;
        let version_number = number.as_u64().ok_or_else(|| {
            anyhow!("change pull failed: the server's version of stored change {id} has no version number, so nothing was written; check it with goodflows change versions {id}")
        })?;
        for (i, artifact) in artifacts.values().enumerate() {
            let path = &artifact.path;
            if local.get(path).is_some_and(|l| matches(path, l)) {
                entries.insert(path.clone(), Entry::Copy(target.join(path)));
                continue;
            }
            let file = scratch.0.join(i.to_string());
            let mut sink = std::fs::File::create(&file)
                .with_context(|| format!("could not create {}", file.display()))?;
            download(api, &client, id, version_number, artifact, &mut sink).await?;
            entries.insert(path.clone(), Entry::Copy(file));
        }
        let staging = top.join(format!("goodflows/.pull-{id}-{pid}"));
        let cancel = api.cancel();
        let interrupted = || cancel.borrow().is_some();
        install(&target, &staging, &entries, &interrupted, &put)?;
    }
    Ok(json!({
        "type": "change_pull",
        "id": id,
        "version": number,
        "dir": dir,
        "files": files.keys().chain(artifacts.keys()).collect::<BTreeSet<_>>(),
        "deleted": deleted,
        "written": !same,
    }))
}

/// A file pull writes: text from the version, or the bytes of a checked
/// download or of a local artifact that already matches.
enum Entry {
    Text(String),
    Copy(PathBuf),
}

fn put(path: &Path, entry: &Entry) -> std::io::Result<()> {
    match entry {
        Entry::Text(text) => std::fs::write(path, text),
        Entry::Copy(source) => std::fs::copy(source, path).map(|_| ()),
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
) -> Result<()> {
    let shown = staging.display();
    let new = staging.join("new");
    let old = staging.join("old");
    let had = target.symlink_metadata().is_ok();
    let stop = || anyhow!("change pull interrupted; nothing was written");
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
        return Err(error.context("change pull failed; nothing was written"));
    }
    let restore = |error: anyhow::Error| -> anyhow::Error {
        if had {
            if let Err(undo) = std::fs::rename(&old, target) {
                return anyhow!(
                    "change pull failed ({error:#}) and could not put the local files back ({undo}); they are in {}",
                    old.display()
                );
            }
        }
        let _ = std::fs::remove_dir_all(staging);
        error.context("change pull failed; nothing was written")
    };
    if let Err(error) = std::fs::rename(&new, target) {
        return Err(restore(anyhow!(
            "could not move the new files into place: {error}"
        )));
    }
    if interrupted() {
        if let Err(error) = std::fs::rename(target, staging.join("undone")) {
            return Err(anyhow!(
                "change pull was interrupted after writing and could not undo it ({error}); the local files are in {shown}/old"
            ));
        }
        return Err(restore(stop()));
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
            let error = install(&target, &staging, &files, &|| false, &|path, entry| {
                calls.set(calls.get() + 1);
                if calls.get() > fail_at {
                    return Err(std::io::Error::other("disk full"));
                }
                put(path, entry)
            })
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
            let error = install(&target, &staging, &files, &interrupted, &put).unwrap_err();
            assert!(format!("{error:#}").contains("interrupted"), "{error:#}");
            assert_eq!(tree(&target), before, "interrupted at check {at}");
            assert!(!staging.exists());
        }
    }

    #[test]
    fn install_writes_exactly_the_version() {
        let (top, files) = setup();
        let target = top.path().join("goodflows/changes/add-login");
        let staging = top.path().join("goodflows/.pull-add-login-1");
        install(&target, &staging, &files, &|| false, &put).unwrap();
        let expected: BTreeMap<String, Vec<u8>> = files
            .iter()
            .map(|(p, e)| match e {
                Entry::Text(t) => (p.clone(), t.clone().into_bytes()),
                Entry::Copy(_) => unreachable!(),
            })
            .collect();
        assert_eq!(tree(&target), expected);
        assert!(!staging.exists());
        let fresh = top.path().join("goodflows/changes/add-new");
        install(&fresh, &staging, &files, &|| false, &put).unwrap();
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
}
