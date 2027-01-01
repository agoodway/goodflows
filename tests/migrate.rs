#![cfg(unix)]

mod common;
use common::*;
use serde_json::{json, Value};
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::process::{Command, Output};

const NAMES: [&str; 3] = [
    "goodflows.toml",
    "goodflows.repo.toml",
    "goodflows.local.toml",
];

/// A project holding only the hidden base config, which names a private value.
fn hidden() -> (Project, String) {
    let p = Project::new("");
    std::fs::remove_file(p.dir.join("goodflows.toml")).unwrap();
    let base = format!(
        "# private-value {}\r\n[[jobs]]\r\nname=\"check\"\r\ncommand=\"touch ran\"\r\n",
        "x".repeat(128)
    );
    write(&p, ".goodflows.toml", &base);
    (p, base)
}

fn write(p: &Project, name: &str, text: &str) {
    std::fs::write(p.dir.join(name), text).unwrap();
}

fn names(p: &Project) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(&p.dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn migrate(p: &Project, args: &[&str]) -> Output {
    // The local layer must be checked even where CI would skip it.
    let output = p
        .command()
        .env("CI", "true")
        .arg("migrate")
        .args(args)
        .output()
        .unwrap();
    checked(output)
}

fn checked(output: Output) -> Output {
    let text = stdout(&output) + &stderr(&output);
    assert!(!text.contains("private-value"), "{text}");
    output
}

fn refused(p: &Project, args: &[&str]) -> Value {
    let args = [args, &["--json"]].concat();
    let output = migrate(p, &args);
    assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

fn migrated(p: &Project, args: &[&str]) -> Value {
    let output = migrate(p, &[args, &["--json"]].concat());
    success(&output);
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn migrate_never_replaces_a_visible_config_or_follows_a_special_source() {
    let (p, base) = hidden();
    for name in NAMES {
        let visible = p.dir.join(name);
        std::fs::write(&visible, "untouched").unwrap();
        assert_eq!(refused(&p, &[])["code"], "config_exists", "{name}");
        assert_eq!(p.read(name), "untouched");
        std::fs::remove_file(&visible).unwrap();
        symlink("missing", &visible).unwrap();
        for args in [&["--dry-run"][..], &[]] {
            assert_eq!(refused(&p, args)["code"], "config_exists", "{name}");
        }
        assert!(visible.is_symlink() && !p.dir.join("missing").exists());
        std::fs::remove_file(&visible).unwrap();
    }

    let repo = p.dir.join(".goodflows.repo.toml");
    symlink(".goodflows.toml", &repo).unwrap();
    refused(&p, &[]);
    std::fs::remove_file(&repo).unwrap();
    let fifo = std::ffi::CString::new(repo.to_str().unwrap()).unwrap();
    // SAFETY: fifo is a valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    refused(&p, &[]);
    std::fs::remove_file(&repo).unwrap();
    std::fs::create_dir(&repo).unwrap();
    refused(&p, &[]);
    std::fs::remove_dir(&repo).unwrap();
    assert_eq!(names(&p), [".goodflows.toml"]);
    assert_eq!(p.read(".goodflows.toml"), base);

    std::fs::remove_file(p.dir.join(".goodflows.toml")).unwrap();
    assert_eq!(refused(&p, &[])["code"], "missing_config");
}

#[test]
fn migrate_checks_every_layer_without_writing_or_quoting_it() {
    let (p, _) = hidden();
    let sources = [
        ".goodflows.local.toml",
        ".goodflows.repo.toml",
        ".goodflows.toml",
    ];
    // The local layer repairs the value, but CI would not apply it.
    write(&p, ".goodflows.repo.toml", "[settings]\nparallelism=-1\n");
    write(&p, ".goodflows.local.toml", "[settings]\nparallelism=2\n");
    refused(&p, &[]);
    write(
        &p,
        ".goodflows.repo.toml",
        "[[jobs]]\nname=\"check\"\ntimeout_secs=60\n",
    );
    for invalid in [
        "[private-value",
        "private-value=true",
        "[[jobs]]\nname=\"check\"\ndepends_on=[\"private-value\"]",
    ] {
        write(&p, ".goodflows.local.toml", invalid);
        for args in [&["--dry-run"][..], &[]] {
            refused(&p, args);
            assert_eq!(names(&p), sources, "{invalid}");
        }
    }
}

#[test]
fn migrate_copies_every_layer_exactly_or_none_of_them() {
    let (p, base) = hidden();
    let repo = "[[jobs]]\nname=\"check\"\ntimeout_secs=60\n";
    let local = "# private-value\n[settings]\nparallelism=1";
    write(&p, ".goodflows.repo.toml", repo);
    write(&p, ".goodflows.local.toml", local);
    for (name, mode) in [(".goodflows.toml", 0o400), (".goodflows.local.toml", 0o600)] {
        std::fs::set_permissions(p.dir.join(name), std::fs::Permissions::from_mode(mode)).unwrap();
    }
    let sources = names(&p);
    let files: Vec<_> = NAMES
        .iter()
        .map(|name| json!({"source": format!(".{name}"), "target": name}))
        .collect();
    let mut expected =
        json!({"type": "config_migration", "schema_version": 1, "dry_run": true, "files": files});
    assert_eq!(migrated(&p, &["--dry-run"]), expected);
    let text = migrate(&p, &["--dry-run"]);
    success(&text);
    for name in NAMES {
        assert!(stdout(&text).contains(&format!("Would copy .{name} -> {name}")));
    }
    assert_eq!(names(&p), sources);

    // The overrides fit this file size limit; the base fails partway through.
    let mut limited = Command::new(env!("CARGO_BIN_EXE_goodflows"));
    limited.arg("migrate").current_dir(&p.dir);
    // SAFETY: signal and setrlimit are async-signal-safe and touch only the child.
    unsafe {
        limited.pre_exec(|| {
            libc::signal(libc::SIGXFSZ, libc::SIG_IGN);
            let limit = libc::rlimit {
                rlim_cur: 128,
                rlim_max: 128,
            };
            match libc::setrlimit(libc::RLIMIT_FSIZE, &limit) {
                0 => Ok(()),
                _ => Err(std::io::Error::last_os_error()),
            }
        });
    }
    let output = checked(limited.output().unwrap());
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(names(&p), sources, "a failed copy left files behind");

    expected["dry_run"] = json!(false);
    assert_eq!(migrated(&p, &[]), expected);
    for (name, text, mode) in [
        (NAMES[0], base.as_str(), Some(0o400)),
        (NAMES[1], repo, None),
        (NAMES[2], local, Some(0o600)),
    ] {
        let source = p.dir.join(format!(".{name}")).metadata().unwrap();
        let target = p.dir.join(name).metadata().unwrap();
        assert_ne!(source.ino(), target.ino(), "{name}");
        assert_eq!(source.mode(), target.mode(), "{name}");
        assert!(
            mode.is_none_or(|mode| target.mode() & 0o777 == mode),
            "{name}"
        );
        assert_eq!(p.read(name), text);
        assert_eq!(p.read(&format!(".{name}")), text);
    }
    assert_eq!(names(&p).len(), 6);
    assert_eq!(refused(&p, &[])["code"], "config_exists");
}

#[test]
fn migrate_storage_copies_finished_logs_and_the_last_run_once() {
    const ID: &str = "e83c7d08-b27d-401b-b696-650b5347028a";
    let p = Project::new("[[jobs]]\nname='check'\ncommand='touch ran'\n");
    // The old layout named a workflow's directory by the BLAKE3 hash of "default".
    let old = p
        .dir
        .join("logs/blood-f78761cf8c3621e851097dff9a4b04633626e62e1f419444898fae02960d89ef");
    let old = old.join(ID);
    std::fs::create_dir_all(&old).unwrap();
    let marker = old.join(".blood-complete");
    std::fs::write(&marker, ID).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&marker)
        .unwrap()
        .set_modified(std::time::UNIX_EPOCH)
        .unwrap();
    // Longer than one copy chunk, and not UTF-8.
    let log = [&b"\xff"[..], &[0; 300_000], b"end"].concat();
    std::fs::write(old.join("001-check.stdout.log"), &log).unwrap();
    let planted = old.join("001-check.stderr.log");
    let private = p.dir.join("private");
    std::fs::write(&private, "x".repeat(4096)).unwrap();
    symlink(&private, &planted).unwrap();
    let saved = p.dir.join(".goodflows/blood-last/goodflows.toml.json");
    std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
    let event = json!({"type": "summary", "run_id": ID, "log_dir": old, "success": true,
        "results": [{"name": "check", "started": true, "status": "passed"}]});
    let record = json!({"exit_code": 0, "summaries": [
        {"workflow": "default", "interrupted": false, "event": event}]})
    .to_string();
    std::fs::write(&saved, &record).unwrap();

    let args = ["--storage", "--log-dir", "logs"];
    let target = p.dir.join(format!("logs/19700101T000000Z-{ID}"));
    let last = p.dir.join(".goodflows/last/goodflows.toml.json");
    refused(&p, &args);
    assert!(
        !target.exists() && !last.exists(),
        "a planted symlink was copied"
    );
    std::fs::remove_file(&planted).unwrap();
    std::fs::write(&planted, "").unwrap();

    let mut expected = migrated(&p, &[&args[..], &["--dry-run"]].concat());
    let targets: Vec<_> = expected["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file["target"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(targets, [target.to_str().unwrap(), last.to_str().unwrap()]);
    assert!(!target.exists() && !last.parent().unwrap().exists());

    expected["dry_run"] = json!(false);
    assert_eq!(migrated(&p, &args), expected);
    assert_eq!(
        std::fs::read(target.join("001-check.stdout.log")).unwrap(),
        log
    );
    let copied: Value = serde_json::from_slice(&std::fs::read(&last).unwrap()).unwrap();
    assert_eq!(copied["summaries"][0]["event"]["log_dir"], json!(target));
    assert_eq!(std::fs::read_to_string(&saved).unwrap(), record);
    assert_eq!(
        std::fs::read(old.join("001-check.stdout.log")).unwrap(),
        log
    );

    // A later migration leaves newer state alone.
    std::fs::write(&last, "newer").unwrap();
    assert_eq!(migrated(&p, &args)["files"], json!([]));
    assert_eq!(std::fs::read_to_string(&last).unwrap(), "newer");
    assert!(!p.dir.join("ran").exists());
}
