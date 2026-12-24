//! Config layers: the base file, an optional product-owned `X.repo.toml`
//! and a gitignored `X.local.toml` beside it, merged as TOML tables before
//! the result is deserialized and validated once.

use anyhow::Result;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Which file a layer is, in merge order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LayerRole {
    Base,
    Repo,
    Local,
}

impl LayerRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Base => "base",
            Self::Repo => "repo",
            Self::Local => "local",
        }
    }
}

/// Whether a layer took part in the merge, and why not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LayerState {
    Applied,
    Absent,
    /// The local layer under CI.
    SkippedCi,
    /// The local layer for Sprite runs and commands.
    SkippedSprite,
    /// Either sibling under `--base-only`.
    SkippedBaseOnly,
}

impl LayerState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::Absent => "absent",
            Self::SkippedCi => "skipped_ci",
            Self::SkippedSprite => "skipped_sprite",
            Self::SkippedBaseOnly => "skipped_base_only",
        }
    }
}

#[derive(Debug, Clone)]
pub struct LayerFile {
    pub role: LayerRole,
    pub path: PathBuf,
    pub state: LayerState,
}

/// The merged document and where each value came from.
#[derive(Debug, Clone)]
pub struct Merged {
    pub table: toml::Table,
    /// Every layer, applied or not, in merge order.
    pub layers: Vec<LayerFile>,
    /// Key path, such as `jobs.test.command` or `settings.env.RUST_LOG`, to
    /// the last layer that set it. A replaced array is recorded at its own path.
    pub sources: BTreeMap<String, LayerRole>,
}

/// Each layer's state for a run's `execution.config_layers`.
pub fn states(layers: &[LayerFile]) -> crate::requirements::Layers {
    let mut states = crate::requirements::Layers::default();
    for layer in layers {
        let state = layer.state.as_str().to_owned();
        match layer.role {
            LayerRole::Base => states.base = state,
            LayerRole::Repo => states.repo = state,
            LayerRole::Local => states.local = state,
        }
    }
    states
}

/// The three layer paths for a base file: `X.toml` pairs with `X.repo.toml`
/// and `X.local.toml` in the same directory.
pub fn layer_paths(base: &Path) -> [(LayerRole, PathBuf); 3] {
    let sibling = |suffix: &str| -> PathBuf {
        let Some(name) = base.file_name() else {
            let mut whole = base.as_os_str().to_os_string();
            whole.push(suffix);
            return PathBuf::from(whole);
        };
        let mut stem = if base.extension().is_some_and(|ext| ext == "toml") {
            base.file_stem().unwrap_or(name).to_os_string()
        } else {
            name.to_os_string()
        };
        stem.push(suffix);
        base.with_file_name(stem)
    };
    [
        (LayerRole::Base, base.to_path_buf()),
        (LayerRole::Repo, sibling(".repo.toml")),
        (LayerRole::Local, sibling(".local.toml")),
    ]
}

/// `Some(SkippedCi)` when the local layer must not apply: `CI` is set to
/// anything other than empty, `0` or `false`, or `GITHUB_ACTIONS` is `true`.
pub fn local_skip(lookup: &dyn Fn(&str) -> Option<String>) -> Option<LayerState> {
    let ci = lookup("CI")
        .is_some_and(|v| !(v.is_empty() || v == "0" || v.eq_ignore_ascii_case("false")));
    let actions = lookup("GITHUB_ACTIONS").is_some_and(|v| v == "true");
    (ci || actions).then_some(LayerState::SkippedCi)
}

/// Merge layers in base, repo, local order. Only jobs merge by name.
pub fn merge(layers: Vec<(LayerRole, PathBuf, toml::Table)>) -> Result<Merged> {
    let mut layers = layers.into_iter();
    let (role, path, table) = layers.next().ok_or_else(|| {
        crate::config::ConfigError::new("missing_config", "config merge requires a base file")
    })?;
    let base_file = file_label(&path);
    let mut merger = Merger {
        sources: BTreeMap::new(),
        role,
        base_file,
        file: String::new(),
    };
    let mut acc = table;
    for (key, value) in &acc {
        merger.record(&[key.as_str()], value);
    }
    let mut files = vec![LayerFile {
        role,
        path,
        state: LayerState::Applied,
    }];
    for (role, path, table) in layers {
        merger.role = role;
        merger.file = file_label(&path);
        merger.check_layer(&table)?;
        merger.merge_table(&mut acc, table, &[], Group::None)?;
        files.push(LayerFile {
            role,
            path,
            state: LayerState::Applied,
        });
    }
    Ok(Merged {
        table: acc,
        layers: files,
        sources: merger.sources,
    })
}

const JOB_GROUP: &[&str] = &["command", "steps", "workflow"];
const PROJECT_GROUP: &[&str] = &["project", "project_env"];

fn file_label(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn layer_error(file: &str, message: String) -> anyhow::Error {
    crate::config::ConfigError::invalid(vec![format!("{file}: {message}")])
}

/// Whether `path` is where a jobs list lives: `jobs` or `workflows.NAME.jobs`.
fn is_jobs_path(path: &[&str]) -> bool {
    matches!(path, ["jobs"] | ["workflows", _, "jobs"])
}

fn source_key(path: &[&str]) -> String {
    if !path.iter().any(|part| part.contains(['.', '"', '\\'])) {
        return path.join(".");
    }
    path.iter()
        .map(|part| {
            if part.contains(['.', '"', '\\']) {
                serde_json::to_string(part).expect("strings serialize as JSON")
            } else {
                part.to_string()
            }
        })
        .collect::<Vec<_>>()
        .join(".")
}

fn tables(value: &toml::Value) -> Option<&Vec<toml::Value>> {
    value
        .as_array()
        .filter(|items| items.iter().all(toml::Value::is_table))
}

#[derive(Clone, Copy)]
enum Group {
    None,
    Job,
}

struct Merger {
    sources: BTreeMap<String, LayerRole>,
    role: LayerRole,
    base_file: String,
    file: String,
}

impl Merger {
    /// Record every leaf of `value` at `path` as set by the current layer.
    fn record(&mut self, path: &[&str], value: &toml::Value) {
        match value {
            toml::Value::Table(table) => {
                for (key, child) in table {
                    self.record(&[path, &[key.as_str()]].concat(), child);
                }
            }
            toml::Value::Array(_) if is_jobs_path(path) && tables(value).is_some() => {
                for (index, job) in value.as_array().into_iter().flatten().enumerate() {
                    let fallback = format!("#{}", index + 1);
                    let name = job
                        .get("name")
                        .and_then(toml::Value::as_str)
                        .unwrap_or(&fallback);
                    self.record(&[path, &[name]].concat(), job);
                }
            }
            _ => {
                self.sources.insert(source_key(path), self.role);
            }
        }
    }

    /// Drop the sources at `path` and below it.
    fn forget(&mut self, path: &[&str]) {
        let key = source_key(path);
        self.sources.remove(&key);
        let prefix = format!("{key}.");
        let keys: Vec<_> = self
            .sources
            .range(prefix.clone()..)
            .take_while(|(name, _)| name.starts_with(&prefix))
            .map(|(name, _)| name.clone())
            .collect();
        for name in keys {
            self.sources.remove(&name);
        }
    }

    /// Every job name in a jobs list, by index; an error naming `file` for a
    /// job without a string name or a name used twice.
    fn job_names(
        file: &str,
        path: &[&str],
        jobs: &[toml::Value],
    ) -> Result<BTreeMap<String, usize>> {
        let mut names = BTreeMap::new();
        let where_ = source_key(path);
        for (index, job) in jobs.iter().enumerate() {
            let entry = index + 1;
            let Some(name) = job.get("name").and_then(toml::Value::as_str) else {
                return Err(layer_error(
                    file,
                    format!("{where_} entry {entry} has no name"),
                ));
            };
            if names.insert(name.to_string(), index).is_some() {
                return Err(layer_error(
                    file,
                    format!(
                        "{where_} entry {entry} repeats job name '{}'",
                        name.escape_debug()
                    ),
                ));
            }
        }
        Ok(names)
    }

    /// Check every jobs list in an overlay before it merges.
    fn check_layer(&self, table: &toml::Table) -> Result<()> {
        if let Some(jobs) = table.get("jobs").and_then(tables) {
            Self::job_names(&self.file, &["jobs"], jobs)?;
        }
        let workflows = table.get("workflows").and_then(toml::Value::as_table);
        for (name, workflow) in workflows.into_iter().flatten() {
            if let Some(jobs) = workflow.get("jobs").and_then(tables) {
                Self::job_names(&self.file, &["workflows", name, "jobs"], jobs)?;
            }
        }
        Ok(())
    }

    fn merge_table(
        &mut self,
        acc: &mut toml::Table,
        over: toml::Table,
        path: &[&str],
        group: Group,
    ) -> Result<()> {
        let exclusive = match group {
            Group::Job => Some(JOB_GROUP),
            Group::None if path == ["reporting"] => Some(PROJECT_GROUP),
            Group::None => None,
        };
        if let Some(keys) = exclusive {
            if keys.iter().any(|key| over.contains_key(*key)) {
                for key in keys.iter().filter(|key| !over.contains_key(**key)) {
                    if acc.remove(*key).is_some() {
                        self.forget(&[path, &[key]].concat());
                    }
                }
            }
        }
        for (key, value) in over {
            let child = [path, &[key.as_str()]].concat();
            match (acc.get_mut(&key), value) {
                (Some(toml::Value::Table(earlier)), toml::Value::Table(later))
                    if !matches!(group, Group::Job) || key != "condition" =>
                {
                    self.merge_table(earlier, later, &child, Group::None)?;
                }
                (Some(toml::Value::Array(earlier)), toml::Value::Array(later))
                    if is_jobs_path(&child)
                        && earlier.iter().all(toml::Value::is_table)
                        && later.iter().all(toml::Value::is_table) =>
                {
                    self.merge_jobs(earlier, later, &child)?;
                }
                (_, later) => {
                    self.forget(&child);
                    self.record(&child, &later);
                    acc.insert(key, later);
                }
            }
        }
        Ok(())
    }

    /// Merge jobs by name: a known job merges in place, a new one appends.
    fn merge_jobs(
        &mut self,
        acc: &mut Vec<toml::Value>,
        over: Vec<toml::Value>,
        path: &[&str],
    ) -> Result<()> {
        let mut names = Self::job_names(&self.base_file, path, acc)?;
        Self::job_names(&self.file, path, &over)?;
        for job in over {
            let toml::Value::Table(job) = job else {
                continue;
            };
            let Some(name) = job.get("name").and_then(toml::Value::as_str) else {
                continue;
            };
            let name = name.to_string();
            let child = [path, &[name.as_str()]].concat();
            match names.get(&name).and_then(|&index| acc.get_mut(index)) {
                Some(toml::Value::Table(earlier)) => {
                    self.merge_table(earlier, job, &child, Group::Job)?;
                }
                _ => {
                    let job = toml::Value::Table(job);
                    self.forget(&child);
                    self.record(&child, &job);
                    names.insert(name, acc.len());
                    acc.push(job);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(role: LayerRole, file: &str, text: &str) -> (LayerRole, PathBuf, toml::Table) {
        (
            role,
            PathBuf::from("/proj").join(file),
            toml::from_str(text).unwrap(),
        )
    }

    fn two(base: &str, repo: &str) -> Result<Merged> {
        merge(vec![
            layer(LayerRole::Base, "goodflows.toml", base),
            layer(LayerRole::Repo, "goodflows.repo.toml", repo),
        ])
    }

    fn jobs(merged: &Merged) -> &Vec<toml::Value> {
        merged.table["jobs"].as_array().unwrap()
    }

    fn names(jobs: &[toml::Value]) -> Vec<&str> {
        jobs.iter().map(|j| j["name"].as_str().unwrap()).collect()
    }

    #[test]
    fn command_overlay_replaces_base_steps() {
        let merged = two(
            r#"
            [[jobs]]
            name = "test"
            timeout_secs = 60
            [[jobs.steps]]
            id = "a"
            command = "a"
            "#,
            r#"
            [[jobs]]
            name = "test"
            command = "cargo test"
            "#,
        )
        .unwrap();
        let job = jobs(&merged)[0].as_table().unwrap();
        assert_eq!(job["command"].as_str(), Some("cargo test"));
        assert!(!job.contains_key("steps"));
        assert_eq!(job["timeout_secs"].as_integer(), Some(60));
        assert_eq!(
            merged.sources.get("jobs.test.command"),
            Some(&LayerRole::Repo)
        );
        assert_eq!(
            merged.sources.get("jobs.test.timeout_secs"),
            Some(&LayerRole::Base)
        );
        assert!(!merged.sources.contains_key("jobs.test.steps"));
    }

    #[test]
    fn new_job_appends_and_base_order_stays() {
        let merged = two(
            r#"
            [[jobs]]
            name = "b"
            command = "b"
            [[jobs]]
            name = "a"
            command = "a"
            "#,
            r#"
            [[jobs]]
            name = "c"
            command = "c"
            [[jobs]]
            name = "a"
            command = "a2"
            "#,
        )
        .unwrap();
        assert_eq!(names(jobs(&merged)), ["b", "a", "c"]);
        assert_eq!(jobs(&merged)[1]["command"].as_str(), Some("a2"));
        assert_eq!(merged.layers.len(), 2);
        assert!(merged.layers.iter().all(|l| l.state == LayerState::Applied));
    }

    #[test]
    fn tables_merge_by_key_and_arrays_replace() {
        let merged = two(
            r#"
            [settings]
            pass_env = ["HOME", "PATH"]
            fail_fast = false
            [settings.env]
            A = "1"
            B = "1"
            [[jobs]]
            name = "test"
            command = "t"
            depends_on = ["x", "y"]
            "#,
            r#"
            [settings]
            pass_env = ["TERM"]
            [settings.env]
            B = "2"
            C = "2"
            [[jobs]]
            name = "test"
            depends_on = ["z"]
            "#,
        )
        .unwrap();
        let settings = merged.table["settings"].as_table().unwrap();
        let env = settings["env"].as_table().unwrap();
        assert_eq!(env["A"].as_str(), Some("1"));
        assert_eq!(env["B"].as_str(), Some("2"));
        assert_eq!(env["C"].as_str(), Some("2"));
        assert_eq!(settings["fail_fast"].as_bool(), Some(false));
        assert_eq!(settings["pass_env"], toml::Value::from(vec!["TERM"]));
        let job = &jobs(&merged)[0];
        assert_eq!(job["depends_on"], toml::Value::from(vec!["z"]));
        assert_eq!(job["command"].as_str(), Some("t"));
        assert_eq!(merged.sources.get("settings.env.A"), Some(&LayerRole::Base));
        assert_eq!(merged.sources.get("settings.env.B"), Some(&LayerRole::Repo));
        assert_eq!(
            merged.sources.get("settings.pass_env"),
            Some(&LayerRole::Repo)
        );
        assert_eq!(
            merged.sources.get("jobs.test.depends_on"),
            Some(&LayerRole::Repo)
        );
        assert!(!merged
            .sources
            .keys()
            .any(|k| k.starts_with("settings.pass_env.")));
    }

    #[test]
    fn project_replaces_project_env() {
        let merged = two(
            "[reporting]\nproject_env = \"GF_PROJECT\"\nurl = \"u\"\n",
            "[reporting]\nproject = \"acme\"\n",
        )
        .unwrap();
        let reporting = merged.table["reporting"].as_table().unwrap();
        assert_eq!(reporting["project"].as_str(), Some("acme"));
        assert!(!reporting.contains_key("project_env"));
        assert_eq!(reporting["url"].as_str(), Some("u"));
        assert!(!merged.sources.contains_key("reporting.project_env"));
    }

    #[test]
    fn partitions_type_change_replaces() {
        let merged = two(
            r#"
            [[jobs]]
            name = "test"
            command = "t"
            partitions = { count = 2, strategy = "hash" }
            "#,
            r#"
            [[jobs]]
            name = "test"
            partitions = 4
            "#,
        )
        .unwrap();
        assert_eq!(jobs(&merged)[0]["partitions"].as_integer(), Some(4));
        assert_eq!(
            merged.sources.get("jobs.test.partitions"),
            Some(&LayerRole::Repo)
        );
        assert!(!merged.sources.contains_key("jobs.test.partitions.count"));
    }

    #[test]
    fn workflow_jobs_merge_by_name() {
        let merged = two(
            r#"
            [workflows.ci]
            settings = { parallelism = 2 }
            [[workflows.ci.jobs]]
            name = "lint"
            command = "l"
            env = { A = "1" }
            [[workflows.ci.jobs]]
            name = "test"
            command = "t"
            "#,
            r#"
            [[workflows.ci.jobs]]
            name = "lint"
            env = { FOO = "bar" }
            [[workflows.ci.jobs]]
            name = "build"
            command = "b"
            "#,
        )
        .unwrap();
        let ci = merged.table["workflows"]["ci"].as_table().unwrap();
        let ci_jobs = ci["jobs"].as_array().unwrap();
        assert_eq!(names(ci_jobs), ["lint", "test", "build"]);
        assert_eq!(ci_jobs[0]["command"].as_str(), Some("l"));
        assert_eq!(ci_jobs[0]["env"]["A"].as_str(), Some("1"));
        assert_eq!(ci["settings"]["parallelism"].as_integer(), Some(2));
        assert_eq!(
            merged.sources.get("workflows.ci.jobs.lint.env.FOO"),
            Some(&LayerRole::Repo)
        );
        assert_eq!(
            merged.sources.get("workflows.ci.jobs.lint.command"),
            Some(&LayerRole::Base)
        );
    }

    fn message(result: Result<Merged>) -> String {
        let error = result.unwrap_err();
        let config = error.downcast_ref::<crate::config::ConfigError>().unwrap();
        assert_eq!(config.code, "config_invalid");
        config.to_string()
    }

    #[test]
    fn missing_and_duplicate_names_name_the_file() {
        let base = "[[jobs]]\nname = \"test\"\ncommand = \"t\"\n";
        assert_eq!(
            message(two(
                base,
                "[[jobs]]\nname = \"a\"\n[[jobs]]\ncommand = \"x\"\n"
            )),
            "goodflows.repo.toml: jobs entry 2 has no name"
        );
        assert_eq!(
            message(two(base, "[[jobs]]\nname = 3\n")),
            "goodflows.repo.toml: jobs entry 1 has no name"
        );
        assert_eq!(
            message(two(
                base,
                "[[jobs]]\nname = \"a\"\n[[jobs]]\nname = \"a\"\n"
            )),
            "goodflows.repo.toml: jobs entry 2 repeats job name 'a'"
        );
        assert_eq!(
            message(two("", "[[workflows.ci.jobs]]\ncommand = \"x\"\n")),
            "goodflows.repo.toml: workflows.ci.jobs entry 1 has no name"
        );
        assert_eq!(
            message(two(
                "[[jobs]]\nname = \"a\"\n[[jobs]]\nname = \"a\"\n",
                "[[jobs]]\nname = \"b\"\n"
            )),
            "goodflows.toml: jobs entry 2 repeats job name 'a'"
        );
    }

    #[test]
    fn non_table_jobs_replace() {
        let merged = two("jobs = 3\n", "[[jobs]]\nname = \"a\"\ncommand = \"x\"\n").unwrap();
        assert_eq!(names(jobs(&merged)), ["a"]);
        assert_eq!(merged.sources.get("jobs.a.command"), Some(&LayerRole::Repo));
        assert!(!merged.sources.contains_key("jobs"));
        let merged = two("[[jobs]]\nname = \"a\"\ncommand = \"x\"\n", "jobs = []\n").unwrap();
        assert_eq!(names(jobs(&merged)), ["a"]);
        let merged = two("[[jobs]]\nname = \"a\"\n", "jobs = [1]\n").unwrap();
        assert_eq!(merged.table["jobs"], toml::Value::from(vec![1]));
        assert_eq!(merged.sources.get("jobs"), Some(&LayerRole::Repo));
    }

    #[test]
    fn local_overrides_repo_overrides_base() {
        let merged = merge(vec![
            layer(
                LayerRole::Base,
                "goodflows.toml",
                "[settings]\nparallelism = 1\nfail_fast = false\n",
            ),
            layer(
                LayerRole::Repo,
                "goodflows.repo.toml",
                "[settings]\nparallelism = 2\ntimeout_secs = 9\n",
            ),
            layer(
                LayerRole::Local,
                "goodflows.local.toml",
                "[settings]\nparallelism = 3\n",
            ),
        ])
        .unwrap();
        let settings = merged.table["settings"].as_table().unwrap();
        assert_eq!(settings["parallelism"].as_integer(), Some(3));
        assert_eq!(settings["fail_fast"].as_bool(), Some(false));
        assert_eq!(
            merged.sources.get("settings.parallelism"),
            Some(&LayerRole::Local)
        );
        assert_eq!(
            merged.sources.get("settings.timeout_secs"),
            Some(&LayerRole::Repo)
        );
        assert_eq!(
            merged.sources.get("settings.fail_fast"),
            Some(&LayerRole::Base)
        );
        let roles: Vec<_> = merged.layers.iter().map(|l| l.role).collect();
        assert_eq!(roles, [LayerRole::Base, LayerRole::Repo, LayerRole::Local]);
    }

    #[test]
    fn local_skip_truth_table() {
        let skip = |vars: &[(&str, &str)]| {
            let vars: Vec<(String, String)> = vars
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            local_skip(&move |key| vars.iter().find(|(k, _)| k == key).map(|(_, v)| v.clone()))
        };
        let ci = Some(LayerState::SkippedCi);
        assert_eq!(skip(&[("CI", "1")]), ci);
        assert_eq!(skip(&[("CI", "true")]), ci);
        assert_eq!(skip(&[("CI", "yes")]), ci);
        assert_eq!(skip(&[("CI", "false")]), None);
        assert_eq!(skip(&[("CI", "FALSE")]), None);
        assert_eq!(skip(&[("CI", "0")]), None);
        assert_eq!(skip(&[("CI", "")]), None);
        assert_eq!(skip(&[]), None);
        assert_eq!(skip(&[("GITHUB_ACTIONS", "true")]), ci);
        assert_eq!(skip(&[("GITHUB_ACTIONS", "false")]), None);
        assert_eq!(skip(&[("CI", "0"), ("GITHUB_ACTIONS", "true")]), ci);
    }

    #[test]
    fn layer_paths_pair_with_the_base() {
        let paths = |base: &str| layer_paths(Path::new(base)).map(|(_, p)| p);
        assert_eq!(
            paths("goodflows.toml"),
            [
                "goodflows.toml",
                "goodflows.repo.toml",
                "goodflows.local.toml"
            ]
            .map(PathBuf::from)
        );
        assert_eq!(
            paths(".goodflows.toml"),
            [
                ".goodflows.toml",
                ".goodflows.repo.toml",
                ".goodflows.local.toml"
            ]
            .map(PathBuf::from)
        );
        assert_eq!(
            paths("sub/ci.toml"),
            ["sub/ci.toml", "sub/ci.repo.toml", "sub/ci.local.toml"].map(PathBuf::from)
        );
        assert_eq!(
            paths("sub/config"),
            [
                "sub/config",
                "sub/config.repo.toml",
                "sub/config.local.toml"
            ]
            .map(PathBuf::from)
        );
        let roles = layer_paths(Path::new("goodflows.toml")).map(|(r, _)| r);
        assert_eq!(roles, [LayerRole::Base, LayerRole::Repo, LayerRole::Local]);
    }
}
