//! Goodflows changes: `goodflows change validate` and `change archive`.
//!
//! A change is a `goodflows/changes/<id>/` directory holding `change.md`,
//! whose `goodflows-change/2` front matter has the goals, the decisions and
//! what is left to the builder; requirement deltas in
//! `specs/<capability>/spec.md`; and `qa-scenarios.md`, the intent scenario
//! set. `change verified` records in `verification.md` which delta and file
//! contents the built change was verified against. Archiving refuses unless
//! that record still matches the checkout, then merges the deltas into
//! `goodflows/specs/` and moves the change to
//! `goodflows/changes/archive/YYYY-MM-DD-<id>/`.

use super::git::Git;
use super::markdown::{self, Invalid};
use super::stored::{artifact_path, case_clashes, hash_file};
use super::sync;
use crate::output::{visible, Output};
use anyhow::{bail, Context, Result};
use clap::Subcommand;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

const FORMAT: &str = "goodflows-change/2";
pub(super) const CHANGES: &str = "goodflows/changes";
const SPECS: &str = "goodflows/specs";
const KEYS: [&str; 11] = [
    "format",
    "id",
    "size",
    "door",
    "capabilities",
    "depends_on",
    "goals",
    "non_goals",
    "anti_goals",
    "decisions",
    "left_to_builder",
];

#[derive(Subcommand)]
pub enum ChangeCommand {
    /// Check goodflows changes: change.md, the spec deltas, the intent scenario set, and how they cite each other
    #[command(
        after_help = "Asks the GoodFlows server, which validates each change's files as a push of it would be
validated, against the project's specs snapshot. It first uploads the specs of the project's default
branch as change specs push does, unless the server already has that commit; --no-fetch skips the
upload. Before sending a change it runs change push's own checks (allowed files, artifact paths,
symlinks, conflict markers, goodflows-change/2 front matter with the directory's id, and links),
and sends nothing for a change that fails them. It sends at most 4 requests at once and reports in
the order of the ids. A validation answered 503 with retry-after is sent again up to 3 times; a
change the server could not validate is reported as not validated, naming --local. Uses the
config's [reporting] project, URL and key.

--local checks offline with this goodflows's copy of the rules and needs no config or key:
change.md's goodflows-change/2 front matter, every specs/<capability>/spec.md delta against
goodflows/specs/, and qa-scenarios.md. Every requirement must cite a goal or decision on a Refs:
line and be covered by a Must scenario; every decision the user made must be cited. Each
artifacts/<path>#sha256=<hex> citation in qa-scenarios.md must name a file under artifacts/ with
that SHA-256, and artifact paths must be ones change push accepts; TBD and TODO are not looked for
under artifacts/.

In both modes warnings flag likely over-specification and never fail it, it exits 1 when any
change has an error, and --json prints one change_validation event whose errors and warnings are
{path, message}, path being relative to the change directory or null. goodflows agents describes
the format.

Examples:
  goodflows change validate                   # every change except goodflows/changes/archive/
  goodflows change validate add-login         # one change
  goodflows change validate add-login --local # offline, without the server
  goodflows change validate --json            # every change's errors and warnings as JSON"
    )]
    Validate {
        /// Change ids under goodflows/changes/ (default: every change there except archive/)
        #[arg(value_name = "ID", value_parser = super::change_id)]
        ids: Vec<String>,
        /// Check offline without the server; sends no request and needs no config or key
        #[arg(long)]
        local: bool,
        /// Upload no specs snapshot; validate against the one the server has
        #[arg(long, conflicts_with = "local")]
        no_fetch: bool,
    },
    /// Record the delta and file contents a built change was verified against, in its verification.md
    #[command(
        after_help = "Run it after verifying the code against the change, once nothing is left to fix. Writes
goodflows/changes/<id>/verification.md (goodflows-verification/1): the merge base with --base, the
SHA-256 of each spec delta, and the SHA-256 of each file the branch changed since that merge base,
committed or not, outside goodflows/changes/ (null for a deleted file). An existing file keeps its
open list and its body; a new one starts with open: []. List findings left unresolved under open;
change archive refuses until open is empty and the hashes still match the checkout.

Examples:
  goodflows change verified add-login               # against origin/HEAD
  goodflows change verified add-login --base main   # against the local main branch
  goodflows change verified add-login --json        # print the recorded hashes as JSON"
    )]
    Verified {
        /// The change id under goodflows/changes/
        #[arg(value_name = "ID", value_parser = super::change_id)]
        id: String,
        /// The branch this one merges into; verification.md records its merge base with HEAD
        #[arg(long, value_name = "REV", default_value = "origin/HEAD")]
        base: String,
    },
    /// Push a verified change as its archived version, merge its deltas into goodflows/specs/ and leave a summary
    #[command(
        after_help = "Refuses, changing nothing, unless the GoodFlows server says the stored change is
in_progress or in_review, or done with no archived version, every delta merges into this
checkout's goodflows/specs/, every depends_on change is archived in this checkout (a dated
directory or summary under goodflows/changes/archive/), and its verification.md (written by change
verified) lists nothing open and still matches the checkout: the same delta contents, and the same
changed files with the same contents since its merge base. It does not check whether the local copy
is synced with the server. Before pushing it uploads the specs of the project's default branch as
change specs push does, unless the server already has that commit; --no-fetch skips the upload.

It then sends goodflows/changes/<id>/ as it is on disk, every file and artifact, as an archive push
named against the server's latest version; the server validates it, and refuses a qa-scenarios.md
other than the approved version's. A push answered 503 with retry-after is sent again up to 3 times.
Once the server stores the archived version, archive applies RENAMED, REMOVED, MODIFIED and then
ADDED requirements to goodflows/specs/<capability>/spec.md (dropping the Refs: lines), writes the
summary goodflows/changes/archive/<date>-<id>.md (format goodflows-change-summary/1, dated by the
archived version's pushed_at in UTC), and deletes the change directory and its sync record. Read the
archived change with goodflows change show <id> --version <N>. When the server already holds an
archived version equal to the directory, a rerun finishes these steps without pushing. An id
archived in this checkout is refused. Archive in the change's branch, before it merges.

Uses the config's [reporting] project, URL and key; --local skips the server, checks the change
offline as goodflows change validate does, needs neither, and moves the whole directory to
goodflows/changes/archive/<UTC date>-<id>/ instead of writing a summary.

Examples:
  goodflows change verified add-login         # after verifying the build
  goodflows change archive add-login          # push, merge and summarize add-login once the server has started it
  goodflows change archive add-login --local  # without the server, as gf-change-build --local does
  goodflows change archive add-login --json   # print the summary path, version and merged specs as JSON"
    )]
    Archive {
        /// The change id under goodflows/changes/
        #[arg(value_name = "ID", value_parser = super::change_id)]
        id: String,
        /// Skip the server; checks the change offline, sends no request and needs no config or key
        #[arg(long)]
        local: bool,
        /// Upload no specs snapshot; validate against the one the server has
        #[arg(long, conflicts_with = "local")]
        no_fetch: bool,
    },
    /// Move a stored change on the board; moving it to ready_for_agent approves the synced version
    #[command(
        after_help = "STATE is backlog, ready_for_human, ready_for_agent, in_progress or abandoned; the
change's change requests move it to in_review and done. Moving to ready_for_agent approves a version
under the project's scenarios.approver policy: the version the sync record names when the local copy
is synced (see goodflows change status), or --version N. Moves to ready_for_human and
ready_for_agent first upload the default branch's specs as change specs push does, unless the server
already has that commit; --no-fetch skips the upload. A move answered 503 with retry-after is sent
again up to 3 times.

Examples:
  goodflows change move add-login ready_for_human                      # ask a person to review it
  goodflows change move add-login ready_for_agent --note Approved   # approve the synced version
  goodflows change move add-login in_progress                          # start building it
  goodflows change move add-login abandoned --json                     # print the new state as JSON"
    )]
    Move {
        /// The stored change's id
        #[arg(value_name = "ID", value_parser = super::change_id)]
        id: String,
        /// The state to move it to
        #[arg(value_name = "STATE", value_parser = ["backlog", "ready_for_human", "ready_for_agent", "in_progress", "abandoned"])]
        state: String,
        /// Why, kept with the move: at most 4,000 characters
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
        /// The version to approve, whatever the local copy's sync state
        #[arg(long, value_name = "N", value_parser = clap::value_parser!(u64).range(1..))]
        version: Option<u64>,
        /// Upload no specs snapshot; the server checks against the one it has
        #[arg(long)]
        no_fetch: bool,
    },
    /// Edit a stored change's title, assignee, priority, tags or board position in one request
    #[command(
        group(clap::ArgGroup::new("fields").required(true).multiple(true)
            .args(["title", "assignee", "priority", "tags", "before", "after"])),
        after_help = "Sends only the fields given. --tags replaces the change's whole tag list with
existing tags of the project (goodflows change tags); --tags \"\" removes them all. Stores no
version and makes no move.

Examples:
  goodflows change set add-login --assignee ana@example.com --priority high  # assign it and raise it
  goodflows change set add-login --tags ui,backend      # exactly these two tags
  goodflows change set add-login --before pics          # place it right before pics on the board
  goodflows change set add-login --assignee none --json # unassign it; print the change as JSON"
    )]
    Set {
        /// The stored change's id
        #[arg(value_name = "ID", value_parser = super::change_id)]
        id: String,
        /// The new title
        #[arg(long, value_name = "TEXT")]
        title: Option<String>,
        /// A member's email, or none to unassign
        #[arg(long, value_name = "EMAIL")]
        assignee: Option<String>,
        /// none, low, medium, high or urgent
        #[arg(long, value_parser = ["none", "low", "medium", "high", "urgent"])]
        priority: Option<String>,
        /// Every tag the change should have, comma-separated
        #[arg(long, value_name = "TAGS")]
        tags: Option<String>,
        /// Place it directly before this change on the board
        #[arg(long, value_name = "ID", conflicts_with = "after")]
        before: Option<String>,
        /// Place it directly after this change on the board
        #[arg(long, value_name = "ID")]
        after: Option<String>,
    },
    /// List, create, rename, recolor and delete the project's tags
    #[command(after_help = "Examples:
  goodflows change tags list                    # every tag and its color
  goodflows change tags create ui --color blue  # a new tag
  goodflows change tags delete ui --yes         # remove it from every change and delete it")]
    Tags {
        #[command(subcommand)]
        command: TagsCommand,
    },
    /// List every recorded move of a stored change, newest first
    #[command(after_help = "Examples:
  goodflows change moves add-login         # who moved it, when, from where to where, and why
  goodflows change moves add-login --json  # every move as the server records it
  goodflows change move add-login backlog  # make one of a person's moves")]
    Moves {
        /// The stored change's id
        #[arg(value_name = "ID", value_parser = super::change_id)]
        id: String,
    },
    /// Upload the specs the server validates changes against
    #[command(after_help = "Examples:
  goodflows change specs push             # upload the default branch's specs
  goodflows change specs push --no-fetch  # use origin's branch as this checkout has it
  goodflows change specs push --json      # print the commit, file count and whether it was unchanged")]
    Specs {
        #[command(subcommand)]
        command: SpecsCommand,
    },
    /// Store the change's files on the GoodFlows server as a new version, merging in a newer version someone else pushed
    #[command(
        after_help = "Reads goodflows/changes/<id>/ as it is on disk, committed or not. The directory may hold
only change.md, specs/<capability>/spec.md, qa-scenarios.md, verification.md and files under
artifacts/, and no symlinks. Each artifact path segment must match [A-Za-z0-9][A-Za-z0-9._-]*, a
path is at most 512 bytes, and no two paths or folders may be equal ignoring case. change.md must
be goodflows-change/2 with id <id> and links that follow the rules, and no text file may hold
conflict markers. Other validation errors do not stop a push: the server validates every version
and checks it again when the change moves.
The push names the version the local copy came from (base_version), read from the sync record
.goodflows/changes/<id>.json, or, without a record on this branch, the newest of the 20 newest
versions equal to the local copy. When someone else pushed a newer version, push merges it into
the local files three ways, moves the sync record to it and exits 1 without pushing: status merged,
or conflicted with conflict markers in the files it names. Review the merge and push again.
Artifacts the server does not store yet are uploaded one at a time; running push again after a
failed upload uploads only what is still missing. Files that match the latest stored version are
reported unchanged. Create the change first with goodflows change new. Uses the config's
[reporting] project, URL and key.

Examples:
  goodflows change validate add-login         # check it first
  goodflows change push add-login             # store add-login's files as a new version
  goodflows change push add-login --json      # print the version, its status and the version it replaced"
    )]
    Push {
        /// The change id under goodflows/changes/
        #[arg(value_name = "ID", value_parser = super::change_id)]
        id: String,
    },
    /// Create a change on the GoodFlows server in Backlog and write its draft into goodflows/changes/<id>/
    #[command(
        after_help = "Creates the change on the server, then writes a goodflows-change/2 template change.md and a
template qa-scenarios.md into goodflows/changes/<id>/ and a sync record at version 0. Pushes
nothing. When the directory already exists, its files stay as they are. Fails, writing nothing,
when the server already has the id (change_exists).

Examples:
  goodflows change new add-login --title Login        # create add-login and its draft
  goodflows change new add-login --title Login --json # print the id, title, state and directory
  goodflows change push add-login                      # once its files validate, store version 1"
    )]
    New {
        /// The new change's id
        #[arg(value_name = "ID", value_parser = super::change_id)]
        id: String,
        /// The change's title on the server
        #[arg(long)]
        title: String,
    },
    /// Show whether each local change is in step with the server, and the server's state for it
    #[command(
        after_help = "Reports, for one change or every directory under goodflows/changes/ except archive/, its
sync state and the server's state, title, assignee, validity and approved version. The sync state
is synced, ahead (local edits), behind (a newer version on the server), diverged (both), untracked
(no sync record), unknown (the record names a version the server does not have) or not_on_server.
Reads the project's change list, one request per 200 changes, and makes no request per change
except one for each local id the list lacks. Exits 0 whatever the states are.

Examples:
  goodflows change status                     # every local change
  goodflows change status add-login           # one change
  goodflows change status --json              # every local change as JSON"
    )]
    Status {
        /// The change id (default: every change under goodflows/changes/ except archive/)
        #[arg(value_name = "ID", value_parser = super::change_id)]
        id: Option<String>,
    },
    /// List the project's stored changes with their state, title, assignee, priority, tags, latest version and linked change requests
    #[command(after_help = "Examples:
  goodflows change list --state backlog,in_progress  # changes in either state
  goodflows change list --tag ui --priority high,urgent  # urgent or high changes tagged ui
  goodflows change list --assignee none --sort rank  # unassigned changes in board order
  goodflows change list --json                       # every stored change as JSON")]
    List {
        /// Show only changes in these comma-separated states, such as backlog,ready_for_agent (default: all)
        #[arg(long, value_name = "STATES")]
        state: Option<String>,
        /// Show only changes assigned to this member's email, or none for unassigned ones
        #[arg(long, value_name = "EMAIL")]
        assignee: Option<String>,
        /// Show only changes that have every one of these comma-separated tags
        #[arg(long, value_name = "TAGS")]
        tag: Option<String>,
        /// Show only changes with one of these comma-separated priorities: none, low, medium, high, urgent
        #[arg(long, value_name = "PRIORITIES")]
        priority: Option<String>,
        /// The order: updated (newest first), rank (the board order) or priority
        #[arg(long, default_value = "updated", value_parser = ["updated", "rank", "priority"])]
        sort: String,
    },
    /// Show a stored change's state, approval, version, where it was pushed from, its linked change requests and its files
    #[command(after_help = "Examples:
  goodflows change show add-login                       # the latest version
  goodflows change show add-login --version 1           # version 1
  goodflows change show add-login --file change.md      # print one file of the latest version
  goodflows change show add-login --file artifacts/login.png   # one artifact's bytes; redirect them to a file")]
    Show {
        /// The stored change's id
        #[arg(value_name = "ID", value_parser = super::change_id)]
        id: String,
        /// The version to show (default: the latest)
        #[arg(long, value_name = "N", value_parser = clap::value_parser!(u64).range(1..))]
        version: Option<u64>,
        /// Print this file instead, such as qa-scenarios.md, or an artifact's bytes, such as artifacts/login.png (stdout must not be a terminal)
        #[arg(long, value_name = "PATH")]
        file: Option<String>,
    },
    /// Write a stored version into goodflows/changes/<id>/, merging local edits into it
    #[command(
        after_help = "Writes the version's files to goodflows/changes/<id>/ under the checkout's top level and
stages nothing. Files unchanged since the sync record (.goodflows/changes/<id>.json) are overwritten.
With local edits and a newer version, pull merges the two three ways: status merged, or conflicted
(exit 1) with conflict markers in the files it names. With local edits and a version that is not
newer, it refuses and lists the edited files. Without a sync record on this branch, the local copy
must equal one of the 20 newest versions, or pull refuses and lists the files that differ.
--force writes the version as it is and deletes local files it does not have; on a change with no
version it deletes the sync record and writes nothing. Downloads only the artifacts whose local file
is missing or differs, and checks each against the version's size and SHA-256 before writing
anything. Refuses a change that is done or has an archived version, unless --version is given and
the directory does not exist, and always refuses a checkout that has
goodflows/changes/archive/<date>-<id>/. A pull writes its whole result or nothing.

Examples:
  goodflows change pull add-login                       # the latest version
  goodflows change pull add-login --version 2 --force   # replace the local files with version 2
  goodflows change pull add-login --json                # print the written and deleted files as JSON"
    )]
    Pull {
        /// The stored change's id
        #[arg(value_name = "ID", value_parser = super::change_id)]
        id: String,
        /// The version to write (default: the latest)
        #[arg(long, value_name = "N", value_parser = clap::value_parser!(u64).range(1..))]
        version: Option<u64>,
        /// Write the version as it is, deleting local files it does not have
        #[arg(long)]
        force: bool,
    },
    /// List every stored version of a change, newest first, with its approval, validity and where it was pushed from
    #[command(after_help = "Examples:
  goodflows change versions add-login         # newest first; the latest is marked
  goodflows change versions add-login --json  # every version as JSON
  goodflows change show add-login --version 1 # one of them")]
    Versions {
        /// The stored change's id
        #[arg(value_name = "ID", value_parser = super::change_id)]
        id: String,
    },
    /// Delete a stored change and all its versions from the server; refused while a change request links it
    #[command(after_help = "Examples:
  goodflows change list                       # find the stored change ids
  goodflows change delete drop-me --yes       # delete every version of drop-me and its sync record
  goodflows change delete drop-me --yes --json # print the deleted id as JSON")]
    Delete {
        /// The stored change's id
        #[arg(value_name = "ID", value_parser = super::change_id)]
        id: String,
        /// Confirm the delete; without it nothing is sent and the command exits 2
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
pub enum TagsCommand {
    /// List every tag of the project with its color
    #[command(after_help = "Examples:
  goodflows change tags list                 # every tag, one line each
  goodflows change tags list --json          # every tag as JSON
  goodflows change set add-login --tags ui   # give a change one of them")]
    List,
    /// Create a tag
    #[command(after_help = "Examples:
  goodflows change tags create ui --color blue   # gray, red, orange, yellow, green, teal, blue, purple or pink
  goodflows change tags create backend           # gray
  goodflows change tags create ui --json         # print the tag as JSON")]
    Create {
        /// The tag's name: 1 to 50 characters, no commas
        name: String,
        /// The tag's color (default: gray)
        #[arg(long)]
        color: Option<String>,
    },
    /// Rename or recolor a tag; every change with it reads the new name and color
    #[command(
        group(clap::ArgGroup::new("edit").required(true).multiple(true).args(["new_name", "color"])),
        after_help = "Examples:
  goodflows change tags edit ui --name frontend          # rename it
  goodflows change tags edit ui --color teal             # recolor it
  goodflows change tags edit ui --name web --color red   # both at once"
    )]
    Edit {
        /// The tag's current name, matched ignoring case
        name: String,
        /// The new name
        #[arg(long = "name", value_name = "NEW")]
        new_name: Option<String>,
        /// The new color
        #[arg(long)]
        color: Option<String>,
    },
    /// Delete a tag and remove it from every change
    #[command(after_help = "Examples:
  goodflows change tags list                    # find the tag's name
  goodflows change tags delete ui --yes         # delete it
  goodflows change tags delete ui --yes --json  # print the deleted name as JSON")]
    Delete {
        /// The tag's name, matched ignoring case
        name: String,
        /// Confirm the delete; without it nothing is sent and the command exits 2
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand)]
pub enum SpecsCommand {
    /// Upload goodflows/specs/ at the tip of the project's default branch as the server's specs snapshot
    #[command(
        after_help = "Reads the project's default_branch from the server, fetches it from origin into
refs/remotes/origin/<branch>, and uploads every goodflows/specs/<capability>/spec.md at its tip with
the ids of the changes archived there. The current branch's specs are never uploaded. --no-fetch
uses refs/remotes/origin/<branch> as this checkout has it. change archive and the moves to
ready_for_human and ready_for_agent upload it themselves when the server lacks that commit.

Examples:
  goodflows change specs push              # upload the default branch's specs
  goodflows change specs push --no-fetch   # use origin's branch as this checkout has it
  goodflows change specs push --json       # print the commit, file count and whether it was unchanged"
    )]
    Push {
        /// Read refs/remotes/origin/<default branch> without fetching it
        #[arg(long)]
        no_fetch: bool,
    },
}

impl ChangeCommand {
    /// Whether the command talks to the server and so reads the config.
    pub fn stored(&self) -> bool {
        !matches!(
            self,
            Self::Validate { local: true, .. }
                | Self::Verified { .. }
                | Self::Archive { local: true, .. }
        )
    }
}

pub async fn change(command: &ChangeCommand, output: &Output) -> Result<u8> {
    let git = Git::new("GOODFLOWS_API_KEY");
    let top = git.toplevel().await?;
    match command {
        ChangeCommand::Validate { ids, .. } => {
            let ids = if ids.is_empty() {
                discover(&top)?
            } else {
                ids.clone()
            };
            let files: Vec<Value> = ids
                .iter()
                .map(|id| {
                    let (report, _) = check(&top, id);
                    let errors = located(id, &report.errors);
                    let warnings = located(id, &report.warnings);
                    validation(id, errors, warnings)
                })
                .collect();
            let ok = files.iter().all(|file| file["ok"] == true);
            output
                .emit(json!({"type": "change_validation", "ok": ok, "files": files}))
                .await?;
            Ok(if ok { 0 } else { 1 })
        }
        ChangeCommand::Archive { id, .. } => {
            let _archiving = sync::archive_lock(&top)?;
            let _lock = sync::lock(&top, id)?;
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_secs();
            let (year, month, day) = crate::retention::civil_from_days((secs / 86_400) as i64);
            let changed = changed_since_stamp(&git, &top, id).await?;
            let event = archive(
                &top,
                id,
                &format!("{year:04}-{month:02}-{day:02}"),
                &changed,
            )?;
            output.emit(event).await?;
            Ok(0)
        }
        ChangeCommand::Verified { id, base } => {
            let target = git
                .resolve(base)
                .await
                .context("pass --base with the branch this one merges into")?;
            let base = git.output(&["merge-base", "HEAD", &target]).await?;
            let base = base.trim();
            let changed = changed_files(&git, base).await?;
            output.emit(stamp(&top, id, base, &changed)?).await?;
            Ok(0)
        }
        _ => unreachable!("stored change commands run in stored::command"),
    }
}

/// The files that differ between `base` and the working tree, committed or
/// not, plus untracked files git does not ignore, outside `goodflows/changes/`.
async fn changed_files(git: &Git, base: &str) -> Result<Vec<String>> {
    let tracked = git
        .output(&[
            "diff",
            "--name-only",
            "--no-renames",
            "--no-relative",
            "-z",
            base,
            "--",
        ])
        .await?;
    let untracked = git
        .output(&[
            "ls-files",
            "--others",
            "--exclude-standard",
            "--full-name",
            "-z",
            "--",
            ":/",
        ])
        .await?;
    let paths: BTreeSet<String> = tracked
        .split('\0')
        .chain(untracked.split('\0'))
        .filter(|path| !path.is_empty() && !path.starts_with(&format!("{CHANGES}/")))
        .map(str::to_owned)
        .collect();
    Ok(paths.into_iter().collect())
}

/// The files the branch changed since the merge base `verification.md`
/// names, or none when the change has no readable `verification.md`.
pub(super) async fn changed_since_stamp(git: &Git, top: &Path, id: &str) -> Result<Vec<String>> {
    let dir = top.join(CHANGES).join(id);
    match read_stamp(&dir, &format!("{CHANGES}/{id}")) {
        Ok(Some(stamp)) => changed_files(git, &stamp.base).await,
        _ => Ok(Vec::new()),
    }
}

/// One change's entry of a `change_validation` event, `errors` and
/// `warnings` being complete `{path, message}` lists.
pub(super) fn validation(id: &str, errors: Vec<Value>, warnings: Vec<Value>) -> Value {
    json!({
        "file": format!("{CHANGES}/{id}"),
        "kind": "change",
        "ok": errors.is_empty(),
        "errors_total": errors.len(),
        "warnings_total": warnings.len(),
        "errors": errors,
        "warnings": warnings,
    })
}

/// Offline problems as `{path, message}`: `path` is the file relative to
/// the change directory, or null for a problem about no single file of
/// the change, whose message then names the file it is about. A line
/// number after the file moves into the message as `line N: `.
pub(super) fn located(id: &str, problems: &[String]) -> Vec<Value> {
    let base = format!("{CHANGES}/{id}");
    problems
        .iter()
        .map(|problem| {
            if let Some(rest) = problem.strip_prefix(&format!("{base}/")) {
                if let Some((path, message)) = rest.split_once(':') {
                    let message = message.strip_prefix(' ').unwrap_or(message);
                    let line = message
                        .split_once(": ")
                        .filter(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
                    let message = match line {
                        Some((n, text)) => format!("line {n}: {text}"),
                        None => message.to_owned(),
                    };
                    return json!({"path": path, "message": message});
                }
            }
            let message = problem
                .strip_prefix(&format!("{base}: "))
                .unwrap_or(problem);
            json!({"path": null, "message": message})
        })
        .collect()
}

/// Every change directory except `archive/`, sorted.
pub(super) fn discover(top: &Path) -> Result<Vec<String>> {
    let ids: Vec<String> = dirs(&top.join(CHANGES))
        .into_iter()
        .filter(|name| name != "archive")
        .collect();
    if ids.is_empty() {
        bail!("found no changes under {CHANGES}/; pass the change ids to check");
    }
    Ok(ids)
}

/// The subdirectory names of `path`, sorted.
fn dirs(path: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// The change id of an archive directory, `YYYY-MM-DD-<id>`.
pub(super) fn archived_id(name: &str) -> Option<String> {
    let date = name.get(..11)?.as_bytes();
    let shape = date.iter().enumerate().all(|(i, b)| match i {
        4 | 7 | 10 => *b == b'-',
        _ => b.is_ascii_digit(),
    });
    (shape && name.len() > 11).then(|| name[11..].to_owned())
}

/// The `depends_on` of a `change.md`, in order and without repeats,
/// leaving out each change id in `archived`, the changes archived at the
/// same commit. `None` when the text has no readable front matter.
pub fn dependencies_at(change_md: &str, archived: &BTreeSet<String>) -> Option<Vec<String>> {
    let fields = front_matter(change_md, "", &mut Vec::new())?;
    let mut ids: Vec<String> = Vec::new();
    for id in fields["depends_on"].as_array().into_iter().flatten() {
        if let Some(id) = id.as_str() {
            if !archived.contains(id) && !ids.iter().any(|known| known == id) {
                ids.push(id.to_owned());
            }
        }
    }
    Some(ids)
}

/// Every active change with its `depends_on` and spec deltas, as read from
/// disk, and the ids of archived changes: each `YYYY-MM-DD-<id>` directory
/// and `YYYY-MM-DD-<id>.md` summary under `goodflows/changes/archive/`. A change's own problems are left
/// to its own check.
struct Graph {
    active: BTreeMap<String, (Vec<String>, Vec<Delta>)>,
    archived: BTreeSet<String>,
}

impl Graph {
    fn read(top: &Path) -> Self {
        let root = top.join(CHANGES);
        let mut active = BTreeMap::new();
        for id in dirs(&root).into_iter().filter(|id| id != "archive") {
            let dir = root.join(&id);
            let depends_on = std::fs::read_to_string(dir.join("change.md"))
                .ok()
                .and_then(|text| front_matter(&text, "", &mut Vec::new()))
                .map(|fields| {
                    fields["depends_on"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default();
            let deltas = deltas(&dir, &format!("{CHANGES}/{id}"), &mut Vec::new());
            active.insert(id, (depends_on, deltas));
        }
        let archived = std::fs::read_dir(root.join("archive"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                match entry.path().is_dir() {
                    true => archived_id(&name),
                    false => archived_id(name.strip_suffix(".md")?),
                }
            })
            .collect();
        Graph { active, archived }
    }

    fn dependencies(&self, id: &str) -> &[String] {
        self.active.get(id).map_or(&[], |(deps, _)| deps.as_slice())
    }

    /// The active changes `id` depends on, directly or through others:
    /// each after its own dependencies, otherwise in id order.
    fn order(&self, id: &str) -> Vec<String> {
        fn visit(graph: &Graph, id: &str, seen: &mut BTreeSet<String>, out: &mut Vec<String>) {
            let mut deps: Vec<&String> = graph.dependencies(id).iter().collect();
            deps.sort();
            for dep in deps {
                if graph.active.contains_key(dep) && seen.insert(dep.clone()) {
                    visit(graph, dep, seen, out);
                    out.push(dep.clone());
                }
            }
        }
        let mut out = Vec::new();
        visit(self, id, &mut BTreeSet::from([id.to_owned()]), &mut out);
        out
    }

    /// A path of active changes from `id` back to `id`, if there is one.
    fn cycle(&self, id: &str) -> Option<Vec<String>> {
        fn walk(
            graph: &Graph,
            target: &str,
            path: &mut Vec<String>,
            seen: &mut BTreeSet<String>,
        ) -> bool {
            let at = path.last().cloned().unwrap_or_default();
            let mut deps: Vec<&String> = graph.dependencies(&at).iter().collect();
            deps.sort();
            for dep in deps {
                if dep == target {
                    path.push(dep.clone());
                    return true;
                }
                if graph.active.contains_key(dep) && seen.insert(dep.clone()) {
                    path.push(dep.clone());
                    if walk(graph, target, path, seen) {
                        return true;
                    }
                    path.pop();
                }
            }
            false
        }
        let mut path = vec![id.to_owned()];
        walk(self, id, &mut path, &mut BTreeSet::new()).then_some(path)
    }

    /// The first active change, other than `id` and those in `skip`, whose
    /// delta adds requirement `name` to `capability` or renames one to it.
    fn adder(&self, id: &str, skip: &[String], capability: &str, name: &str) -> Option<String> {
        self.active
            .iter()
            .filter(|(other, _)| *other != id && !skip.contains(other))
            .find(|(_, (_, deltas))| {
                deltas
                    .iter()
                    .filter(|d| d.capability == capability)
                    .any(|d| {
                        d.requirements
                            .iter()
                            .any(|r| r.op == Op::Added && r.name == name)
                            || d.renames.iter().any(|(_, to)| to == name)
                    })
            })
            .map(|(other, _)| other.clone())
    }
}

/// `goodflows/specs/<capability>/spec.md` with the deltas of the active
/// dependencies in `order` applied, and whether the spec file is new. A
/// dependency delta that does not apply is that change's own error and is
/// skipped here.
fn base_spec(
    top: &Path,
    graph: &Graph,
    order: &[String],
    capability: &str,
) -> Result<(Spec, bool), String> {
    let shown = format!("{SPECS}/{capability}/spec.md");
    let (mut spec, created) = match std::fs::read_to_string(top.join(&shown)) {
        Ok(text) => (
            Spec::parse(&text)
                .ok_or_else(|| format!("{shown}: has no \"## Requirements\" heading"))?,
            false,
        ),
        Err(_) => (Spec::new(capability), true),
    };
    for dep in order {
        let deltas = graph.active.get(dep).map_or(&[][..], |(_, d)| d.as_slice());
        for delta in deltas.iter().filter(|d| d.capability == capability) {
            if let Ok((merged, _)) = spec.clone().merge(delta, &shown, &|_| None) {
                spec = merged;
            }
        }
    }
    Ok((spec, created))
}

#[derive(Default)]
pub(super) struct Report {
    pub(super) errors: Vec<String>,
    warnings: Vec<String>,
}

/// What archiving needs from a change that validated.
pub(super) struct Checked {
    merged: Vec<Merged>,
}

impl Checked {
    /// The capabilities the change's deltas touch, sorted.
    pub(super) fn capabilities(&self) -> Vec<String> {
        let all: BTreeSet<&String> = self.merged.iter().map(|m| &m.capability).collect();
        all.into_iter().cloned().collect()
    }
}

/// A capability spec after the change's delta is applied.
struct Merged {
    capability: String,
    created: bool,
    spec: Spec,
    counts: [usize; 4],
    /// The spec already holds the delta as the merge leaves it, so
    /// nothing is written (a rerun after a kill, D25).
    unchanged: bool,
}

#[derive(Clone, Copy, PartialEq)]
enum Op {
    Added,
    Modified,
    Removed,
    Renamed,
}

struct Requirement {
    op: Op,
    name: String,
    refs: Option<Vec<String>>,
    scenarios: Vec<String>,
    /// The block from its heading to the next heading, verbatim.
    text: String,
}

struct Delta {
    capability: String,
    file: String,
    requirements: Vec<Requirement>,
    renames: Vec<(String, String)>,
}

/// One change's problems, and what archiving needs when it has none.
pub(super) fn check(top: &Path, id: &str) -> (Report, Option<Checked>) {
    let mut report = Report::default();
    let base = format!("{CHANGES}/{id}");
    let dir = top.join(CHANGES).join(id);
    if !dir.is_dir() {
        report
            .errors
            .push(format!("{base}: no such change directory"));
        return (report, None);
    }
    let file = format!("{base}/change.md");
    let text = match std::fs::read_to_string(dir.join("change.md")) {
        Ok(text) => text,
        Err(_) => {
            report.errors.push(format!(
                "{file}: missing or not UTF-8; every change needs a change.md"
            ));
            String::new()
        }
    };
    let meta = front_matter(&text, &file, &mut report.errors)
        .map(|fields| meta(&fields, id, &file, &mut report));

    let deltas = deltas(&dir, &base, &mut report.errors);
    let graph = Graph::read(top);
    let order = graph.order(id);
    if let Some(meta) = &meta {
        for dep in &meta.depends_on {
            if !graph.active.contains_key(dep) && !graph.archived.contains(dep) {
                report.errors.push(format!(
                    "{file}: depends_on names {dep}, which is neither an active change nor archived in {CHANGES}/archive/"
                ));
            }
        }
    }
    if let Some(path) = graph.cycle(id) {
        report.errors.push(format!(
            "{file}: depends_on makes a cycle: {}",
            path.join(" → ")
        ));
    }
    if let Some(meta) = &meta {
        let found: BTreeSet<&str> = deltas.iter().map(|d| d.capability.as_str()).collect();
        for capability in &meta.capabilities {
            if !found.contains(capability.as_str()) {
                report.errors.push(format!(
                    "{file}: capability {capability} has no delta at {base}/specs/{capability}/spec.md"
                ));
            }
        }
        for delta in &deltas {
            if !meta.capabilities.contains(&delta.capability) {
                report.errors.push(format!(
                    "{}: capability {} is not listed in change.md's capabilities",
                    delta.file, delta.capability
                ));
            }
        }
    }

    let mut merged = Vec::new();
    for delta in &deltas {
        let shown = format!("{SPECS}/{}/spec.md", delta.capability);
        let (spec, created) = match base_spec(top, &graph, &order, &delta.capability) {
            Ok(base) => base,
            Err(problem) => {
                report.errors.push(problem);
                continue;
            }
        };
        let added_by = |name: &str| graph.adder(id, &order, &delta.capability, name);
        match spec.merge(delta, &shown, &added_by) {
            Ok((spec, counts)) => merged.push(Merged {
                capability: delta.capability.clone(),
                created,
                spec,
                counts,
                unchanged: false,
            }),
            Err(problems) => report.errors.extend(problems),
        }
    }

    // Refs: every requirement cites goals or decisions the change defines.
    let mut cited = BTreeSet::new();
    for delta in &deltas {
        for requirement in &delta.requirements {
            let at = format!("{}: requirement \"{}\"", delta.file, requirement.name);
            match &requirement.refs {
                None => report.errors.push(format!(
                    "{at} has no Refs: line naming the goals or decisions it comes from"
                )),
                Some(refs) => {
                    for r in refs {
                        if meta.as_ref().is_some_and(|m| !m.ids.contains_key(r)) {
                            report.errors.push(format!("{at} cites unknown id {r}"));
                        }
                        cited.insert(r.clone());
                    }
                }
            }
            if requirement.scenarios.len() > 3 {
                report.warnings.push(format!(
                    "{at} has {} scenarios; keep spec scenarios to the boundaries and put the rest in qa-scenarios.md",
                    requirement.scenarios.len()
                ));
            }
        }
    }
    if let Some(meta) = &meta {
        for (id, kind) in &meta.ids {
            if cited.contains(id) {
                continue;
            }
            match kind.as_str() {
                "user" => report.errors.push(format!(
                    "{file}: decision {id} was made by the user, but no requirement cites it"
                )),
                "agent" => report.warnings.push(format!(
                    "{file}: decision {id} is cited by no requirement; it may decide something the builder could"
                )),
                "goal" => report
                    .warnings
                    .push(format!("{file}: goal {id} is cited by no requirement")),
                _ => {}
            }
        }
        let count: usize = deltas.iter().map(|d| d.requirements.len()).sum();
        let budget = if meta.size == "small" { 8 } else { 20 };
        if count > budget {
            report.warnings.push(format!(
                "{base}: {count} requirements is more than {budget} for a {} change; check for over-specification or split the change",
                meta.size
            ));
        }
    }

    scenarios(
        &dir,
        &base,
        id,
        &deltas,
        &merged,
        (top, &graph, &order),
        &mut report.errors,
    );
    artifacts(&dir, &base, &mut report.errors);
    leftovers(&dir, &base, &mut report.errors);
    if let Err(problems) = read_stamp(&dir, &base) {
        report.errors.extend(problems);
    }

    let checked = report.errors.is_empty().then_some(Checked { merged });
    (report, checked)
}

/// The checks of `change.md` that push makes itself (D20): readable
/// `goodflows-change/2` front matter without `status`, an `id` equal to the
/// directory name, and `links` that follow the rules.
pub(super) fn structure(top: &Path, id: &str) -> Vec<String> {
    let file = format!("{CHANGES}/{id}/change.md");
    let mut errors = Vec::new();
    let Ok(text) = std::fs::read_to_string(top.join(&file)) else {
        return vec![format!(
            "{file}: missing or not UTF-8; every change needs a change.md"
        )];
    };
    if text.is_empty() {
        errors.push(format!(
            "{file}: must start with YAML front matter between --- lines"
        ));
    }
    let Some(fields) = front_matter(&text, &file, &mut errors) else {
        return errors;
    };
    let advice = format!("drop status and set format: {FORMAT}");
    if fields["format"] != FORMAT {
        errors.push(format!("{file}: format must be {FORMAT}; {advice}"));
    }
    if fields.get("status").is_some() {
        errors.push(format!(
            "{file}: status is not a {FORMAT} field, since the server holds the change's state; {advice}"
        ));
    }
    if fields["id"] != id {
        errors.push(format!(
            "{file}: id must be {id}, the change's directory name"
        ));
    }
    errors.extend(links(&fields, &file));
    errors
}

struct Meta {
    depends_on: Vec<String>,
    size: String,
    capabilities: Vec<String>,
    /// Goal and decision ids: `goal`, `non_goal`, `anti_goal`, or the
    /// decision's `by`.
    ids: BTreeMap<String, String>,
}

pub(super) fn front_matter(text: &str, file: &str, errors: &mut Vec<String>) -> Option<Value> {
    if text.is_empty() {
        return None;
    }
    let Some(front) = markdown::split(text) else {
        errors.push(format!(
            "{file}: must start with YAML front matter between --- lines"
        ));
        return None;
    };
    let parsed =
        markdown::refuse_anchors(front.yaml, file).and_then(|()| markdown::parse(front.yaml, file));
    match parsed {
        Ok(fields) => Some(fields),
        Err(error) => {
            errors.extend(markdown::problems(error));
            None
        }
    }
}

fn meta(fields: &Value, dir_id: &str, file: &str, report: &mut Report) -> Meta {
    let errors = &mut report.errors;
    errors.extend(links(fields, file));
    for key in fields.as_object().into_iter().flat_map(|o| o.keys()) {
        if !KEYS.contains(&key.as_str()) && key != "links" && key != "status" {
            errors.push(format!("{file}: unknown field {key}"));
        }
    }
    for key in KEYS {
        if fields.get(key).is_none() {
            errors.push(format!("{file}: {key} is required"));
        }
    }
    let advice = format!("drop status and set format: {FORMAT}");
    if fields.get("format").is_some() && fields["format"] != FORMAT {
        errors.push(format!("{file}: format must be {FORMAT}; {advice}"));
    }
    if fields.get("status").is_some() {
        errors.push(format!(
            "{file}: status is not a {FORMAT} field, since the server holds the change's state; {advice}"
        ));
    }
    if fields["id"] != dir_id {
        errors.push(format!(
            "{file}: id must be {dir_id}, the change's directory name"
        ));
    }
    let mut pick = |key: &str, allowed: &[&str]| -> String {
        match fields[key].as_str() {
            Some(value) if allowed.contains(&value) => value.to_owned(),
            _ => {
                if fields.get(key).is_some() {
                    errors.push(format!("{file}: {key} must be {}", allowed.join(" or ")));
                }
                String::new()
            }
        }
    };
    let size = pick("size", &["small", "project"]);
    pick("door", &["one_way", "two_way"]);

    let mut capabilities = Vec::new();
    for value in list(fields, "capabilities", file, errors) {
        match value.as_str().filter(|c| capability_name(c)) {
            Some(c) if capabilities.iter().any(|known| known == c) => {
                errors.push(format!("{file}: capability {c} is listed twice"));
            }
            Some(c) => capabilities.push(c.to_owned()),
            None => errors.push(format!(
                "{file}: capabilities must be names such as change-requests or area/name (a-z, 0-9 and -)"
            )),
        }
    }
    let mut depends_on = Vec::new();
    for value in list(fields, "depends_on", file, errors) {
        match value.as_str().map(super::change_id) {
            Some(Ok(id)) => depends_on.push(id),
            _ => errors.push(format!("{file}: depends_on must list change ids")),
        }
    }

    let mut ids = BTreeMap::new();
    for (key, kind) in [
        ("goals", "goal"),
        ("non_goals", "non_goal"),
        ("anti_goals", "anti_goal"),
    ] {
        for (index, item) in list(fields, key, file, errors).iter().enumerate() {
            let at = format!("{file}: {key}[{index}]");
            object(item, &["id", "text"], &[], &at, errors);
            if let Some(id) = item_id(item, &at, errors) {
                add_id(&mut ids, id, kind, file, errors);
            }
        }
    }
    for (index, item) in list(fields, "decisions", file, errors).iter().enumerate() {
        let at = format!("{file}: decisions[{index}]");
        object(
            item,
            &["id", "question", "answer", "by", "why"],
            &["rejected"],
            &at,
            errors,
        );
        let by = match item["by"].as_str() {
            Some(by @ ("user" | "agent")) => by,
            _ => {
                errors.push(format!("{at}: by must be user or agent"));
                "agent"
            }
        };
        if item.get("rejected").is_some_and(|r| {
            !r.as_array().is_some_and(|r| {
                r.iter()
                    .all(|o| o.as_str().is_some_and(|o| !o.trim().is_empty()))
            })
        }) {
            errors.push(format!("{at}: rejected must list the options not chosen"));
        }
        if let Some(id) = item_id(item, &at, errors) {
            add_id(&mut ids, id, by, file, errors);
        }
    }
    let left = list(fields, "left_to_builder", file, errors);
    if left
        .iter()
        .any(|item| item.as_str().is_none_or(|s| s.trim().is_empty()))
    {
        errors.push(format!(
            "{file}: left_to_builder must list nonempty strings"
        ));
    }
    if left.is_empty() && fields.get("left_to_builder").is_some() {
        report.warnings.push(format!(
            "{file}: left_to_builder is empty; name what the builder decides, so silence never means forgotten"
        ));
    }
    Meta {
        depends_on,
        size,
        capabilities,
        ids,
    }
}

/// The first problem with the front matter's optional `links`, held to the
/// upload check for a run record's `links`. Errors name the field or entry
/// at fault and never echo a key or value written inside `links`, other
/// than a thread URL's normalized form.
pub(super) fn links(fields: &Value, file: &str) -> Option<String> {
    let value = fields.get("links")?;
    if value.is_null() {
        return Some(format!(
            "{file}: links has no value; list tickets or threads under it, or delete the line"
        ));
    }
    let tickets = value.get("tickets").and_then(Value::as_array);
    for (i, ticket) in tickets.into_iter().flatten().enumerate() {
        let at = format!("links.tickets[{i}]");
        if ticket.is_number() {
            return Some(format!(
                "{file}: {at} is a number in YAML, but tickets are strings; quote it, such as \"291\". A ticket of only digits with a leading zero, such as 007, is refused quoted or not"
            ));
        }
        if ticket.is_boolean() {
            return Some(format!(
                "{file}: {at} is true or false in YAML, but tickets are strings; quote it, such as \"True\""
            ));
        }
        if ticket.is_null() {
            return Some(format!(
                "{file}: {at} is null in YAML, but tickets are strings; quote it, such as \"~\", or delete the entry if it is empty"
            ));
        }
        if ticket.as_str().is_some_and(leading_zero) {
            return Some(format!(
                "{file}: {at} is only digits with a leading zero, which goodflows_web reads as a number, and quoting does not help; write the ticket with its prefix, such as GOO-007, or leave it out"
            ));
        }
    }
    let violation = crate::reporting::run_contract::check_links(value).err()?;
    let at = violation.path.as_str();
    let thread = at.starts_with("links.threads[");
    let problem = match (violation.code, at) {
        ("invalid_field", "links") => "must be a mapping with tickets, threads or both".to_owned(),
        ("unsupported_field", "links") => {
            "may hold only the keys tickets and threads; delete any other key".to_owned()
        }
        ("null_field", _) => "has no value; list at least one entry, or delete the line".to_owned(),
        ("empty_list", _) => "is empty; list at least one entry, or delete the line".to_owned(),
        ("too_many_entries", _) => {
            format!(
                "lists more than {max} entries; keep at most {max} and delete the rest",
                max = crate::links::MAX_ENTRIES
            )
        }
        ("invalid_field", "links.tickets" | "links.threads") => "must be a list".to_owned(),
        ("duplicate_entry", _) if thread => "repeats an earlier thread URL; delete it".to_owned(),
        ("duplicate_entry", _) => "repeats an earlier ticket, ignoring case; delete it".to_owned(),
        ("field_too_long", _) => format!(
            "is longer than {} bytes; link a shorter URL or leave it out",
            crate::reporting::run_contract::MAX_URL_BYTES
        ),
        (_, _) if thread => {
            let normalized = value
                .pointer(&format!("/threads/{}", index(at)))
                .and_then(Value::as_str)
                .and_then(crate::links::thread_url);
            match normalized {
                Some(url) => format!("is not in normalized form; write it as {url}"),
                None => {
                    "must be an https URL with a host and no user name, password, query or fragment"
                        .to_owned()
                }
            }
        }
        (_, _) => {
            "must be 1 to 64 bytes of printable ASCII with no spaces or commas, such as GOO-291"
                .to_owned()
        }
    };
    Some(format!("{file}: {at} {problem}"))
}

/// The index in a path such as `links.threads[3]`.
fn index(path: &str) -> &str {
    path.rsplit_once('[')
        .map_or("", |(_, i)| i.trim_end_matches(']'))
}

/// Only digits, after an optional sign, with a leading zero, such as `007`.
fn leading_zero(ticket: &str) -> bool {
    let digits = ticket.strip_prefix(['+', '-']).unwrap_or(ticket);
    digits.len() > 1 && digits.starts_with('0') && digits.bytes().all(|b| b.is_ascii_digit())
}

fn list<'a>(fields: &'a Value, key: &str, file: &str, errors: &mut Vec<String>) -> &'a [Value] {
    match &fields[key] {
        Value::Array(items) => items,
        Value::Null => &[],
        _ => {
            errors.push(format!("{file}: {key} must be a list"));
            &[]
        }
    }
}

/// An object with the `required` keys as nonempty strings and nothing but
/// those and the `optional` keys.
fn object(item: &Value, required: &[&str], optional: &[&str], at: &str, errors: &mut Vec<String>) {
    let Some(map) = item.as_object() else {
        errors.push(format!("{at}: must be a mapping"));
        return;
    };
    for key in map.keys() {
        if !required.contains(&key.as_str()) && !optional.contains(&key.as_str()) {
            errors.push(format!("{at}: unknown field {key}"));
        }
    }
    for key in required {
        if *key != "by"
            && map
                .get(*key)
                .and_then(Value::as_str)
                .is_none_or(|s| s.trim().is_empty())
        {
            errors.push(format!("{at}: {key} must be a nonempty string"));
        }
    }
}

fn item_id<'a>(item: &'a Value, at: &str, errors: &mut Vec<String>) -> Option<&'a str> {
    let id = item["id"].as_str()?;
    let ok = id.len() <= 32
        && id.starts_with(|c: char| c.is_ascii_alphanumeric())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    if !ok {
        errors.push(format!(
            "{at}: id must be up to 32 letters, digits, ., _ or -, such as G1 or D2"
        ));
        return None;
    }
    Some(id)
}

fn add_id(
    ids: &mut BTreeMap<String, String>,
    id: &str,
    kind: &str,
    file: &str,
    errors: &mut Vec<String>,
) {
    if ids.insert(id.to_owned(), kind.to_owned()).is_some() {
        errors.push(format!(
            "{file}: id {id} is used twice; goal and decision ids share one namespace"
        ));
    }
}

pub(super) fn capability_name(name: &str) -> bool {
    name.split('/').all(|segment| {
        segment.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
            && segment
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    })
}

/// Every file under `dir`, sorted.
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            found.extend(files(&path));
        } else {
            found.push(path);
        }
    }
    found
}

/// The change's `specs/<capability>/spec.md` deltas.
fn deltas(dir: &Path, base: &str, errors: &mut Vec<String>) -> Vec<Delta> {
    let specs = dir.join("specs");
    let mut deltas = Vec::new();
    for path in files(&specs) {
        let Ok(relative) = path.strip_prefix(&specs) else {
            continue;
        };
        let relative = relative.to_string_lossy().replace('\\', "/");
        let file = format!("{base}/specs/{relative}");
        let Some(capability) = relative.strip_suffix("/spec.md") else {
            errors.push(format!(
                "{file}: specs/ holds only <capability>/spec.md deltas"
            ));
            continue;
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => deltas.push(parse_delta(&text, capability, &file, errors)),
            Err(_) => errors.push(format!("{file}: not UTF-8")),
        }
    }
    deltas
}

/// The file's lines without their endings, with byte offsets and whether
/// they are part of a fenced code block.
fn lines(text: &str) -> Vec<(usize, &str, bool)> {
    let mut out = Vec::new();
    let mut offset = 0;
    let mut fence: Option<&str> = None;
    for raw in text.split_inclusive('\n') {
        let line = raw.trim_end_matches(['\n', '\r']);
        let trimmed = line.trim_start();
        let marker = ["```", "~~~"].into_iter().find(|m| trimmed.starts_with(m));
        let code = fence.is_some() || marker.is_some();
        match (fence, marker) {
            (Some(open), Some(m)) if m == open => fence = None,
            (None, Some(m)) => fence = Some(m),
            _ => {}
        }
        out.push((offset, line, code));
        offset += raw.len();
    }
    out
}

fn heading(line: &str) -> Option<(usize, &str)> {
    let level = line.bytes().take_while(|b| *b == b'#').count();
    ((1..=6).contains(&level) && line[level..].starts_with(' '))
        .then(|| (level, line[level..].trim()))
}

fn requirement_name(title: &str) -> Option<&str> {
    title
        .strip_prefix("Requirement:")
        .map(str::trim)
        .filter(|n| !n.is_empty())
}

fn parse_delta(text: &str, capability: &str, file: &str, errors: &mut Vec<String>) -> Delta {
    let mut delta = Delta {
        capability: capability.to_owned(),
        file: file.to_owned(),
        requirements: Vec::new(),
        renames: Vec::new(),
    };
    let mut op = None;
    // The open requirement, its start offset, and whether a line after its
    // heading has been seen (only the first may be Refs:).
    let mut open: Option<(Requirement, usize, bool)> = None;
    let mut from: Option<String> = None;
    let close =
        |open: &mut Option<(Requirement, usize, bool)>, end: usize, into: &mut Vec<Requirement>| {
            if let Some((mut requirement, start, _)) = open.take() {
                requirement.text = text[start..end].to_owned();
                into.push(requirement);
            }
        };
    for (offset, line, code) in lines(text) {
        if let Some((level, title)) = heading(line).filter(|(level, _)| !code && *level <= 3) {
            close(&mut open, offset, &mut delta.requirements);
            match level {
                2 => {
                    op = match title {
                        "ADDED Requirements" => Some(Op::Added),
                        "MODIFIED Requirements" => Some(Op::Modified),
                        "REMOVED Requirements" => Some(Op::Removed),
                        "RENAMED Requirements" => Some(Op::Renamed),
                        _ => {
                            errors.push(format!("{file}: unknown section \"## {title}\"; a delta has ADDED, MODIFIED, REMOVED and RENAMED Requirements sections"));
                            None
                        }
                    }
                }
                3 => match (op, requirement_name(title)) {
                    (Some(Op::Renamed), _) => errors.push(format!(
                        "{file}: RENAMED Requirements lists - FROM: and - TO: lines, not ### headings"
                    )),
                    (Some(op), Some(name)) => {
                        open = Some((
                            Requirement {
                                op,
                                name: name.to_owned(),
                                refs: None,
                                scenarios: Vec::new(),
                                text: String::new(),
                            },
                            offset,
                            false,
                        ))
                    }
                    (None, _) => errors.push(format!(
                        "{file}: \"### {title}\" is outside an ADDED, MODIFIED or REMOVED Requirements section"
                    )),
                    (Some(_), None) => errors.push(format!(
                        "{file}: \"### {title}\" must be \"### Requirement: <name>\""
                    )),
                },
                _ => {}
            }
            continue;
        }
        if let Some((requirement, _, seen)) = &mut open {
            if !code && !*seen && !line.trim().is_empty() {
                *seen = true;
                if let Some(refs) = line.trim().strip_prefix("Refs:") {
                    requirement.refs = Some(
                        refs.split(',')
                            .map(|r| r.trim().to_owned())
                            .filter(|r| !r.is_empty())
                            .collect(),
                    );
                }
            }
            if let Some((4, title)) = heading(line).filter(|_| !code) {
                if let Some(name) = title.strip_prefix("Scenario:") {
                    requirement.scenarios.push(name.trim().to_owned());
                }
            }
        } else if op == Some(Op::Renamed) && !code {
            let item = line.trim().trim_start_matches(['-', '*']).trim();
            let name = |rest: &str| {
                requirement_name(
                    rest.trim()
                        .trim_matches('`')
                        .trim()
                        .trim_start_matches("###")
                        .trim(),
                )
                .map(str::to_owned)
            };
            if let Some(rest) = item.strip_prefix("FROM:") {
                if from.is_some() {
                    errors.push(format!("{file}: a RENAMED FROM: line has no TO: line"));
                }
                from = name(rest);
                if from.is_none() {
                    errors.push(format!(
                        "{file}: RENAMED lines read - FROM: `### Requirement: <old name>`"
                    ));
                }
            } else if let Some(rest) = item.strip_prefix("TO:") {
                match (from.take(), name(rest)) {
                    (Some(old), Some(new)) => delta.renames.push((old, new)),
                    _ => errors.push(format!(
                        "{file}: each RENAMED - TO: `### Requirement: <new name>` line follows its - FROM: line"
                    )),
                }
            }
        }
    }
    close(&mut open, text.len(), &mut delta.requirements);
    if from.is_some() {
        errors.push(format!("{file}: a RENAMED FROM: line has no TO: line"));
    }
    if delta.requirements.is_empty() && delta.renames.is_empty() {
        errors.push(format!("{file}: the delta changes no requirement"));
    }
    delta
}

/// A durable capability spec: the text up to its first requirement, the
/// `### ` blocks under `## Requirements`, and the text after them.
#[derive(Clone)]
struct Spec {
    head: String,
    blocks: Vec<(Option<String>, String)>,
    tail: String,
}

impl Spec {
    fn new(capability: &str) -> Self {
        Spec {
            head: format!("# {capability} Specification\n\n## Requirements\n"),
            blocks: Vec::new(),
            tail: String::new(),
        }
    }

    fn parse(text: &str) -> Option<Self> {
        let lines = lines(text);
        let start = lines
            .iter()
            .position(|(_, line, code)| !code && heading(line) == Some((2, "Requirements")))?;
        let mut cuts = Vec::new();
        let mut tail = text.len();
        for (offset, line, code) in &lines[start + 1..] {
            match heading(line).filter(|_| !code) {
                Some((level, _)) if level <= 2 => {
                    tail = *offset;
                    break;
                }
                Some((3, title)) => {
                    cuts.push((*offset, requirement_name(title).map(str::to_owned)))
                }
                _ => {}
            }
        }
        let head_end = cuts.first().map_or(tail, |(offset, _)| *offset);
        let blocks = cuts
            .iter()
            .enumerate()
            .map(|(i, (offset, name))| {
                let end = cuts.get(i + 1).map_or(tail, |(next, _)| *next);
                (name.clone(), text[*offset..end].to_owned())
            })
            .collect();
        Some(Spec {
            head: text[..head_end].to_owned(),
            blocks,
            tail: text[tail..].to_owned(),
        })
    }

    fn render(&self) -> String {
        fn gap(out: &mut String) {
            if !out.is_empty() && !out.ends_with("\n\n") {
                out.push_str(if out.ends_with('\n') { "\n" } else { "\n\n" });
            }
        }
        let mut out = self.head.clone();
        for (_, text) in &self.blocks {
            gap(&mut out);
            out.push_str(text);
        }
        if !self.tail.is_empty() {
            gap(&mut out);
            out.push_str(&self.tail);
        }
        out
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.blocks
            .iter()
            .position(|(n, _)| n.as_deref() == Some(name))
    }

    /// The spec with `delta` applied in OpenSpec's order (RENAMED, REMOVED,
    /// MODIFIED, ADDED), and how many of each it applied; or every target
    /// that is missing or already taken. `added_by` names the active change
    /// that adds a missing target, for the hint.
    fn merge(
        mut self,
        delta: &Delta,
        shown: &str,
        added_by: &dyn Fn(&str) -> Option<String>,
    ) -> Result<(Spec, [usize; 4]), Vec<String>> {
        let mut problems = Vec::new();
        let file = &delta.file;
        let missing = |problems: &mut Vec<String>, op: &str, name: &str| {
            let hint = added_by(name).map_or(String::new(), |change| {
                format!(
                    "; active change {change} adds this requirement; add {change} to depends_on"
                )
            });
            problems.push(format!(
                "{file}: {op} requirement \"{name}\" is not in {shown}{hint}"
            ))
        };
        for (from, to) in &delta.renames {
            match self.find(from) {
                Some(_) if self.find(to).is_some() => problems.push(format!(
                    "{}: RENAMED requirement \"{from}\" to \"{to}\", which {shown} already has",
                    delta.file
                )),
                Some(i) => {
                    let text = &self.blocks[i].1;
                    let rest = text.find('\n').map_or("\n", |n| &text[n..]);
                    self.blocks[i] = (Some(to.clone()), format!("### Requirement: {to}{rest}"));
                }
                None => missing(&mut problems, "RENAMED", from),
            }
        }
        let of = |op: Op| delta.requirements.iter().filter(move |r| r.op == op);
        for requirement in of(Op::Removed) {
            match self.find(&requirement.name) {
                Some(i) => drop(self.blocks.remove(i)),
                None => missing(&mut problems, "REMOVED", &requirement.name),
            }
        }
        for requirement in of(Op::Modified) {
            match self.find(&requirement.name) {
                Some(i) => self.blocks[i].1 = merged_text(requirement),
                None => missing(&mut problems, "MODIFIED", &requirement.name),
            }
        }
        for requirement in of(Op::Added) {
            if self.find(&requirement.name).is_some() {
                problems.push(format!(
                    "{}: ADDED requirement \"{}\" is already in {shown} (or added twice); use MODIFIED",
                    delta.file, requirement.name
                ));
            } else {
                self.blocks
                    .push((Some(requirement.name.clone()), merged_text(requirement)));
            }
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        let counts = [
            of(Op::Added).count(),
            of(Op::Modified).count(),
            of(Op::Removed).count(),
            delta.renames.len(),
        ];
        Ok((self, counts))
    }

    /// Whether the spec already holds `delta` as merging it would leave it.
    fn holds(&self, delta: &Delta) -> bool {
        let renamed = delta
            .renames
            .iter()
            .all(|(from, to)| self.find(from).is_none() && self.find(to).is_some());
        renamed
            && delta.requirements.iter().all(|r| match r.op {
                Op::Removed => self.find(&r.name).is_none(),
                _ => self
                    .find(&r.name)
                    .is_some_and(|i| self.blocks[i].1.trim_end() == merged_text(r).trim_end()),
            })
    }

    /// The `#### Scenario:` names of a requirement.
    fn scenarios(&self, name: &str) -> Vec<String> {
        let Some(i) = self.find(name) else {
            return Vec::new();
        };
        lines(&self.blocks[i].1)
            .into_iter()
            .filter(|(_, _, code)| !code)
            .filter_map(|(_, line, _)| match heading(line) {
                Some((4, title)) => title.strip_prefix("Scenario:").map(|s| s.trim().to_owned()),
                _ => None,
            })
            .collect()
    }
}

/// A delta requirement as the durable spec keeps it: without its `Refs:`
/// line, whose ids mean something only inside the change.
fn merged_text(requirement: &Requirement) -> String {
    let mut out = String::new();
    let mut dropped = false;
    for (_, line, code) in lines(&requirement.text) {
        if !dropped && !code && line.trim().starts_with("Refs:") {
            dropped = true;
            continue;
        }
        out.push_str(line);
        out.push('\n');
    }
    format!("{}\n", out.trim_end())
}

/// Checks `qa-scenarios.md`: a valid intent set for this change whose Must
/// scenarios cover every added and modified requirement.
fn scenarios(
    dir: &Path,
    base: &str,
    id: &str,
    deltas: &[Delta],
    merged: &[Merged],
    (top, graph, order): (&Path, &Graph, &[String]),
    errors: &mut Vec<String>,
) {
    let file = format!("{base}/qa-scenarios.md");
    let Ok(text) = std::fs::read_to_string(dir.join("qa-scenarios.md")) else {
        errors.push(format!(
            "{file}: missing; every change needs an intent scenario set"
        ));
        return;
    };
    match markdown::scenario_set(&text, &file) {
        Ok(set) => {
            if set.source != "intent" {
                errors.push(format!("{file}: source must be intent"));
            }
            if let Err(error) = markdown::sections(&text, &set.ids, &file) {
                errors.extend(markdown::problems(error));
            }
        }
        Err(error) => errors.extend(markdown::problems(error)),
    }
    let Some(fields) = front_matter(&text, &file, &mut Vec::new()) else {
        return;
    };
    if fields["change"] != id {
        errors.push(format!(
            "{file}: change must be {id}, the id the change request links"
        ));
    }
    let mut other: BTreeMap<String, Option<Spec>> = BTreeMap::new();
    let mut covered = BTreeSet::new();
    for (index, scenario) in fields["scenarios"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let at = format!("{file}: scenarios[{index}]");
        for cover in scenario["covers"].as_array().into_iter().flatten() {
            let (Some(capability), Some(requirement)) =
                (cover["capability"].as_str(), cover["requirement"].as_str())
            else {
                errors.push(format!(
                    "{at}: each covers entry names a capability and a requirement"
                ));
                continue;
            };
            let spec = match merged.iter().find(|m| m.capability == capability) {
                Some(m) => Some(&m.spec),
                None => other
                    .entry(capability.to_owned())
                    .or_insert_with(|| {
                        base_spec(top, graph, order, capability)
                            .ok()
                            .map(|(spec, _)| spec)
                    })
                    .as_ref(),
            };
            if spec.is_none_or(|s| s.find(requirement).is_none()) {
                errors.push(format!(
                    "{at}: covers {capability}: \"{requirement}\", which neither this change nor {SPECS} has"
                ));
                continue;
            }
            if let Some(name) = cover["scenario"].as_str() {
                let delta = deltas.iter().find(|d| d.capability == capability);
                let names = delta
                    .and_then(|d| d.requirements.iter().find(|r| r.name == requirement))
                    .map_or_else(
                        || spec.map_or_else(Vec::new, |s| s.scenarios(requirement)),
                        |r| r.scenarios.clone(),
                    );
                if !names.iter().any(|n| n == name) {
                    errors.push(format!(
                        "{at}: covers scenario \"{name}\", which requirement \"{requirement}\" does not have; use implied: true"
                    ));
                }
            } else if cover["implied"] != true {
                errors.push(format!(
                    "{at}: each covers entry has a scenario name or implied: true"
                ));
            }
            if scenario["priority"] == "must" {
                covered.insert((capability.to_owned(), requirement.to_owned()));
            }
        }
    }
    for delta in deltas {
        for requirement in &delta.requirements {
            if requirement.op != Op::Removed
                && !covered.contains(&(delta.capability.clone(), requirement.name.clone()))
            {
                errors.push(format!(
                    "{}: requirement \"{}\" is covered by no Must scenario in qa-scenarios.md",
                    delta.file, requirement.name
                ));
            }
        }
    }
}

/// Checks the paths under `artifacts/` by push's rules, and every
/// `artifacts/...#sha256=...` citation in the body of `qa-scenarios.md`
/// against the file's bytes on disk. An uncited artifact is fine.
fn artifacts(dir: &Path, base: &str, errors: &mut Vec<String>) {
    let paths: Vec<String> = files(&dir.join("artifacts"))
        .iter()
        .filter_map(|path| path.strip_prefix(dir).ok())
        .map(|path| path.to_string_lossy().replace('\\', "/"))
        .collect();
    for path in &paths {
        if !artifact_path(path) {
            errors.push(format!(
                "{base}/{}: push refuses this artifact path; each segment must match [A-Za-z0-9][A-Za-z0-9._-]*, and a path must be at most 512 bytes with artifacts/. Rename or remove it",
                visible(path)
            ));
        }
    }
    let clashes = case_clashes(paths.iter().map(String::as_str));
    for path in &clashes {
        let others: Vec<String> = clashes
            .iter()
            .filter(|other| {
                *other != path && !case_clashes([path.as_str(), other.as_str()]).is_empty()
            })
            .map(|other| visible(other).into_owned())
            .collect();
        errors.push(format!(
            "{base}/{}: equal ignoring ASCII case to {}, as a whole path or in a folder; a macOS or Windows checkout cannot hold both, so push refuses them. Rename them apart",
            visible(path),
            others.join(", ")
        ));
    }

    let file = format!("{base}/qa-scenarios.md");
    let Ok(text) = std::fs::read_to_string(dir.join("qa-scenarios.md")) else {
        return;
    };
    let Some(front) = markdown::split(&text) else {
        return;
    };
    let first = text[..front.body_start].matches('\n').count() + 1;
    let mut hashes: BTreeMap<&str, Option<String>> = BTreeMap::new();
    for (index, line) in front.body.lines().enumerate() {
        let at = format!("{file}:{}", first + index);
        let tokens = line.split(|c: char| {
            c.is_whitespace() || matches!(c, '(' | ')' | '[' | ']' | '<' | '>' | '`' | '"' | '\'')
        });
        for token in tokens.filter(|t| t.starts_with("artifacts/") && t.contains("#sha256=")) {
            let shown = visible(token);
            let (path, cited) = token.split_once("#sha256=").unwrap_or_default();
            if !artifact_path(path) || !sha256(cited, 64) {
                errors.push(format!(
                    "{at}: citation {shown} is not artifacts/<path>#sha256=<64 lowercase hex> with a path push accepts; put the citation alone in backticks and fix it"
                ));
                continue;
            }
            let actual = hashes.entry(path).or_insert_with(|| {
                let local = dir.join(path);
                local
                    .is_file()
                    .then(|| hash_file(&local).ok().map(|(_, sha256)| sha256))
                    .flatten()
            });
            match actual {
                None => errors.push(format!(
                    "{at}: citation {shown} names {path}, which the change does not have; add the file under {base}/ or fix the citation"
                )),
                Some(actual) if actual != cited => errors.push(format!(
                    "{at}: citation {shown} does not match the file's bytes; the file is now {path}#sha256={actual}. Cite that if the new file is the one to use, which needs the intent set approved again, or restore the cited file"
                )),
                Some(_) => {}
            }
        }
    }
}

/// `TBD` and `TODO` left anywhere in the change outside `artifacts/`.
fn leftovers(dir: &Path, base: &str, errors: &mut Vec<String>) {
    for path in files(dir) {
        let Ok(relative) = path.strip_prefix(dir) else {
            continue;
        };
        if relative.starts_with("artifacts") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let shown = relative.to_string_lossy();
        for (number, line) in text.lines().enumerate() {
            let words = line.split(|c: char| !c.is_ascii_alphanumeric());
            if words.into_iter().any(|w| w == "TBD" || w == "TODO") {
                errors.push(format!(
                    "{base}/{shown}:{}: TBD or TODO; decide it, or name it in left_to_builder",
                    number + 1
                ));
            }
        }
    }
}

const VERIFICATION: &str = "goodflows-verification/1";
const STAMP_KEYS: [&str; 6] = ["format", "change", "base", "deltas", "files", "open"];

/// A change's `verification.md`: what the built change was verified against.
struct Stamp {
    /// The merge base the changed files were found against.
    base: String,
    /// SHA-256 of each spec delta, by capability.
    deltas: BTreeMap<String, String>,
    /// SHA-256 of each changed file, `None` for a deleted one.
    files: BTreeMap<String, Option<String>>,
    /// Findings left unresolved; archive refuses until there are none.
    open: Vec<String>,
    body: String,
}

fn sha256(text: &str, len: usize) -> bool {
    text.len() == len
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The change's `verification.md`, or `None` when it has none.
fn read_stamp(dir: &Path, base: &str) -> Result<Option<Stamp>, Vec<String>> {
    let file = format!("{base}/verification.md");
    let path = dir.join("verification.md");
    if !path.exists() {
        return Ok(None);
    }
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Err(vec![format!("{file}: not UTF-8")]);
    };
    let mut errors = Vec::new();
    let Some(fields) = front_matter(&text, &file, &mut errors) else {
        if errors.is_empty() {
            errors.push(format!(
                "{file}: is empty; write it with goodflows change verified"
            ));
        }
        return Err(errors);
    };
    for key in fields.as_object().into_iter().flat_map(|o| o.keys()) {
        if !STAMP_KEYS.contains(&key.as_str()) {
            errors.push(format!("{file}: unknown field {key}"));
        }
    }
    for key in STAMP_KEYS {
        if fields.get(key).is_none() {
            errors.push(format!("{file}: {key} is required"));
        }
    }
    if fields["format"] != VERIFICATION {
        errors.push(format!("{file}: format must be {VERIFICATION}"));
    }
    let id = base.rsplit('/').next().unwrap_or_default();
    if fields.get("change").is_some() && fields["change"] != id {
        errors.push(format!(
            "{file}: change must be {id}, the change's directory name"
        ));
    }
    let stamp_base = fields["base"].as_str().unwrap_or_default();
    if fields.get("base").is_some() && !sha256(stamp_base, 40) && !sha256(stamp_base, 64) {
        errors.push(format!("{file}: base must be a full lowercase commit SHA"));
    }
    let mut deltas = BTreeMap::new();
    let mut files = BTreeMap::new();
    for key in ["deltas", "files"] {
        let Some(map) = fields[key].as_object() else {
            if fields.get(key).is_some() {
                errors.push(format!("{file}: {key} must be a mapping"));
            }
            continue;
        };
        for (name, hash) in map {
            match (key, hash.as_str()) {
                (_, Some(hash)) if sha256(hash, 64) => {
                    if key == "deltas" {
                        deltas.insert(name.clone(), hash.to_owned());
                    } else {
                        files.insert(name.clone(), Some(hash.to_owned()));
                    }
                }
                ("files", None) if hash.is_null() => {
                    files.insert(name.clone(), None);
                }
                _ => errors.push(format!(
                    "{file}: {key}[{name}] must be a lowercase SHA-256{}",
                    if key == "files" {
                        ", or null for a deleted file"
                    } else {
                        ""
                    }
                )),
            }
        }
    }
    let open: Vec<String> = list(&fields, "open", &file, &mut errors)
        .iter()
        .filter_map(|item| {
            let text = item.as_str().filter(|s| !s.trim().is_empty());
            if text.is_none() {
                errors.push(format!("{file}: open must list nonempty strings"));
            }
            text.map(str::to_owned)
        })
        .collect();
    if !errors.is_empty() {
        return Err(errors);
    }
    Ok(Some(Stamp {
        base: stamp_base.to_owned(),
        deltas,
        files,
        open,
        body: markdown::split(&text).map_or("", |f| f.body).to_owned(),
    }))
}

/// SHA-256 of each `specs/<capability>/spec.md` delta in the change.
fn delta_hashes(dir: &Path) -> BTreeMap<String, String> {
    let specs = dir.join("specs");
    files(&specs)
        .into_iter()
        .filter_map(|path| {
            let relative = path
                .strip_prefix(&specs)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            let capability = relative.strip_suffix("/spec.md")?.to_owned();
            Some((
                capability,
                markdown::sha256_hex(&std::fs::read(&path).ok()?),
            ))
        })
        .collect()
}

/// SHA-256 of each changed file, `None` for one that no longer exists.
fn file_hashes(top: &Path, changed: &[String]) -> BTreeMap<String, Option<String>> {
    changed
        .iter()
        .map(|path| {
            let hash = std::fs::read(top.join(path)).ok();
            (path.clone(), hash.map(|bytes| markdown::sha256_hex(&bytes)))
        })
        .collect()
}

/// Writes the change's `verification.md` for `base` and the `changed`
/// files, keeping an existing file's open list and body.
fn stamp(top: &Path, id: &str, base: &str, changed: &[String]) -> Result<Value> {
    let shown = format!("{CHANGES}/{id}");
    let dir = top.join(CHANGES).join(id);
    if !dir.join("change.md").is_file() {
        bail!("{shown}/change.md does not exist; stamp a change after it is built");
    }
    let old = read_stamp(&dir, &shown).map_err(|mut problems| {
        problems.insert(
            0,
            format!("{shown}/verification.md is invalid; fix it or delete it, then stamp again"),
        );
        Invalid(problems)
    })?;
    let (open, body) = old.map_or((Vec::new(), String::new()), |s| (s.open, s.body));
    let stamp = Stamp {
        base: base.to_owned(),
        deltas: delta_hashes(&dir),
        files: file_hashes(top, changed),
        open,
        body,
    };
    // JSON strings are valid YAML double-quoted scalars, so any path or
    // finding round-trips.
    let quote = |text: &str| Value::from(text).to_string();
    let mut text = format!("---\nformat: {VERIFICATION}\nchange: {id}\nbase: {base}\n");
    text.push_str(if stamp.deltas.is_empty() {
        "deltas: {}\n"
    } else {
        "deltas:\n"
    });
    for (capability, hash) in &stamp.deltas {
        text.push_str(&format!("  {}: {hash}\n", quote(capability)));
    }
    text.push_str(if stamp.files.is_empty() {
        "files: {}\n"
    } else {
        "files:\n"
    });
    for (path, hash) in &stamp.files {
        text.push_str(&format!(
            "  {}: {}\n",
            quote(path),
            hash.as_deref().unwrap_or("null")
        ));
    }
    text.push_str(if stamp.open.is_empty() {
        "open: []\n"
    } else {
        "open:\n"
    });
    for finding in &stamp.open {
        text.push_str(&format!("  - {}\n", quote(finding)));
    }
    text.push_str("---\n");
    text.push_str(&stamp.body);
    let path = format!("{shown}/verification.md");
    std::fs::write(dir.join("verification.md"), text)?;
    Ok(json!({
        "type": "change_verified",
        "id": id,
        "path": path,
        "base": base,
        "deltas": stamp.deltas,
        "files": stamp.files,
        "open": stamp.open,
    }))
}

/// Why the stamp no longer describes the checkout, given the files changed
/// since its base; empty when it still does.
fn stale(top: &Path, dir: &Path, stamp: &Stamp, changed: &[String], rerun: bool) -> Vec<String> {
    let mut problems: Vec<String> = stamp
        .open
        .iter()
        .map(|finding| format!("open: {finding}"))
        .collect();
    let deltas = delta_hashes(dir);
    for capability in deltas
        .keys()
        .chain(stamp.deltas.keys())
        .collect::<BTreeSet<_>>()
    {
        if deltas.get(capability) != stamp.deltas.get(capability) {
            problems.push(format!(
                "the {capability} delta changed after it was verified"
            ));
        }
    }
    let files = file_hashes(top, changed);
    for path in files
        .keys()
        .chain(stamp.files.keys())
        .collect::<BTreeSet<_>>()
    {
        // A rerun's own merge may already have written goodflows/specs/ (D25).
        if rerun && path.starts_with(&format!("{SPECS}/")) {
            continue;
        }
        match (stamp.files.get(path), files.get(path)) {
            (Some(_), None) => problems.push(format!(
                "{path} was verified as changed, but it now matches the base"
            )),
            (verified, now) if verified != now => {
                problems.push(format!("{path} changed after it was verified"))
            }
            _ => {}
        }
    }
    problems
}

/// What archiving a change the server validated needs from this checkout:
/// every `depends_on` change archived under `goodflows/changes/archive/`,
/// and every delta merging into `goodflows/specs/` as it is here. Refuses,
/// naming each problem, otherwise.
fn mergeable(top: &Path, id: &str, rerun: bool) -> Result<Checked> {
    let base = format!("{CHANGES}/{id}");
    let dir = top.join(CHANGES).join(id);
    let mut problems = Vec::new();
    let file = format!("{base}/change.md");
    let graph = Graph::read(top);
    let text = std::fs::read_to_string(dir.join("change.md")).unwrap_or_default();
    if let Some(fields) = front_matter(&text, &file, &mut problems) {
        for dep in fields["depends_on"].as_array().into_iter().flatten() {
            let dep = dep.as_str().unwrap_or_default();
            if !graph.archived.contains(dep) {
                problems.push(format!(
                    "{file}: depends_on names {dep}, which is not archived in {CHANGES}/archive/ in this checkout; archive it first, or merge the branch that archived it"
                ));
            }
        }
    }
    let mut merged = Vec::new();
    for delta in deltas(&dir, &base, &mut problems) {
        let shown = format!("{SPECS}/{}/spec.md", delta.capability);
        let (spec, created) = match base_spec(top, &graph, &[], &delta.capability) {
            Ok(base) => base,
            Err(problem) => {
                problems.push(problem);
                continue;
            }
        };
        match spec.clone().merge(&delta, &shown, &|_| None) {
            Ok((spec, counts)) => merged.push(Merged {
                capability: delta.capability.clone(),
                created,
                spec,
                counts,
                unchanged: false,
            }),
            Err(_) if rerun && spec.holds(&delta) => {
                let of = |op: Op| delta.requirements.iter().filter(|r| r.op == op).count();
                let counts = [
                    of(Op::Added),
                    of(Op::Modified),
                    of(Op::Removed),
                    delta.renames.len(),
                ];
                merged.push(Merged {
                    capability: delta.capability.clone(),
                    created,
                    spec,
                    counts,
                    unchanged: true,
                });
            }
            Err(found) => problems.extend(found),
        }
    }
    if !problems.is_empty() {
        let mut all = vec![format!(
            "change {id} cannot be merged into this checkout's {SPECS}/; nothing was archived"
        )];
        all.extend(problems);
        return Err(Invalid(all).into());
    }
    Ok(Checked { merged })
}

/// Every check `change archive` makes in the checkout before it writes:
/// with `local` today's offline checks, otherwise the merge into this
/// checkout's specs and the dependencies archived here (`rerun` counting a
/// delta the specs already hold as merged); then no active dependency, and
/// a `verification.md` that lists nothing open and still matches the
/// checkout, ignoring `goodflows/specs/` on a rerun. `changed` lists the
/// files the branch changed since the stamp's base.
pub(super) fn ready(
    top: &Path,
    id: &str,
    local: bool,
    rerun: bool,
    changed: &[String],
) -> Result<Checked> {
    let checked = if local {
        let (report, checked) = check(top, id);
        let Some(checked) = checked else {
            let mut problems = vec![format!(
                "change {id} has errors; nothing was archived (goodflows change validate {id} lists them)"
            )];
            problems.extend(report.errors);
            return Err(Invalid(problems).into());
        };
        checked
    } else {
        mergeable(top, id, rerun)?
    };
    let graph = Graph::read(top);
    let active: Vec<&str> = graph
        .dependencies(id)
        .iter()
        .filter(|dep| graph.active.contains_key(*dep))
        .map(String::as_str)
        .collect();
    if !active.is_empty() {
        bail!(
            "change {id} depends on {}, which is still active; archive it first",
            active.join(", ")
        );
    }
    let dir = top.join(CHANGES).join(id);
    let Ok(Some(stamp)) = read_stamp(&dir, &format!("{CHANGES}/{id}")) else {
        bail!(
            "change {id} has no verification.md; verify the code against the change, then run goodflows change verified {id}"
        );
    };
    let problems = stale(top, &dir, &stamp, changed, rerun);
    if !problems.is_empty() {
        let mut all = vec![format!(
            "change {id}'s verification.md does not match the checkout; nothing was archived. Resolve what is open, verify the change again, then run goodflows change verified {id}"
        )];
        all.extend(problems);
        return Err(Invalid(all).into());
    }
    Ok(checked)
}

/// The local step of an archive: writes the merged specs and `extra`
/// (paths relative to the top level, with their text), then runs
/// `finish`, which moves or deletes the change directory. When a write,
/// `finish` or an interruption fails it, every file written is put back as
/// it was, so the checkout is left as it was (D7), and the error carries
/// `undone`, which says where the archive stands. Returns the
/// `change_archive` event's `specs`.
pub(super) fn land(
    top: &Path,
    checked: &Checked,
    extra: &[(String, String)],
    interrupted: &dyn Fn() -> bool,
    finish: impl FnOnce() -> Result<()>,
    undone: &str,
) -> Result<Vec<Value>> {
    let mut files: Vec<(String, String)> = checked
        .merged
        .iter()
        .filter(|m| !m.unchanged)
        .map(|m| (format!("{SPECS}/{}/spec.md", m.capability), m.spec.render()))
        .collect();
    files.extend(extra.iter().cloned());
    let mut undo: Vec<(PathBuf, Option<Vec<u8>>)> = Vec::new();
    let mut made: Vec<PathBuf> = Vec::new();
    let stop = || anyhow::anyhow!("change archive interrupted; nothing was changed");
    let landed = (|| -> Result<()> {
        for (path, text) in &files {
            if interrupted() {
                return Err(stop());
            }
            let absolute = top.join(path);
            let parent = absolute.parent().context("a spec path has a parent")?;
            let missing: Vec<PathBuf> = parent
                .ancestors()
                .take_while(|dir| !dir.exists())
                .map(Path::to_path_buf)
                .collect();
            std::fs::create_dir_all(parent)
                .with_context(|| format!("could not create {}", parent.display()))?;
            made.extend(missing.into_iter().rev());
            let before = match std::fs::read(&absolute) {
                Ok(bytes) => Some(bytes),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                Err(e) => return Err(e).with_context(|| format!("could not read {path}")),
            };
            let name = absolute.file_name().unwrap_or_default().to_string_lossy();
            let staged = parent.join(format!(".{name}.{}", std::process::id()));
            if let Err(error) = std::fs::write(&staged, text) {
                let _ = std::fs::remove_file(&staged);
                return Err(error).with_context(|| format!("could not write {path}"));
            }
            undo.push((absolute.clone(), before));
            if let Err(error) = std::fs::rename(&staged, &absolute) {
                let _ = std::fs::remove_file(&staged);
                return Err(error).with_context(|| format!("could not write {path}"));
            }
        }
        if interrupted() {
            return Err(stop());
        }
        finish()
    })();
    if let Err(error) = landed {
        for (path, before) in undo.iter().rev() {
            let _ = match before {
                Some(bytes) => std::fs::write(path, bytes),
                None => std::fs::remove_file(path),
            };
        }
        for dir in made.iter().rev() {
            let _ = std::fs::remove_dir(dir);
        }
        return Err(error.context(undone.to_owned()));
    }
    Ok(checked
        .merged
        .iter()
        .map(|merged| {
            let [added, modified, removed, renamed] = merged.counts;
            json!({
                "capability": merged.capability,
                "path": format!("{SPECS}/{}/spec.md", merged.capability),
                "created": merged.created,
                "added": added,
                "modified": modified,
                "removed": removed,
                "renamed": renamed,
            })
        })
        .collect())
}

/// `change archive --local`: checks the change offline, merges it into
/// `goodflows/specs/` and moves it to `goodflows/changes/archive/<date>-<id>`.
/// `changed` lists the files the branch changed since the stamp's base.
fn archive(top: &Path, id: &str, date: &str, changed: &[String]) -> Result<Value> {
    let entries = super::stored::archived_entries(top, id)?;
    if !entries.is_empty() {
        return Err(super::stored::already_archived(id, &entries));
    }
    let checked = ready(top, id, true, false, changed)?;
    let dir = top.join(CHANGES).join(id);
    let destination = format!("{CHANGES}/archive/{date}-{id}");
    let specs = land(
        top,
        &checked,
        &[],
        &|| false,
        || {
            std::fs::create_dir_all(top.join(CHANGES).join("archive"))?;
            std::fs::rename(&dir, top.join(&destination))
                .with_context(|| format!("could not move {CHANGES}/{id} to {destination}"))
        },
        "nothing was archived; the checkout is as it was",
    )?;
    Ok(json!({
        "type": "change_archive",
        "id": id,
        "version": null,
        "path": destination,
        "specs": specs,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHANGE: &str = "---
format: goodflows-change/2
id: add-login
size: small
door: two_way
capabilities: [auth]
depends_on: []
goals: [{id: G1, text: People sign in with email}]
non_goals: []
anti_goals: []
decisions:
  - {id: D1, question: How long do sessions last?, answer: 30 days, by: user, why: matches the mobile app}
  - {id: D2, question: Where do failures go?, answer: back to the form, by: agent, why: simplest}
left_to_builder: [The form's layout]
---

## Why

Sign in.
";

    const DELTA: &str = "## ADDED Requirements

### Requirement: Sessions last 30 days
Refs: D1, G1
A session SHALL expire 30 days after sign in.

#### Scenario: Day 31
- **WHEN** a session is 31 days old
- **THEN** the user signs in again

## MODIFIED Requirements

### Requirement: Sign out
Refs: G1
Signing out SHALL end every session of the user.

## REMOVED Requirements

### Requirement: Remember me
Refs: D1

## RENAMED Requirements

- FROM: `### Requirement: Login`
- TO: `### Requirement: Sign in`
";

    const SPEC: &str = "# auth Specification

## Purpose

Auth.

## Requirements

### Requirement: Login
People log in.

### Requirement: Sign out
Signing out ends the session.

### Requirement: Remember me
A checkbox.

## Notes

Kept.
";

    const SET: &str = "---
format: qa-scenarios/2
source: intent
change: add-login
specs: uncommitted
scenarios:
  - id: 1
    name: Old sessions expire
    priority: must
    covers:
      - {capability: auth, requirement: Sessions last 30 days, scenario: Day 31}
  - id: 2
    name: Sign out ends sessions
    priority: must
    covers:
      - {capability: auth, requirement: Sign out, implied: true}
---

# QA

## Scenarios

### 1. Old sessions expire (Must)

steps

### 2. Sign out ends sessions (Must)

steps
";

    fn project(files: &[(&str, &str)]) -> tempfile::TempDir {
        let top = tempfile::tempdir().unwrap();
        for (path, text) in files {
            let path = top.path().join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        top
    }

    fn valid() -> Vec<(&'static str, String)> {
        vec![
            ("goodflows/changes/add-login/change.md", CHANGE.to_owned()),
            (
                "goodflows/changes/add-login/specs/auth/spec.md",
                DELTA.to_owned(),
            ),
            (
                "goodflows/changes/add-login/qa-scenarios.md",
                SET.to_owned(),
            ),
            ("goodflows/specs/auth/spec.md", SPEC.to_owned()),
        ]
    }

    fn report(files: Vec<(&str, String)>) -> Report {
        let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        check(project(&files).path(), "add-login").0
    }

    fn with(path: &str, from: &str, to: &str) -> Vec<(&'static str, String)> {
        let mut files = valid();
        let file = files.iter_mut().find(|(p, _)| p.ends_with(path)).unwrap();
        assert!(file.1.contains(from), "{from}");
        file.1 = file.1.replace(from, to);
        files
    }

    fn has(problems: &[String], text: &str) -> bool {
        problems.iter().any(|p| p.contains(text))
    }

    #[test]
    fn a_valid_change_warns_only_about_the_uncited_agent_decision() {
        let report = report(valid());
        assert_eq!(report.errors, Vec::<String>::new());
        assert_eq!(
            report.warnings,
            vec!["goodflows/changes/add-login/change.md: decision D2 is cited by no requirement; it may decide something the builder could"]
        );
    }

    /// The report of the valid change with `links` set to `yaml`.
    fn with_links(yaml: &str) -> Report {
        report(with(
            "change.md",
            "left_to_builder: [The form's layout]\n",
            &format!("left_to_builder: [The form's layout]\nlinks: {yaml}\n"),
        ))
    }

    /// The errors about `links` in `report`.
    fn link_errors(report: &Report) -> Vec<&String> {
        report
            .errors
            .iter()
            .filter(|e| e.contains("links"))
            .collect()
    }

    // QA scenario 1
    #[test]
    fn well_formed_links_validate() {
        let r = with_links(
            r#"{tickets: ["GOO-291", "eng-7"], threads: ["https://ampcode.com/threads/T-3bb6cad7-8c04-413a-b23c-5fca67cd4f7b"]}"#,
        );
        assert_eq!(r.errors, Vec::<String>::new());
        for yaml in [
            r#"{tickets: ["291"]}"#,
            "{tickets: [GOO-1]}",
            r#"{threads: ["https://h.example/a%7Eb%2fc"]}"#,
            "\n  tickets:\n    - GOO-1\n    - \"0\"\n    - \"+7\"\n",
        ] {
            assert_eq!(with_links(yaml).errors, Vec::<String>::new(), "{yaml}");
        }
    }

    // QA scenario 2
    #[test]
    fn malformed_links_are_errors_at_the_entry_at_fault() {
        let r = with_links("{tickets: [291]}");
        assert!(has(&r.errors, "links.tickets[0]"), "{:?}", r.errors);
        assert!(has(&r.errors, "quote"), "{:?}", r.errors);
        let r = with_links("{tickets: [0x1F]}");
        assert!(has(&r.errors, "links.tickets[0]"), "{:?}", r.errors);
        for yaml in [
            "{tickets: [007]}",
            r#"{tickets: ["007"]}"#,
            "{tickets: [-01]}",
            r#"{tickets: ["+00"]}"#,
        ] {
            let r = with_links(yaml);
            let errors = link_errors(&r);
            assert_eq!(errors.len(), 1, "{yaml}: {:?}", r.errors);
            assert!(errors[0].contains("links.tickets[0]"), "{yaml}: {errors:?}");
            assert!(errors[0].contains("quoting"), "{yaml}: {errors:?}");
        }
        let many: Vec<String> = (1..=33).map(|n| format!("GOO-{n}")).collect();
        let many = format!("{{tickets: [{}]}}", many.join(", "));
        let long = format!("{{tickets: [{}]}}", "G".repeat(65));
        for (yaml, at) in [
            ("", "links"),
            ("{}", "links"),
            (r#"{tickets: ["GOO-1"], prs: [4]}"#, "links"),
            ("{tickets: []}", "links.tickets"),
            (r#"{tickets: ["GOO-1", "goo-1"]}"#, "links.tickets[1]"),
            (r#"{tickets: ["GOO,2"]}"#, "links.tickets[0]"),
            (r#"{tickets: ["GOO 1"]}"#, "links.tickets[0]"),
            (many.as_str(), "links.tickets"),
            ("[GOO-1]", "links"),
            ("{tickets: GOO-1}", "links.tickets"),
            ("{tickets: [{a: b}]}", "links.tickets[0]"),
            ("{threads: [7]}", "links.threads[0]"),
            (r#"{tickets: [""]}"#, "links.tickets[0]"),
            (long.as_str(), "links.tickets[0]"),
            (r#"{tickets: ["GOO-é"]}"#, "links.tickets[0]"),
            (r#"{tickets: ["GOO-\x85"]}"#, "links.tickets[0]"),
            (r#"{tickets: ["GOO-\x01"]}"#, "links.tickets[0]"),
            (r#"{tickets: ["GOO-\t1"]}"#, "links.tickets[0]"),
        ] {
            let r = with_links(yaml);
            let errors = link_errors(&r);
            assert!(!errors.is_empty(), "{yaml}: {:?}", r.errors);
            assert!(errors.iter().all(|e| e.contains(at)), "{yaml}: {errors:?}");
        }
        let r = with_links(&format!("{{tickets: [{}]}}", "G".repeat(64)));
        assert_eq!(r.errors, Vec::<String>::new());
        // A ticket YAML reads as a bool or null is told to quote it.
        for yaml in ["{tickets: [True]}", "{tickets: [NULL]}", "{tickets: [~]}"] {
            let r = with_links(yaml);
            let errors = link_errors(&r);
            assert_eq!(errors.len(), 1, "{yaml}: {:?}", r.errors);
            assert!(errors[0].contains("links.tickets[0]"), "{yaml}: {errors:?}");
            assert!(errors[0].contains("quote it"), "{yaml}: {errors:?}");
        }
        // An unquoted integer too large for the parser, as the ticket or as
        // a mapping key inside it (serde_yaml_ng reports a key's error at
        // the mapping's path), is told a ticket is a quoted string, without
        // echoing the value and without telling it to quote the key.
        for (yaml, at) in [
            ("{tickets: [99999999999999999999999]}", "links.tickets[0]"),
            (
                "{tickets: [GOO-1, -99999999999999999999999]}",
                "links.tickets[1]",
            ),
            (
                "{tickets: [{56565656565656565656565: k}]}",
                "links.tickets[0]",
            ),
        ] {
            let r = with_links(yaml);
            let errors = link_errors(&r);
            assert_eq!(errors.len(), 1, "{yaml}: {:?}", r.errors);
            assert!(errors[0].contains(at), "{yaml}: {errors:?}");
            assert!(
                errors[0].contains("holds a number too large to read"),
                "{yaml}: {errors:?}"
            );
            assert!(
                errors[0].contains("a ticket is a quoted string"),
                "{yaml}: {errors:?}"
            );
            assert!(!errors[0].contains("quote it"), "{yaml}: {errors:?}");
            assert!(!errors[0].contains("99999"), "{yaml}: {errors:?}");
            assert!(!errors[0].contains("56565"), "{yaml}: {errors:?}");
        }
        // The same integer nested inside a ticket is not the ticket, so
        // quoting it would not help.
        for (yaml, at) in [
            ("{tickets: [[55555555555555555555555]]}", "links.tickets[0]"),
            (
                "{tickets: [GOO-1, {k: 66666666666666666666666}]}",
                "links.tickets[1]",
            ),
        ] {
            let r = with_links(yaml);
            let errors = link_errors(&r);
            assert_eq!(errors.len(), 1, "{yaml}: {:?}", r.errors);
            assert!(errors[0].contains(at), "{yaml}: {errors:?}");
            assert!(errors[0].contains("cannot be read"), "{yaml}: {errors:?}");
            assert!(
                !errors[0].contains("holds a number too large to read"),
                "{yaml}: {errors:?}"
            );
            assert!(!errors[0].contains("55555"), "{yaml}: {errors:?}");
            assert!(!errors[0].contains("66666"), "{yaml}: {errors:?}");
        }
        // Entry limits say what to do next.
        let r = with_links(&many);
        assert!(has(&r.errors, "keep at most 32"), "{:?}", r.errors);
        let r = with_links(&format!(
            r#"{{threads: ["https://h.example/{}"]}}"#,
            "a".repeat(2048)
        ));
        assert!(
            has(
                &r.errors,
                "links.threads[0] is longer than 2048 bytes; link a shorter URL"
            ),
            "{:?}",
            r.errors
        );
        // Today's unreadable front matter error stays for a fraction.
        let r = with_links("{tickets: [1.5]}");
        assert!(has(&r.errors, "only integer numbers"), "{:?}", r.errors);
    }

    // QA scenario 3
    #[test]
    fn validate_and_the_run_upload_check_agree_on_the_links_fixture() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/workflow-runs/links.json"
        ))
        .unwrap();
        let valid = &fixture["record"]["links"];
        assert_eq!(crate::reporting::run_contract::check_links(valid), Ok(()));
        assert_eq!(with_links(&valid.to_string()).errors, Vec::<String>::new());
        for case in fixture["invalid"].as_array().unwrap() {
            let links = &case["links"];
            let violation = crate::reporting::run_contract::check_links(links).unwrap_err();
            let r = with_links(&links.to_string());
            let errors = link_errors(&r);
            assert!(!errors.is_empty(), "{}", case["case"]);
            assert!(
                errors.iter().any(|e| e.contains(&violation.path)),
                "{}: {errors:?}",
                case["case"]
            );
        }
    }

    // QA scenario 4
    #[test]
    fn thread_errors_give_the_normalized_form_and_never_the_rejected_url() {
        let r = with_links(r#"{threads: ["https://AmpCode.com:443/threads/T-x"]}"#);
        let errors = link_errors(&r);
        assert_eq!(errors.len(), 1, "{:?}", r.errors);
        assert!(errors[0].contains("links.threads[0]"), "{errors:?}");
        assert!(
            errors[0].contains("https://ampcode.com/threads/T-x"),
            "{errors:?}"
        );
        assert!(!errors[0].contains("AmpCode.com:443"), "{errors:?}");

        for (yaml, secret) in [
            (
                r#"{threads: ["https://ampcode.com/threads/T-x?token=s3cret#m"]}"#,
                "s3cret",
            ),
            (r#"{threads: ["https://u:s3cret@h.example/x"]}"#, "s3cret"),
            (r#"{threads: ["http://h.example/s3cret"]}"#, "s3cret"),
            (
                r#"{threads: ["https://h.example/a", "https://h.example/a"]}"#,
                "h.example",
            ),
            (r#"{threads: [{"https://h/x?t=s3cret": b}]}"#, "s3cret"),
            (r#"{tickets: ["s3cret,"], s3cret: [1]}"#, "s3cret"),
            (r#"{"https://h/x?t=s3cret": [1]}"#, "s3cret"),
            (
                r#"{threads: [{"https://h/x?t=s3cret": 1, "https://h/x?t=s3cret": 2}]}"#,
                "s3cret",
            ),
            (
                r#"{"https://h/x?t=s3cret": [1], "https://h/x?t=s3cret": [2]}"#,
                "s3cret",
            ),
            (r#"{"https://h/x?t=s3cret": {a: 1, a: 2}}"#, "s3cret"),
        ] {
            let r = with_links(yaml);
            let errors = link_errors(&r);
            assert!(!errors.is_empty(), "{yaml}");
            assert!(
                r.errors.iter().all(|e| !e.contains(secret)),
                "{yaml}: {:?}",
                r.errors
            );
        }
        let r = with_links(r#"{threads: ["https://ampcode.com/threads/T-x?token=s3cret#m"]}"#);
        assert!(has(&r.errors, "links.threads[0]"), "{:?}", r.errors);
        // A repeated key fails the YAML parse; the error keeps the position.
        let r =
            with_links(r#"{threads: [{"https://h/x?t=s3cret": 1, "https://h/x?t=s3cret": 2}]}"#);
        assert!(
            has(&r.errors, "links.threads[0] repeats a key"),
            "{:?}",
            r.errors
        );
        let r = with_links(r#"{"https://h/x?t=s3cret": [1], "https://h/x?t=s3cret": [2]}"#);
        assert!(has(&r.errors, "links repeats a key"), "{:?}", r.errors);
    }

    #[test]
    fn traceability_problems_are_errors() {
        let r = report(with("auth/spec.md", "Refs: D1, G1\n", "Refs: G9\n"));
        assert!(has(
            &r.errors,
            "\"Sessions last 30 days\" cites unknown id G9"
        ));
        let r = report(with("auth/spec.md", "Refs: D1\n", ""));
        assert!(has(
            &r.errors,
            "requirement \"Remember me\" has no Refs: line"
        ));
        // D1 is the user's; once no Refs: line names it, it is an error.
        let files = with("auth/spec.md", "Refs: D1, G1\n", "Refs: G1\n")
            .into_iter()
            .map(|(p, t)| (p, t.replace("Refs: D1\n", "Refs: G1\n")))
            .collect();
        let r = report(files);
        assert!(has(
            &r.errors,
            "decision D1 was made by the user, but no requirement cites it"
        ));
    }

    #[test]
    fn every_added_and_modified_requirement_needs_a_must() {
        let r = report(with(
            "qa-scenarios.md",
            "    priority: must\n    covers:\n      - {capability: auth, requirement: Sign out",
            "    priority: should\n    covers:\n      - {capability: auth, requirement: Sign out",
        ));
        assert!(has(
            &r.errors,
            "requirement \"Sign out\" is covered by no Must scenario"
        ));
        assert!(!has(&r.errors, "\"Sessions last 30 days\" is covered"));
        assert!(
            !has(&r.errors, "\"Remember me\" is covered"),
            "removed needs no scenario"
        );
        let r = report(with(
            "qa-scenarios.md",
            "scenario: Day 31",
            "scenario: Day 32",
        ));
        assert!(has(
            &r.errors,
            "covers scenario \"Day 32\", which requirement \"Sessions last 30 days\" does not have"
        ));
        let r = report(with(
            "qa-scenarios.md",
            "requirement: Sign out,",
            "requirement: Sign off,",
        ));
        assert!(has(
            &r.errors,
            "covers auth: \"Sign off\", which neither this change nor"
        ));
    }

    #[test]
    fn delta_targets_are_checked_against_the_durable_spec() {
        let r = report(with(
            "goodflows/specs/auth/spec.md",
            "### Requirement: Remember me\nA checkbox.\n\n",
            "",
        ));
        assert!(has(
            &r.errors,
            "REMOVED requirement \"Remember me\" is not in goodflows/specs/auth/spec.md"
        ));
        let r = report(with(
            "add-login/specs/auth/spec.md",
            "### Requirement: Sessions last 30 days",
            "### Requirement: Sign out",
        ));
        assert!(has(
            &r.errors,
            "ADDED requirement \"Sign out\" is already in"
        ));
        let r = report(with(
            "add-login/specs/auth/spec.md",
            "TO: `### Requirement: Sign in`",
            "TO: `### Requirement: Sign out`",
        ));
        assert!(has(
            &r.errors,
            "RENAMED requirement \"Login\" to \"Sign out\""
        ));
    }

    #[test]
    fn front_matter_problems_are_all_listed() {
        let r = report(with(
            "change.md",
            "id: add-login\nsize: small",
            "id: add-logout\nstatus: done\nsize: small\nowner: me",
        ));
        for problem in [
            "id must be add-login",
            "status is not a goodflows-change/2 field",
            "unknown field owner",
        ] {
            assert!(has(&r.errors, problem), "{problem}: {:?}", r.errors);
        }
        let r = report(with(
            "change.md",
            "capabilities: [auth]",
            "capabilities: [auth, billing]",
        ));
        assert!(has(&r.errors, "capability billing has no delta"));
        let r = report(with(
            "change.md",
            "Sign in.",
            "Sign in. TODO pick a provider",
        ));
        assert!(has(&r.errors, "change.md:19: TBD or TODO"));
    }

    #[test]
    fn archive_merges_in_order_and_moves_the_change() {
        let files: Vec<(&str, String)> = valid();
        let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let top = project(&files);
        stamp(top.path(), "add-login", BASE, &[]).unwrap();
        let event = archive(top.path(), "add-login", "2026-11-25", &[]).unwrap();
        assert_eq!(
            event["path"],
            "goodflows/changes/archive/2026-11-25-add-login"
        );
        assert_eq!(
            event["specs"][0],
            json!({"capability": "auth", "path": "goodflows/specs/auth/spec.md", "created": false,
                   "added": 1, "modified": 1, "removed": 1, "renamed": 1})
        );
        let spec =
            std::fs::read_to_string(top.path().join("goodflows/specs/auth/spec.md")).unwrap();
        assert_eq!(
            spec,
            "# auth Specification\n\n## Purpose\n\nAuth.\n\n## Requirements\n\n### Requirement: Sign in\nPeople log in.\n\n### Requirement: Sign out\nSigning out SHALL end every session of the user.\n\n### Requirement: Sessions last 30 days\nA session SHALL expire 30 days after sign in.\n\n#### Scenario: Day 31\n- **WHEN** a session is 31 days old\n- **THEN** the user signs in again\n\n## Notes\n\nKept.\n"
        );
        let moved = top
            .path()
            .join("goodflows/changes/archive/2026-11-25-add-login");
        assert!(!std::fs::read_to_string(moved.join("change.md"))
            .unwrap()
            .contains("\nstatus:"));
        assert!(!top.path().join("goodflows/changes/add-login").exists());
    }

    #[test]
    fn archive_refuses_changing_nothing() {
        let files = with("change.md", "size: small", "status: approved\nsize: small");
        let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let top = project(&files);
        let error = archive(top.path(), "add-login", "2026-11-25", &[]).unwrap_err();
        assert!(error.to_string().contains("has errors"), "{error}");
        let files = with(
            "goodflows/specs/auth/spec.md",
            "### Requirement: Login",
            "### Requirement: Log in",
        );
        let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let top = project(&files);
        let error = archive(top.path(), "add-login", "2026-11-25", &[]).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("RENAMED requirement \"Login\" is not in"),
            "{error}"
        );
        assert_eq!(
            std::fs::read_to_string(top.path().join("goodflows/specs/auth/spec.md")).unwrap(),
            SPEC.replace("Requirement: Login", "Requirement: Log in")
        );
        assert!(top
            .path()
            .join("goodflows/changes/add-login/change.md")
            .is_file());
    }

    #[test]
    fn a_new_capability_spec_is_created() {
        let delta = DELTA.split("## MODIFIED").next().unwrap();
        let mut files = with("add-login/specs/auth/spec.md", DELTA, delta);
        files.retain(|(p, _)| !p.starts_with("goodflows/specs"));
        let files = files.into_iter().map(|(p, t)| (p, t.replace("      - {capability: auth, requirement: Sign out, implied: true}", "      - {capability: auth, requirement: Sessions last 30 days, implied: true}"))).collect::<Vec<_>>();
        let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let top = project(&files);
        stamp(top.path(), "add-login", BASE, &[]).unwrap();
        let event = archive(top.path(), "add-login", "2026-11-25", &[]).unwrap();
        assert_eq!(event["specs"][0]["created"], true);
        let spec =
            std::fs::read_to_string(top.path().join("goodflows/specs/auth/spec.md")).unwrap();
        assert!(spec.starts_with("# auth Specification\n\n## Requirements\n\n### Requirement: Sessions last 30 days\nA session SHALL"), "{spec}");
    }

    const BASE: &str = "0123456789abcdef0123456789abcdef01234567";

    fn archived(top: &Path) -> bool {
        top.join("goodflows/changes/archive/2026-11-25-add-login")
            .exists()
    }

    #[test]
    fn archive_refuses_a_missing_or_stale_verification() {
        let files: Vec<(&str, String)> = valid();
        let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let top = project(&files);
        let top = top.path();
        let error = archive(top, "add-login", "2026-11-25", &[]).unwrap_err();
        assert!(
            error.to_string().contains("has no verification.md"),
            "{error}"
        );

        let changed = ["src/login.rs".to_owned(), "src/old.rs".to_owned()];
        std::fs::create_dir_all(top.join("src")).unwrap();
        std::fs::write(top.join("src/login.rs"), "fn login() {}\n").unwrap();
        // src/old.rs is deleted on the branch: it is stamped as null.
        let event = stamp(top, "add-login", BASE, &changed).unwrap();
        assert_eq!(event["files"]["src/old.rs"], Value::Null);
        assert_eq!(
            event["files"]["src/login.rs"],
            markdown::sha256_hex(b"fn login() {}\n")
        );

        let refused = |changed: &[String], text: &str| {
            let error = archive(top, "add-login", "2026-11-25", changed).unwrap_err();
            assert!(error.to_string().contains(text), "{text}: {error}");
            assert!(!archived(top));
        };
        // Code edited after the stamp.
        std::fs::write(top.join("src/login.rs"), "fn login() { todo() }\n").unwrap();
        refused(&changed, "src/login.rs changed after it was verified");
        std::fs::write(top.join("src/login.rs"), "fn login() {}\n").unwrap();
        // A file the branch changes that was not verified.
        let mut more = changed.to_vec();
        more.push("src/extra.rs".to_owned());
        refused(&more, "src/extra.rs changed after it was verified");
        // A stamped file the branch no longer changes.
        refused(
            &changed[..1],
            "src/old.rs was verified as changed, but it now matches the base",
        );
        // The spec delta edited after the stamp.
        let delta = top.join("goodflows/changes/add-login/specs/auth/spec.md");
        let text = std::fs::read_to_string(&delta).unwrap();
        std::fs::write(&delta, text.replace("30 days after", "31 days after")).unwrap();
        refused(&changed, "the auth delta changed after it was verified");
        std::fs::write(&delta, text).unwrap();

        archive(top, "add-login", "2026-11-25", &changed).unwrap();
        assert!(archived(top));
        assert!(top
            .join("goodflows/changes/archive/2026-11-25-add-login/verification.md")
            .is_file());
    }

    #[test]
    fn stamp_keeps_open_findings_and_the_body_and_archive_refuses_them() {
        let files: Vec<(&str, String)> = valid();
        let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let top = project(&files);
        let top = top.path();
        // Paths and findings that need YAML quoting round-trip.
        let changed = ["src/a: \"b\" #c.rs".to_owned(), "docs/ünï.md".to_owned()];
        stamp(top, "add-login", BASE, &changed).unwrap();
        let file = top.join("goodflows/changes/add-login/verification.md");
        let text = std::fs::read_to_string(&file).unwrap();
        let finding = "D3: [code] says \"null\" on 404: fix #2";
        std::fs::write(
            &file,
            text.replace("open: []", &format!("open:\n  - {}", Value::from(finding)))
                + "\nAll four verifiers ran.\n",
        )
        .unwrap();

        stamp(top, "add-login", BASE, &changed).unwrap();
        let dir = top.join("goodflows/changes/add-login");
        let stamped = read_stamp(&dir, "goodflows/changes/add-login")
            .unwrap()
            .unwrap();
        assert_eq!(stamped.open, vec![finding]);
        assert_eq!(stamped.body, "\nAll four verifiers ran.\n");
        assert_eq!(
            stamped.files.keys().collect::<Vec<_>>(),
            vec!["docs/ünï.md", "src/a: \"b\" #c.rs"]
        );
        assert_eq!(check(top, "add-login").0.errors, Vec::<String>::new());

        let error = archive(top, "add-login", "2026-11-25", &changed).unwrap_err();
        assert!(
            error.to_string().contains(&format!("open: {finding}")),
            "{error}"
        );
        assert!(!archived(top));
    }

    #[test]
    fn validate_checks_the_verification_format() {
        let mut files = valid();
        files.push((
            "goodflows/changes/add-login/verification.md",
            format!("---\nformat: goodflows-verification/1\nchange: add-logout\nbase: {BASE}\ndeltas: {{auth: abc}}\nfiles: {{a.rs: null}}\nopen: [\"\"]\nby: me\n---\n"),
        ));
        let r = report(files);
        for problem in [
            "verification.md: unknown field by",
            "verification.md: change must be add-login",
            "verification.md: deltas[auth] must be a lowercase SHA-256",
            "verification.md: open must list nonempty strings",
        ] {
            assert!(has(&r.errors, problem), "{problem}: {:?}", r.errors);
        }
        assert!(!has(&r.errors, "files[a.rs]"), "{:?}", r.errors);
    }

    const PASSKEYS: &str = "---
format: goodflows-change/2
id: add-passkeys
size: small
door: two_way
capabilities: [auth]
depends_on: []
goals: [{id: G1, text: Passkeys}]
non_goals: []
anti_goals: []
decisions: []
left_to_builder: [x]
---
";

    /// add-login modifies Passkeys, which active change add-passkeys adds.
    fn with_passkeys(depends_on: &str) -> Vec<(&'static str, String)> {
        let mut files = with(
            "add-login/specs/auth/spec.md",
            "## REMOVED Requirements",
            "### Requirement: Passkeys\nRefs: G1\nPasskeys SHALL also work on Android.\n\n## REMOVED Requirements",
        );
        for (path, text) in &mut files {
            if path.ends_with("add-login/change.md") {
                *text = text.replace("depends_on: []", depends_on);
            }
            if path.ends_with("add-login/qa-scenarios.md") {
                *text = text.replace(
                    "      - {capability: auth, requirement: Sign out, implied: true}",
                    "      - {capability: auth, requirement: Sign out, implied: true}\n      - {capability: auth, requirement: Passkeys, implied: true}",
                );
            }
        }
        files.push((
            "goodflows/changes/add-passkeys/change.md",
            PASSKEYS.to_owned(),
        ));
        files.push((
            "goodflows/changes/add-passkeys/specs/auth/spec.md",
            "## ADDED Requirements\n\n### Requirement: Passkeys\nRefs: G1\nPasskeys SHALL work.\n"
                .to_owned(),
        ));
        files
    }

    #[test]
    fn dependencies_must_be_active_or_archived() {
        let files = with("change.md", "depends_on: []", "depends_on: [nope]");
        assert!(has(
            &report(files.clone()).errors,
            "depends_on names nope, which is neither"
        ));
        let mut files = files;
        files.push((
            "goodflows/changes/archive/2026-11-01-nope/change.md",
            "x".to_owned(),
        ));
        assert_eq!(report(files).errors, Vec::<String>::new());
    }

    #[test]
    fn cycles_name_their_path() {
        let r = report(with(
            "change.md",
            "depends_on: []",
            "depends_on: [add-login]",
        ));
        assert!(
            has(&r.errors, "depends_on makes a cycle: add-login → add-login"),
            "{:?}",
            r.errors
        );
        let mut files = with("change.md", "depends_on: []", "depends_on: [other]");
        files.push((
            "goodflows/changes/other/change.md",
            PASSKEYS
                .replace("id: add-passkeys", "id: other")
                .replace("depends_on: []", "depends_on: [add-login]"),
        ));
        let r = report(files);
        assert!(
            has(&r.errors, "cycle: add-login → other → add-login"),
            "{:?}",
            r.errors
        );
    }

    #[test]
    fn targets_resolve_with_dependency_deltas_applied() {
        let r = report(with_passkeys("depends_on: []"));
        assert!(
            has(&r.errors, "MODIFIED requirement \"Passkeys\" is not in goodflows/specs/auth/spec.md; active change add-passkeys adds this requirement; add add-passkeys to depends_on"),
            "{:?}", r.errors
        );
        let r = report(with_passkeys("depends_on: [add-passkeys]"));
        assert_eq!(r.errors, Vec::<String>::new());
    }

    /// A checkout whose change modifies goodflows/specs/auth/spec.md and
    /// creates goodflows/specs/billing/spec.md, with what archiving it
    /// would write.
    fn landing() -> (tempfile::TempDir, Checked) {
        let mut files = valid();
        files.push((
            "goodflows/changes/add-login/specs/billing/spec.md",
            "## ADDED Requirements\n\n### Requirement: Invoices\nRefs: G1\nAn invoice SHALL be sent monthly.\n\n#### Scenario: Month end\n- **WHEN** a month ends\n- **THEN** an invoice is sent\n".to_owned(),
        ));
        let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let top = project(&files);
        let checked = mergeable(top.path(), "add-login", false).unwrap();
        (top, checked)
    }

    const SUMMARY_PATH: &str = "goodflows/changes/archive/2026-11-25-add-login.md";

    fn assert_as_it_was(top: &Path) {
        assert_eq!(
            std::fs::read_to_string(top.join("goodflows/specs/auth/spec.md")).unwrap(),
            SPEC
        );
        assert!(!top.join("goodflows/specs/billing").exists());
        assert!(!top.join("goodflows/changes/archive").exists());
        assert!(!top.join(SUMMARY_PATH).exists());
        let mut left: Vec<String> = std::fs::read_dir(top.join("goodflows/specs"))
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        assert_eq!(left, ["auth"]);
        assert_eq!(
            std::fs::read_dir(top.join("goodflows/specs/auth"))
                .unwrap()
                .count(),
            1,
            "no staged file is left"
        );
    }

    #[test]
    fn land_puts_the_checkout_back_when_finish_fails() {
        let (top, checked) = landing();
        let extra = [(SUMMARY_PATH.to_owned(), "summary".to_owned())];
        let error = land(
            top.path(),
            &checked,
            &extra,
            &|| false,
            || anyhow::bail!("could not remove the directory"),
            "the checkout is as it was",
        )
        .unwrap_err();
        assert_eq!(
            format!("{error:#}"),
            "the checkout is as it was: could not remove the directory"
        );
        assert_as_it_was(top.path());
    }

    #[test]
    fn land_puts_the_checkout_back_when_interrupted_after_the_first_write() {
        let (top, checked) = landing();
        let extra = [(SUMMARY_PATH.to_owned(), "summary".to_owned())];
        let checks = std::cell::Cell::new(0);
        let finished = std::cell::Cell::new(false);
        let error = land(
            top.path(),
            &checked,
            &extra,
            &|| {
                checks.set(checks.get() + 1);
                checks.get() > 1
            },
            || {
                finished.set(true);
                Ok(())
            },
            "the checkout is as it was",
        )
        .unwrap_err();
        assert!(format!("{error:#}").contains("interrupted"), "{error:#}");
        assert_eq!(checks.get(), 2, "interrupted before the second write");
        assert!(!finished.get());
        assert_as_it_was(top.path());
    }

    /// A staged file whose write fails partway, as on a full disk, is
    /// removed with the rest: its path links to /dev/full.
    #[cfg(target_os = "linux")]
    #[test]
    fn land_removes_a_staged_file_whose_write_fails() {
        let (top, checked) = landing();
        let staged = top.path().join(format!(
            "goodflows/specs/auth/.spec.md.{}",
            std::process::id()
        ));
        std::os::unix::fs::symlink("/dev/full", &staged).unwrap();
        let extra = [(SUMMARY_PATH.to_owned(), "summary".to_owned())];
        let error = land(
            top.path(),
            &checked,
            &extra,
            &|| false,
            || Ok(()),
            "the checkout is as it was",
        )
        .unwrap_err();
        assert!(
            format!("{error:#}").contains("could not write goodflows/specs/auth/spec.md"),
            "{error:#}"
        );
        assert!(std::fs::symlink_metadata(&staged).is_err());
        assert_as_it_was(top.path());
    }

    #[test]
    fn land_writes_every_file_when_nothing_fails() {
        let (top, checked) = landing();
        let extra = [(SUMMARY_PATH.to_owned(), "summary".to_owned())];
        land(top.path(), &checked, &extra, &|| false, || Ok(()), "unused").unwrap();
        assert_ne!(
            std::fs::read_to_string(top.path().join("goodflows/specs/auth/spec.md")).unwrap(),
            SPEC
        );
        assert!(top.path().join("goodflows/specs/billing/spec.md").is_file());
        assert_eq!(
            std::fs::read_to_string(top.path().join(SUMMARY_PATH)).unwrap(),
            "summary"
        );
    }

    #[test]
    fn archive_waits_for_active_dependencies() {
        let files = with_passkeys("depends_on: [add-passkeys]");
        let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let top = project(&files);
        let error = archive(top.path(), "add-login", "2026-11-25", &[]).unwrap_err();
        assert!(
            error
                .to_string()
                .contains("depends on add-passkeys, which is still active"),
            "{error}"
        );
        assert_eq!(
            std::fs::read_to_string(top.path().join("goodflows/specs/auth/spec.md")).unwrap(),
            SPEC
        );
    }
}
