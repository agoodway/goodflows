mod common;
use common::*;
use serde_json::{json, Value};
use std::fs::File;
use std::io::{Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::process::{Output, Stdio};
use std::time::Duration;

/// Two jobs whose names become the same log file name.
const CI: &str = r#"
[[jobs]]
name = "test / unit"
partitions = 2
command = 'printf "first\npart %s\n" "$GOODFLOWS_PARTITION"; printf "\033[31merr\r!" >&2'
[[jobs]]
name = "test___unit"
command = "printf other"
"#;

/// Run with `--log-dir logs` and return the run id and its log directory.
fn run(p: &Project, args: &[&str]) -> (String, PathBuf) {
    let output = p.run(&[&["run", "--json=summary", "--log-dir", "logs"], args].concat());
    success(&output);
    let summary = events(&output).pop().unwrap();
    let id = summary["run_id"].as_str().unwrap().to_owned();
    (id, p.dir.join(summary["log_dir"].as_str().unwrap()))
}

/// `goodflows logs ID --log-dir logs ARGS`, killed if it blocks, as an
/// unguarded open of a FIFO would.
fn logs(p: &Project, id: &str, args: &[&str]) -> Output {
    let child = p
        .command()
        .args(["logs", id, "--log-dir", "logs"])
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id() as i32;
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || sender.send(child.wait_with_output()));
    match receiver.recv_timeout(Duration::from_secs(20)) {
        Ok(output) => output.unwrap(),
        Err(_) => {
            // SAFETY: kill only signals the child spawned above, not yet reaped.
            unsafe { libc::kill(pid, libc::SIGKILL) };
            panic!("goodflows logs {args:?} did not finish");
        }
    }
}

fn report(p: &Project, id: &str, args: &[&str]) -> Value {
    let output = logs(p, id, &[args, &["--json"]].concat());
    success(&output);
    events(&output).pop().unwrap()
}

/// Each returned stream as `(job, partition, stream, text)`.
fn rows(p: &Project, id: &str, args: &[&str]) -> Value {
    let report = report(p, id, args);
    let rows = report["logs"].as_array().unwrap().iter();
    rows.map(|row| json!([row["job"], row["partition"], row["stream"], row["text"]]))
        .collect()
}

/// The error of a refused read, which must print no log text.
fn refused(p: &Project, id: &str, args: &[&str], code: &str) -> Value {
    let output = logs(p, id, &[args, &["--json"]].concat());
    assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
    let events = events(&output);
    assert_eq!(events.len(), 1, "{events:?}");
    assert_eq!(
        (&events[0]["type"], &events[0]["code"]),
        (&json!("error"), &json!(code)),
        "{args:?}: {events:?}"
    );
    events[0].clone()
}

#[test]
fn logs_select_jobs_by_exact_name_without_a_config() {
    let p = Project::new(&format!(
        "{CI}[[workflows.suite.jobs]]\nname = 'simple'\ncommand = 'printf \"abc\\377end\"'\n"
    ));
    let (id, _) = run(&p, &[]);
    let (suite, _) = run(&p, &["suite"]);
    std::fs::remove_file(p.dir.join("goodflows.toml")).unwrap();

    let all = report(&p, &id, &[]);
    assert_eq!(all["type"], "local_logs");
    assert_eq!(all["run_id"], id.as_str());
    assert_eq!(all["workflow"], "default");
    let escape = "\u{1b}[31merr\r!";
    assert_eq!(
        rows(&p, &id, &[]),
        json!([
            ["test / unit", 1, "stdout", "first\npart 1\n"],
            ["test / unit", 1, "stderr", escape],
            ["test / unit", 2, "stdout", "first\npart 2\n"],
            ["test / unit", 2, "stderr", escape],
            ["test___unit", null, "stdout", "other"],
            ["test___unit", null, "stderr", ""],
        ])
    );
    assert_eq!(
        rows(
            &p,
            &id,
            &["--job", "test / unit", "--stream", "stdout", "--tail", "1"]
        ),
        json!([
            ["test / unit", 1, "stdout", "part 1\n"],
            ["test / unit", 2, "stdout", "part 2\n"],
        ])
    );
    assert_eq!(
        rows(&p, &id, &["--job=test___unit", "--stream=stdout"]),
        json!([["test___unit", null, "stdout", "other"]])
    );
    // This name would share the file name too, but no job has it.
    refused(&p, &id, &["--job", "test ? unit"], "missing_logs");

    // A named workflow's run is found only under its workflow.
    refused(&p, &suite, &[], "missing_logs");
    assert_eq!(
        rows(&p, &suite, &["--workflow", "suite", "--stream", "stdout"]),
        json!([["simple", null, "stdout", "abc\u{fffd}end"]])
    );
    refused(&p, "../outside", &[], "usage");
}

#[test]
fn text_logs_escape_terminal_control_sequences() {
    let p = Project::new(CI);
    let (id, _) = run(&p, &[]);
    let output = logs(&p, &id, &["--stream", "stderr"]);
    success(&output);
    assert_eq!(
        stdout(&output),
        "[test / unit partition 1 stderr]\n\\x1b[31merr\\r!\n\
         [test / unit partition 2 stderr]\n\\x1b[31merr\\r!\n\
         [test___unit stderr]\n"
    );
}

#[test]
fn logs_refuse_files_that_are_not_the_runs_own() {
    let p = Project::new(CI);
    let (id, dir) = run(&p, &[]);
    let log = dir.join("001-test___unit.p01.stdout.log");
    let outside = p.dir.join("outside");
    std::fs::write(&outside, "private").unwrap();

    std::fs::remove_file(&log).unwrap();
    symlink(&outside, &log).unwrap();
    refused(&p, &id, &[], "missing_logs");
    std::fs::remove_file(&log).unwrap();
    std::fs::hard_link(&outside, &log).unwrap();
    refused(&p, &id, &[], "missing_logs");
    std::fs::remove_file(&log).unwrap();
    let fifo = std::ffi::CString::new(log.to_str().unwrap()).unwrap();
    // SAFETY: fifo is a NUL-terminated path that outlives the call.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    refused(&p, &id, &[], "missing_logs");
    std::fs::remove_file(&log).unwrap();
    std::fs::write(&log, "restored").unwrap();
    assert_eq!(rows(&p, &id, &[])[0][3], "restored");

    // A symlinked log directory is refused too.
    let real = p.dir.join("real");
    std::fs::rename(p.dir.join("logs"), &real).unwrap();
    symlink(&real, p.dir.join("logs")).unwrap();
    let output = logs(&p, &id, &["--json"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(!stdout(&output).contains("restored"), "{output:?}");
    std::fs::remove_file(p.dir.join("logs")).unwrap();
    std::fs::rename(&real, p.dir.join("logs")).unwrap();

    // A live run holds its lock.
    let index = dir.join(".goodflows.lock");
    let lock = File::open(&index).unwrap();
    // SAFETY: lock is an open file for both calls.
    assert_eq!(unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) }, 0);
    refused(&p, &id, &[], "missing_logs");
    assert_eq!(unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_UN) }, 0);

    // The lock file indexes the job names; one that does not match is refused.
    let names = p.read(index.strip_prefix(&p.dir).unwrap().to_str().unwrap());
    assert_eq!(names, r#"["test / unit","test___unit"]"#);
    for altered in [r#"["../outside","test___unit"]"#, r#"["test / unit"]"#, "{"] {
        std::fs::write(&index, altered).unwrap();
        refused(&p, &id, &[], "missing_logs");
    }
    std::fs::write(&index, names).unwrap();
    assert_eq!(rows(&p, &id, &[])[0][3], "restored");
}

#[test]
fn logs_tail_a_huge_file_and_refuse_to_print_it_whole() {
    let p = Project::new(CI);
    let (id, dir) = run(&p, &[]);
    // A sparse 4 GiB line, then one longer than a read block, then the end.
    let line = "x".repeat(17_000);
    let mut log = File::create(dir.join("001-test___unit.p01.stdout.log")).unwrap();
    log.seek(SeekFrom::Start(1 << 32)).unwrap();
    write!(log, "\n{line}\nend").unwrap();
    let args = |tail: &'static str| ["--job", "test / unit", "--stream", "stdout", tail];
    assert_eq!(
        rows(&p, &id, &args("--tail=2"))[0][3],
        format!("{line}\nend")
    );
    refused(&p, &id, &args("--tail=3"), "logs_too_large");
    refused(&p, &id, &args("--tail=3")[..4], "logs_too_large");
}

#[test]
fn logs_without_a_name_index_trust_only_recorded_job_names() {
    // Older runs kept an ambiguous name in a `.job` file, or nowhere.
    let p = Project::new(CI);
    let (id, dir) = run(&p, &[]);
    std::fs::write(dir.join(".goodflows.lock"), "").unwrap();
    let meta = dir.join("001-test___unit.p01.job");
    std::fs::write(&meta, "test / unit").unwrap();
    assert_eq!(
        rows(&p, &id, &["--job", "test / unit", "--stream", "stdout"]),
        json!([["test / unit", 1, "stdout", "first\npart 1\n"]])
    );
    std::fs::remove_file(&meta).unwrap();
    assert_eq!(rows(&p, &id, &[]).as_array().unwrap().len(), 6);
    refused(&p, &id, &["--job", "test___unit"], "missing_logs");
}

#[test]
fn logs_of_a_pruned_run_say_so() {
    let p = Project::new(CI);
    let (id, dir) = run(&p, &[]);
    run(&p, &["--log-runs", "1"]);
    assert!(!dir.exists());
    let error = refused(&p, &id, &[], "missing_logs");
    assert_eq!(
        error["message"],
        format!("logs missing or pruned for run {id}")
    );
}
