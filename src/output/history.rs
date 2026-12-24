//! Text rendering of `history list` and `history show`.
//!
//! Every value comes from the server and is untrusted: each string passes
//! through [`visible`], and a missing or null value prints as `-`.

use super::report::duration;
use super::{instance, instance_of, visible};
use anyhow::Result;
use serde_json::Value;
use std::io::Write;

const ABSENT: &str = "-";

/// A server string escaped for the terminal, or `-` when absent or not a string.
fn field(value: &Value) -> String {
    value
        .as_str()
        .map_or_else(|| ABSENT.to_owned(), |s| visible(s).into_owned())
}

/// A number, an escaped string, or `-`.
fn scalar(value: &Value) -> String {
    match value {
        Value::Number(n) => n.to_string(),
        Value::String(s) => visible(s).into_owned(),
        Value::Bool(b) => b.to_string(),
        _ => ABSENT.to_owned(),
    }
}

fn millis(value: &Value) -> String {
    value.as_u64().map_or_else(|| ABSENT.to_owned(), duration)
}

fn bytes(n: u64) -> String {
    const MIB: u64 = 1024 * 1024;
    if n < MIB {
        format!("{} KiB", n.div_ceil(1024))
    } else if n < 1024 * MIB {
        format!("{:.1} MiB", n as f64 / MIB as f64)
    } else {
        format!("{:.1} GiB", n as f64 / (1024 * MIB) as f64)
    }
}

/// The first 12 characters of a commit, with `*` when the tree was dirty.
fn commit(source: &Value) -> String {
    let Some(commit) = source["commit"].as_str() else {
        return ABSENT.to_owned();
    };
    let short: String = visible(commit).chars().take(12).collect();
    if source["dirty"] == true {
        format!("{short}*")
    } else {
        short
    }
}

/// Left-aligned columns separated by two spaces, without trailing blanks.
fn table(out: &mut impl Write, indent: &str, head: &[&str], rows: &[Vec<String>]) -> Result<()> {
    let mut widths: Vec<usize> = head.iter().map(|h| h.chars().count()).collect();
    for row in rows {
        for (width, cell) in widths.iter_mut().zip(row) {
            *width = (*width).max(cell.chars().count());
        }
    }
    let line = |cells: &mut dyn Iterator<Item = &str>| {
        let padded: Vec<String> = cells
            .zip(&widths)
            .map(|(cell, width)| format!("{cell:<width$}"))
            .collect();
        format!("{indent}{}", padded.join("  ").trim_end())
    };
    writeln!(out, "{}", line(&mut head.iter().copied()))?;
    for row in rows {
        writeln!(out, "{}", line(&mut row.iter().map(String::as_str)))?;
    }
    Ok(())
}

/// Whether requirements were enforced and met, and whether the run was
/// complete: `met, complete`, `not met, incomplete` or `not enforced`.
fn verdict(requirements: &Value) -> String {
    if requirements["enforced"] != true {
        return "not enforced".to_owned();
    }
    let met = match requirements["met"].as_bool() {
        Some(true) => "met",
        Some(false) => "not met",
        None => ABSENT,
    };
    let complete = match requirements["complete"].as_bool() {
        Some(true) => "complete",
        Some(false) => "incomplete",
        None => ABSENT,
    };
    format!("{met}, {complete}")
}

/// The unmet job names, each once, in order.
fn unmet_names(requirements: &Value) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for entry in requirements["unmet"].as_array().into_iter().flatten() {
        let name = field(&entry["job"]);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    names
}

/// `history list`: one row per run, then the next page's cursor if any.
/// Scope, config mode and requirements get columns only when a run on the
/// page reports `execution`; older records report none of them.
pub(super) fn runs(event: &Value, out: &mut impl Write) -> Result<()> {
    let runs: &[Value] = event["runs"].as_array().map_or(&[], Vec::as_slice);
    let enforcement = runs.iter().any(|run| run["execution"].is_object());
    if runs.is_empty() {
        writeln!(out, "No stored runs.")?;
    } else {
        let rows: Vec<Vec<String>> = runs
            .iter()
            .map(|run| {
                let mut row = vec![
                    field(&run["started_at"]),
                    field(&run["outcome"]),
                    field(&run["workflow"]),
                    field(&run["environment"]),
                    commit(&run["source"]),
                    field(&run["source"]["branch"]),
                    field(&run["ci"]["event"]),
                    millis(&run["duration_ms"]),
                ];
                if enforcement {
                    let requirements = &run["requirements"];
                    row.push(field(&run["execution"]["scope"]));
                    row.push(field(&run["execution"]["config_mode"]));
                    row.push(if !requirements.is_object() {
                        ABSENT.to_owned()
                    } else if requirements["enforced"] != true {
                        "not_enforced".to_owned()
                    } else if requirements["met"] == true {
                        "met".to_owned()
                    } else {
                        format!("unmet:{}", unmet_names(requirements).join(","))
                    });
                }
                row.push(field(&run["run_id"]));
                row
            })
            .collect();
        let mut head = vec![
            "STARTED", "OUTCOME", "WORKFLOW", "ENV", "COMMIT", "BRANCH", "EVENT", "DURATION",
        ];
        if enforcement {
            head.extend(["SCOPE", "CONFIG", "REQUIRED"]);
        }
        head.push("RUN ID");
        table(out, "", &head, &rows)?;
    }
    if let Some(cursor) = event["next_cursor"].as_str() {
        writeln!(out, "next: --cursor {}", visible(cursor))?;
    }
    Ok(())
}

/// `history show`: the run's fields, one row per result, the command and
/// graph text (absent for a public key), then the linked test reports.
pub(super) fn run(event: &Value, out: &mut impl Write) -> Result<()> {
    let run = &event["run"];
    let doc = &run["document"];
    writeln!(out, "Run {}", field(&run["run_id"]))?;
    let mut header = vec![
        ("workflow", field(&doc["workflow"])),
        ("environment", field(&doc["environment"])),
        ("outcome", field(&doc["outcome"])),
        ("started", field(&doc["started_at"])),
        ("duration", millis(&doc["duration_ms"])),
        (
            "parallelism",
            format!(
                "{} (max in flight {})",
                scalar(&doc["parallelism"]),
                scalar(&doc["max_in_flight"])
            ),
        ),
        ("graph", field(&doc["graph_sha256"])),
    ];
    if let Some(jobs) = doc["requested_jobs"].as_array() {
        let names: Vec<String> = jobs.iter().map(field).collect();
        header.push(("requested jobs", names.join(", ")));
    }
    if doc["parent_run_id"].is_string() {
        header.push((
            "called by",
            format!(
                "{} in run {}",
                field(&doc["caller_job"]),
                field(&doc["parent_run_id"])
            ),
        ));
    }
    let execution = &doc["execution"];
    if execution.is_object() {
        header.push(("scope", field(&execution["scope"])));
        let layers = &execution["config_layers"];
        header.push((
            "config",
            format!(
                "{} (base {}, repo {}, local {})",
                field(&execution["config_mode"]),
                field(&layers["base"]),
                field(&layers["repo"]),
                field(&layers["local"])
            ),
        ));
    }
    let requirements = &doc["requirements"];
    if requirements.is_object() {
        header.push(("requirements", verdict(requirements)));
        let names = |key: &str| -> Vec<String> {
            requirements[key]
                .as_array()
                .into_iter()
                .flatten()
                .map(field)
                .collect()
        };
        header.push(("required", names("required").join(", ")));
        let unmet: Vec<String> = requirements["unmet"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|entry| {
                format!(
                    "{} {}",
                    visible(&instance_of(entry, "job")),
                    field(&entry["reason"])
                )
            })
            .collect();
        if !unmet.is_empty() {
            header.push(("unmet", unmet.join(", ")));
        }
        let out_of_scope: Vec<String> = requirements["out_of_scope"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|entry| field(&entry["job"]))
            .collect();
        if !out_of_scope.is_empty() {
            header.push(("not selected", out_of_scope.join(", ")));
        }
    }
    let source = &doc["source"];
    header.push((
        "source",
        if source.is_object() {
            let mut line = field(&source["commit"]);
            match source["dirty"].as_bool() {
                Some(true) => line.push_str(" (dirty)"),
                Some(false) => line.push_str(" (clean)"),
                None => {}
            }
            if let Some(branch) = source["branch"].as_str() {
                line.push_str(&format!(" on {}", visible(branch)));
            }
            line
        } else {
            ABSENT.to_owned()
        },
    ));
    let ci = &doc["ci"];
    if ci.is_object() {
        let mut parts = vec![field(&ci["provider"])];
        for (key, label) in [
            ("event", "event"),
            ("run_id", "run"),
            ("attempt", "attempt"),
            ("pull_request", "pull request"),
            ("runner", "runner"),
        ] {
            if !ci[key].is_null() {
                parts.push(format!("{label} {}", scalar(&ci[key])));
            }
        }
        header.push(("ci", parts.join(", ")));
        if ci["url"].is_string() {
            header.push(("ci url", field(&ci["url"])));
        }
    }
    // A public key gets `threads` as null when the run has threads, and no
    // `threads` key when it has only tickets.
    let links = &doc["links"];
    if let Some(tickets) = links["tickets"].as_array() {
        let tickets: Vec<String> = tickets.iter().map(field).collect();
        header.push(("tickets", tickets.join(", ")));
    }
    match links.get("threads") {
        Some(Value::Array(threads)) => {
            header.extend(threads.iter().map(|thread| ("thread", field(thread))));
        }
        Some(Value::Null) => header.push(("thread", ABSENT.to_owned())),
        _ => {}
    }
    let host = &doc["host"];
    let mut host_line = format!(
        "{} {}, {} CPUs",
        field(&host["os"]),
        field(&host["arch"]),
        scalar(&host["logical_cpus"])
    );
    if let (Some(total), Some(available)) = (
        host["mem_total_bytes"].as_u64(),
        host["mem_available_bytes"].as_u64(),
    ) {
        host_line.push_str(&format!(
            ", {} memory ({} available)",
            bytes(total),
            bytes(available)
        ));
    }
    header.push(("host", host_line));
    for (label, value) in header {
        writeln!(out, "  {label}: {value}")?;
    }

    let results: &[Value] = doc["results"].as_array().map_or(&[], Vec::as_slice);
    writeln!(out, "\nResults")?;
    if results.is_empty() {
        writeln!(out, "  none")?;
    } else {
        let rows: Vec<Vec<String>> = results.iter().map(result_row).collect();
        table(
            out,
            "  ",
            &[
                "JOB", "STATUS", "DURATION", "BLOCKED", "QUEUED", "EXIT", "CPU", "PEAK RSS", "CALL",
            ],
            &rows,
        )?;
        writeln!(out, "\nCommands")?;
        for result in results {
            writeln!(
                out,
                "  {}: {}",
                visible(&instance(result)),
                field(&result["command"])
            )?;
        }
        let errors: Vec<_> = results.iter().filter(|r| r["error"].is_string()).collect();
        if !errors.is_empty() {
            writeln!(out, "\nErrors")?;
            for result in errors {
                writeln!(
                    out,
                    "  {}: {}",
                    visible(&instance(result)),
                    field(&result["error"])
                )?;
            }
        }
    }
    if let Some(jobs) = doc["graph"]["jobs"].as_array() {
        writeln!(out, "\nGraph")?;
        for job in jobs {
            graph_line(out, "  ", &field(&job["name"]), job)?;
            for step in job["steps"].as_array().into_iter().flatten() {
                graph_line(out, "    ", &field(&step["id"]), step)?;
            }
        }
    }

    let reports: &[Value] = run["test_reports"].as_array().map_or(&[], Vec::as_slice);
    writeln!(out, "\nTest reports")?;
    if reports.is_empty() {
        writeln!(out, "  none")?;
    } else {
        let rows: Vec<Vec<String>> = reports
            .iter()
            .map(|report| {
                let partition = match (&report["partition"], &report["partition_count"]) {
                    (Value::Null, _) => ABSENT.to_owned(),
                    (index, Value::Null) => scalar(index),
                    (index, count) => format!("{}/{}", scalar(index), scalar(count)),
                };
                vec![
                    field(&report["job"]),
                    partition,
                    field(&report["job_status"]),
                    field(&report["suite_id"]),
                    field(&report["report_id"]),
                    field(&report["status"]),
                ]
            })
            .collect();
        table(
            out,
            "  ",
            &[
                "JOB",
                "PARTITION",
                "JOB STATUS",
                "SUITE",
                "REPORT",
                "STATUS",
            ],
            &rows,
        )?;
    }
    Ok(())
}

/// One result row: timings, exit code, summed CPU and the peak resident set
/// of its commands, and the called workflow and child run of a call.
fn result_row(result: &Value) -> Vec<String> {
    let commands: &[Value] = result["commands"].as_array().map_or(&[], Vec::as_slice);
    let cpu: Vec<u64> = commands
        .iter()
        .flat_map(|c| [&c["cpu_user_ms"], &c["cpu_system_ms"]])
        .filter_map(Value::as_u64)
        .collect();
    let cpu = if cpu.is_empty() {
        ABSENT.to_owned()
    } else {
        duration(cpu.iter().fold(0u64, |sum, ms| sum.saturating_add(*ms)))
    };
    let rss = commands
        .iter()
        .filter_map(|c| c["peak_rss_bytes"].as_u64())
        .max()
        .map_or_else(|| ABSENT.to_owned(), bytes);
    let call = match result["workflow"].as_str() {
        Some(workflow) => match result["child_run_id"].as_str() {
            Some(child) => format!("{} run {}", visible(workflow), visible(child)),
            None => format!("{} (not started)", visible(workflow)),
        },
        None => String::new(),
    };
    vec![
        visible(&instance(result)).into_owned(),
        field(&result["status"]),
        millis(&result["duration_ms"]),
        millis(&result["blocked_ms"]),
        millis(&result["queued_ms"]),
        scalar(&result["exit_code"]),
        cpu,
        rss,
        call,
    ]
}

/// A graph job or step: its command (or `-`), the condition it runs under,
/// and for a call job its target.
fn graph_line(out: &mut impl Write, indent: &str, name: &str, item: &Value) -> Result<()> {
    write!(out, "{indent}{name}: ")?;
    match item["call"]["workflow"].as_str() {
        Some(workflow) => write!(out, "calls {}", visible(workflow))?,
        None => write!(out, "{}", field(&item["command"]))?,
    }
    let condition = &item["condition"];
    if condition.is_object() {
        write!(
            out,
            "  if {} {}",
            field(&condition["kind"]),
            field(&condition["text"])
        )?;
    }
    writeln!(out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// E07's stored run: partition 2/3 of required `test` failed and 3/3
    /// was skipped by fail-fast.
    fn enforced() -> Value {
        let case: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/enforcement/cases/E07.json"
        ))
        .unwrap();
        case["web"]["documents"]["run"].clone()
    }

    fn legacy() -> Value {
        serde_json::from_str(include_str!("../../tests/fixtures/workflow-runs/full.json")).unwrap()
    }

    fn show(document: Value) -> String {
        let event = json!({"run": {"run_id": document["run_id"], "document": document,
            "test_reports": []}});
        let mut out = Vec::new();
        run(&event, &mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    fn list(runs: Vec<Value>) -> String {
        let mut out = Vec::new();
        self::runs(&json!({"runs": runs, "next_cursor": null}), &mut out).unwrap();
        String::from_utf8(out).unwrap()
    }

    #[test]
    fn show_prints_the_scope_config_mode_and_requirements() {
        let text = show(enforced());
        for expected in [
            "  scope: full\n",
            "  config: base_only (base applied, repo skipped_base_only, local skipped_base_only)\n",
            "  requirements: not met, complete\n",
            "  required: test\n",
            "  unmet: test (2/3) failed, test (3/3) skipped_fail_fast\n",
        ] {
            assert!(text.contains(expected), "missing {expected:?} in\n{text}");
        }
        assert!(!text.contains("not selected"), "{text}");

        let mut diagnostic = enforced();
        diagnostic["execution"]["scope"] = json!("selected");
        diagnostic["requirements"] = json!({"enforced": false, "complete": false, "met": null,
            "sources": {"config": ["test"], "cli": []}, "required": ["test", "lint"],
            "passed": [], "out_of_scope": [{"job": "lint", "reason": "not_selected"}],
            "unmet": []});
        let text = show(diagnostic);
        for expected in [
            "  scope: selected\n",
            "  requirements: not enforced\n",
            "  required: test, lint\n",
            "  not selected: lint\n",
        ] {
            assert!(text.contains(expected), "missing {expected:?} in\n{text}");
        }
        assert!(!text.contains("  unmet:"), "{text}");
    }

    #[test]
    fn legacy_records_show_and_list_nothing_new() {
        let text = show(legacy());
        for absent in ["scope:", "config:", "requirements:", "required:", "unmet:"] {
            assert!(!text.contains(absent), "{absent} in\n{text}");
        }
        let text = list(vec![legacy()]);
        let head = text.lines().next().unwrap();
        assert!(head.ends_with("DURATION  RUN ID"), "{text}");
        assert!(!head.contains("SCOPE"), "{text}");
    }

    #[test]
    fn list_adds_scope_config_and_requirements_when_a_run_reports_them() {
        let mut met = enforced();
        met["run_id"] = json!("e0700002-0000-4000-8000-000000000002");
        met["requirements"]["met"] = json!(true);
        met["requirements"]["unmet"] = json!([]);
        let mut unenforced = enforced();
        unenforced["requirements"]["enforced"] = json!(false);
        let mut floorless = enforced();
        floorless.as_object_mut().unwrap().remove("requirements");
        let text = list(vec![enforced(), met, unenforced, floorless, legacy()]);
        let rows: Vec<Vec<&str>> = text
            .lines()
            .map(|l| l.split_whitespace().collect())
            .collect();
        assert_eq!(
            rows[0][8..],
            ["SCOPE", "CONFIG", "REQUIRED", "RUN", "ID"],
            "{text}"
        );
        let cells = |row: &[&str]| row[8..11].join(" ");
        assert_eq!(cells(&rows[1]), "full base_only unmet:test", "{text}");
        assert_eq!(cells(&rows[2]), "full base_only met", "{text}");
        assert_eq!(cells(&rows[3]), "full base_only not_enforced", "{text}");
        assert_eq!(cells(&rows[4]), "full base_only -", "{text}");
        // A legacy run on the same page reports nothing.
        assert_eq!(cells(&rows[5]), "- - -", "{text}");
    }
}
