//! Local validation of an uploaded run record.
//!
//! The rules mirror the run-history contract in the goodflows_web repository
//! (its `workflow-run-storage` spec): the history document at
//! `schema_version` 1 with the workflow-call fields, plus the upload envelope
//! (`graph`, `ci`, `source.branch`). Validation runs on
//! the encoded `serde_json::Value`, so it checks exactly what is sent and
//! what a replay reads back.
//!
//! Only the first violation is reported, as a JSON path in the server's
//! `results[3].name` style and a code from a fixed list. An unknown key is
//! reported on its enclosing object, so no submitted key or value ever
//! reaches the error.

use super::contract::{MAX_NAME_BYTES, MAX_SAFE_INTEGER};
use reqwest::Url;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};

/// The largest encoded record the server accepts by default.
pub const MAX_BODY_BYTES: usize = 4_194_304;
/// Objects and arrays nest at most this many levels.
pub const MAX_DEPTH: usize = 8;
/// `requested_jobs`, `commands`, `graph.jobs`, `depends_on` and `steps`.
const MAX_ENTRIES: usize = 1024;
/// `command`, `error`, and graph command and condition text.
const MAX_TEXT_BYTES: usize = 1024;
const MAX_BRANCH_BYTES: usize = 256;
pub const MAX_CI_RUN_ID_BYTES: usize = 256;
pub const MAX_URL_BYTES: usize = 2048;
const MAX_PARTITIONS: i64 = crate::config::MAX_PARTITIONS as i64;

/// The first rule a record breaks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// `body` for the whole document, otherwise for example `results[3].name`.
    pub path: String,
    pub code: &'static str,
}

/// Validate `record`, whose encoding is `encoded_len` bytes.
pub fn validate(record: &Value, encoded_len: usize) -> Result<(), Violation> {
    let body = Path::Body;
    if encoded_len > MAX_BODY_BYTES {
        return Err(body.fail("too_large"));
    }
    if depth(record) > MAX_DEPTH {
        return Err(body.fail("too_deep"));
    }
    let doc = object(record, &body, DOCUMENT)?;
    let at = |key| Path::Key(&body, key);
    if integer(&doc["schema_version"], &at("schema_version"))? != 1 {
        return Err(at("schema_version").fail("invalid_field"));
    }
    name(&doc["workflow"], &at("workflow"))?;
    if let Some(environment) = doc.get("environment") {
        name(environment, &at("environment"))?;
    }
    if let Some(requested) = doc.get("requested_jobs") {
        let path = at("requested_jobs");
        for (i, job) in list(requested, &path, 1, MAX_ENTRIES)?.iter().enumerate() {
            name(job, &Path::Index(&path, i))?;
        }
    }
    uuid(&doc["run_id"], &at("run_id"))?;
    if let Some(parent) = doc.get("parent_run_id") {
        uuid(parent, &at("parent_run_id"))?;
    }
    if let Some(caller) = doc.get("caller_job") {
        name(caller, &at("caller_job"))?;
    }
    started_at(&doc["started_at"], &at("started_at"))?;
    one_of(&doc["outcome"], &at("outcome"), OUTCOMES)?;
    at_least(&doc["duration_ms"], &at("duration_ms"), 0)?;
    at_least(&doc["parallelism"], &at("parallelism"), 1)?;
    hex(&doc["graph_sha256"], &at("graph_sha256"), &[64])?;
    at_least(&doc["max_in_flight"], &at("max_in_flight"), 0)?;
    host(&doc["host"], &at("host"))?;
    if let Some(source) = doc.get("source") {
        self::source(source, &at("source"))?;
    }
    if let Some(ci) = doc.get("ci") {
        self::ci(ci, &at("ci"))?;
    }
    if let Some(links) = doc.get("links") {
        self::links(links, &at("links"))?;
    }
    if let Some(execution) = doc.get("execution") {
        self::execution(execution, &at("execution"))?;
    }
    let path = at("results");
    let results = list(&doc["results"], &path, 0, usize::MAX)?;
    if let Some(requirements) = doc.get("requirements") {
        self::requirements(requirements, &at("requirements"), results.len())?;
    }
    for (i, result) in results.iter().enumerate() {
        self::result(result, &Path::Index(&path, i))?;
    }
    if let Some(graph) = doc.get("graph") {
        self::graph(graph, &at("graph"))?;
    }

    // Cross-field rules, once every field has its type.
    match (
        doc.contains_key("parent_run_id"),
        doc.contains_key("caller_job"),
    ) {
        (true, false) => return Err(at("parent_run_id").fail("unpaired_field")),
        (false, true) => return Err(at("caller_job").fail("unpaired_field")),
        _ => {}
    }
    for (i, result) in results.iter().enumerate() {
        let result = result.as_object().expect("checked above");
        if result.contains_key("child_run_id") && !result.contains_key("workflow") {
            let path = Path::Index(&path, i);
            return Err(Path::Key(&path, "child_run_id").fail("unpaired_field"));
        }
    }
    if let Some(execution) = doc.get("execution") {
        execution_consistency(doc, execution, results, &body)?;
    } else {
        // Absence means unreported: a legacy record makes no claim.
        if doc.contains_key("requirements") {
            return Err(at("requirements").fail("unpaired_field"));
        }
        for (i, result) in results.iter().enumerate() {
            if result.get("executed").is_some() {
                let path = Path::Index(&path, i);
                return Err(Path::Key(&path, "executed").fail("unpaired_field"));
            }
        }
    }
    let status = |s: &str| results.iter().any(|r| r["status"] == s);
    let failed = status("failed") || status("timed_out");
    // An enforced unmet requirement fails a run no job failed, unless a
    // cancellation came first.
    let unmet = doc.get("requirements").is_some_and(|r| {
        r["enforced"] == true && r["unmet"].as_array().is_some_and(|u| !u.is_empty())
    });
    let consistent = match doc["outcome"].as_str() {
        Some("failed") => failed || (unmet && !status("cancelled")),
        Some("passed") => !failed && !status("cancelled") && !unmet,
        // A signal can cancel a run after its last job finished.
        _ => !failed,
    };
    if !consistent {
        return Err(at("outcome").fail("inconsistent_outcome"));
    }
    if let Some(graph) = doc.get("graph") {
        graph_consistency(graph, results, &body)?;
    }
    Ok(())
}

/// The goodflows name rule, which is also the server's: 1 to
/// [`MAX_NAME_BYTES`] UTF-8 bytes, no control characters, and not only
/// whitespace. Every name check calls this.
pub fn valid_name(name: &str) -> bool {
    valid_label(name, MAX_NAME_BYTES) && !name.trim().is_empty()
}

/// 1 to `max` UTF-8 bytes with no control characters.
pub fn valid_label(text: &str, max: usize) -> bool {
    !text.is_empty() && text.len() <= max && !text.chars().any(char::is_control)
}

const OUTCOMES: &[&str] = &["passed", "failed", "cancelled"];
const STATUSES: &[&str] = &["passed", "failed", "skipped", "timed_out", "cancelled"];

/// Required keys must be present. Optional keys may be absent but never
/// null. Nullable keys must be present and may be null.
#[derive(Clone, Copy, PartialEq)]
enum Presence {
    Required,
    Optional,
    Nullable,
}
use Presence::{Nullable, Optional, Required};

type Fields = &'static [(&'static str, Presence)];

const DOCUMENT: Fields = &[
    ("schema_version", Required),
    ("workflow", Required),
    ("environment", Optional),
    ("requested_jobs", Optional),
    ("run_id", Required),
    ("parent_run_id", Optional),
    ("caller_job", Optional),
    ("started_at", Required),
    ("outcome", Required),
    ("duration_ms", Required),
    ("parallelism", Required),
    ("graph_sha256", Required),
    ("max_in_flight", Required),
    ("host", Required),
    ("source", Optional),
    ("ci", Optional),
    ("links", Optional),
    ("execution", Optional),
    ("requirements", Optional),
    ("results", Required),
    ("graph", Optional),
];
const HOST: Fields = &[
    ("os", Required),
    ("arch", Required),
    ("logical_cpus", Required),
    ("mem_total_bytes", Optional),
    ("mem_available_bytes", Optional),
];
const SOURCE: Fields = &[
    ("commit", Required),
    ("dirty", Optional),
    ("branch", Optional),
];
const CI: Fields = &[
    ("provider", Required),
    ("event", Optional),
    ("run_id", Optional),
    ("attempt", Optional),
    ("pull_request", Optional),
    ("runner", Optional),
    ("url", Optional),
];
/// At least one of the two, checked by `links`.
const LINKS: Fields = &[("threads", Optional), ("tickets", Optional)];
const RESULT: Fields = &[
    ("name", Required),
    ("partition", Optional),
    ("workflow", Optional),
    ("child_run_id", Optional),
    ("status", Required),
    ("exit_code", Nullable),
    ("command", Nullable),
    ("error", Nullable),
    ("duration_ms", Required),
    ("started", Required),
    ("executed", Optional),
    ("blocked_ms", Required),
    ("queued_ms", Required),
    ("commands", Optional),
];
const PARTITION: Fields = &[("index", Required), ("count", Required)];
const EXECUTION: Fields = &[
    ("scope", Required),
    ("root_run_id", Required),
    ("config_mode", Required),
    ("config_layers", Required),
];
const LAYERS: Fields = &[("base", Required), ("repo", Required), ("local", Required)];
const REQUIREMENTS: Fields = &[
    ("enforced", Required),
    ("complete", Required),
    ("met", Nullable),
    ("sources", Required),
    ("required", Required),
    ("passed", Required),
    ("out_of_scope", Required),
    ("unmet", Required),
];
const SOURCES: Fields = &[("config", Required), ("cli", Required)];
const OUT_OF_SCOPE: Fields = &[("job", Required), ("reason", Required)];
const UNMET: Fields = &[
    ("job", Required),
    ("partition", Optional),
    ("status", Required),
    ("reason", Required),
];
const REASONS: &[&str] = &[
    "failed",
    "timed_out",
    "cancelled",
    "skipped_condition",
    "skipped_dependency",
    "skipped_fail_fast",
    "no_command_executed",
    "call_no_evidence",
];
const COMMAND: Fields = &[
    ("kind", Required),
    ("step", Optional),
    ("wall_ms", Required),
    ("cpu_user_ms", Optional),
    ("cpu_system_ms", Optional),
    ("peak_rss_bytes", Optional),
];
const GRAPH: Fields = &[("jobs", Required)];
const GRAPH_JOB: Fields = &[
    ("name", Required),
    ("command", Nullable),
    ("depends_on", Required),
    ("partitions", Nullable),
    ("timeout_secs", Nullable),
    ("shell", Required),
    ("condition", Nullable),
    ("steps", Required),
    ("call", Optional),
];
const GRAPH_PARTITIONS: Fields = &[("count", Required), ("strategy", Required)];
const GRAPH_CONDITION: Fields = &[("kind", Required), ("text", Required)];
const GRAPH_STEP: Fields = &[
    ("id", Required),
    ("command", Required),
    ("shell", Nullable),
    ("condition", Nullable),
];
const GRAPH_CALL: Fields = &[("workflow", Required), ("graph_sha256", Required)];

/// A JSON path, kept on the stack and rendered only for an error.
#[derive(Clone, Copy)]
enum Path<'a> {
    Body,
    Key(&'a Path<'a>, &'static str),
    Index(&'a Path<'a>, usize),
}

impl Path<'_> {
    fn render(&self, out: &mut String) {
        match self {
            Path::Body => {}
            Path::Key(parent, key) => {
                parent.render(out);
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(key);
            }
            Path::Index(parent, index) => {
                parent.render(out);
                out.push_str(&format!("[{index}]"));
            }
        }
    }

    fn fail(&self, code: &'static str) -> Violation {
        let mut path = String::new();
        self.render(&mut path);
        if path.is_empty() {
            path.push_str("body");
        }
        Violation { path, code }
    }
}

type Check<T = ()> = Result<T, Violation>;

/// Objects and arrays nest this many levels; a scalar is 0.
fn depth(value: &Value) -> usize {
    match value {
        Value::Object(map) => 1 + map.values().map(depth).max().unwrap_or(0),
        Value::Array(items) => 1 + items.iter().map(depth).max().unwrap_or(0),
        _ => 0,
    }
}

/// An object with exactly the allowed keys, required ones present and
/// optional ones not null.
fn object<'v>(value: &'v Value, path: &Path, fields: Fields) -> Check<&'v Map<String, Value>> {
    let Value::Object(map) = value else {
        return Err(path.fail("invalid_field"));
    };
    if map
        .keys()
        .any(|key| !fields.iter().any(|(name, _)| name == key))
    {
        return Err(path.fail("unsupported_field"));
    }
    for &(key, presence) in fields {
        match (map.get(key), presence) {
            (None, Required | Nullable) => return Err(Path::Key(path, key).fail("missing_field")),
            (Some(Value::Null), Required | Optional) => {
                return Err(Path::Key(path, key).fail("null_field"))
            }
            _ => {}
        }
    }
    Ok(map)
}

/// A present, non-null value of a nullable key.
fn present(value: &Value) -> Option<&Value> {
    (!value.is_null()).then_some(value)
}

fn list<'v>(value: &'v Value, path: &Path, min: usize, max: usize) -> Check<&'v Vec<Value>> {
    let Value::Array(items) = value else {
        return Err(path.fail("invalid_field"));
    };
    if items.len() > max {
        return Err(path.fail("too_many_entries"));
    }
    if items.len() < min {
        return Err(path.fail("empty_list"));
    }
    Ok(items)
}

fn string<'v>(value: &'v Value, path: &Path) -> Check<&'v str> {
    match value {
        Value::String(text) if text.contains('\0') => Err(path.fail("nul_character")),
        Value::String(text) => Ok(text),
        _ => Err(path.fail("invalid_field")),
    }
}

fn name(value: &Value, path: &Path) -> Check {
    if valid_name(string(value, path)?) {
        Ok(())
    } else {
        Err(path.fail("invalid_name"))
    }
}

fn text(value: &Value, path: &Path) -> Check {
    if string(value, path)?.len() > MAX_TEXT_BYTES {
        Err(path.fail("field_too_long"))
    } else {
        Ok(())
    }
}

fn label(value: &Value, path: &Path, max: usize) -> Check {
    let text = string(value, path)?;
    if text.len() > max {
        Err(path.fail("field_too_long"))
    } else if !valid_label(text, max) {
        Err(path.fail("invalid_field"))
    } else {
        Ok(())
    }
}

fn one_of<'v>(value: &'v Value, path: &Path, allowed: &[&str]) -> Check<&'v str> {
    let text = string(value, path)?;
    if allowed.contains(&text) {
        Ok(text)
    } else {
        Err(path.fail("invalid_field"))
    }
}

fn boolean(value: &Value, path: &Path) -> Check {
    if value.is_boolean() {
        Ok(())
    } else {
        Err(path.fail("invalid_field"))
    }
}

/// An integer within ±(2^53-1). A fraction, including `1.0`, is not one.
fn integer(value: &Value, path: &Path) -> Check<i64> {
    let Value::Number(number) = value else {
        return Err(path.fail("invalid_field"));
    };
    let safe = MAX_SAFE_INTEGER as i64;
    if let Some(n) = number.as_i64() {
        return if n.unsigned_abs() <= MAX_SAFE_INTEGER {
            Ok(n)
        } else {
            Err(path.fail("unsafe_integer"))
        };
    }
    if number.as_u64().is_some() {
        return Err(path.fail("unsafe_integer"));
    }
    // A float: an integer too large for 64 bits, or a fraction.
    match number.as_f64() {
        Some(f) if f.fract() == 0.0 && f.abs() > safe as f64 => Err(path.fail("unsafe_integer")),
        _ => Err(path.fail("invalid_field")),
    }
}

fn at_least(value: &Value, path: &Path, min: i64) -> Check<i64> {
    let n = integer(value, path)?;
    if n < min {
        Err(path.fail("invalid_field"))
    } else {
        Ok(n)
    }
}

fn is_hex(text: &str) -> bool {
    text.bytes()
        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Lowercase hex of one of `lengths`.
fn hex(value: &Value, path: &Path, lengths: &[usize]) -> Check {
    let text = string(value, path)?;
    if lengths.contains(&text.len()) && is_hex(text) {
        Ok(())
    } else {
        Err(path.fail("invalid_field"))
    }
}

/// A lowercase canonical UUID.
fn uuid(value: &Value, path: &Path) -> Check {
    let text = string(value, path)?;
    let groups: Vec<_> = text.split('-').map(str::len).collect();
    if groups == [8, 4, 4, 4, 12] && is_hex(&text.replace('-', "")) {
        Ok(())
    } else {
        Err(path.fail("invalid_field"))
    }
}

/// Exactly `YYYY-MM-DDTHH:MM:SSZ`, naming a real UTC second.
fn started_at(value: &Value, path: &Path) -> Check {
    let text = string(value, path)?;
    let b = text.as_bytes();
    let digits = |range: std::ops::Range<usize>| {
        b[range.clone()].iter().all(u8::is_ascii_digit).then(|| {
            b[range]
                .iter()
                .fold(0u32, |n, d| n * 10 + u32::from(d - b'0'))
        })
    };
    let shape = b.len() == 20
        && b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b'T'
        && b[13] == b':'
        && b[16] == b':'
        && b[19] == b'Z';
    let valid = shape
        && match (
            digits(0..4),
            digits(5..7),
            digits(8..10),
            digits(11..13),
            digits(14..16),
            digits(17..19),
        ) {
            (Some(year), Some(month), Some(day), Some(hour), Some(minute), Some(second)) => {
                let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
                let days = match month {
                    1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                    4 | 6 | 9 | 11 => 30,
                    2 if leap => 29,
                    2 => 28,
                    _ => 0,
                };
                (1..=days).contains(&day) && hour < 24 && minute < 60 && second < 60
            }
            _ => false,
        };
    if valid {
        Ok(())
    } else {
        Err(path.fail("invalid_field"))
    }
}

fn host(value: &Value, path: &Path) -> Check {
    let host = object(value, path, HOST)?;
    let at = |key| Path::Key(path, key);
    name(&host["os"], &at("os"))?;
    name(&host["arch"], &at("arch"))?;
    at_least(&host["logical_cpus"], &at("logical_cpus"), 1)?;
    for key in ["mem_total_bytes", "mem_available_bytes"] {
        if let Some(bytes) = host.get(key) {
            at_least(bytes, &at(key), 0)?;
        }
    }
    Ok(())
}

fn source(value: &Value, path: &Path) -> Check {
    let source = object(value, path, SOURCE)?;
    let at = |key| Path::Key(path, key);
    hex(&source["commit"], &at("commit"), &[40, 64])?;
    if let Some(dirty) = source.get("dirty") {
        boolean(dirty, &at("dirty"))?;
    }
    if let Some(branch) = source.get("branch") {
        label(branch, &at("branch"), MAX_BRANCH_BYTES)?;
    }
    Ok(())
}

fn ci(value: &Value, path: &Path) -> Check {
    let ci = object(value, path, CI)?;
    let at = |key| Path::Key(path, key);
    one_of(&ci["provider"], &at("provider"), &["github_actions"])?;
    for key in ["event", "runner"] {
        if let Some(value) = ci.get(key) {
            name(value, &at(key))?;
        }
    }
    if let Some(run_id) = ci.get("run_id") {
        label(run_id, &at("run_id"), MAX_CI_RUN_ID_BYTES)?;
    }
    for key in ["attempt", "pull_request"] {
        if let Some(value) = ci.get(key) {
            at_least(value, &at(key), 1)?;
        }
    }
    if let Some(url) = ci.get("url") {
        let path = at("url");
        let text = string(url, &path)?;
        if text.len() > MAX_URL_BYTES {
            return Err(path.fail("field_too_long"));
        }
        let https =
            Url::parse(text).is_ok_and(|url| url.scheme() == "https" && url.host_str().is_some());
        if !https {
            return Err(path.fail("invalid_field"));
        }
    }
    Ok(())
}

/// The upload check for a record's `links` value alone, reported under
/// `links` as [`validate`] reports it. `goodflows change validate` holds a
/// change's `links` to the same check.
pub fn check_links(value: &Value) -> Result<(), Violation> {
    links(value, &Path::Key(&Path::Body, "links"))
}

/// The rules goodflows_web shares: thread URLs already in normalized form
/// with RFC 3986 host and path characters, tickets unique ignoring ASCII
/// case, and each list 1 to 32 entries.
fn links(value: &Value, path: &Path) -> Check {
    let links = object(value, path, LINKS)?;
    if links.is_empty() {
        return Err(path.fail("invalid_field"));
    }
    if let Some(threads) = links.get("threads") {
        let path = Path::Key(path, "threads");
        let threads = list(threads, &path, 1, crate::links::MAX_ENTRIES)?;
        for (i, url) in threads.iter().enumerate() {
            let path = Path::Index(&path, i);
            let text = string(url, &path)?;
            if text.len() > MAX_URL_BYTES {
                return Err(path.fail("field_too_long"));
            }
            if !crate::links::normalized_thread_url(text) {
                return Err(path.fail("invalid_field"));
            }
            if threads[..i].contains(url) {
                return Err(path.fail("duplicate_entry"));
            }
        }
    }
    if let Some(tickets) = links.get("tickets") {
        let path = Path::Key(path, "tickets");
        let tickets = list(tickets, &path, 1, crate::links::MAX_ENTRIES)?;
        for (i, ticket) in tickets.iter().enumerate() {
            let path = Path::Index(&path, i);
            let text = string(ticket, &path)?;
            if !crate::links::valid_ticket(text) {
                return Err(path.fail("invalid_field"));
            }
            let repeated = tickets[..i].iter().any(|earlier| {
                earlier
                    .as_str()
                    .is_some_and(|e| e.eq_ignore_ascii_case(text))
            });
            if repeated {
                return Err(path.fail("duplicate_entry"));
            }
        }
    }
    Ok(())
}

fn result(value: &Value, path: &Path) -> Check {
    let result = object(value, path, RESULT)?;
    let at = |key| Path::Key(path, key);
    name(&result["name"], &at("name"))?;
    if let Some(value) = result.get("partition") {
        partition(value, &at("partition"))?;
    }
    if let Some(workflow) = result.get("workflow") {
        name(workflow, &at("workflow"))?;
    }
    if let Some(child) = result.get("child_run_id") {
        uuid(child, &at("child_run_id"))?;
    }
    one_of(&result["status"], &at("status"), STATUSES)?;
    if let Some(code) = present(&result["exit_code"]) {
        let path = at("exit_code");
        if i32::try_from(integer(code, &path)?).is_err() {
            return Err(path.fail("invalid_field"));
        }
    }
    for key in ["command", "error"] {
        if let Some(value) = present(&result[key]) {
            text(value, &at(key))?;
        }
    }
    for key in ["duration_ms", "blocked_ms", "queued_ms"] {
        at_least(&result[key], &at(key), 0)?;
    }
    boolean(&result["started"], &at("started"))?;
    if let Some(executed) = result.get("executed") {
        boolean(executed, &at("executed"))?;
    }
    if let Some(commands) = result.get("commands") {
        let path = at("commands");
        for (i, command) in list(commands, &path, 1, MAX_ENTRIES)?.iter().enumerate() {
            let path = Path::Index(&path, i);
            let fields = object(command, &path, COMMAND)?;
            let at = |key| Path::Key(&path, key);
            one_of(&fields["kind"], &at("kind"), &["condition", "command"])?;
            if let Some(step) = fields.get("step") {
                name(step, &at("step"))?;
            }
            at_least(&fields["wall_ms"], &at("wall_ms"), 0)?;
            for key in ["cpu_user_ms", "cpu_system_ms"] {
                if let Some(ms) = fields.get(key) {
                    at_least(ms, &at(key), 0)?;
                }
            }
            if let Some(rss) = fields.get("peak_rss_bytes") {
                at_least(rss, &at("peak_rss_bytes"), 1)?;
            }
        }
    }
    Ok(())
}

fn partition(value: &Value, path: &Path) -> Check {
    let fields = object(value, path, PARTITION)?;
    let index = at_least(&fields["index"], &Path::Key(path, "index"), 1)?;
    let count = at_least(&fields["count"], &Path::Key(path, "count"), 1)?;
    if index > count || count > MAX_PARTITIONS {
        return Err(path.fail("invalid_field"));
    }
    Ok(())
}

fn execution(value: &Value, path: &Path) -> Check {
    let execution = object(value, path, EXECUTION)?;
    let at = |key| Path::Key(path, key);
    one_of(
        &execution["scope"],
        &at("scope"),
        &["diagnostic", "retry", "selected", "full"],
    )?;
    uuid(&execution["root_run_id"], &at("root_run_id"))?;
    let mode = one_of(
        &execution["config_mode"],
        &at("config_mode"),
        &["layered", "base_only", "reject_overrides"],
    )?;
    let path = at("config_layers");
    let layers = object(&execution["config_layers"], &path, LAYERS)?;
    let at = |key| Path::Key(&path, key);
    one_of(&layers["base"], &at("base"), &["applied"])?;
    let repo = one_of(
        &layers["repo"],
        &at("repo"),
        &["applied", "absent", "skipped_base_only"],
    )?;
    let local = one_of(
        &layers["local"],
        &at("local"),
        &[
            "applied",
            "absent",
            "skipped_ci",
            "skipped_sprite",
            "skipped_base_only",
        ],
    )?;
    for (key, state) in [("repo", repo), ("local", local)] {
        let allowed = match mode {
            "base_only" => matches!(state, "absent" | "skipped_base_only"),
            "reject_overrides" => !matches!(state, "applied" | "skipped_base_only"),
            _ => state != "skipped_base_only",
        };
        if !allowed {
            return Err(at(key).fail("invalid_field"));
        }
    }
    Ok(())
}

/// Each field of `requirements` alone; [`requirements_consistency`] checks
/// them against each other and the results.
fn requirements(value: &Value, path: &Path, results: usize) -> Check {
    let requirements = object(value, path, REQUIREMENTS)?;
    let at = |key| Path::Key(path, key);
    boolean(&requirements["enforced"], &at("enforced"))?;
    boolean(&requirements["complete"], &at("complete"))?;
    if let Some(met) = present(&requirements["met"]) {
        boolean(met, &at("met"))?;
    }
    let names = |value: &Value, path: &Path| -> Check {
        for (i, job) in list(value, path, 0, MAX_ENTRIES)?.iter().enumerate() {
            name(job, &Path::Index(path, i))?;
        }
        Ok(())
    };
    let sources_path = at("sources");
    let sources = object(&requirements["sources"], &sources_path, SOURCES)?;
    for key in ["config", "cli"] {
        names(&sources[key], &Path::Key(&sources_path, key))?;
    }
    for key in ["required", "passed"] {
        names(&requirements[key], &at(key))?;
    }
    let path = at("out_of_scope");
    for (i, entry) in list(&requirements["out_of_scope"], &path, 0, MAX_ENTRIES)?
        .iter()
        .enumerate()
    {
        let path = Path::Index(&path, i);
        let entry = object(entry, &path, OUT_OF_SCOPE)?;
        name(&entry["job"], &Path::Key(&path, "job"))?;
        one_of(
            &entry["reason"],
            &Path::Key(&path, "reason"),
            &["not_selected"],
        )?;
    }
    let path = at("unmet");
    for (i, entry) in list(&requirements["unmet"], &path, 0, results)?
        .iter()
        .enumerate()
    {
        let path = Path::Index(&path, i);
        let entry = object(entry, &path, UNMET)?;
        let at = |key| Path::Key(&path, key);
        name(&entry["job"], &at("job"))?;
        if let Some(value) = entry.get("partition") {
            partition(value, &at("partition"))?;
        }
        one_of(&entry["status"], &at("status"), STATUSES)?;
        one_of(&entry["reason"], &at("reason"), REASONS)?;
    }
    Ok(())
}

/// The rules of a record that reports `execution`: its root, evidence on
/// every result, and requirements that follow from the results.
fn execution_consistency(
    doc: &Map<String, Value>,
    execution: &Value,
    results: &[Value],
    body: &Path,
) -> Check {
    let path = Path::Key(body, "execution");
    let own = execution["root_run_id"] == doc["run_id"];
    if own == doc.contains_key("parent_run_id") {
        return Err(Path::Key(&path, "root_run_id").fail("invalid_field"));
    }
    let results_path = Path::Key(body, "results");
    for (i, result) in results.iter().enumerate() {
        let path = Path::Index(&results_path, i);
        match result.get("executed") {
            None => return Err(Path::Key(&path, "executed").fail("missing_field")),
            Some(Value::Bool(true)) if result["status"] == "skipped" => {
                return Err(Path::Key(&path, "executed").fail("invalid_field"))
            }
            _ => {}
        }
    }
    let scope = execution["scope"].as_str().expect("checked by execution");
    let path = Path::Key(body, "requirements");
    match doc.get("requirements") {
        Some(requirements) => requirements_consistency(requirements, scope, results, &path),
        None if scope == "diagnostic" => Err(path.fail("missing_field")),
        None => Ok(()),
    }
}

/// The reasons an instance with `status` can be unmet; `call` for a
/// workflow-call result.
fn reason_fits(status: &str, reason: &str, call: bool) -> bool {
    match status {
        "skipped" => reason.starts_with("skipped_"),
        "passed" if call => reason == "call_no_evidence",
        "passed" => reason == "no_command_executed",
        _ => reason == status,
    }
}

/// `requirements` as the evaluator would have written it for these
/// results in this scope. A contradiction between sets is reported on
/// `requirements`, a fault in one unmet entry on that entry's field.
fn requirements_consistency(
    requirements: &Value,
    scope: &str,
    results: &[Value],
    path: &Path,
) -> Check {
    let inconsistent = || Err(path.fail("inconsistent_requirements"));
    let mut union: Vec<&str> = Vec::new();
    let sources = &requirements["sources"];
    for name in strings(&sources["config"])
        .into_iter()
        .chain(strings(&sources["cli"]))
    {
        if !union.contains(&name) {
            union.push(name);
        }
    }
    let required = strings(&requirements["required"]);
    if required != union {
        return inconsistent();
    }
    let passed = strings(&requirements["passed"]);
    let out_of_scope: Vec<&str> = requirements["out_of_scope"]
        .as_array()
        .expect("checked")
        .iter()
        .map(|e| e["job"].as_str().expect("checked"))
        .collect();
    let unmet = requirements["unmet"].as_array().expect("checked");
    let enforced = requirements["enforced"] == true;
    let complete = requirements["complete"] == true;
    if scope == "diagnostic" {
        let empty = passed.is_empty() && out_of_scope.is_empty() && unmet.is_empty();
        return if enforced || complete || !requirements["met"].is_null() || !empty {
            inconsistent()
        } else {
            Ok(())
        };
    }
    if !enforced || complete != (scope == "full") {
        return inconsistent();
    }
    if scope == "full" && !out_of_scope.is_empty() {
        return inconsistent();
    }
    // Each name in at most one set, once, and every one required.
    let unmet_jobs: HashSet<&str> = unmet
        .iter()
        .map(|e| e["job"].as_str().expect("checked"))
        .collect();
    let mut seen = HashSet::new();
    for name in passed.iter().chain(&out_of_scope).chain(&unmet_jobs) {
        if !seen.insert(*name) || !required.contains(name) {
            return inconsistent();
        }
    }
    // Every in-scope required name has a full set of instances, and the
    // instances that are not evidence are exactly the unmet entries.
    let mut expected = Vec::new();
    let mut expected_passed = Vec::new();
    for name in &required {
        let instances: Vec<&Value> = results.iter().filter(|r| r["name"] == *name).collect();
        if out_of_scope.contains(name) {
            if !instances.is_empty() {
                return inconsistent();
            }
            continue;
        }
        if !continuous(&instances) {
            return inconsistent();
        }
        let before = expected.len();
        for result in instances {
            if !(result["status"] == "passed" && result["executed"] == true) {
                expected.push(result);
            }
        }
        if expected.len() == before {
            expected_passed.push(*name);
        }
    }
    if requirements["met"] != Value::Bool(unmet.is_empty()) {
        return inconsistent();
    }
    let unmet_path = Path::Key(path, "unmet");
    let mut listed = vec![false; expected.len()];
    for (i, entry) in unmet.iter().enumerate() {
        let path = Path::Index(&unmet_path, i);
        let at = |key| Path::Key(&path, key);
        let partition = entry.get("partition");
        let named: Vec<usize> = (0..expected.len())
            .filter(|&n| expected[n]["name"] == entry["job"])
            .collect();
        let Some(&n) = named
            .iter()
            .find(|&&n| expected[n].get("partition") == partition)
        else {
            return Err(if named.is_empty() {
                path.fail("inconsistent_requirements")
            } else {
                at("partition").fail("inconsistent_requirements")
            });
        };
        if std::mem::replace(&mut listed[n], true) {
            return inconsistent();
        }
        let result = expected[n];
        if entry["status"] != result["status"] {
            return Err(at("status").fail("inconsistent_requirements"));
        }
        let status = entry["status"].as_str().expect("checked");
        let reason = entry["reason"].as_str().expect("checked");
        if !reason_fits(status, reason, result.get("workflow").is_some()) {
            return Err(at("reason").fail("inconsistent_requirements"));
        }
    }
    if listed.contains(&false) {
        return inconsistent();
    }
    let passed: HashSet<&str> = passed.into_iter().collect();
    if passed != expected_passed.into_iter().collect() {
        return inconsistent();
    }
    Ok(())
}

/// A list of names that `requirements` checked.
fn strings(value: &Value) -> Vec<&str> {
    value
        .as_array()
        .expect("checked by requirements")
        .iter()
        .map(|v| v.as_str().expect("checked by requirements"))
        .collect()
}

/// One instance without a partition, or partitions `1..=count` of one
/// count, each once.
fn continuous(instances: &[&Value]) -> bool {
    let Some(first) = instances.first() else {
        return false;
    };
    let Some(count) = first.get("partition").map(|p| &p["count"]) else {
        return instances.len() == 1;
    };
    let mut indices: Vec<i64> = Vec::new();
    for instance in instances {
        let Some(partition) = instance.get("partition") else {
            return false;
        };
        if &partition["count"] != count {
            return false;
        }
        indices.push(partition["index"].as_i64().expect("checked by result"));
    }
    indices.sort_unstable();
    count.as_i64() == Some(indices.len() as i64)
        && indices.iter().enumerate().all(|(i, &n)| n == i as i64 + 1)
}

fn condition(value: &Value, path: &Path) -> Check {
    let Some(value) = present(value) else {
        return Ok(());
    };
    let condition = object(value, path, GRAPH_CONDITION)?;
    one_of(
        &condition["kind"],
        &Path::Key(path, "kind"),
        &["expression", "shell"],
    )?;
    text(&condition["text"], &Path::Key(path, "text"))
}

fn graph(value: &Value, path: &Path) -> Check {
    let graph = object(value, path, GRAPH)?;
    let path = Path::Key(path, "jobs");
    for (i, job) in list(&graph["jobs"], &path, 1, MAX_ENTRIES)?
        .iter()
        .enumerate()
    {
        let path = Path::Index(&path, i);
        let job = object(job, &path, GRAPH_JOB)?;
        let at = |key| Path::Key(&path, key);
        name(&job["name"], &at("name"))?;
        if let Some(command) = present(&job["command"]) {
            text(command, &at("command"))?;
        }
        let deps = at("depends_on");
        for (j, dep) in list(&job["depends_on"], &deps, 0, MAX_ENTRIES)?
            .iter()
            .enumerate()
        {
            name(dep, &Path::Index(&deps, j))?;
        }
        if let Some(partitions) = present(&job["partitions"]) {
            let path = at("partitions");
            let fields = object(partitions, &path, GRAPH_PARTITIONS)?;
            let count = Path::Key(&path, "count");
            if at_least(&fields["count"], &count, 1)? > MAX_PARTITIONS {
                return Err(count.fail("invalid_field"));
            }
            one_of(
                &fields["strategy"],
                &Path::Key(&path, "strategy"),
                &["index"],
            )?;
        }
        if let Some(timeout) = present(&job["timeout_secs"]) {
            at_least(timeout, &at("timeout_secs"), 1)?;
        }
        boolean(&job["shell"], &at("shell"))?;
        condition(&job["condition"], &at("condition"))?;
        let steps = at("steps");
        for (j, step) in list(&job["steps"], &steps, 0, MAX_ENTRIES)?
            .iter()
            .enumerate()
        {
            let path = Path::Index(&steps, j);
            let step = object(step, &path, GRAPH_STEP)?;
            let at = |key| Path::Key(&path, key);
            name(&step["id"], &at("id"))?;
            text(&step["command"], &at("command"))?;
            if let Some(shell) = present(&step["shell"]) {
                boolean(shell, &at("shell"))?;
            }
            condition(&step["condition"], &at("condition"))?;
        }
        if let Some(call) = job.get("call") {
            let path = at("call");
            let call = object(call, &path, GRAPH_CALL)?;
            name(&call["workflow"], &Path::Key(&path, "workflow"))?;
            hex(
                &call["graph_sha256"],
                &Path::Key(&path, "graph_sha256"),
                &[64],
            )?;
        }
    }
    Ok(())
}

/// Unique job names, known dependencies, no cycle, and every result naming
/// a graph job. Runs on a graph that passed `graph`.
fn graph_consistency(graph: &Value, results: &[Value], body: &Path) -> Check {
    let graph_path = Path::Key(body, "graph");
    let jobs_path = Path::Key(&graph_path, "jobs");
    let jobs = graph["jobs"].as_array().expect("checked by graph");
    let mut index = HashMap::new();
    for (i, job) in jobs.iter().enumerate() {
        if index.insert(job["name"].as_str(), i).is_some() {
            let path = Path::Index(&jobs_path, i);
            return Err(Path::Key(&path, "name").fail("duplicate_name"));
        }
    }
    let mut deps = Vec::with_capacity(jobs.len());
    for (i, job) in jobs.iter().enumerate() {
        let path = Path::Index(&jobs_path, i);
        let path = Path::Key(&path, "depends_on");
        let mut edges = Vec::new();
        for (j, dep) in job["depends_on"]
            .as_array()
            .expect("checked")
            .iter()
            .enumerate()
        {
            match index.get(&dep.as_str()) {
                Some(&target) => edges.push(target),
                None => return Err(Path::Index(&path, j).fail("unknown_dependency")),
            }
        }
        deps.push(edges);
    }
    // Depth-first search with colors: 0 unseen, 1 on the stack, 2 done.
    let mut color = vec![0u8; jobs.len()];
    for start in 0..jobs.len() {
        if color[start] != 0 {
            continue;
        }
        let mut stack = vec![(start, 0)];
        color[start] = 1;
        while let Some(top) = stack.last_mut() {
            let node = top.0;
            if let Some(&dep) = deps[node].get(top.1) {
                top.1 += 1;
                match color[dep] {
                    0 => {
                        color[dep] = 1;
                        stack.push((dep, 0));
                    }
                    1 => {
                        let path = Path::Index(&jobs_path, node);
                        return Err(Path::Key(&path, "depends_on").fail("dependency_cycle"));
                    }
                    _ => {}
                }
            } else {
                color[node] = 2;
                stack.pop();
            }
        }
    }
    let names: HashSet<_> = index.keys().collect();
    let results_path = Path::Key(body, "results");
    for (i, result) in results.iter().enumerate() {
        if !names.contains(&result["name"].as_str()) {
            let path = Path::Index(&results_path, i);
            return Err(Path::Key(&path, "name").fail("unknown_job"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use sha2::{Digest, Sha256};

    const MINIMAL: &str = include_str!("../../tests/fixtures/workflow-runs/minimal.json");
    const FULL: &str = include_str!("../../tests/fixtures/workflow-runs/full.json");
    const CHILD: &str = include_str!("../../tests/fixtures/workflow-runs/child.json");
    /// History files captured when run-history upload was designed, byte for byte.
    const HISTORY_PARENT: &str =
        include_str!("../../tests/fixtures/workflow-runs/history-parent-default.json");
    const HISTORY_CHILD: &str =
        include_str!("../../tests/fixtures/workflow-runs/history-child-suite.json");
    /// A valid record with links and the invalid `links` values, for
    /// goodflows_web to vendor.
    const LINKS: &str = include_str!("../../tests/fixtures/workflow-runs/links.json");

    fn parse(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    fn check(record: &Value) -> Result<(), Violation> {
        validate(record, serde_json::to_vec(record).unwrap().len())
    }

    #[track_caller]
    fn fails(record: &Value, path: &str, code: &'static str) {
        let expected = Violation {
            path: path.into(),
            code,
        };
        assert_eq!(check(record), Err(expected));
    }

    /// `text` with `change` applied.
    fn with(text: &str, change: impl FnOnce(&mut Value)) -> Value {
        let mut record = parse(text);
        change(&mut record);
        record
    }

    /// `text` with the value at JSON `pointer` replaced.
    fn set(text: &str, pointer: &str, value: Value) -> Value {
        with(text, |r| *r.pointer_mut(pointer).unwrap() = value)
    }

    fn remove(value: &mut Value, key: &str) {
        value.as_object_mut().unwrap().remove(key).unwrap();
    }

    #[test]
    fn the_fixtures_and_the_captured_history_files_pass() {
        for (name, text) in [
            ("minimal", MINIMAL),
            ("full", FULL),
            ("child", CHILD),
            ("history-parent-default", HISTORY_PARENT),
            ("history-child-suite", HISTORY_CHILD),
        ] {
            assert_eq!(check(&parse(text)), Ok(()), "{name}");
        }
        // The copies are those captured bytes.
        let digest = |text: &str| format!("{:x}", Sha256::digest(text));
        assert_eq!(
            digest(HISTORY_PARENT),
            "885e038c0f9b987034b408e021199f81da87b707b7f19d97781cc9a1ff79b6dc"
        );
        assert_eq!(
            digest(HISTORY_CHILD),
            "72e944d953fea14064d52c743e85c247f1bbdcaacbf5a054def8053bab0020b1"
        );
        // Every result in the captures has a null `error`, and the call
        // result a null `command` and `exit_code`.
        let parent = parse(HISTORY_PARENT);
        let call = &parent["results"][1];
        assert!(call["command"].is_null() && call["exit_code"].is_null());
        assert!(parent["results"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["error"].is_null()));
        // `full.json` covers every optional part of the upload.
        let full = parse(FULL);
        for key in ["environment", "requested_jobs", "ci", "graph"] {
            assert!(full.get(key).is_some(), "{key}");
        }
        assert!(full["source"]["branch"].is_string());
        let jobs = &full["graph"]["jobs"];
        assert!(jobs[1]["partitions"].is_object() && jobs[1]["steps"][0]["condition"].is_object());
        assert!(jobs[0]["condition"].is_object() && jobs[2]["call"].is_object());
    }

    #[test]
    fn the_links_fixture_pins_the_shared_rules() {
        let fixture = parse(LINKS);
        let record = &fixture["record"];
        assert_eq!(check(record), Ok(()));
        // Percent triplets are valid as written, never decoded.
        assert_eq!(record["links"]["threads"][1], "https://h.example/a%7Eb%2fc");
        let cases = fixture["invalid"].as_array().unwrap();
        assert_eq!(cases.len(), 19);
        for case in cases {
            let mut record = record.clone();
            record["links"] = case["links"].clone();
            let error = check(&record).unwrap_err();
            assert_eq!(
                error.path,
                case["path"].as_str().unwrap(),
                "{}",
                case["case"]
            );
        }
    }

    #[test]
    fn links_follow_the_shared_rules() {
        let fixture = parse(LINKS);
        let with_links = |links: Value| {
            let mut record = fixture["record"].clone();
            record["links"] = links;
            record
        };
        let thread = "https://ampcode.com/threads/T-3bb6cad7-8c04-413a-b23c-5fca67cd4f7b";
        fails(&with_links(json!({})), "links", "invalid_field");
        fails(&with_links(json!({"x": []})), "links", "unsupported_field");
        fails(
            &with_links(json!({"tickets": null})),
            "links.tickets",
            "null_field",
        );
        fails(
            &with_links(json!({"tickets": []})),
            "links.tickets",
            "empty_list",
        );
        fails(
            &with_links(json!({"threads": []})),
            "links.threads",
            "empty_list",
        );
        let many: Vec<_> = (1..=33).map(|n| format!("GOO-{n}")).collect();
        fails(
            &with_links(json!({"tickets": many})),
            "links.tickets",
            "too_many_entries",
        );
        assert_eq!(check(&with_links(json!({"tickets": many[..32]}))), Ok(()));
        fails(
            &with_links(json!({"tickets": ["GOO-1", "GOO-2", "goo-1"]})),
            "links.tickets[2]",
            "duplicate_entry",
        );
        fails(
            &with_links(json!({"threads": [thread, thread]})),
            "links.threads[1]",
            "duplicate_entry",
        );
        for bad in ["GOO-1,GOO-2", "GOO 1", "", &"x".repeat(65)] {
            fails(
                &with_links(json!({"tickets": [bad]})),
                "links.tickets[0]",
                "invalid_field",
            );
        }
        fails(
            &with_links(json!({"tickets": [1]})),
            "links.tickets[0]",
            "invalid_field",
        );
        let long = format!("https://h/{}", "a".repeat(MAX_URL_BYTES));
        fails(
            &with_links(json!({"threads": [long]})),
            "links.threads[0]",
            "field_too_long",
        );
        // Rejected, not rewritten to its normalized form.
        fails(
            &with_links(json!({
                "threads": ["https://AmpCode.com:443/threads/T-3bb6cad7-8c04-413a-b23c-5fca67cd4f7b"]
            })),
            "links.threads[0]",
            "invalid_field",
        );
        // WHATWG keeps these as written, so only the character rules catch
        // them: RFC 3986 parsers such as goodflows_web's reject them.
        for kept in [
            "https://a{b.com/x",
            "https://h.example/a|b",
            "https://h.example/a%zzb",
        ] {
            assert_eq!(Url::parse(kept).unwrap().as_str(), kept);
            fails(
                &with_links(json!({"threads": [kept]})),
                "links.threads[0]",
                "invalid_field",
            );
        }
        // Only threads, only tickets, or both.
        assert_eq!(check(&with_links(json!({"threads": [thread]}))), Ok(()));
        assert_eq!(check(&with_links(json!({"tickets": ["GOO-1"]}))), Ok(()));
        assert_eq!(
            check(&with_links(json!({"threads": ["https://[::1]/x"]}))),
            Ok(())
        );
    }

    #[test]
    fn keys_are_allowlisted_and_optional_keys_are_never_null() {
        fails(&with(FULL, |r| remove(r, "host")), "host", "missing_field");
        fails(
            &with(FULL, |r| r["project"] = json!("goodcases")),
            "body",
            "unsupported_field",
        );
        fails(
            &with(FULL, |r| remove(&mut r["results"][0], "command")),
            "results[0].command",
            "missing_field",
        );
        for (path, pointer) in [
            ("environment", "/environment"),
            ("source", "/source"),
            ("ci", "/ci"),
            ("graph", "/graph"),
            ("source.branch", "/source/branch"),
            ("host.mem_total_bytes", "/host/mem_total_bytes"),
            ("results[1].partition", "/results/1/partition"),
            (
                "results[0].commands[0].peak_rss_bytes",
                "/results/0/commands/0/peak_rss_bytes",
            ),
        ] {
            fails(&set(FULL, pointer, Value::Null), path, "null_field");
        }
        // The three nullable result keys may be null.
        let nulls = with(FULL, |r| {
            for key in ["command", "exit_code", "error"] {
                r["results"][0][key] = Value::Null;
            }
        });
        assert_eq!(check(&nulls), Ok(()));
    }

    #[test]
    fn errors_name_the_enclosing_object_and_never_a_submitted_value() {
        let record = with(FULL, |r| {
            r["results"][0]["secret_token_xyz"] = json!("secret-value");
        });
        fails(&record, "results[0]", "unsupported_field");
        let record = with(FULL, |r| {
            r["results"][0]["command"] = json!(format!("sentinel-{}", "x".repeat(1100)));
        });
        let error = check(&record).unwrap_err();
        assert_eq!(error.path, "results[0].command");
        assert!(!format!("{error:?}").contains("sentinel"));
    }

    #[test]
    fn run_level_fields_follow_the_server_rules() {
        let field = |key: &str, value: Value| with(FULL, |r| r[key] = value);
        fails(
            &field("schema_version", json!(2)),
            "schema_version",
            "invalid_field",
        );
        fails(
            &field("schema_version", json!("1")),
            "schema_version",
            "invalid_field",
        );
        for run_id in [
            "FB7D2711-6B67-4F5A-9104-492032A9E1E5",
            "fb7d27116b674f5a9104492032a9e1e5",
            "fb7d2711-6b67-4f5a-9104-492032a9e1e",
            "gb7d2711-6b67-4f5a-9104-492032a9e1e5",
        ] {
            fails(&field("run_id", json!(run_id)), "run_id", "invalid_field");
        }
        for started_at in [
            "2026-11-05T12:00:00.123Z",
            "2026-11-05T12:00:00+00:00",
            "2026-11-05 12:00:00Z",
            "2026-02-29T12:00:00Z",
            "2026-11-05T24:00:00Z",
            "2026-13-05T12:00:00Z",
        ] {
            fails(
                &field("started_at", json!(started_at)),
                "started_at",
                "invalid_field",
            );
        }
        assert_eq!(
            check(&field("started_at", json!("2028-02-29T23:59:59Z"))),
            Ok(())
        );
        fails(
            &field("outcome", json!("green")),
            "outcome",
            "invalid_field",
        );
        fails(
            &field("parallelism", json!(0)),
            "parallelism",
            "invalid_field",
        );
        fails(
            &field("duration_ms", json!(-1)),
            "duration_ms",
            "invalid_field",
        );
        fails(
            &field("duration_ms", json!(1.0)),
            "duration_ms",
            "invalid_field",
        );
        fails(
            &field("graph_sha256", json!("AB".repeat(32))),
            "graph_sha256",
            "invalid_field",
        );
        fails(
            &field("graph_sha256", json!("ab".repeat(31))),
            "graph_sha256",
            "invalid_field",
        );
        assert_eq!(
            check(&with(FULL, |r| remove(&mut r["host"], "mem_total_bytes"))),
            Ok(()),
            "memory fields are optional"
        );
        fails(
            &with(FULL, |r| r["host"]["logical_cpus"] = json!(0)),
            "host.logical_cpus",
            "invalid_field",
        );
    }

    #[test]
    fn names_are_1_to_64_bytes_without_control_characters_or_only_whitespace() {
        fails(
            &with(FULL, |r| r["workflow"] = json!("w".repeat(65))),
            "workflow",
            "invalid_name",
        );
        assert_eq!(
            check(&with(FULL, |r| r["workflow"] = json!("é".repeat(32)))),
            Ok(())
        );
        fails(
            &with(FULL, |r| r["workflow"] = json!("   ")),
            "workflow",
            "invalid_name",
        );
        fails(
            &with(FULL, |r| r["environment"] = json!("")),
            "environment",
            "invalid_name",
        );
        fails(
            &with(FULL, |r| r["requested_jobs"][0] = json!("a\tb")),
            "requested_jobs[0]",
            "invalid_name",
        );
        fails(
            &with(CHILD, |r| r["caller_job"] = json!("call\u{1b}[31m")),
            "caller_job",
            "invalid_name",
        );
        // A result name over 64 bytes, as before `validate-job-names`.
        fails(
            &with(FULL, |r| r["results"][3]["name"] = json!("n".repeat(65))),
            "results[3].name",
            "invalid_name",
        );
        fails(
            &with(FULL, |r| {
                r["results"][1]["commands"][0]["step"] = json!(" ")
            }),
            "results[1].commands[0].step",
            "invalid_name",
        );
        fails(
            &with(FULL, |r| {
                r["graph"]["jobs"][1]["steps"][0]["id"] = json!("s".repeat(65))
            }),
            "graph.jobs[1].steps[0].id",
            "invalid_name",
        );
    }

    #[test]
    fn lists_have_1_to_1024_entries() {
        let names = |n: usize| json!((0..n).map(|i| format!("j{i}")).collect::<Vec<_>>());
        fails(
            &with(FULL, |r| r["requested_jobs"] = json!([])),
            "requested_jobs",
            "empty_list",
        );
        fails(
            &with(FULL, |r| r["requested_jobs"] = names(1025)),
            "requested_jobs",
            "too_many_entries",
        );
        assert_eq!(
            check(&with(FULL, |r| r["requested_jobs"] = names(1024))),
            Ok(())
        );
        let commands = |n: usize| {
            with(FULL, |r| {
                let entry = r["results"][0]["commands"][0].clone();
                r["results"][0]["commands"] = json!(vec![entry; n]);
            })
        };
        fails(&commands(0), "results[0].commands", "empty_list");
        fails(&commands(1025), "results[0].commands", "too_many_entries");
        assert_eq!(check(&commands(1024)), Ok(()));
        fails(
            &with(FULL, |r| {
                let job = r["graph"]["jobs"][0].clone();
                r["graph"]["jobs"] = json!(vec![job; 1025]);
            }),
            "graph.jobs",
            "too_many_entries",
        );
        fails(
            &with(FULL, |r| r["graph"]["jobs"] = json!([])),
            "graph.jobs",
            "empty_list",
        );
        fails(
            &with(FULL, |r| {
                r["graph"]["jobs"][1]["depends_on"] = json!(vec!["build"; 1025])
            }),
            "graph.jobs[1].depends_on",
            "too_many_entries",
        );
        fails(
            &with(FULL, |r| {
                let step = r["graph"]["jobs"][1]["steps"][1].clone();
                r["graph"]["jobs"][1]["steps"] = json!(vec![step; 1025]);
            }),
            "graph.jobs[1].steps",
            "too_many_entries",
        );
    }

    #[test]
    fn text_integer_and_partition_bounds() {
        for (path, pointer) in [
            ("results[0].command", "/results/0/command"),
            ("results[0].error", "/results/0/error"),
            ("graph.jobs[0].command", "/graph/jobs/0/command"),
            (
                "graph.jobs[0].condition.text",
                "/graph/jobs/0/condition/text",
            ),
            (
                "graph.jobs[1].steps[0].command",
                "/graph/jobs/1/steps/0/command",
            ),
            (
                "graph.jobs[1].steps[0].condition.text",
                "/graph/jobs/1/steps/0/condition/text",
            ),
        ] {
            fails(
                &set(FULL, pointer, json!("x".repeat(1025))),
                path,
                "field_too_long",
            );
            let at_limit = set(FULL, pointer, json!("é".repeat(512)));
            assert_eq!(check(&at_limit), Ok(()), "{path}");
        }
        let exit_code = |code: Value| with(FULL, |r| r["results"][0]["exit_code"] = code);
        fails(
            &exit_code(json!(2_147_483_648i64)),
            "results[0].exit_code",
            "invalid_field",
        );
        fails(
            &exit_code(json!(-2_147_483_649i64)),
            "results[0].exit_code",
            "invalid_field",
        );
        assert_eq!(check(&exit_code(json!(i32::MIN))), Ok(()));
        assert_eq!(check(&exit_code(json!(i32::MAX))), Ok(()));
        fails(
            &with(FULL, |r| {
                r["results"][0]["commands"][0]["peak_rss_bytes"] = json!(0)
            }),
            "results[0].commands[0].peak_rss_bytes",
            "invalid_field",
        );
        let partition = |index: i64, count: i64| {
            with(FULL, |r| {
                r["results"][1]["partition"] = json!({"index": index, "count": count})
            })
        };
        fails(&partition(1, 65), "results[1].partition", "invalid_field");
        fails(
            &partition(0, 2),
            "results[1].partition.index",
            "invalid_field",
        );
        fails(&partition(3, 2), "results[1].partition", "invalid_field");
        assert_eq!(check(&partition(64, 64)), Ok(()));
        fails(
            &with(FULL, |r| {
                r["graph"]["jobs"][1]["partitions"]["count"] = json!(65)
            }),
            "graph.jobs[1].partitions.count",
            "invalid_field",
        );
    }

    #[test]
    fn the_outcome_agrees_with_the_result_statuses() {
        let run = |outcome: &str, status: &str| {
            with(FULL, |r| {
                r["outcome"] = json!(outcome);
                r["results"][0]["status"] = json!(status);
            })
        };
        // Passed with a failure, failed without one, passed with a
        // cancellation: rejected.
        fails(&run("passed", "failed"), "outcome", "inconsistent_outcome");
        fails(
            &run("passed", "timed_out"),
            "outcome",
            "inconsistent_outcome",
        );
        fails(&run("failed", "passed"), "outcome", "inconsistent_outcome");
        fails(
            &run("passed", "cancelled"),
            "outcome",
            "inconsistent_outcome",
        );
        fails(
            &run("cancelled", "failed"),
            "outcome",
            "inconsistent_outcome",
        );
        // A signal after the last job: cancelled with every result passed.
        assert_eq!(check(&run("cancelled", "passed")), Ok(()));
        assert_eq!(check(&run("failed", "timed_out")), Ok(()));
        assert_eq!(check(&run("cancelled", "cancelled")), Ok(()));
        assert_eq!(check(&run("passed", "skipped")), Ok(()));
    }

    #[test]
    fn source_and_ci_follow_their_rules() {
        let branch = |b: Value| with(FULL, |r| r["source"]["branch"] = b);
        fails(
            &branch(json!("b".repeat(257))),
            "source.branch",
            "field_too_long",
        );
        assert_eq!(check(&branch(json!("b".repeat(256)))), Ok(()));
        fails(&branch(json!("a\nb")), "source.branch", "invalid_field");
        fails(&branch(json!("")), "source.branch", "invalid_field");
        fails(
            &with(FULL, |r| r["source"]["commit"] = json!("a".repeat(41))),
            "source.commit",
            "invalid_field",
        );
        assert_eq!(
            check(&with(FULL, |r| r["source"]["commit"] = json!("a".repeat(64)))),
            Ok(())
        );
        fails(
            &with(FULL, |r| remove(&mut r["ci"], "provider")),
            "ci.provider",
            "missing_field",
        );
        fails(
            &with(FULL, |r| r["ci"]["provider"] = json!("gitlab")),
            "ci.provider",
            "invalid_field",
        );
        fails(
            &with(FULL, |r| r["ci"]["attempt"] = json!(0)),
            "ci.attempt",
            "invalid_field",
        );
        fails(
            &with(FULL, |r| r["ci"]["pull_request"] = json!("42")),
            "ci.pull_request",
            "invalid_field",
        );
        fails(
            &with(FULL, |r| {
                r["ci"]["url"] = json!("http://ghe.local/a/b/actions/runs/1")
            }),
            "ci.url",
            "invalid_field",
        );
        fails(
            &with(FULL, |r| {
                r["ci"]["url"] = json!(format!("https://github.com/{}", "a".repeat(2030)))
            }),
            "ci.url",
            "field_too_long",
        );
        fails(
            &with(FULL, |r| r["ci"]["token"] = json!("x")),
            "ci",
            "unsupported_field",
        );
        fails(
            &with(FULL, |r| r["ci"]["run_id"] = json!("1".repeat(257))),
            "ci.run_id",
            "field_too_long",
        );
        assert_eq!(
            check(&with(FULL, |r| r["ci"] = json!({"provider": "github_actions"}))),
            Ok(())
        );
    }

    #[test]
    fn the_graph_is_well_formed_and_covers_the_results() {
        fails(
            &with(FULL, |r| r["graph"]["jobs"][0]["env"] = json!({})),
            "graph.jobs[0]",
            "unsupported_field",
        );
        fails(
            &with(FULL, |r| {
                r["graph"]["jobs"][1]["partitions"]["strategy"] = json!("hash")
            }),
            "graph.jobs[1].partitions.strategy",
            "invalid_field",
        );
        fails(
            &with(FULL, |r| remove(&mut r["graph"]["jobs"][0], "steps")),
            "graph.jobs[0].steps",
            "missing_field",
        );
        fails(
            &with(FULL, |r| r["graph"]["jobs"][2]["name"] = json!("build")),
            "graph.jobs[2].name",
            "duplicate_name",
        );
        fails(
            &with(FULL, |r| {
                r["graph"]["jobs"][1]["depends_on"] = json!(["deploy"])
            }),
            "graph.jobs[1].depends_on[0]",
            "unknown_dependency",
        );
        // A two-job cycle: build -> test -> build.
        fails(
            &with(FULL, |r| {
                r["graph"]["jobs"][0]["depends_on"] = json!(["test"])
            }),
            "graph.jobs[1].depends_on",
            "dependency_cycle",
        );
        fails(
            &with(FULL, |r| {
                r["graph"]["jobs"][0]["depends_on"] = json!(["build"])
            }),
            "graph.jobs[0].depends_on",
            "dependency_cycle",
        );
        fails(
            &with(FULL, |r| r["results"][0]["name"] = json!("deploy")),
            "results[0].name",
            "unknown_job",
        );
        // A graph is optional, and without one results are not cross-checked.
        assert_eq!(
            check(&with(FULL, |r| {
                remove(r, "graph");
                r["results"][0]["name"] = json!("deploy");
            })),
            Ok(())
        );
        let call = |change: &dyn Fn(&mut Value)| {
            with(FULL, |r| change(&mut r["graph"]["jobs"][2]["call"]))
        };
        fails(
            &call(&|c| c["graph_sha256"] = json!("AB".repeat(32))),
            "graph.jobs[2].call.graph_sha256",
            "invalid_field",
        );
        fails(
            &call(&|c| c["graph_sha256"] = json!("ab")),
            "graph.jobs[2].call.graph_sha256",
            "invalid_field",
        );
        fails(
            &call(&|c| remove(c, "workflow")),
            "graph.jobs[2].call.workflow",
            "missing_field",
        );
        fails(
            &call(&|c| c["jobs"] = json!([])),
            "graph.jobs[2].call",
            "unsupported_field",
        );
        fails(
            &call(&|c| *c = Value::Null),
            "graph.jobs[2].call",
            "null_field",
        );
    }

    #[test]
    fn workflow_call_fields_come_in_pairs() {
        fails(
            &with(CHILD, |r| remove(r, "caller_job")),
            "parent_run_id",
            "unpaired_field",
        );
        fails(
            &with(CHILD, |r| remove(r, "parent_run_id")),
            "caller_job",
            "unpaired_field",
        );
        fails(
            &with(CHILD, |r| r["parent_run_id"] = Value::Null),
            "parent_run_id",
            "null_field",
        );
        fails(
            &with(CHILD, |r| r["caller_job"] = Value::Null),
            "caller_job",
            "null_field",
        );
        fails(
            &with(CHILD, |r| {
                r["parent_run_id"] = json!("FB7D2711-6B67-4F5A-9104-492032A9E1E5")
            }),
            "parent_run_id",
            "invalid_field",
        );
        fails(
            &with(FULL, |r| remove(&mut r["results"][3], "workflow")),
            "results[3].child_run_id",
            "unpaired_field",
        );
        fails(
            &with(FULL, |r| r["results"][3]["child_run_id"] = Value::Null),
            "results[3].child_run_id",
            "null_field",
        );
        fails(
            &with(FULL, |r| r["results"][3]["workflow"] = Value::Null),
            "results[3].workflow",
            "null_field",
        );
        // A call that never activated a child has `workflow` only.
        assert_eq!(
            check(&with(FULL, |r| remove(
                &mut r["results"][3],
                "child_run_id"
            ))),
            Ok(())
        );
    }

    /// `MINIMAL` padded with passed results to encode to exactly `len` bytes.
    fn sized(len: usize) -> Value {
        let result = |error: usize| json!({"name":"a","status":"passed","exit_code":null,"command":null,"error":"x".repeat(error),"duration_ms":0,"started":true,"blocked_ms":0,"queued_ms":0});
        let mut record = parse(MINIMAL);
        let empty = serde_json::to_vec(&record).unwrap().len();
        let entry = serde_json::to_vec(&result(MAX_TEXT_BYTES)).unwrap().len() + 1;
        // Full-size results joined by commas, then shorten errors from the end.
        let count = (len - empty + 1).div_ceil(entry);
        let mut errors = vec![MAX_TEXT_BYTES; count];
        let mut excess = empty + count * entry - 1 - len;
        for error in errors.iter_mut().rev() {
            let cut = excess.min(*error);
            *error -= cut;
            excess -= cut;
        }
        record["results"] = errors.into_iter().map(result).collect();
        assert_eq!(serde_json::to_vec(&record).unwrap().len(), len);
        record
    }

    #[test]
    fn document_wide_limits() {
        fails(&sized(MAX_BODY_BYTES + 1), "body", "too_large");
        assert_eq!(check(&sized(MAX_BODY_BYTES)), Ok(()));
        fails(
            &with(FULL, |r| r["workflow"] = json!("c\u{0}i")),
            "workflow",
            "nul_character",
        );
        fails(
            &with(FULL, |r| r["results"][0]["error"] = json!("oops\u{0}")),
            "results[0].error",
            "nul_character",
        );
        // The body is level 1, so eight nested arrays make depth 9.
        let nested = |levels: usize| (0..levels).fold(json!(1), |inner, _| json!([inner]));
        fails(&with(FULL, |r| r["deep"] = nested(8)), "body", "too_deep");
        fails(
            &with(FULL, |r| r["deep"] = nested(7)),
            "body",
            "unsupported_field",
        );
        let duration = |value: Value| with(FULL, |r| r["duration_ms"] = value);
        assert_eq!(check(&duration(json!(MAX_SAFE_INTEGER))), Ok(()));
        for value in [json!(MAX_SAFE_INTEGER + 1), json!(u64::MAX), parse("1e20")] {
            fails(&duration(value), "duration_ms", "unsafe_integer");
        }
        fails(
            &with(FULL, |r| {
                r["results"][0]["exit_code"] = json!(-(1i64 << 53))
            }),
            "results[0].exit_code",
            "unsafe_integer",
        );
    }

    /// `FULL` as a new writer records it: `execution`, evidence on every
    /// result, and `build` plus both `test` partitions required and met.
    fn enforced() -> Value {
        with(FULL, |r| {
            r["execution"] = json!({
                "scope": "full",
                "root_run_id": r["run_id"],
                "config_mode": "layered",
                "config_layers": {"base": "applied", "repo": "applied", "local": "absent"},
            });
            r["requirements"] = json!({
                "enforced": true, "complete": true, "met": true,
                "sources": {"config": ["build", "test"], "cli": ["test", "integration"]},
                "required": ["build", "test", "integration"],
                "passed": ["build", "test", "integration"],
                "out_of_scope": [],
                "unmet": [],
            });
            for result in r["results"].as_array_mut().unwrap() {
                result["executed"] = json!(true);
            }
        })
    }

    /// `enforced()` with `change` applied.
    fn enforced_with(change: impl FnOnce(&mut Value)) -> Value {
        let mut record = enforced();
        change(&mut record);
        record
    }

    #[test]
    fn execution_is_well_formed_and_matches_the_trust_mode() {
        assert_eq!(check(&enforced()), Ok(()));
        let layers = |mode: &str, repo: &str, local: &str| {
            enforced_with(|r| {
                r["execution"]["config_mode"] = json!(mode);
                r["execution"]["config_layers"]["repo"] = json!(repo);
                r["execution"]["config_layers"]["local"] = json!(local);
            })
        };
        for (mode, repo, local) in [
            ("layered", "absent", "skipped_ci"),
            ("layered", "applied", "skipped_sprite"),
            ("base_only", "skipped_base_only", "skipped_base_only"),
            ("base_only", "absent", "absent"),
            ("reject_overrides", "absent", "skipped_ci"),
        ] {
            assert_eq!(check(&layers(mode, repo, local)), Ok(()), "{mode}");
        }
        let repo = "execution.config_layers.repo";
        let local = "execution.config_layers.local";
        for (mode, r, l, path) in [
            ("layered", "skipped_base_only", "absent", repo),
            ("layered", "absent", "skipped_base_only", local),
            ("base_only", "absent", "applied", local),
            ("base_only", "absent", "skipped_ci", local),
            ("reject_overrides", "applied", "absent", repo),
            ("reject_overrides", "absent", "applied", local),
            ("layered", "skipped_ci", "absent", repo),
        ] {
            fails(&layers(mode, r, l), path, "invalid_field");
        }
        fails(
            &enforced_with(|r| r["execution"]["config_layers"]["base"] = json!("absent")),
            "execution.config_layers.base",
            "invalid_field",
        );
        for (key, value) in [
            ("scope", json!("partial")),
            ("config_mode", json!("trusted")),
            ("root_run_id", json!("FB7D2711-6B67-4F5A-9104-492032A9E1E5")),
        ] {
            fails(
                &enforced_with(|r| r["execution"][key] = value),
                &format!("execution.{key}"),
                "invalid_field",
            );
        }
        fails(
            &enforced_with(|r| r["execution"]["config_layers"]["x"] = json!("applied")),
            "execution.config_layers",
            "unsupported_field",
        );
        fails(
            &enforced_with(|r| remove(&mut r["execution"], "config_layers")),
            "execution.config_layers",
            "missing_field",
        );
    }

    #[test]
    fn evidence_and_requirements_need_execution() {
        // Legacy records keep validating without either.
        assert_eq!(check(&parse(FULL)), Ok(()));
        fails(
            &with(FULL, |r| r["results"][2]["executed"] = json!(true)),
            "results[2].executed",
            "unpaired_field",
        );
        fails(
            &enforced_with(|r| remove(r, "execution")),
            "requirements",
            "unpaired_field",
        );
        fails(
            &enforced_with(|r| remove(&mut r["results"][3], "executed")),
            "results[3].executed",
            "missing_field",
        );
        fails(
            &enforced_with(|r| r["results"][0]["executed"] = json!("yes")),
            "results[0].executed",
            "invalid_field",
        );
        // A normal run without a floor has no requirements; a diagnostic
        // always has them.
        assert_eq!(check(&enforced_with(|r| remove(r, "requirements"))), Ok(()));
        fails(
            &enforced_with(|r| {
                remove(r, "requirements");
                r["execution"]["scope"] = json!("diagnostic");
            }),
            "requirements",
            "missing_field",
        );
        let diagnostic = enforced_with(|r| {
            r["execution"]["scope"] = json!("diagnostic");
            let q = &mut r["requirements"];
            q["enforced"] = json!(false);
            q["complete"] = json!(false);
            q["met"] = Value::Null;
            q["passed"] = json!([]);
        });
        assert_eq!(check(&diagnostic), Ok(()));
        for (key, value) in [
            ("met", json!(true)),
            ("complete", json!(true)),
            ("enforced", json!(true)),
            ("passed", json!(["build"])),
            (
                "out_of_scope",
                json!([{"job": "build", "reason": "not_selected"}]),
            ),
        ] {
            let mut record = diagnostic.clone();
            record["requirements"][key] = value;
            fails(&record, "requirements", "inconsistent_requirements");
        }
        // Outside a diagnostic, requirements are always enforced.
        fails(
            &enforced_with(|r| r["requirements"]["enforced"] = json!(false)),
            "requirements",
            "inconsistent_requirements",
        );
    }

    #[test]
    fn requirements_follow_from_the_results() {
        let unmet = |status: &str, executed: bool, entry: Value| {
            enforced_with(|r| {
                r["outcome"] = json!(if status == "cancelled" {
                    "cancelled"
                } else {
                    "failed"
                });
                r["results"][2]["status"] = json!(status);
                r["results"][2]["executed"] = json!(executed);
                let q = &mut r["requirements"];
                q["met"] = json!(false);
                q["passed"] = json!(["build", "integration"]);
                q["unmet"] = json!([entry]);
            })
        };
        let entry = |status: &str, reason: &str| {
            json!({"job": "test", "partition": {"index": 2, "count": 2},
                   "status": status, "reason": reason})
        };
        for (status, executed, reason) in [
            ("failed", true, "failed"),
            ("timed_out", true, "timed_out"),
            ("cancelled", false, "cancelled"),
            ("skipped", false, "skipped_dependency"),
            ("skipped", false, "skipped_fail_fast"),
            ("passed", false, "no_command_executed"),
        ] {
            let record = unmet(status, executed, entry(status, reason));
            assert_eq!(check(&record), Ok(()), "{status} {reason}");
        }
        // A required call that passed without evidence.
        let call = enforced_with(|r| {
            r["outcome"] = json!("failed");
            r["results"][3]["executed"] = json!(false);
            let q = &mut r["requirements"];
            q["met"] = json!(false);
            q["passed"] = json!(["build", "test"]);
            q["unmet"] = json!([{"job": "integration", "status": "passed",
                                 "reason": "call_no_evidence"}]);
        });
        assert_eq!(check(&call), Ok(()));
        let mut wrong = call.clone();
        wrong["requirements"]["unmet"][0]["reason"] = json!("no_command_executed");
        fails(
            &wrong,
            "requirements.unmet[0].reason",
            "inconsistent_requirements",
        );

        let bad = "inconsistent_requirements";
        fails(
            &unmet("passed", false, entry("passed", "call_no_evidence")),
            "requirements.unmet[0].reason",
            bad,
        );
        fails(
            &unmet("failed", true, entry("skipped", "skipped_condition")),
            "requirements.unmet[0].status",
            bad,
        );
        // The entry names partition 1, which passed.
        let mut other = entry("failed", "failed");
        other["partition"]["index"] = json!(1);
        fails(
            &unmet("failed", true, other),
            "requirements.unmet[0].partition",
            bad,
        );
        let mut whole = entry("failed", "failed");
        remove(&mut whole, "partition");
        fails(
            &unmet("failed", true, whole),
            "requirements.unmet[0].partition",
            bad,
        );
        // A partitioned failure missing from `unmet`, or listed twice.
        fails(
            &enforced_with(|r| {
                r["outcome"] = json!("failed");
                r["results"][1]["status"] = json!("failed");
            }),
            "requirements",
            bad,
        );
        fails(
            &with(
                &unmet("failed", true, entry("failed", "failed")).to_string(),
                |r| {
                    let first = r["requirements"]["unmet"][0].clone();
                    r["requirements"]["unmet"]
                        .as_array_mut()
                        .unwrap()
                        .push(first);
                },
            ),
            "requirements",
            bad,
        );
        // More unmet entries than results is never a decision.
        let many = enforced_with(|r| {
            r["requirements"]["unmet"] = json!(vec![entry("failed", "failed"); 5]);
        });
        fails(&many, "requirements.unmet", "too_many_entries");
        for (key, value) in [
            ("required", json!(["test", "build", "integration"])),
            ("required", json!(["build", "test", "test", "integration"])),
            ("passed", json!(["build", "test"])),
            ("passed", json!(["build", "test", "integration", "build"])),
            ("met", json!(false)),
            ("met", Value::Null),
            ("complete", json!(false)),
        ] {
            fails(
                &enforced_with(|r| r["requirements"][key] = value),
                "requirements",
                bad,
            );
        }
        // Out of scope only in a partial run, and only for names with no
        // result; complete only in full scope.
        let selected = enforced_with(|r| {
            r["execution"]["scope"] = json!("selected");
            r["results"].as_array_mut().unwrap().truncate(3);
            let q = &mut r["requirements"];
            q["complete"] = json!(false);
            q["passed"] = json!(["build", "test"]);
            q["out_of_scope"] = json!([{"job": "integration", "reason": "not_selected"}]);
        });
        assert_eq!(check(&selected), Ok(()));
        let mut retry = selected.clone();
        retry["execution"]["scope"] = json!("retry");
        assert_eq!(check(&retry), Ok(()));
        let mut complete = selected.clone();
        complete["requirements"]["complete"] = json!(true);
        fails(&complete, "requirements", bad);
        let mut ran = selected.clone();
        ran["requirements"]["out_of_scope"][0]["job"] = json!("build");
        ran["requirements"]["passed"] = json!(["test", "integration"]);
        fails(&ran, "requirements", bad);
        let mut reason = selected.clone();
        reason["requirements"]["out_of_scope"][0]["reason"] = json!("skipped");
        fails(
            &reason,
            "requirements.out_of_scope[0].reason",
            "invalid_field",
        );
        // A missing partition instance.
        fails(
            &enforced_with(|r| {
                r["results"].as_array_mut().unwrap().remove(2);
            }),
            "requirements",
            bad,
        );
        fails(
            &enforced_with(|r| r["requirements"]["required"][0] = json!(" ")),
            "requirements.required[0]",
            "invalid_name",
        );
    }

    #[test]
    fn the_outcome_agrees_with_an_enforced_requirement() {
        let skipped = enforced_with(|r| {
            r["outcome"] = json!("failed");
            r["results"][0]["status"] = json!("skipped");
            r["results"][0]["executed"] = json!(false);
            let q = &mut r["requirements"];
            q["met"] = json!(false);
            q["passed"] = json!(["test", "integration"]);
            q["unmet"] = json!([{"job": "build", "status": "skipped",
                                 "reason": "skipped_condition"}]);
        });
        // Failed although no job failed.
        assert_eq!(check(&skipped), Ok(()));
        let mut passed = skipped.clone();
        passed["outcome"] = json!("passed");
        fails(&passed, "outcome", "inconsistent_outcome");
        let mut cancelled = skipped.clone();
        cancelled["outcome"] = json!("cancelled");
        assert_eq!(check(&cancelled), Ok(()));
        // A cancellation takes precedence over the unmet requirement.
        let mut both = skipped.clone();
        both["results"][3]["status"] = json!("cancelled");
        both["requirements"]["passed"] = json!(["test"]);
        both["requirements"]["unmet"]
            .as_array_mut()
            .unwrap()
            .push(json!({"job": "integration", "status": "cancelled", "reason": "cancelled"}));
        fails(&both, "outcome", "inconsistent_outcome");
        both["outcome"] = json!("cancelled");
        assert_eq!(check(&both), Ok(()));
        // Met, nothing failed: failed is a contradiction.
        fails(
            &enforced_with(|r| r["outcome"] = json!("failed")),
            "outcome",
            "inconsistent_outcome",
        );
    }

    /// Every document in the shared enforcement corpus that the Web stores
    /// passes, and every E20 document it refuses fails at the same path.
    #[test]
    fn the_shared_enforcement_documents_validate_as_the_web_does() {
        fn steps<'v>(steps: &'v Value, out: &mut Vec<&'v Value>) {
            for step in steps.as_array().into_iter().flatten() {
                out.push(step);
                steps_of(step, out);
            }
        }
        fn steps_of<'v>(step: &'v Value, out: &mut Vec<&'v Value>) {
            if let Some(nested) = step.get("concurrently") {
                steps(nested, out);
            }
        }
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/enforcement/cases");
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        files.sort();
        assert_eq!(files.len(), 36);
        let (mut accepted, mut refused) = (0, 0);
        for file in files {
            let case = parse(&std::fs::read_to_string(&file).unwrap());
            let id = case["id"].as_str().unwrap();
            let mut all = Vec::new();
            steps(&case["web"]["steps"], &mut all);
            for step in all {
                let Some(document) = step["upload"].as_str() else {
                    continue;
                };
                let body = &case["web"]["documents"][document];
                assert!(body.is_object(), "{id} {document}");
                let expect = &step["expect"];
                match expect["http_status"].as_u64() {
                    Some(200 | 201) => {
                        assert_eq!(check(body), Ok(()), "{id} {document}");
                        accepted += 1;
                    }
                    Some(422) if id == "E20" => {
                        let error = check(body).expect_err(&format!("{id} {document}"));
                        assert_eq!(
                            error.path,
                            expect["error_path"].as_str().unwrap(),
                            "{id} {document}: {error:?}"
                        );
                        refused += 1;
                    }
                    _ => {}
                }
            }
        }
        assert_eq!(refused, 16);
        assert!(accepted > 40, "{accepted}");
    }
}
