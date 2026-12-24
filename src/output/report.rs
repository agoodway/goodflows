//! The closing text run report, rendered from the `summary` event alone.

use super::{instance, invocation_label, short_id, text, visible};
use anyhow::Result;
use colored::Colorize;
use serde_json::Value;
use std::io::Write;

/// Text-only summary key: the `--config` path the user passed explicitly.
pub(super) const CONFIG: &str = "rerun_config";
/// Text-only summary key: the caller's Sprite identity of a remote run.
pub(super) const SPRITE: &str = "rerun_sprite";
/// Text-only summary key: true when a signal arrived before the summary.
pub(super) const INTERRUPTED: &str = "interrupted";
/// Text-only summary key: the root's [`Guarantees`], when known.
pub(super) const GUARANTEES: &str = "rerun_guarantees";

/// The delivery and completeness guarantees a root run was given, which the
/// summary itself does not carry: a full rerun hint keeps them, and they
/// explain an exit that differs from the outcome.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Guarantees {
    pub require_complete: bool,
    pub require_reporting: bool,
}

/// The runner's skip reason for a job whose dependency did not pass.
const DEPENDENCY_SKIP: &str = "dependency did not pass";

/// Result statuses from most to least severe: a row takes the first status any
/// of its instances has. Must list every `runner::Status` (enforced by the
/// `severity_lists_every_runner_status` test), so every row finds a status.
const SEVERITY: [&str; 5] = ["failed", "timed_out", "cancelled", "passed", "skipped"];

/// One configured job in the run report, with partition instances rolled up.
struct Row<'a> {
    name: &'a str,
    status: &'static str,
    /// Longest duration among instances that entered execution.
    duration: Option<u64>,
    note: String,
    /// Skipped because a dependency did not pass, so a rerun of the failed
    /// jobs should include it.
    dependency_skipped: bool,
}

/// Groups consecutive results with the same name. The runner emits results in
/// configured job order, then partition index, so groups are configured jobs.
fn rows(results: &[Value]) -> Vec<Row<'_>> {
    let mut rows = Vec::new();
    let mut rest = results;
    while let Some(first) = rest.first() {
        let name = text(first, "name");
        let len = rest.iter().take_while(|r| text(r, "name") == name).count();
        let (group, tail) = rest.split_at(len);
        rest = tail;
        let counts =
            SEVERITY.map(|status| group.iter().filter(|r| text(r, "status") == status).count());
        let status = SEVERITY
            .iter()
            .zip(counts)
            .find(|(_, n)| *n > 0)
            .map(|(status, _)| *status)
            .expect("every runner status is listed in SEVERITY");
        let duration = group
            .iter()
            .filter(|r| r["started"] == true)
            .filter_map(|r| r["duration_ms"].as_u64())
            .max();
        let mut notes = Vec::new();
        // A workflow-call job is one row; its child invocation has its own report.
        if let Some(target) = first["workflow"].as_str() {
            notes.push(match first["child_run_id"].as_str() {
                Some(child) => format!(
                    "workflow {} [{}]",
                    visible(target),
                    visible(short_id(child))
                ),
                None => format!("workflow {}", visible(target)),
            });
        }
        let partitioned = group.iter().any(|r| r["partition"].is_object());
        let all_passed = group.iter().all(|r| text(r, "status") == "passed");
        if partitioned && !all_passed {
            let breakdown: Vec<_> = SEVERITY
                .iter()
                .zip(counts)
                .filter(|(status, n)| **status != "passed" && *n > 0)
                .map(|(status, n)| format!("{n}/{} {}", group.len(), status.replace('_', " ")))
                .collect();
            notes.push(breakdown.join(", "));
        }
        let mut dependency_skipped = false;
        if status == "skipped" {
            let mut reasons: Vec<&str> = Vec::new();
            for error in group.iter().filter_map(|r| r["error"].as_str()) {
                dependency_skipped |= error == DEPENDENCY_SKIP;
                if !error.is_empty() && !reasons.contains(&error) {
                    reasons.push(error);
                }
            }
            if !reasons.is_empty() {
                notes.push(visible(&reasons.join("; ")).into_owned());
            }
        }
        rows.push(Row {
            name,
            status,
            duration,
            note: notes.join("  "),
            dependency_skipped,
        });
    }
    rows
}

/// `ms` below a second, `x.ys` below a minute, `XmYYs` from a minute (truncated).
pub(super) fn duration(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms}ms")
    } else if ms < 60_000 {
        format!("{}.{}s", ms / 1000, ms % 1000 / 100)
    } else {
        format!("{}m{:02}s", ms / 60_000, ms % 60_000 / 1000)
    }
}

fn row_label(status: &str) -> (&'static str, colored::Color) {
    use colored::Color;
    match status {
        "passed" => ("PASS", Color::Green),
        "skipped" => ("SKIP", Color::Yellow),
        "cancelled" => ("CANCEL", Color::Yellow),
        "timed_out" => ("TIMEOUT", Color::Red),
        _ => ("FAIL", Color::Red),
    }
}

/// The closing text report, built only from the `summary` event.
pub(super) fn report(event: &Value, out: &mut impl Write) -> Result<()> {
    let results: &[Value] = event["results"].as_array().map_or(&[], Vec::as_slice);
    let has = |status: &str| results.iter().any(|r| text(r, "status") == status);
    // `outcome` comes from the same signal snapshot as the exit code; the
    // fallback covers summaries without it.
    let (outcome, failed) = if event["outcome"] == "failed" || has("failed") || has("timed_out") {
        ("FAILED".red(), true)
    } else if event["outcome"] == "cancelled" || has("cancelled") || event[INTERRUPTED] == true {
        // A signal after every job finished still makes the run exit 128+n.
        ("CANCELLED".yellow(), false)
    } else {
        ("PASSED".green(), false)
    };
    write!(out, "\n{}  {}", invocation_label(event), outcome.bold())?;
    // A passed execution whose process exit is not 0 is not a success.
    let differing_exit = differing_exit(event);
    if let Some(code) = differing_exit {
        write!(out, "  {}", format!("EXIT {code}").red().bold())?;
    }
    if let Some(ms) = event["duration_ms"].as_u64() {
        write!(out, "  in {}", duration(ms))?;
    }
    writeln!(out)?;
    // A child invocation's report names the call that started it.
    let child = event["parent_run_id"].as_str();
    if let Some(parent) = child {
        writeln!(
            out,
            "called by {} in run {}",
            visible(text(event, "caller_job")),
            visible(parent)
        )?;
    }

    let rows = rows(results);
    // Alignment counts chars, so it assumes narrow (single-column) characters;
    // wide characters such as CJK in job names shift that row's later columns.
    let name_width = rows
        .iter()
        .map(|r| r.name.chars().count())
        .max()
        .unwrap_or(0);
    let label_width = rows
        .iter()
        .map(|r| row_label(r.status).0.len())
        .max()
        .unwrap_or(0);
    let durations: Vec<_> = rows.iter().map(|r| r.duration.map(duration)).collect();
    let duration_width = durations
        .iter()
        .flatten()
        .map(String::len)
        .max()
        .unwrap_or(0);
    for (row, elapsed) in rows.iter().zip(&durations) {
        let (label, color) = row_label(row.status);
        let mut line = format!(
            "  {}{}  {:<name_width$}",
            label.color(color),
            " ".repeat(label_width - label.len()),
            row.name
        );
        if duration_width > 0 {
            line.push_str(&format!(
                "  {:>duration_width$}",
                elapsed.as_deref().unwrap_or("")
            ));
        }
        if !row.note.is_empty() {
            line.push_str("  ");
            line.push_str(&row.note);
        }
        writeln!(out, "{}", line.trim_end())?;
    }
    let counts: Vec<_> = [
        ("passed", "passed"),
        ("failed", "failed"),
        ("timed_out", "timed out"),
        ("skipped", "skipped"),
        ("cancelled", "cancelled"),
    ]
    .iter()
    .filter_map(|(status, word)| {
        let n = rows.iter().filter(|r| r.status == *status).count();
        (n > 0).then(|| format!("{n} {word}"))
    })
    .collect();
    writeln!(
        out,
        "{}",
        if counts.is_empty() {
            "no jobs".to_owned()
        } else {
            counts.join(", ")
        }
    )?;

    let guarantees = serde_json::from_value::<Guarantees>(event[GUARANTEES].clone()).ok();
    requirement_lines(event, out)?;
    if let Some(delivery) = event["delivery"].as_str().filter(|d| *d != "disabled") {
        writeln!(out, "delivery: {}", visible(delivery))?;
    }
    if let Some(code) = differing_exit {
        writeln!(
            out,
            "exit {code}: the jobs passed, but {}",
            exit_reason(event, guarantees)
        )?;
    }

    let log_dir = event["log_dir"].as_str();
    // A run that failed only on an unmet requirement has no failed result.
    if failed && (has("failed") || has("timed_out")) {
        writeln!(out, "\nFailures")?;
        let logs = log_dir.map(|dir| log_paths(results, dir));
        let mut first = true;
        for (i, result) in results.iter().enumerate() {
            if !matches!(text(result, "status"), "failed" | "timed_out") {
                continue;
            }
            if !first {
                writeln!(out)?;
            }
            first = false;
            let paths = logs.as_ref().and_then(|logs| logs[i].as_ref());
            failure(result, paths, out)?;
        }
    }

    let history_file = event["history_file"].as_str();
    let rerun_jobs = rerun_jobs(event, &rows);
    if log_dir.is_some() || history_file.is_some() || !rerun_jobs.is_empty() {
        writeln!(out)?;
    }
    if let Some(dir) = log_dir {
        writeln!(out, "Logs: {}", visible(dir))?;
    }
    if let Some(file) = history_file {
        writeln!(out, "History: {}", visible(file))?;
    }
    if !rerun_jobs.is_empty() {
        let context = Rerun::of(
            event,
            event[CONFIG].as_str(),
            event[SPRITE].as_str(),
            guarantees.unwrap_or_default(),
        );
        match rerun_jobs.iter().find(|name| name.contains(',')) {
            Some(name) => {
                writeln!(
                    out,
                    "Selective rerun unavailable: job {} contains a comma, which --jobs cannot select.",
                    shell_quote(name)
                )?;
                writeln!(out, "Rerun workflow: {}", context.command(None))?;
            }
            None => {
                writeln!(out, "Rerun failed: {}", context.command(Some(&rerun_jobs)))?;
                // A partial rerun cannot be complete; only the whole
                // workflow can prove it.
                if context.guarantees.require_complete {
                    writeln!(out, "Rerun workflow: {}", context.command(None))?;
                }
            }
        }
    }
    Ok(())
}

/// The root's process exit when it is not 0 although the execution passed:
/// a required delivery or a complete execution was missing. A signal's exit
/// is not one; the header already says cancelled.
fn differing_exit(event: &Value) -> Option<u64> {
    let code = event["exit_code"].as_u64()?;
    (event["outcome"] == "passed" && event[INTERRUPTED] != true && code != 0 && code < 128)
        .then_some(code)
}

/// Why a passed execution exited nonzero. With the run's [`Guarantees`]
/// unknown, every guarantee the summary shows unmet is named.
fn exit_reason(event: &Value, guarantees: Option<Guarantees>) -> String {
    let delivery = event["delivery"].as_str().unwrap_or("disabled");
    let mut reasons = Vec::new();
    if guarantees.map_or(delivery != "acknowledged" && delivery != "disabled", |g| {
        g.require_reporting && delivery != "acknowledged"
    }) {
        reasons.push(format!(
            "--require-reporting: the server did not acknowledge every run record (delivery: {})",
            visible(delivery)
        ));
    }
    if guarantees.map_or(event["requirements"]["complete"] == false, |g| {
        g.require_complete && event["requirements"]["complete"] != true
    }) {
        reasons.push("--require-complete: the execution is incomplete".into());
    }
    if reasons.is_empty() {
        "the run did not succeed".into()
    } else {
        reasons.join("; ")
    }
}

/// The required jobs this invocation did not meet, with why, and whether it
/// was partial or a diagnostic run.
fn requirement_lines(event: &Value, out: &mut impl Write) -> Result<()> {
    let requirements = &event["requirements"];
    if !requirements.is_object() {
        return Ok(());
    }
    if requirements["enforced"] == false {
        writeln!(
            out,
            "requirements not enforced (--no-require-passed): {}",
            visible(&names(&requirements["required"]).join(", "))
        )?;
        return Ok(());
    }
    let unmet: Vec<_> = requirements["unmet"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|unmet| {
            let mut job = text(unmet, "job").to_owned();
            if let (Some(index), Some(count)) = (
                unmet["partition"]["index"].as_u64(),
                unmet["partition"]["count"].as_u64(),
            ) {
                job = format!("{job} {index}/{count}");
            }
            format!("{} ({})", visible(&job), visible(text(unmet, "reason")))
        })
        .collect();
    if !unmet.is_empty() {
        writeln!(out, "{} {}", "Required not met:".red(), unmet.join(", "))?;
    }
    if let Some(scope) = event["execution"]["scope"]
        .as_str()
        .filter(|scope| matches!(*scope, "selected" | "retry"))
    {
        let excluded: Vec<_> = requirements["out_of_scope"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|entry| text(entry, "job"))
            .collect();
        let mut line = format!("scope: {scope}");
        if !excluded.is_empty() {
            let jobs = if excluded.len() == 1 { "job" } else { "jobs" };
            line += &format!(
                "  partial: {} required {jobs} not selected ({})",
                excluded.len(),
                visible(&excluded.join(", "))
            );
        }
        writeln!(out, "{line}")?;
    }
    Ok(())
}

fn names(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect()
}

/// The jobs a root summary's rerun selects, as `run --failed` reruns them.
pub(crate) fn rerun_names(event: &Value) -> Vec<String> {
    let results: &[Value] = event["results"].as_array().map_or(&[], Vec::as_slice);
    rerun_jobs(event, &rows(results))
        .into_iter()
        .map(str::to_owned)
        .collect()
}

/// The jobs a root report's rerun selects: failed and timed-out jobs, jobs
/// with an unmet requirement (such as a required job skipped by its
/// condition), and dependents skipped because a dependency did not pass;
/// `--jobs` adds each selected job's prerequisites. Only the root report
/// offers a rerun: rerunning a child directly would skip the preparation its
/// caller runs first. A cancelled run offers none.
fn rerun_jobs<'a>(event: &Value, rows: &[Row<'a>]) -> Vec<&'a str> {
    let failed = |row: &Row| matches!(row.status, "failed" | "timed_out");
    let unmet: Vec<&str> =
        if event["outcome"] == "failed" && event["requirements"]["enforced"] == true {
            event["requirements"]["unmet"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|unmet| text(unmet, "job"))
                .collect()
        } else {
            Vec::new()
        };
    if !event["parent_run_id"].is_null() || (!rows.iter().any(failed) && unmet.is_empty()) {
        return Vec::new();
    }
    rows.iter()
        .filter(|row| failed(row) || row.dependency_skipped || unmet.contains(&row.name))
        .map(|row| row.name)
        .collect()
}

/// Adds what the text report prints after the job rows to a JSON summary:
/// each started command job's `stdout_log` and `stderr_log` under `log_dir`,
/// and for a failed root run the `rerun_command` that the `Rerun failed:`
/// line prints, or the `Rerun workflow:` line when a job name contains a
/// comma, and the `rerun_workflow_command` a `--require-complete` run adds.
pub(super) fn add_report_fields(
    event: &mut Value,
    config: Option<&str>,
    sprite: Option<&str>,
    guarantees: Guarantees,
) {
    let results: &[Value] = event["results"].as_array().map_or(&[], Vec::as_slice);
    let rows = rows(results);
    let jobs = rerun_jobs(event, &rows);
    let rerun = Rerun::of(event, config, sprite, guarantees);
    let selective = !jobs.iter().any(|name| name.contains(','));
    let command = (!jobs.is_empty()).then(|| rerun.command(selective.then_some(&jobs[..])));
    let workflow_command =
        (!jobs.is_empty() && selective && guarantees.require_complete).then(|| rerun.command(None));
    let logs = event["log_dir"].as_str().map(|dir| log_paths(results, dir));
    if let Some(command) = command {
        event["rerun_command"] = command.into();
    }
    if let Some(command) = workflow_command {
        event["rerun_workflow_command"] = command.into();
    }
    let results = event["results"].as_array_mut().into_iter().flatten();
    for (result, paths) in results.zip(logs.into_iter().flatten()) {
        if let Some([stdout, stderr]) = paths {
            result["stdout_log"] = stdout.into();
            result["stderr_log"] = stderr.into();
        }
    }
}

/// Each result's stdout and stderr log paths under the run's log `dir`. Only
/// a started command job has log files; a call's child has its own.
fn log_paths(results: &[Value], dir: &str) -> Vec<Option<[String; 2]>> {
    // Results are in selected job order, so a job's position among the
    // distinct names is the index its log files are named by.
    let mut job = 0;
    results
        .iter()
        .enumerate()
        .map(|(i, result)| {
            if i > 0 && text(result, "name") != text(&results[i - 1], "name") {
                job += 1;
            }
            if result["started"] != true || !result["workflow"].is_null() {
                return None;
            }
            let partition = result["partition"]["index"].as_u64().map(|i| i as u32);
            let stem = crate::runner::log_stem(job, text(result, "name"), partition);
            Some(["stdout", "stderr"].map(|stream| {
                let path = std::path::Path::new(dir).join(format!("{stem}.{stream}.log"));
                path.to_string_lossy().into_owned()
            }))
        })
        .collect()
}

/// One Failures entry for a failed or timed-out instance, with its log files
/// when the run has them, and its output tails.
fn failure(result: &Value, logs: Option<&[String; 2]>, out: &mut impl Write) -> Result<()> {
    let status = if text(result, "status") == "timed_out" {
        "TIMED OUT"
    } else {
        "FAILED"
    };
    write!(out, "--- {}  {}", instance(result), status.red())?;
    if let Some(code) = result["exit_code"].as_i64() {
        write!(out, "  exit {code}")?;
    }
    writeln!(out)?;
    let step = result["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|step| matches!(text(step, "status"), "failed" | "timed_out"));
    if let Some(step) = step {
        writeln!(out, "  step: {}", text(step, "id"))?;
    }
    // A failed call points to its child, whose report details the failed jobs.
    if let Some(target) = result["workflow"].as_str() {
        writeln!(out, "  workflow: {}", visible(target))?;
        if let Some(child) = result["child_run_id"].as_str() {
            writeln!(out, "  child run: {}", visible(child))?;
        }
    }
    if let Some(command) = result["command"].as_str() {
        writeln!(out, "  command: {}", visible(command))?;
    }
    if let Some(error) = result["error"].as_str() {
        writeln!(out, "  error: {}", visible(error))?;
    }
    let log_lines = |out: &mut dyn Write| -> std::io::Result<()> {
        for (stream, path) in ["stdout", "stderr"].iter().zip(logs.into_iter().flatten()) {
            writeln!(out, "  {stream} log: {}", visible(path))?;
        }
        Ok(())
    };
    // Output longer than a stream's tail shows both streams together, in the
    // order they were written: the start, where errors printed first are,
    // then the end, with the log paths for the full output under it.
    let long = ["stdout_truncated", "stderr_truncated", "output_truncated"]
        .iter()
        .any(|key| result[*key] == true);
    if let (true, Some(head)) = (long, result["output_head"].as_str()) {
        let tail = text(result, "output_tail");
        writeln!(out, "  stdout and stderr:")?;
        if result["output_truncated"] == true {
            for line in head.lines() {
                writeln!(out, "    {}", visible(line))?;
            }
            match result["output_omitted_bytes"].as_u64() {
                Some(bytes) => writeln!(out, "    … {bytes} bytes omitted …")?,
                None => writeln!(out, "    … output omitted …")?,
            }
            // A cut just before a line break would print an empty line.
            for line in tail.strip_prefix('\n').unwrap_or(tail).lines() {
                writeln!(out, "    {}", visible(line))?;
            }
        } else {
            for line in format!("{head}{tail}").lines() {
                writeln!(out, "    {}", visible(line))?;
            }
        }
        log_lines(out)?;
        return Ok(());
    }
    log_lines(out)?;
    for stream in ["stdout", "stderr"] {
        let Some(tail) = result[format!("{stream}_tail")]
            .as_str()
            .filter(|tail| !tail.is_empty())
        else {
            continue;
        };
        let omitted = if result[format!("{stream}_truncated")] == true {
            " (earlier output omitted)"
        } else {
            ""
        };
        writeln!(out, "  {stream}{omitted}:")?;
        for line in tail.lines() {
            writeln!(out, "    {}", visible(line))?;
        }
    }
    Ok(())
}

/// What a rerun hint preserves from the original run.
struct Rerun<'a> {
    workflow: &'a str,
    environment: Option<&'a str>,
    /// Only when the original run passed `--config` explicitly.
    config: Option<&'a str>,
    /// Only for a remote run: its original caller-supplied identity.
    sprite: Option<&'a str>,
    /// `--base-only` or `--reject-overrides`, from the run's config mode.
    trust: Option<&'static str>,
    /// `--no-require-passed`: the run was a diagnostic.
    diagnostic: bool,
    /// The root's CLI requirement names, new and inherited.
    cli: Vec<&'a str>,
    guarantees: Guarantees,
}

impl<'a> Rerun<'a> {
    /// The rerun context of the `summary` event with the explicit `--config`
    /// path, Sprite identity and guarantees, if any.
    fn of(
        event: &'a Value,
        config: Option<&'a str>,
        sprite: Option<&'a str>,
        guarantees: Guarantees,
    ) -> Self {
        Self {
            workflow: text(event, "workflow"),
            environment: event["environment"].as_str(),
            config,
            sprite,
            trust: match event["execution"]["config_mode"].as_str() {
                Some("base_only") => Some("--base-only"),
                Some("reject_overrides") => Some("--reject-overrides"),
                _ => None,
            },
            diagnostic: event["execution"]["scope"] == "diagnostic",
            cli: names(&event["requirements"]["sources"]["cli"]),
            guarantees,
        }
    }

    /// `goodflows run` with the workflow, any config and environment,
    /// (optionally) jobs, and the run's enforcement flags. A partial rerun
    /// (`jobs`) keeps only the CLI requirements it selects, since a new
    /// explicit requirement outside the selection is an error, and never
    /// `--require-complete`, which a partial run cannot satisfy. Option
    /// values use equals form so a leading hyphen is never read as a flag; a
    /// workflow beginning with `-` goes last, after `--`.
    fn command(&self, jobs: Option<&[&str]>) -> String {
        let mut words = vec!["goodflows".to_owned(), "run".to_owned()];
        let hyphen = self.workflow.starts_with('-');
        if !hyphen {
            words.push(shell_quote(self.workflow));
        }
        if let Some(config) = self.config {
            words.push(format!("--config={}", shell_quote(config)));
        }
        if let Some(environment) = self.environment {
            words.push(format!("--env={}", shell_quote(environment)));
        }
        if let Some(sprite) = self.sprite {
            words.push(format!("--sprite={}", shell_quote(sprite)));
        }
        if let Some(jobs) = jobs {
            words.push(format!("--jobs={}", shell_quote(&jobs.join(","))));
        }
        if self.diagnostic {
            words.push("--no-require-passed".into());
        } else {
            let required: Vec<_> = self
                .cli
                .iter()
                .filter(|name| jobs.is_none_or(|jobs| jobs.contains(name)))
                .copied()
                .collect();
            if !required.is_empty() {
                words.push(format!(
                    "--require-passed={}",
                    shell_quote(&required.join(","))
                ));
            }
            if jobs.is_none() && self.guarantees.require_complete {
                words.push("--require-complete".into());
            }
        }
        if self.guarantees.require_reporting {
            words.push("--require-reporting".into());
        }
        if let Some(trust) = self.trust {
            words.push(trust.into());
        }
        if hyphen {
            words.push("--".into());
            words.push(shell_quote(self.workflow));
        }
        words.join(" ")
    }
}

/// POSIX shell quoting: plain tokens stay bare, anything else is single-quoted
/// with each embedded apostrophe written as `'"'"'`.
pub(super) fn shell_quote(value: &str) -> String {
    if !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '/' | '-'))
    {
        value.to_owned()
    } else {
        format!("'{}'", value.replace('\'', r#"'"'"'"#))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// `rows` relies on every runner status appearing in `SEVERITY`. The
    /// exhaustive match makes adding a `Status` variant a compile error here.
    #[test]
    fn severity_lists_every_runner_status() {
        use crate::runner::Status;
        let all = |status: Status| match status {
            Status::Passed
            | Status::Failed
            | Status::Skipped
            | Status::TimedOut
            | Status::Cancelled => status,
        };
        for status in [
            Status::Passed,
            Status::Failed,
            Status::Skipped,
            Status::TimedOut,
            Status::Cancelled,
        ]
        .map(all)
        {
            let name = serde_json::to_value(status).unwrap();
            assert!(
                SEVERITY.contains(&name.as_str().unwrap()),
                "{name} missing from SEVERITY"
            );
        }
    }

    fn rendered(event: Value) -> String {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        super::super::render(false, super::super::Mode::Stream, event, &mut out, &mut err).unwrap();
        assert!(err.is_empty());
        String::from_utf8(out).unwrap()
    }

    fn result(name: &str, status: &str, started: bool, ms: u64) -> Value {
        json!({"name": name, "status": status, "started": started, "duration_ms": ms,
               "command": null, "exit_code": null, "error": null, "outputs": {}})
    }

    fn part(mut result: Value, index: u64, count: u64) -> Value {
        result["partition"] = json!({"index": index, "count": count});
        result
    }

    fn with(mut result: Value, key: &str, value: Value) -> Value {
        result[key] = value;
        result
    }

    fn summary(results: Vec<Value>) -> Value {
        json!({"type": "summary", "workflow": "ci", "duration_ms": 710, "results": results})
    }

    fn report_of(results: Vec<Value>) -> String {
        colored::control::set_override(false);
        rendered(summary(results))
    }

    /// The table row for `name`, with internal runs of spaces collapsed.
    fn row(report: &str, name: &str) -> String {
        report
            .lines()
            .find(|line| line.starts_with("  ") && line.split_whitespace().nth(1) == Some(name))
            .unwrap_or_else(|| panic!("no row for {name}: {report}"))
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn rows_roll_up_partitions() {
        let report = report_of(vec![
            result("plain", "passed", true, 12),
            part(result("allpass", "passed", true, 5), 1, 3),
            part(result("allpass", "passed", true, 9), 2, 3),
            part(result("allpass", "passed", true, 7), 3, 3),
            part(result("mixed", "failed", true, 30), 1, 3),
            part(result("mixed", "passed", true, 50), 2, 3),
            part(result("mixed", "failed", true, 40), 3, 3),
            part(result("some", "passed", true, 20), 1, 3),
            part(
                with(
                    result("some", "skipped", true, 0),
                    "error",
                    json!("condition false"),
                ),
                2,
                3,
            ),
            part(
                with(
                    result("some", "skipped", true, 3),
                    "error",
                    json!("condition false"),
                ),
                3,
                3,
            ),
            part(
                with(
                    result("blocked", "skipped", false, 0),
                    "error",
                    json!("dependency did not pass"),
                ),
                1,
                2,
            ),
            part(
                with(
                    result("blocked", "skipped", false, 0),
                    "error",
                    json!("dependency did not pass"),
                ),
                2,
                2,
            ),
            with(
                result("cond", "skipped", true, 0),
                "error",
                json!("condition evaluated false"),
            ),
            part(
                with(
                    result("reasons", "skipped", false, 0),
                    "error",
                    json!("dependency did not pass"),
                ),
                1,
                3,
            ),
            part(
                with(
                    result("reasons", "skipped", false, 0),
                    "error",
                    json!("fail_fast: previous job failed"),
                ),
                2,
                3,
            ),
            part(
                with(
                    result("reasons", "skipped", false, 0),
                    "error",
                    json!("dependency did not pass"),
                ),
                3,
                3,
            ),
            result("zero", "passed", true, 0),
            with(
                result("queued", "cancelled", false, 0),
                "error",
                json!("cancelled by signal"),
            ),
            with(
                result("running", "cancelled", true, 80),
                "error",
                json!("cancelled by signal"),
            ),
        ]);
        assert_eq!(row(&report, "plain"), "PASS plain 12ms");
        assert_eq!(row(&report, "allpass"), "PASS allpass 9ms");
        assert_eq!(row(&report, "mixed"), "FAIL mixed 50ms 2/3 failed");
        assert_eq!(row(&report, "some"), "PASS some 20ms 2/3 skipped");
        assert_eq!(
            row(&report, "blocked"),
            "SKIP blocked 2/2 skipped dependency did not pass"
        );
        assert_eq!(
            row(&report, "cond"),
            "SKIP cond 0ms condition evaluated false"
        );
        assert_eq!(
            row(&report, "reasons"),
            "SKIP reasons 3/3 skipped dependency did not pass; fail_fast: previous job failed"
        );
        assert_eq!(row(&report, "zero"), "PASS zero 0ms");
        assert_eq!(row(&report, "queued"), "CANCEL queued");
        assert_eq!(row(&report, "running"), "CANCEL running 80ms");
        // One row per configured job, in result order.
        let names: Vec<_> = report
            .lines()
            .filter(|l| l.starts_with("  "))
            .filter_map(|l| l.split_whitespace().nth(1))
            .take(11)
            .collect();
        assert_eq!(
            names,
            [
                "plain", "allpass", "mixed", "some", "blocked", "cond", "reasons", "zero",
                "queued", "running"
            ]
        );
    }

    #[test]
    fn rollup_orders_breakdown_by_severity() {
        let report = report_of(vec![
            part(result("t", "timed_out", true, 1), 1, 4),
            part(result("t", "cancelled", true, 1), 2, 4),
            part(result("t", "failed", true, 1), 3, 4),
            part(result("t", "skipped", false, 0), 4, 4),
        ]);
        assert_eq!(
            row(&report, "t"),
            "FAIL t 1ms 1/4 failed, 1/4 timed out, 1/4 cancelled, 1/4 skipped"
        );
    }

    #[test]
    fn header_follows_the_summary_outcome() {
        let mut event = summary(vec![result("a", "passed", true, 1)]);
        event["outcome"] = json!("cancelled");
        colored::control::set_override(false);
        assert!(rendered(event).starts_with("\nci  CANCELLED  in "));
    }

    #[test]
    fn durations_use_the_coarsest_readable_unit() {
        for (ms, text) in [
            (0, "0ms"),
            (999, "999ms"),
            (1000, "1.0s"),
            (1234, "1.2s"),
            (59_999, "59.9s"),
            (60_000, "1m00s"),
            (65_400, "1m05s"),
            (3_725_000, "62m05s"),
        ] {
            assert_eq!(duration(ms), text);
        }
    }

    #[test]
    fn header_states_outcome_and_wall_time() {
        let header = |results: Vec<Value>| report_of(results).lines().nth(1).unwrap().to_owned();
        assert_eq!(
            header(vec![
                result("a", "passed", true, 1),
                result("b", "skipped", false, 0)
            ]),
            "ci  PASSED  in 710ms"
        );
        assert_eq!(
            header(vec![
                result("a", "cancelled", true, 1),
                result("b", "passed", true, 1)
            ]),
            "ci  CANCELLED  in 710ms"
        );
        assert_eq!(
            header(vec![
                result("a", "cancelled", true, 1),
                result("b", "timed_out", true, 1)
            ]),
            "ci  FAILED  in 710ms"
        );
        assert_eq!(
            header(vec![
                result("a", "failed", true, 1),
                result("b", "cancelled", true, 1)
            ]),
            "ci  FAILED  in 710ms"
        );
        // A signal that arrives after every job finished still cancels the run.
        let interrupted = |results| {
            colored::control::set_override(false);
            let event = with(summary(results), INTERRUPTED, json!(true));
            rendered(event).lines().nth(1).unwrap().to_owned()
        };
        assert_eq!(
            interrupted(vec![result("a", "passed", true, 1)]),
            "ci  CANCELLED  in 710ms"
        );
        assert_eq!(
            interrupted(vec![result("a", "failed", true, 1)]),
            "ci  FAILED  in 710ms"
        );
    }

    #[test]
    fn table_pads_names_and_counts_configured_jobs() {
        let report = report_of(vec![
            result("fmt", "passed", true, 204),
            result("lint", "passed", true, 110),
            with(
                part(result("test", "failed", true, 3), 1, 2),
                "exit_code",
                json!(1),
            ),
            with(
                part(result("test", "failed", true, 2), 2, 2),
                "exit_code",
                json!(1),
            ),
            with(
                result("deploy", "skipped", false, 0),
                "error",
                json!("dependency did not pass"),
            ),
        ]);
        let expected = "\nci  FAILED  in 710ms\n  PASS  fmt     204ms\n  PASS  lint    110ms\n  FAIL  test      3ms  2/2 failed\n  SKIP  deploy         dependency did not pass\n2 passed, 1 failed, 1 skipped\n";
        assert!(report.starts_with(expected), "{report}");
        let passing = report_of(vec![result("a", "passed", true, 1)]);
        assert_eq!(
            passing,
            "\nci  PASSED  in 710ms\n  PASS  a  1ms\n1 passed\n"
        );
    }

    #[test]
    fn failures_detail_each_failed_instance() {
        let failed = |index, tail: &str| {
            let r = part(result("test", "failed", true, 3), index, 2);
            let r = with(r, "exit_code", json!(1));
            let r = with(r, "command", json!("cargo test"));
            let r = with(r, "error", json!("exited with 1"));
            let r = with(r, "stderr_tail", json!(tail));
            let r = with(r, "stderr_truncated", json!(index == 2));
            let r = with(r, "stdout_tail", json!(""));
            with(r, "stdout_truncated", json!(false))
        };
        // The second configured job's partitions log as `002-test.pNN`; an
        // empty tail is left out and job text stays escaped.
        let mut event = summary(vec![
            result("lint", "passed", true, 2),
            failed(1, "boom-1\n"),
            failed(2, "boom-2\x1b[31m\nmore\n"),
            with(
                result("other", "cancelled", true, 4),
                "error",
                json!("cancelled by signal"),
            ),
        ]);
        event["log_dir"] = json!("logs/run");
        colored::control::set_override(false);
        let report = rendered(event);
        let failures = &report[report.find("\nFailures\n").unwrap()..];
        assert!(
            failures.starts_with("\nFailures\n--- test (1/2)  FAILED  exit 1\n  command: cargo test\n  error: exited with 1\n  stdout log: logs/run/002-test.p01.stdout.log\n  stderr log: logs/run/002-test.p01.stderr.log\n  stderr:\n    boom-1\n\n--- test (2/2)  FAILED  exit 1\n  command: cargo test\n  error: exited with 1\n  stdout log: logs/run/002-test.p02.stdout.log\n  stderr log: logs/run/002-test.p02.stderr.log\n  stderr (earlier output omitted):\n    boom-2\\u{1b}[31m\n    more\n\n"),
            "{report}"
        );
        assert!(!failures.contains("other"), "{report}");
        // Without a log directory there are no log paths.
        let report = report_of(vec![failed(1, "boom-1\n")]);
        assert!(!report.contains(" log: "), "{report}");
        assert!(report.contains("  stderr:\n    boom-1\n"), "{report}");

        // A stream longer than its tail shows both streams together. Uncut,
        // head and tail join mid-line into the whole output.
        let combined = |truncated: bool, omitted: Option<u64>| {
            let r = with(failed(2, "end\n"), "output_head", json!("first err"));
            let r = with(r, "output_tail", json!("or\nend\n"));
            let r = with(r, "output_truncated", json!(truncated));
            let r = match omitted {
                Some(n) => with(r, "output_omitted_bytes", json!(n)),
                None => r,
            };
            let mut event = summary(vec![r]);
            event["log_dir"] = json!("logs/run");
            let report = rendered(event);
            let entry = &report[report.find("  error: ").unwrap()..];
            entry[..entry.find("\n\n").unwrap() + 1].to_owned()
        };
        let logs = "  stdout log: logs/run/001-test.p02.stdout.log\n  stderr log: logs/run/001-test.p02.stderr.log\n";
        assert_eq!(
            combined(false, Some(0)),
            format!(
                "  error: exited with 1\n  stdout and stderr:\n    first error\n    end\n{logs}"
            )
        );
        assert_eq!(
            combined(true, Some(1234)),
            format!("  error: exited with 1\n  stdout and stderr:\n    first err\n    … 1234 bytes omitted …\n    or\n    end\n{logs}")
        );
        // A summary from before `output_omitted_bytes` has no count.
        assert!(combined(true, None).contains("\n    … output omitted …\n"));

        // A failed step names the step; its command is the step's.
        let stepped = with(
            result("test", "failed", true, 3),
            "steps",
            json!([
                {"id": "unit", "command": "true", "status": "passed", "exit_code": 0, "error": null},
                {"id": "integration", "command": "make it", "status": "failed", "exit_code": 2, "error": "exited with 2"},
                {"id": "after", "command": "true", "status": "skipped", "exit_code": null, "error": "previous step did not pass"},
            ]),
        );
        let stepped = with(stepped, "command", json!("make it"));
        let stepped = with(stepped, "exit_code", json!(2));
        let stepped = with(stepped, "error", json!("step 'integration': exited with 2"));
        let report = report_of(vec![stepped]);
        assert!(
            report.contains("--- test  FAILED  exit 2\n  step: integration\n  command: make it\n  error: step 'integration': exited with 2\n"),
            "{report}"
        );

        // Failures before or after every step invent no step, command or code.
        for error in ["failed to open log", "job output 'x': unknown"] {
            let r = with(
                result("prep", "failed", true, 1),
                "steps",
                json!([
                    {"id": "a", "command": "true", "status": if error.starts_with("job") {"passed"} else {"skipped"}, "exit_code": null, "error": null},
                ]),
            );
            let report = report_of(vec![with(r, "error", json!(error))]);
            let failures = &report[report.find("\nFailures\n").unwrap()..];
            assert!(
                failures.starts_with(&format!(
                    "\nFailures\n--- prep  FAILED\n  error: {error}\n\n"
                )),
                "{report}"
            );
        }

        // A timeout without an exit code stays explicit.
        let timeout = with(
            result("slow", "timed_out", true, 1000),
            "command",
            json!("sleep 5"),
        );
        let timeout = with(timeout, "error", json!("timed out after 1s"));
        let timeout = with(timeout, "stdout_tail", json!("before"));
        let report = report_of(vec![timeout]);
        assert!(
            report.contains(
                "--- slow  TIMED OUT\n  command: sleep 5\n  error: timed out after 1s\n  stdout:\n    before\n"
            ),
            "{report}"
        );
        assert!(report.contains("  TIMEOUT  slow  1.0s"), "{report}");

        // A timed-out step is the failing step; no exit code is invented.
        let stepped = with(
            result("test", "timed_out", true, 1000),
            "steps",
            json!([
                {"id": "a", "command": "true", "status": "passed", "exit_code": 0, "error": null},
                {"id": "slow", "command": "sleep 5", "status": "timed_out", "exit_code": null, "error": "timed out after 1s"},
            ]),
        );
        let report = report_of(vec![stepped]);
        let entry = &report[report.find("\nFailures\n").unwrap() + "\nFailures\n".len()..];
        assert!(
            entry.starts_with("--- test  TIMED OUT\n  step: slow\n"),
            "{report}"
        );
        assert!(!entry.contains("exit"), "{report}");
    }

    #[test]
    fn report_escapes_control_characters_from_jobs() {
        let r = with(
            result("bad", "failed", true, 1),
            "command",
            json!("printf '\x1b[2J'"),
        );
        let r = with(r, "error", json!("oops\rhidden"));
        let skip = with(
            result("later", "skipped", true, 0),
            "error",
            json!("reason\x1b[31m"),
        );
        let report = report_of(vec![r, skip]);
        assert!(!report.contains(['\x1b', '\r', '\x07']), "{report:?}");
        for expected in [
            "  command: printf '\\u{1b}[2J'\n",
            "  error: oops\\rhidden\n",
            "  SKIP  later  0ms  reason\\u{1b}[31m\n",
        ] {
            assert!(report.contains(expected), "{expected:?}: {report:?}");
        }
    }

    #[test]
    fn logs_and_rerun_hint() {
        colored::control::set_override(false);
        let mut event = summary(vec![
            result("lint", "failed", true, 1),
            part(result("test", "failed", true, 1), 1, 2),
            part(result("test", "timed_out", true, 1), 2, 2),
            result("deploy", "skipped", false, 0),
        ]);
        let report = rendered(event.clone());
        assert!(!report.contains("Logs:"));
        assert!(
            report.ends_with("\nRerun failed: goodflows run ci --jobs='lint,test'\n"),
            "{report}"
        );
        event["log_dir"] = json!("logs/ci");
        event["environment"] = json!("prod");
        let report = rendered(event);
        assert!(
            report.ends_with(
                "\n\nLogs: logs/ci\nRerun failed: goodflows run ci --env=prod --jobs='lint,test'\n"
            ),
            "{report}"
        );

        let success = summary(vec![result("a", "passed", true, 1)]);
        let report = rendered(with(success, "log_dir", json!("logs")));
        assert!(report.ends_with("1 passed\n\nLogs: logs\n"), "{report}");
        assert!(!report.contains("Rerun") && !report.contains("Failures"));

        // The history file follows the log directory, or stands alone.
        let success = summary(vec![result("a", "passed", true, 1)]);
        let logged = with(success.clone(), "log_dir", json!("logs/run"));
        let report = rendered(with(logged, "history_file", json!("/w/h/ci/run.json")));
        assert!(
            report.ends_with("1 passed\n\nLogs: logs/run\nHistory: /w/h/ci/run.json\n"),
            "{report}"
        );
        let report = rendered(with(success, "history_file", json!("/w/h/ci/run.json")));
        assert!(
            report.ends_with("1 passed\n\nHistory: /w/h/ci/run.json\n"),
            "{report}"
        );

        let comma = summary(vec![result("test,unit", "failed", true, 1)]);
        let report = rendered(comma);
        assert!(
            report.ends_with("Selective rerun unavailable: job 'test,unit' contains a comma, which --jobs cannot select.\nRerun workflow: goodflows run ci\n"),
            "{report}"
        );

        // The fallback keeps the environment and a leading-hyphen workflow.
        let mut comma = summary(vec![result("test,unit", "failed", true, 1)]);
        comma["environment"] = json!("prod");
        comma["workflow"] = json!("-wf");
        let report = rendered(comma);
        assert!(
            report.ends_with("\nRerun workflow: goodflows run --env=prod -- -wf\n"),
            "{report}"
        );

        // A timed-out-only run still gets a hint.
        let report = rendered(summary(vec![
            result("ok", "passed", true, 1),
            result("slow", "timed_out", true, 1000),
        ]));
        assert!(
            report.ends_with("\nRerun failed: goodflows run ci --jobs=slow\n"),
            "{report}"
        );

        // Dependents skipped because a dependency did not pass are rerun too, in
        // row order; other skips and cancellations are not.
        let blocked = |name| {
            with(
                result(name, "skipped", false, 0),
                "error",
                json!(DEPENDENCY_SKIP),
            )
        };
        let report = rendered(summary(vec![
            blocked("early"),
            result("build", "failed", true, 1),
            part(blocked("deploy"), 1, 2),
            part(blocked("deploy"), 2, 2),
            with(
                result("late", "skipped", false, 0),
                "error",
                json!("fail_fast: previous job failed"),
            ),
            with(
                result("cond", "skipped", true, 0),
                "error",
                json!("condition evaluated false"),
            ),
            with(
                result("stopped", "cancelled", false, 0),
                "error",
                json!("cancelled by signal"),
            ),
        ]));
        assert!(
            report.ends_with("\nRerun failed: goodflows run ci --jobs='early,build,deploy'\n"),
            "{report}"
        );
        // Without a failure, a dependency skip gets no hint.
        let report = rendered(summary(vec![
            with(
                result("dep", "cancelled", true, 1),
                "error",
                json!("cancelled by signal"),
            ),
            blocked("after"),
        ]));
        assert!(!report.contains("Rerun"), "{report}");
        // A comma in a dependent's name also forces the full-workflow fallback.
        let report = rendered(summary(vec![
            result("build", "failed", true, 1),
            blocked("a,b"),
        ]));
        assert!(
            report.ends_with("job 'a,b' contains a comma, which --jobs cannot select.\nRerun workflow: goodflows run ci\n"),
            "{report}"
        );

        // An explicit --config path is carried into both hint forms.
        let event = with(
            summary(vec![result("t", "failed", true, 1)]),
            CONFIG,
            json!("ci/goodflows.toml"),
        );
        assert!(rendered(event)
            .ends_with("\nRerun failed: goodflows run ci --config=ci/goodflows.toml --jobs=t\n"));
        let event = with(
            summary(vec![result("t,u", "failed", true, 1)]),
            CONFIG,
            json!("my config.toml"),
        );
        assert!(rendered(event)
            .ends_with("\nRerun workflow: goodflows run ci --config='my config.toml'\n"));
    }

    #[test]
    fn call_rows_and_child_reports_link_invocations() {
        colored::control::set_override(false);
        let child = "0123456789abcdef-0000-0000-0000-000000000000";
        let call = |status, ms| {
            let r = with(
                result("integration", status, true, ms),
                "workflow",
                json!("suite"),
            );
            with(r, "child_run_id", json!(child))
        };
        let failed = with(call("failed", 0), "error", json!("workflow 'suite' failed"));
        let skipped = with(
            with(
                result("again", "skipped", false, 0),
                "workflow",
                json!("suite"),
            ),
            "error",
            json!(DEPENDENCY_SKIP),
        );
        let mut event = summary(vec![
            result("prepare", "passed", true, 5),
            failed,
            skipped,
            with(
                result("publish", "skipped", false, 0),
                "error",
                json!(DEPENDENCY_SKIP),
            ),
        ]);
        event["invocation_id"] = json!("feedbeef-0000-0000-0000-000000000000");
        // A call's logs belong to its child run.
        event["log_dir"] = json!("logs/run");
        let report = rendered(event.clone());
        assert!(!report.contains(" log: "), "{report}");
        assert!(
            report.starts_with("\nci [feedbeef]  FAILED  in 710ms\n"),
            "{report}"
        );
        // A started call shows its integer duration (0ms included) and child.
        assert_eq!(
            row(&report, "integration"),
            "FAIL integration 0ms workflow suite [01234567]"
        );
        // A call skipped before activation has no duration or child.
        assert_eq!(
            row(&report, "again"),
            "SKIP again workflow suite dependency did not pass"
        );
        assert!(
            report.contains("1 passed, 1 failed, 2 skipped\n"),
            "{report}"
        );
        assert!(
            report.contains(&format!(
                "--- integration  FAILED\n  workflow: suite\n  child run: {child}\n  error: workflow 'suite' failed\n"
            )),
            "{report}"
        );
        assert!(
            !report.contains("command:") && !report.contains("exit"),
            "{report}"
        );
        assert!(
            report
                .ends_with("\nRerun failed: goodflows run ci --jobs='integration,again,publish'\n"),
            "{report}"
        );

        // A child report names its caller and parent and offers no rerun.
        let mut child_event = summary(vec![with(
            result("test", "failed", true, 3),
            "error",
            json!("exited with 1"),
        )]);
        child_event["workflow"] = json!("suite");
        child_event["invocation_id"] = json!(child);
        child_event["parent_run_id"] = json!("feedbeef-0000-0000-0000-000000000000");
        child_event["caller_job"] = json!("integ\x1bration");
        let report = rendered(child_event);
        assert!(
            report.starts_with("\nsuite [01234567]  FAILED  in 710ms\ncalled by integ\\u{1b}ration in run feedbeef-0000-0000-0000-000000000000\n"),
            "{report}"
        );
        assert!(report.contains("--- test  FAILED\n"), "{report}");
        assert!(!report.contains("Rerun"), "{report}");
    }

    #[test]
    fn rerun_quotes_for_the_shell_and_cli() {
        assert_eq!(shell_quote("a-b_c.d:e/f"), "a-b_c.d:e/f");
        assert_eq!(shell_quote(""), "''");
        assert_eq!(shell_quote("it's $x"), r#"'it'"'"'s $x'"#);
        let rerun = |workflow, environment, config, jobs: &[&str]| {
            Rerun {
                workflow,
                environment,
                config,
                sprite: None,
                trust: None,
                diagnostic: false,
                cli: Vec::new(),
                guarantees: Guarantees::default(),
            }
            .command(Some(jobs))
        };
        assert_eq!(
            rerun("my flow", Some("-prod"), None, &["a b", "-x"]),
            "goodflows run 'my flow' --env=-prod --jobs='a b,-x'"
        );
        assert_eq!(
            rerun("-wf", None, None, &["t"]),
            "goodflows run --jobs=t -- -wf"
        );
        assert_eq!(
            rerun("ci", Some("prod"), Some("-my dir/it's.toml"), &["t"]),
            r#"goodflows run ci --config='-my dir/it'"'"'s.toml' --env=prod --jobs=t"#
        );
    }

    #[test]
    fn rerun_hints_keep_the_runs_enforcement_flags() {
        colored::control::set_override(false);
        let mut event = summary(vec![
            result("lint", "passed", true, 1),
            part(result("test", "failed", true, 1), 1, 2),
            part(result("test", "passed", true, 1), 2, 2),
        ]);
        event["outcome"] = json!("failed");
        event["execution"] = json!({"scope": "full", "config_mode": "reject_overrides"});
        event["requirements"] = json!({"enforced": true, "complete": true, "met": false,
            "sources": {"config": [], "cli": ["lint", "test"]}, "required": ["lint", "test"],
            "passed": ["lint"], "out_of_scope": [],
            "unmet": [{"job": "test", "partition": {"index": 1, "count": 2},
                       "status": "failed", "reason": "failed"}]});
        event[GUARANTEES] = json!({"require_complete": true, "require_reporting": true});
        let report = rendered(event.clone());
        assert!(
            report.contains("\nRequired not met: test 1/2 (failed)\n"),
            "{report}"
        );
        // The partial hint drops `lint`, which it does not select, and
        // --require-complete; the full one keeps both.
        assert!(
            report.ends_with(
                "Rerun failed: goodflows run ci --jobs=test --require-passed=test --require-reporting --reject-overrides\n\
                 Rerun workflow: goodflows run ci --require-passed='lint,test' --require-complete --require-reporting --reject-overrides\n"
            ),
            "{report}"
        );
        // JSON carries both.
        let mut json_event = event.clone();
        add_report_fields(
            &mut json_event,
            None,
            None,
            Guarantees {
                require_complete: true,
                require_reporting: false,
            },
        );
        assert_eq!(
            json_event["rerun_command"],
            "goodflows run ci --jobs=test --require-passed=test --reject-overrides"
        );
        assert_eq!(
            json_event["rerun_workflow_command"],
            "goodflows run ci --require-passed='lint,test' --require-complete --reject-overrides"
        );

        // A diagnostic run keeps --no-require-passed and adds no names.
        event["execution"]["scope"] = json!("diagnostic");
        event["requirements"]["enforced"] = json!(false);
        event[GUARANTEES] = json!({"require_complete": false, "require_reporting": false});
        let report = rendered(event);
        assert!(
            report.contains("\nrequirements not enforced (--no-require-passed): lint, test\n"),
            "{report}"
        );
        assert!(
            report.ends_with("Rerun failed: goodflows run ci --jobs=test --no-require-passed --reject-overrides\n"),
            "{report}"
        );
    }

    #[test]
    fn remote_rerun_hints_keep_the_sprite_identity() {
        // Selective rerun keeps identity, profile and the controller config spelling.
        let event = with(
            with(
                with(
                    summary(vec![result("t", "failed", true, 1)]),
                    CONFIG,
                    json!("custom.toml"),
                ),
                SPRITE,
                json!("T-example"),
            ),
            "environment",
            json!("test"),
        );
        assert!(
            rendered(event).ends_with(
                "\nRerun failed: goodflows run ci --config=custom.toml --env=test --sprite=T-example --jobs=t\n"
            )
        );
        // Comma fallback: identity before the final `-- -wf`, no --jobs.
        let mut event = with(
            with(
                summary(vec![result("test,unit", "failed", true, 1)]),
                SPRITE,
                json!("T-example"),
            ),
            "environment",
            json!("prod"),
        );
        event["workflow"] = json!("-wf");
        assert!(rendered(event)
            .ends_with("\nRerun workflow: goodflows run --env=prod --sprite=T-example -- -wf\n"));
        // Identities are shell-quoted like every other value.
        let event = with(
            summary(vec![result("t", "failed", true, 1)]),
            SPRITE,
            json!("thread 'x'"),
        );
        assert!(rendered(event).ends_with(
            r#" --sprite='thread '"'"'x'"'"'' --jobs=t
"#
        ));
    }
}
