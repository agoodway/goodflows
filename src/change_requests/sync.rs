//! The sync record of a stored change: `.goodflows/changes/<id>.json`
//! under the checkout's top level names the server version the local copy
//! of `goodflows/changes/<id>/` came from, each of its files' SHA-256 at
//! that point, and the branch it was written on. One record per checkout
//! and change id; `.goodflows/changes/<id>.lock` serializes the commands
//! that write it.

use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};

const RECORDS: &str = ".goodflows/changes";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub id: String,
    pub version: u64,
    /// The branch it was written on, null on a detached HEAD.
    pub branch: Option<String>,
    /// SHA-256 of each file of the copy at `version`, by path, artifacts included.
    pub files: BTreeMap<String, String>,
}

fn path(top: &Path, id: &str) -> PathBuf {
    top.join(RECORDS).join(format!("{id}.json"))
}

/// The record of `id`, if there is one.
pub fn read(top: &Path, id: &str) -> Result<Option<Record>> {
    let file = path(top, id);
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("could not read {RECORDS}/{id}.json")),
    };
    let record: Record = serde_json::from_str(&text).map_err(|_| {
        anyhow!("{RECORDS}/{id}.json is not a valid sync record; delete it and run the command again, which finds the version the local copy came from")
    })?;
    if record.id != id {
        bail!("{RECORDS}/{id}.json is the sync record of another change; delete it and run the command again");
    }
    Ok(Some(record))
}

/// Writes `record`, replacing any record of its id at once.
pub fn write(top: &Path, record: &Record) -> Result<()> {
    let staged = stage(top, record)?;
    commit(top, &record.id, &staged)
}

/// Writes `record` beside its final place, for [`commit`] to move it there.
pub fn stage(top: &Path, record: &Record) -> Result<PathBuf> {
    let dir = top.join(RECORDS);
    std::fs::create_dir_all(&dir).with_context(|| format!("could not create {RECORDS}"))?;
    let staged = dir.join(format!(".{}.json.{}", record.id, std::process::id()));
    std::fs::write(&staged, serde_json::to_vec_pretty(record)?)
        .with_context(|| format!("could not write {}", staged.display()))?;
    Ok(staged)
}

/// Moves a staged record into place.
pub fn commit(top: &Path, id: &str, staged: &Path) -> Result<()> {
    std::fs::rename(staged, path(top, id))
        .with_context(|| format!("could not write {RECORDS}/{id}.json"))
}

/// Removes the record of `id`, if there is one.
pub fn remove(top: &Path, id: &str) -> Result<()> {
    match std::fs::remove_file(path(top, id)) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("could not remove {RECORDS}/{id}.json"))
        }
        _ => Ok(()),
    }
}

/// An exclusive lock on the sync record of one change, released when
/// dropped or when the process ends. Dropping it removes the lock file.
pub struct Lock {
    file: File,
    path: PathBuf,
}

impl Drop for Lock {
    fn drop(&mut self) {
        // Removed while still held: a command that opened this file
        // before it was removed finds it gone once it takes the lock, and
        // opens a new one.
        if same_file(&self.file, &self.path) {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

/// Whether `path` still names the open `file`.
fn same_file(file: &File, path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (file.metadata(), std::fs::metadata(path)) {
        (Ok(open), Ok(named)) => open.dev() == named.dev() && open.ino() == named.ino(),
        _ => false,
    }
}

/// Takes the lock on `id`'s sync record, failing at once when another
/// goodflows command holds it.
pub fn lock(top: &Path, id: &str) -> Result<Lock> {
    let dir = top.join(RECORDS);
    std::fs::create_dir_all(&dir).with_context(|| format!("could not create {RECORDS}"))?;
    let path = dir.join(format!("{id}.lock"));
    loop {
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .with_context(|| format!("could not open {RECORDS}/{id}.lock"))?;
        if !crate::retention::flock(&file, true)
            .with_context(|| format!("could not lock {RECORDS}/{id}.lock"))?
        {
            bail!("another goodflows command is syncing change {id}, so nothing was changed; wait for it to finish and run this again");
        }
        // The command that held it removed the file as it let go.
        if same_file(&file, &path) {
            return Ok(Lock { file, path });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_round_trips_and_a_second_lock_is_refused() {
        let top = tempfile::tempdir().unwrap();
        assert_eq!(read(top.path(), "add-login").unwrap(), None);
        let record = Record {
            id: "add-login".into(),
            version: 3,
            branch: Some("plan".into()),
            files: BTreeMap::from([("change.md".into(), "ab".repeat(32))]),
        };
        write(top.path(), &record).unwrap();
        assert_eq!(read(top.path(), "add-login").unwrap(), Some(record));
        let held = lock(top.path(), "add-login").unwrap();
        let error = lock(top.path(), "add-login").err().unwrap();
        assert!(error
            .to_string()
            .contains("another goodflows command is syncing change add-login"));
        drop(held);
        lock(top.path(), "add-login").unwrap();
        remove(top.path(), "add-login").unwrap();
        assert_eq!(read(top.path(), "add-login").unwrap(), None);
    }
}
