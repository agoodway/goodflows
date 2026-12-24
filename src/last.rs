//! The last-run record: every local run's `summary` events, kept beside the
//! config so `goodflows last` can show them again and `goodflows run
//! --failed` can rerun what did not pass. Unlike the opt-in history file it
//! is always written, it keeps only the latest run, and it holds the failure
//! output tails that history never stores.

use crate::config::ConfigError;
use crate::output::Output;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// `.goodflows/last/<config file name>.json` beside the config file.
pub fn path(config_file: &Path) -> PathBuf {
    let mut name = config_file.file_name().unwrap_or_default().to_os_string();
    name.push(".json");
    config_file
        .parent()
        .unwrap_or(Path::new("."))
        .join(".goodflows/last")
        .join(name)
}

#[derive(Deserialize)]
struct Record {
    /// The explicit `--config` the run was given, which its rerun hint keeps.
    #[serde(default)]
    config: Option<String>,
    /// The run's exit code. Records written before it was kept have none.
    #[serde(default)]
    exit_code: Option<u8>,
    /// The caller's enforcement choices, which `run --failed` keeps.
    /// Records written before enforcement have none.
    #[serde(default)]
    enforcement: Option<Enforcement>,
    /// Every invocation's summary in the order the run emitted them: called
    /// workflows first, the root last.
    summaries: Vec<Summary>,
}

#[derive(Serialize, Deserialize)]
struct Summary {
    workflow: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    environment: Option<String>,
    /// Set when the run calls workflows, so its events carry invocations.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    invocation: Option<Invocation>,
    /// A signal arrived before the summary.
    interrupted: bool,
    /// The `summary` event before `Output` adds the context above.
    event: Value,
}

/// What `run --failed` must carry over from the run it retries.
#[derive(Serialize, Deserialize, Default)]
struct Enforcement {
    #[serde(default)]
    diagnostic: bool,
    #[serde(default)]
    config_mode: crate::requirements::ConfigMode,
    /// The root's CLI requirement names, inherited by a retry.
    #[serde(default)]
    cli_required: Vec<String>,
    #[serde(default)]
    require_reporting: bool,
    /// Not kept by a retry, which is always partial, but by the full rerun
    /// hint `last` prints again.
    #[serde(default)]
    require_complete: bool,
}

#[derive(Serialize, Deserialize)]
struct Invocation {
    id: String,
    /// The parent run id and caller job of a called workflow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    parent: Option<(String, String)>,
}

/// Collects one local run's summaries; the root invocation writes them.
pub struct Recorder {
    paths: Vec<PathBuf>,
    summaries: Mutex<Vec<Summary>>,
}

impl Recorder {
    pub fn new(config_file: &Path) -> Self {
        Self {
            paths: vec![path(config_file)],
            summaries: Mutex::default(),
        }
    }

    /// Also write the record to `path`: a detached run keeps its own copy,
    /// which a later run cannot replace.
    pub fn also(mut self, path: PathBuf) -> Self {
        self.paths.push(path);
        self
    }

    /// Keep one invocation's `summary` event with the context `Output` adds
    /// to it: `invocation` is its id and any parent run and caller job.
    pub fn add(
        &self,
        workflow: &str,
        environment: Option<&str>,
        invocation: Option<(&str, Option<(&str, &str)>)>,
        interrupted: bool,
        event: Value,
    ) {
        let summary = Summary {
            workflow: workflow.into(),
            environment: environment.map(Into::into),
            invocation: invocation.map(|(id, parent)| Invocation {
                id: id.into(),
                parent: parent.map(|(run, job)| (run.into(), job.into())),
            }),
            interrupted,
            event,
        };
        self.summaries
            .lock()
            .expect("last run mutex poisoned")
            .push(summary);
    }

    /// Replace the record with the summaries kept so far and the run's
    /// `exit_code`. The root calls this after adding its own summary, which
    /// is last.
    pub fn write(
        &self,
        config: Option<&str>,
        exit_code: u8,
        enforcement: &crate::requirements::Context,
    ) -> Result<()> {
        let summaries = self.summaries.lock().expect("last run mutex poisoned");
        let enforcement = Enforcement {
            diagnostic: enforcement.diagnostic,
            config_mode: enforcement.config_mode,
            cli_required: enforcement.cli.clone(),
            require_reporting: enforcement.require_reporting,
            require_complete: enforcement.require_complete,
        };
        let mut bytes = serde_json::to_vec(&json!({
            "schema_version": 1,
            "config": config,
            "exit_code": exit_code,
            "enforcement": enforcement,
            "summaries": &*summaries,
        }))?;
        bytes.push(b'\n');
        // Every path is written even when an earlier one fails; the first
        // failure is returned.
        let write = |path: &PathBuf| -> Result<()> {
            let dir = path.parent().context("last run path has no parent")?;
            crate::fsutil::create_state_dir(dir)
                .with_context(|| format!("create {}", dir.display()))?;
            crate::fsutil::write_atomic(path, &bytes, true)
                .with_context(|| format!("write {}", path.display()))
        };
        let results: Vec<_> = self.paths.iter().map(write).collect();
        results.into_iter().collect()
    }
}

/// The record for `config_file`, with at least the root summary.
fn read(config_file: &Path) -> Result<Record> {
    let path = path(config_file);
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let mut error = ConfigError::new(
                "no_last_run",
                format!(
                    "no previous local run of {} (looked for {})",
                    config_file.display(),
                    path.display()
                ),
            );
            error.hint = Some("run `goodflows run` first".into());
            return Err(error.into());
        }
        Err(error) => {
            return Err(error).with_context(|| format!("read {}", path.display()));
        }
    };
    parse(&path, &bytes)
}

fn parse(path: &Path, bytes: &[u8]) -> Result<Record> {
    let record: Record =
        serde_json::from_slice(bytes).with_context(|| format!("parse {}", path.display()))?;
    anyhow::ensure!(
        !record.summaries.is_empty(),
        "{} holds no run summary",
        path.display()
    );
    Ok(record)
}

/// `goodflows last`: emit the last run's summaries again, exactly as the run
/// emitted them, so text mode prints the same reports and failure details,
/// and exit with the run's final exit code, which a required delivery or
/// completeness can make nonzero although the jobs passed.
pub async fn show(config_file: &Path, output: &Output) -> Result<u8> {
    let record = read(config_file)?;
    let root = record
        .summaries
        .last()
        .expect("read keeps the root summary");
    // A record from before `exit_code` was kept: 0 for a pass, else 1, as
    // the signal number of an interrupted run is unknown.
    let code = record
        .exit_code
        .or_else(|| root.event["exit_code"].as_u64().map(|code| code as u8))
        .unwrap_or(if root.event["success"] == true && !root.interrupted {
            0
        } else {
            1
        });
    emit(record, output).await?;
    Ok(code)
}

/// Emit the summaries of the record a [`Recorder`] wrote at `path`, as
/// [`show`] does.
pub async fn replay(path: &Path, output: &Output) -> Result<()> {
    let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    emit(parse(path, &bytes)?, output).await
}

/// The root `summary` event of the record a [`Recorder`] wrote at `path`.
pub fn root_summary(path: &Path) -> Result<Value> {
    let bytes = std::fs::read(path).with_context(|| format!("read {}", path.display()))?;
    let mut record = parse(path, &bytes)?;
    Ok(record
        .summaries
        .pop()
        .expect("parse keeps the root summary")
        .event)
}

async fn emit(record: Record, output: &Output) -> Result<()> {
    let root = record.summaries.len() - 1;
    let guarantees = record
        .enforcement
        .as_ref()
        .map(|e| (e.require_complete, e.require_reporting));
    for (index, summary) in record.summaries.into_iter().enumerate() {
        let mut output = output.with_workflow(&summary.workflow);
        if let Some(environment) = &summary.environment {
            output = output.with_environment(environment);
        }
        if let Some(invocation) = &summary.invocation {
            let parent = invocation
                .parent
                .as_ref()
                .map(|(run, job)| (run.as_str(), job.as_str()));
            output = output.with_invocation(&invocation.id, parent);
        }
        // Only the root report offers a rerun, which keeps `--config` and
        // the run's guarantees.
        let config = record.config.as_deref().filter(|_| index == root);
        if let Some((complete, reporting)) = guarantees.filter(|_| index == root) {
            output = output.with_guarantees(complete, reporting);
        }
        output
            .emit_summary(summary.event, config, None, summary.interrupted)
            .await?;
    }
    Ok(())
}

/// What `goodflows run --failed` reruns: the last run's workflow and
/// environment, and the jobs its `Rerun failed:` hint names.
#[derive(Debug)]
pub struct Failed {
    pub workflow: String,
    pub environment: Option<String>,
    pub jobs: Vec<String>,
    /// The retried run's diagnostic mode, trust mode, CLI requirement names
    /// and delivery guarantee, all kept by the retry.
    pub diagnostic: bool,
    pub config_mode: crate::requirements::ConfigMode,
    pub cli_required: Vec<String>,
    pub require_reporting: bool,
    /// The configured requirement names the retried run evaluated, when it
    /// recorded them.
    config_required: Option<Vec<String>>,
}

impl Failed {
    /// Refuse a retry when the workflow's configured `require_passed` is
    /// not the one the retried run evaluated: the retry keeps the original
    /// policy sources instead of silently dropping or adding names. A record
    /// from before enforcement is not checked.
    pub fn check_config_required(&self, now: &[String]) -> Result<()> {
        match &self.config_required {
            Some(before) if before != now => {
                let list = |names: &[String]| {
                    if names.is_empty() {
                        "none".to_owned()
                    } else {
                        names.join(", ")
                    }
                };
                let mut error = ConfigError::new(
                    "required_jobs_changed",
                    format!(
                        "run --failed: workflow '{}' now requires [{}], but the last run required [{}]",
                        self.workflow,
                        list(now),
                        list(before)
                    ),
                );
                error.hint = Some("rerun the whole workflow".into());
                Err(error.into())
            }
            _ => Ok(()),
        }
    }
}

/// The last run's failed selection. A `workflow` or `environment` the
/// caller named must match the last run's.
pub fn failed(
    config_file: &Path,
    workflow: Option<&str>,
    environment: Option<&str>,
) -> Result<Failed> {
    let record = read(config_file)?;
    let root = record
        .summaries
        .last()
        .expect("read keeps the root summary");
    let last = describe(&root.workflow, root.environment.as_deref());
    if workflow.is_some_and(|name| name != root.workflow)
        || environment.is_some_and(|name| Some(name) != root.environment.as_deref())
    {
        let asked = describe(workflow.unwrap_or(&root.workflow), environment);
        return Err(ConfigError::new(
            "no_last_run",
            format!("no previous local run of {asked}; the last run was {last}"),
        )
        .into());
    }
    let jobs = crate::output::rerun_names(&root.event);
    if jobs.is_empty() {
        let outcome = root.event["outcome"].as_str().unwrap_or("unknown");
        return Err(ConfigError::new(
            "no_failed_jobs",
            format!("the last run of {last} has no failed jobs to rerun (outcome: {outcome})"),
        )
        .into());
    }
    // Only a record that kept enforcement names its configured requirements;
    // before it, a missing `requirements` meant nothing either way.
    let config_required = record.enforcement.is_some().then(|| {
        root.event["requirements"]["sources"]["config"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|name| name.as_str().map(str::to_owned))
            .collect()
    });
    let enforcement = record.enforcement.unwrap_or_default();
    Ok(Failed {
        workflow: root.workflow.clone(),
        environment: root.environment.clone(),
        jobs,
        diagnostic: enforcement.diagnostic,
        config_mode: enforcement.config_mode,
        cli_required: enforcement.cli_required,
        require_reporting: enforcement.require_reporting,
        config_required,
    })
}

fn describe(workflow: &str, environment: Option<&str>) -> String {
    match environment {
        Some(environment) => format!("workflow '{workflow}' with --env {environment}"),
        None => format!("workflow '{workflow}'"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEPENDENCY_SKIP: &str = "dependency did not pass";

    fn result(name: &str, status: &str, error: Option<&str>) -> Value {
        json!({"name": name, "status": status, "error": error})
    }

    fn rerun_jobs(summary: &Value) -> Vec<String> {
        crate::output::rerun_names(summary)
    }

    #[test]
    fn rerun_jobs_follow_the_rerun_hint() {
        let summary = json!({"results": [
            result("early", "failed", Some("exited with 1")),
            result("ok", "passed", None),
            // One failed partition fails the job.
            result("test", "passed", None),
            result("test", "timed_out", Some("timed out")),
            // Skipped only because a dependency failed: rerun.
            result("deploy", "skipped", Some(DEPENDENCY_SKIP)),
            // Skipped by fail-fast or a false condition: not rerun.
            result("late", "skipped", Some("fail_fast: previous job failed")),
            result("cond", "skipped", Some("condition is false")),
            // A cancelled job is not rerun.
            result("slow", "cancelled", Some("cancelled")),
        ]});
        assert_eq!(rerun_jobs(&summary), ["early", "test", "deploy"]);
        // No failure, no rerun, even with a dependency skip.
        let cancelled = json!({"results": [
            result("a", "cancelled", None),
            result("b", "skipped", Some(DEPENDENCY_SKIP)),
        ]});
        assert!(rerun_jobs(&cancelled).is_empty());
    }

    #[test]
    fn unmet_required_jobs_are_rerun_even_without_a_failed_job() {
        // A required job skipped by its condition failed the run alone.
        let unmet = json!([{"job": "cond", "status": "skipped", "reason": "skipped_condition"}]);
        let summary = |outcome: &str, enforced: bool| {
            json!({"outcome": outcome, "results": [
                result("ok", "passed", None),
                result("cond", "skipped", Some("condition is false")),
            ], "requirements": {"enforced": enforced, "unmet": unmet}})
        };
        assert_eq!(rerun_jobs(&summary("failed", true)), ["cond"]);
        // A diagnostic or cancelled run offers no rerun for it.
        assert!(rerun_jobs(&summary("failed", false)).is_empty());
        assert!(rerun_jobs(&summary("cancelled", true)).is_empty());
    }

    #[test]
    fn a_retry_refuses_changed_configured_requirements() {
        let failed = |config_required: Option<Vec<String>>| Failed {
            workflow: "ci".into(),
            environment: None,
            jobs: vec!["test".into()],
            diagnostic: false,
            config_mode: Default::default(),
            cli_required: Vec::new(),
            require_reporting: false,
            config_required,
        };
        let names = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let kept = failed(Some(names(&["lint", "test"])));
        assert!(kept
            .check_config_required(&names(&["lint", "test"]))
            .is_ok());
        let error = kept.check_config_required(&names(&["lint"])).unwrap_err();
        let error = error.downcast_ref::<ConfigError>().unwrap();
        assert_eq!(error.code, "required_jobs_changed");
        assert!(kept.check_config_required(&[]).is_err());
        // A record from before enforcement has nothing to compare.
        assert!(failed(None).check_config_required(&names(&["x"])).is_ok());
    }
}
