//! `goodflows-change-summary/1`: the file an archived change leaves in
//! `goodflows/changes/archive/<date>-<id>.md`, naming the archived version
//! the server holds.

use super::{changes, markdown, verify_run};
use anyhow::{anyhow, Result};
use markdown::Problems;
use serde_json::Value;
use std::path::Path;

/// The `format` of a change summary.
pub const FORMAT: &str = "goodflows-change-summary/1";
/// The keys a summary's front matter must have; `links` is the one
/// optional key.
pub const KEYS: [&str; 7] = [
    "format",
    "id",
    "title",
    "project",
    "version",
    "archived_at",
    "capabilities",
];
/// The longest `title`, in characters.
pub const MAX_TITLE_CHARS: usize = 200;

/// What a valid summary names.
pub struct Summary {
    pub id: String,
    pub version: u64,
    pub archived_at: String,
}

impl Summary {
    /// The name the summary has under `goodflows/changes/archive/`:
    /// `<the date of archived_at>-<id>.md`.
    pub fn file_name(&self) -> String {
        format!("{}-{}.md", &self.archived_at[..10], self.id)
    }
}

/// The summary in `text`, or every problem with it.
pub fn read(text: &str, file: &str) -> Result<Summary> {
    let front = markdown::split(text).ok_or_else(|| {
        anyhow!("{file}: a change summary must start with YAML front matter between --- lines")
    })?;
    let mut problems = Problems::default();
    problems.take(markdown::refuse_anchors(front.yaml, file));
    let fields = markdown::parse(front.yaml, file)?;
    problems.check()?;
    let mut problems = Problems::default();
    for key in fields.as_object().into_iter().flat_map(|o| o.keys()) {
        if !KEYS.contains(&key.as_str()) && key != "links" {
            problems.push(format!(
                "{file}: unknown field {key}; a summary holds only {} and links",
                KEYS.join(", ")
            ));
        }
    }
    for key in KEYS {
        if fields.get(key).is_none() {
            problems.push(format!("{file}: {key} is required"));
        }
    }
    if fields.get("format").is_some() && fields["format"] != FORMAT {
        problems.push(format!("{file}: format must be {FORMAT}"));
    }
    let id = match fields.get("id") {
        None => None,
        Some(value) => match value.as_str().map(super::change_id) {
            Some(Ok(id)) => Some(id),
            Some(Err(rule)) => {
                problems.push(format!("{file}: id {rule}"));
                None
            }
            None => {
                problems.push(format!("{file}: id must be a change id, as a string"));
                None
            }
        },
    };
    if fields.get("title").is_some()
        && !fields["title"]
            .as_str()
            .is_some_and(|t| (1..=MAX_TITLE_CHARS).contains(&t.chars().count()))
    {
        problems.push(format!(
            "{file}: title must be a string of 1 to {MAX_TITLE_CHARS} characters"
        ));
    }
    if fields.get("project").is_some()
        && !fields["project"]
            .as_str()
            .is_some_and(crate::config::valid_project_slug)
    {
        problems.push(format!(
            "{file}: project must be the reporting project, 1-64 bytes matching [a-z0-9][a-z0-9_-]*"
        ));
    }
    if fields.get("version").is_some() && fields["version"].as_u64().is_none_or(|v| v < 1) {
        problems.push(format!(
            "{file}: version must be the archived version's number, a whole number of at least 1"
        ));
    }
    let archived_at = match fields.get("archived_at") {
        None => None,
        Some(value) => match value.as_str() {
            Some(t) if t.ends_with('Z') && verify_run::rfc3339(t) => Some(t.to_owned()),
            _ => {
                problems.push(format!(
                    "{file}: archived_at must be an RFC 3339 UTC time ending in Z, such as 2026-11-19T14:30:00Z"
                ));
                None
            }
        },
    };
    if fields.get("capabilities").is_some()
        && !fields["capabilities"].as_array().is_some_and(|list| {
            list.iter()
                .all(|c| c.as_str().is_some_and(changes::capability_name))
        })
    {
        problems.push(format!(
            "{file}: capabilities must list capability names such as change-requests or area/name (a-z, 0-9 and -)"
        ));
    }
    problems.0.extend(changes::links(&fields, file));
    if front.body.trim().is_empty() {
        problems.push(format!(
            "{file}: the body is empty; write the line naming goodflows change show <id> --version <version>"
        ));
    }
    problems.check()?;
    Ok(Summary {
        id: id.unwrap_or_default(),
        version: fields["version"].as_u64().unwrap_or_default(),
        archived_at: archived_at.unwrap_or_default(),
    })
}

/// The summary `change archive` writes for archived version `version`.
/// Text values are JSON strings, which YAML reads as double-quoted scalars.
pub fn render(
    id: &str,
    title: &str,
    project: &str,
    version: u64,
    archived_at: &str,
    capabilities: &[String],
    links: Option<&Value>,
) -> String {
    let quote = |text: &str| Value::from(text).to_string();
    let capabilities: Vec<String> = capabilities.iter().map(|c| quote(c)).collect();
    let mut text = format!(
        "---\nformat: {FORMAT}\nid: {}\ntitle: {}\nproject: {}\nversion: {version}\narchived_at: {archived_at}\ncapabilities: [{}]\n",
        quote(id),
        quote(title),
        quote(project),
        capabilities.join(", ")
    );
    if let Some(links) = links {
        text.push_str(&format!("links: {links}\n"));
    }
    text.push_str(&format!(
        "---\n\nArchived change {id}. Read it on the server with goodflows change show {id} --version {version}.\n"
    ));
    text
}

/// The problems of the summary at `path`, including a name under
/// `goodflows/changes/archive/` other than `<date>-<id>.md`.
pub fn check(text: &str, file: &str, path: &Path) -> Result<()> {
    let summary = read(text, file)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let expected = summary.file_name();
    if in_archive(path) && name.as_deref() != Some(expected.as_str()) {
        return Err(anyhow!(
            "{file}: a summary under goodflows/changes/archive/ must be named {expected}, the date of its archived_at and its id; rename it"
        ));
    }
    Ok(())
}

/// Whether `path` sits directly in a `goodflows/changes/archive/` directory.
fn in_archive(path: &Path) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    let parent = if parent.as_os_str().is_empty() {
        Path::new(".")
    } else {
        parent
    };
    let Ok(dir) = parent.canonicalize() else {
        return false;
    };
    dir.ends_with("goodflows/changes/archive")
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID: &str = "---\nformat: goodflows-change-summary/1\nid: add-login\ntitle: \"Add login\"\nproject: acme\nversion: 3\narchived_at: 2026-11-19T14:30:00Z\ncapabilities: [auth, area/name]\n---\n\nRead it with goodflows change show add-login --version 3.\n";

    fn errors(text: &str) -> Vec<String> {
        read(text, "s.md")
            .err()
            .map(markdown::problems)
            .unwrap_or_default()
    }

    #[test]
    fn a_valid_summary_reads_and_names_its_file() {
        let summary = read(VALID, "s.md").unwrap();
        assert_eq!(summary.file_name(), "2026-11-19-add-login.md");
        let linked = VALID.replace(
            "capabilities",
            "links: {tickets: [\"GOO-1\"]}\ncapabilities",
        );
        assert_eq!(errors(&linked), Vec::<String>::new());
    }

    #[test]
    fn each_field_is_checked() {
        for (from, to, field) in [
            ("goodflows-change-summary/1", "goodflows-change/2", "format"),
            ("id: add-login", "id: Add_Login", "id"),
            ("title: \"Add login\"", "title: \"\"", "title"),
            ("project: acme", "project: Acme", "project"),
            ("version: 3", "version: 0", "version"),
            ("version: 3", "version: \"3\"", "version"),
            ("14:30:00Z", "14:30:00+02:00", "archived_at"),
            ("[auth, area/name]", "[Auth]", "capabilities"),
            ("project: acme", "project: acme\nstatus: done", "status"),
            ("project: acme\n", "", "project is required"),
            ("project: acme", "project: acme\nlinks: {prs: [1]}", "links"),
        ] {
            let errors = errors(&VALID.replace(from, to));
            assert_eq!(errors.len(), 1, "{to}: {errors:?}");
            assert!(errors[0].contains(field), "{to}: {errors:?}");
        }
        let long = format!("title: \"{}\"", "t".repeat(MAX_TITLE_CHARS + 1));
        assert!(errors(&VALID.replace("title: \"Add login\"", &long))[0].contains("title"));
        let bodyless = VALID.split_inclusive("---\n").take(2).collect::<String>();
        assert!(errors(&bodyless)[0].contains("body"));
        for (from, field) in [
            ("format: goodflows-change-summary/1", "format"),
            ("id: add-login", "id"),
            ("title: \"Add login\"", "title"),
            ("project: acme", "project"),
            ("version: 3", "version"),
            ("archived_at: 2026-11-19T14:30:00Z", "archived_at"),
            ("capabilities: [auth, area/name]", "capabilities"),
        ] {
            let key = from.split(':').next().unwrap();
            let errors = errors(&VALID.replace(from, &format!("{key}: null")));
            assert_eq!(errors.len(), 1, "{key}: null: {errors:?}");
            assert!(errors[0].contains(field), "{key}: null: {errors:?}");
        }
    }

    #[test]
    fn a_rendered_summary_reads_back_for_ids_yaml_would_read_as_other_types() {
        for id in ["1234", "null", "true", "1e3", "add-login"] {
            let text = render(
                id,
                "Add login",
                "1234",
                3,
                "2026-11-19T14:30:00Z",
                &["auth".to_owned()],
                None,
            );
            let summary = read(&text, "s.md").unwrap_or_else(|e| panic!("{id}: {e:#}\n{text}"));
            assert_eq!(summary.id, id);
            assert_eq!(summary.version, 3);
        }
    }
}
