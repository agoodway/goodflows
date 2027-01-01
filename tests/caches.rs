mod common;
use common::*;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Output;

/// A private user cache directory and home for one test.
struct Env {
    _dir: tempfile::TempDir,
    cache_home: PathBuf,
    home: PathBuf,
}

impl Env {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let (cache_home, home) = (root.join("xdg"), root.join("home"));
        std::fs::create_dir_all(&home).unwrap();
        Self {
            _dir: dir,
            cache_home,
            home,
        }
    }

    fn fresh_home(&self, name: &str) -> PathBuf {
        let home = self.home.parent().unwrap().join(name);
        std::fs::create_dir_all(&home).unwrap();
        home
    }

    fn run_in(&self, p: &Project, home: &Path, args: &[&str], vars: &[(&str, &str)]) -> Output {
        let mut command = p.command();
        command
            .env("XDG_CACHE_HOME", &self.cache_home)
            .env("HOME", home)
            .env_remove("GOODFLOWS_CACHE_KEY")
            .env_remove("GITHUB_SHA")
            .env_remove("GOODFLOWS_CACHE_COMPRESSION")
            .args(args);
        for (key, value) in vars {
            command.env(key, value);
        }
        command.output().unwrap()
    }

    fn run(&self, p: &Project, args: &[&str]) -> Output {
        self.run_in(p, &self.home, args, &[])
    }

    /// Every stored archive, of either format, in every project store.
    fn entries(&self) -> Vec<PathBuf> {
        let mut entries = self.archives(".tgz");
        entries.extend(self.archives(".tar.zst"));
        entries
    }

    /// Every stored archive whose name ends with `suffix`.
    fn archives(&self, suffix: &str) -> Vec<PathBuf> {
        files_under(&self.cache_home)
            .into_iter()
            .filter(|f| f.to_str().is_some_and(|f| f.ends_with(suffix)))
            .collect()
    }
}

fn git(dir: &Path, args: &[&str]) {
    let output = std::process::Command::new("git")
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
}

/// A project in a Git checkout whose origin is `remote`, so two checkouts
/// with the same remote share one local store.
fn checkout(config: &str, remote: &str) -> Project {
    let p = Project::new(config);
    git(&p.dir, &["init", "-q"]);
    git(&p.dir, &["remote", "add", "origin", remote]);
    p
}

fn of_type(output: &Output, kind: &str) -> Vec<Value> {
    events(output)
        .into_iter()
        .filter(|e| e["type"] == kind)
        .collect()
}

fn restored(output: &Output) -> Value {
    let events = of_type(output, "cache_restored");
    assert_eq!(events.len(), 1, "{}", stdout(output));
    events[0].clone()
}

fn result_of(event: &Value) -> (&str, Value) {
    (event["result"].as_str().unwrap(), event["tier"].clone())
}

const DEPS: &str = r#"
[[jobs]]
name = "deps"
command = "test -d deps || { mkdir -p deps && cat mix.lock > deps/built; }"
[[jobs.caches]]
name = "deps"
paths = ["deps"]
key.files = ["mix.lock"]
"#;

#[test]
fn a_miss_saves_and_a_fresh_copy_restores_the_exact_key() {
    let env = Env::new();
    let a = checkout(DEPS, "git@EXAMPLE.com:Org/app.git");
    std::fs::write(a.dir.join("mix.lock"), "v1").unwrap();
    let output = env.run(&a, &["--json"]);
    success(&output);
    let event = restored(&output);
    assert_eq!(result_of(&event), ("miss", Value::Null));
    assert_eq!(event["job"], "deps");
    assert_eq!(event["cache"], "deps");
    let saved = of_type(&output, "cache_saved");
    assert_eq!(saved.len(), 1, "{}", stdout(&output));
    assert_eq!(saved[0]["tiers"], json!(["local"]));
    assert_eq!(env.entries().len(), 1);
    // The store is private.
    use std::os::unix::fs::PermissionsExt;
    let store = env.entries()[0].parent().unwrap().to_path_buf();
    let mode = std::fs::metadata(&store).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
    // The first half of sha256("remote:example.com/Org/app"). Another name
    // would abandon every existing store.
    assert_eq!(
        store,
        env.cache_home
            .join("goodflows/d744948d50583d71e3cae68528322676")
    );

    // Another checkout of the same repository, by a different remote spelling.
    let b = checkout(DEPS, "https://user@example.com/Org/app/");
    std::fs::write(b.dir.join("mix.lock"), "v1").unwrap();
    let output = env.run(&b, &["--json"]);
    success(&output);
    let event = restored(&output);
    assert_eq!(result_of(&event), ("exact", json!("local")));
    assert!(event["bytes"].as_u64().unwrap() > 0);
    assert_eq!(b.read("deps/built"), "v1");
    let skipped = of_type(&output, "cache_save_skipped");
    assert_eq!(skipped[0]["reason"], "hit");
    assert!(of_type(&output, "cache_saved").is_empty());

    // Text mode prints one line per restore and save.
    let c = checkout(DEPS, "https://example.com/Org/app.git");
    std::fs::write(c.dir.join("mix.lock"), "v1").unwrap();
    let output = env.run(&c, &[]);
    success(&output);
    let text = stdout(&output);
    assert!(
        text.contains("deps cache deps: restored (exact, local,"),
        "{text}"
    );
    assert!(text.contains("deps cache deps: not saved (hit)"), "{text}");

    // Another repository never reads these entries.
    let other = checkout(DEPS, "https://example.com/Org/other");
    std::fs::write(other.dir.join("mix.lock"), "v1").unwrap();
    let output = env.run(&other, &["--json"]);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("miss", Value::Null));
}

#[test]
fn two_worktrees_without_a_remote_share_entries() {
    let env = Env::new();
    let main = Project::new(DEPS);
    std::fs::write(main.dir.join("mix.lock"), "v1").unwrap();
    git(&main.dir, &["init", "-q"]);
    git(&main.dir, &["add", "goodflows.toml", "mix.lock"]);
    git(&main.dir, &["commit", "-qm", "init"]);
    success(&env.run(&main, &[]));
    let second = Project::new("");
    std::fs::remove_dir_all(&second.dir).unwrap();
    git(
        &main.dir,
        &[
            "worktree",
            "add",
            "-q",
            "--detach",
            second.dir.to_str().unwrap(),
        ],
    );
    let output = env.run(&second, &["--json"]);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("exact", json!("local")));
    assert_eq!(second.read("deps/built"), "v1");
}

#[test]
fn a_fallback_fills_a_missing_path_and_an_existing_tree_is_present() {
    let env = Env::new();
    let p = checkout(DEPS, "https://example.com/org/fallback");
    std::fs::write(p.dir.join("mix.lock"), "v1").unwrap();
    success(&env.run(&p, &[]));
    std::fs::remove_dir_all(p.dir.join("deps")).unwrap();
    std::fs::write(p.dir.join("mix.lock"), "v2").unwrap();
    let output = env.run(&p, &["--json"]);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("fallback", json!("local")));
    // The fallback's tree is kept, so the job did not rebuild it.
    assert_eq!(p.read("deps/built"), "v1");
    // The job passed after a fallback, so the new key is saved.
    assert_eq!(of_type(&output, "cache_saved").len(), 1);

    // An existing tree with only a fallback stored stays as it is.
    std::fs::write(p.dir.join("mix.lock"), "v3").unwrap();
    std::fs::write(p.dir.join("deps/mine"), "edited").unwrap();
    let output = env.run(&p, &["--json"]);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("present", json!("workdir")));
    assert_eq!(p.read("deps/mine"), "edited");
}

#[test]
fn a_rerun_extracts_nothing_and_a_changed_lockfile_saves_a_new_key() {
    let env = Env::new();
    let config = DEPS.replace("name = \"deps\"\npaths", "name = \"Build/deps\"\npaths");
    let p = checkout(&config, "https://example.com/org/rerun");
    std::fs::write(p.dir.join("mix.lock"), "v1").unwrap();
    success(&env.run(&p, &[]));
    // A name that is no plain file name is escaped.
    assert!(p
        .dir
        .join(".goodflows/cache-stamps/%42uild%2Fdeps")
        .is_file());
    std::fs::write(p.dir.join("deps/local-edit"), "kept").unwrap();
    let output = env.run(&p, &["--json"]);
    success(&output);
    let event = restored(&output);
    assert_eq!(result_of(&event), ("exact", json!("workdir")));
    assert_eq!(event["bytes"], 0);
    assert_eq!(p.read("deps/local-edit"), "kept");
    assert_eq!(of_type(&output, "cache_save_skipped")[0]["reason"], "hit");

    std::fs::write(p.dir.join("mix.lock"), "v2").unwrap();
    let output = env.run(&p, &["--json"]);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("present", json!("workdir")));
    assert_eq!(of_type(&output, "cache_saved").len(), 1);
    assert_eq!(env.entries().len(), 2);
    // The stamp now matches, so the next run is an exact workdir hit.
    let output = env.run(&p, &["--json"]);
    assert_eq!(result_of(&restored(&output)), ("exact", json!("workdir")));
}

#[test]
fn only_files_that_key_globs_match_change_the_key() {
    let env = Env::new();
    let config = format!("{DEPS}fallback = false\n").replace(
        "[\"mix.lock\"]",
        "['**/m*x.l*ck', './apps//[a-c]*/**/lib[!0-3]?.lock', 'apps.lock']",
    );
    let p = checkout(&config, "https://example.com/org/globs");
    let files = [
        ("mix.lock", "miss"),
        ("apps/z/mix.lock", "miss"),
        ("apps/beta/deep/lib7x.lock", "miss"),
        ("apps/a/lib4é.lock", "miss"),
        ("apps.lock", "miss"),
        // A negated class, a class and the run history.
        ("apps/a/lib1x.lock", "exact"),
        ("apps/z/lib7x.lock", "exact"),
        ("goodflows/history/mix.lock", "exact"),
    ];
    for (file, _) in files {
        let path = p.dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "v1").unwrap();
    }
    success(&env.run(&p, &[]));
    for (file, expected) in files {
        std::fs::write(p.dir.join(file), "v2").unwrap();
        std::fs::remove_dir_all(p.dir.join("deps")).unwrap();
        let output = env.run(&p, &["--json"]);
        success(&output);
        assert_eq!(restored(&output)["result"], expected, "{file}");
    }
}

#[test]
fn a_changed_key_value_changes_the_key() {
    let env = Env::new();
    let config = r#"
[[jobs]]
name = "deps"
command = "mkdir -p deps"
[[jobs.caches]]
name = "deps"
paths = ["deps"]
key.values = ["env.MODE"]
fallback = false
"#;
    let p = checkout(config, "https://example.com/org/values");
    for (mode, expected) in [("one", "miss"), ("two", "miss"), ("one", "exact")] {
        let _ = std::fs::remove_dir_all(p.dir.join("deps"));
        let output = env.run_in(&p, &env.home, &["--json"], &[("MODE", mode)]);
        success(&output);
        assert_eq!(restored(&output)["result"], expected, "{mode}");
    }
}

#[test]
fn an_existing_key_is_not_archived_again() {
    let env = Env::new();
    let a = checkout(DEPS, "https://example.com/org/exists");
    std::fs::write(a.dir.join("mix.lock"), "v1").unwrap();
    success(&env.run(&a, &[]));
    // A present tree with no stamp whose key is already stored.
    let b = checkout(DEPS, "https://example.com/org/exists");
    std::fs::write(b.dir.join("mix.lock"), "v1").unwrap();
    std::fs::create_dir(b.dir.join("deps")).unwrap();
    let output = env.run(&b, &["--json"]);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("present", json!("workdir")));
    assert_eq!(
        of_type(&output, "cache_save_skipped")[0]["reason"],
        "exists"
    );
}

fn failing(save: &str, command: &str, extra: &str) -> String {
    format!(
        "[[jobs]]\nname = \"deps\"\ncommand = \"{command}\"\n{extra}[[jobs.caches]]\nname = \"deps\"\npaths = [\"deps\"]\nsave = \"{save}\"\n"
    )
}

#[test]
fn save_always_keeps_a_failed_jobs_cache_but_never_a_timed_out_one() {
    let env = Env::new();
    let p = checkout(
        &failing("always", "mkdir -p deps && exit 1", ""),
        "https://example.com/org/always",
    );
    let output = env.run(&p, &["--json"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(of_type(&output, "cache_saved").len(), 1);

    let env = Env::new();
    let p = checkout(
        &failing("passed", "mkdir -p deps && exit 1", ""),
        "https://example.com/org/passed",
    );
    let output = env.run(&p, &["--json"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        of_type(&output, "cache_save_skipped")[0]["reason"],
        "not_passed"
    );
    assert!(env.entries().is_empty());

    let p = checkout(
        &failing("always", "mkdir -p deps && sleep 5", "timeout_secs = 1\n"),
        "https://example.com/org/timeout",
    );
    let output = env.run(&p, &["--json"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        of_type(&output, "cache_save_skipped")[0]["reason"],
        "not_passed"
    );
    assert!(env.entries().is_empty());
    assert!(!p.dir.join(".goodflows/cache-stamps/deps").exists());
}

#[test]
fn a_cancelled_job_saves_nothing() {
    let env = Env::new();
    let p = checkout(
        &failing("always", "mkdir -p deps && touch started && sleep 30", ""),
        "https://example.com/org/cancel",
    );
    let mut command = p.command();
    command
        .env("XDG_CACHE_HOME", &env.cache_home)
        .env("HOME", &env.home)
        .arg("--json")
        .stdout(std::process::Stdio::piped());
    let child = command.spawn().unwrap();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while !p.dir.join("started").exists() {
        assert!(
            std::time::Instant::now() < deadline,
            "the job never started"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert_eq!(unsafe { libc::kill(child.id() as i32, libc::SIGINT) }, 0);
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(130));
    assert_eq!(
        of_type(&output, "cache_save_skipped")[0]["reason"],
        "not_passed"
    );
    assert!(env.entries().is_empty());
}

#[test]
fn a_read_only_profile_restores_but_never_saves() {
    let env = Env::new();
    let config = format!("{DEPS}[environments.pr.cache]\nwrite = false\n");
    let p = checkout(&config, "https://example.com/org/readonly");
    std::fs::write(p.dir.join("mix.lock"), "v1").unwrap();
    let output = env.run(&p, &["--json", "--env", "pr"]);
    success(&output);
    assert_eq!(
        of_type(&output, "cache_save_skipped")[0]["reason"],
        "read_only"
    );
    assert!(env.entries().is_empty());
    // The stamp still records the key the tree was built for.
    let output = env.run(&p, &["--json", "--env", "pr"]);
    assert_eq!(result_of(&restored(&output)), ("exact", json!("workdir")));
}

#[test]
fn partitions_saving_one_key_leave_one_entry() {
    let env = Env::new();
    let p = checkout(
        r#"
[[jobs]]
name = "deps"
command = "mkdir -p deps && if [ \"$GOODFLOWS_PARTITION\" = 2 ]; then sleep 1; echo x > deps/late; fi; echo x > deps/f-$GOODFLOWS_PARTITION"
partitions = 2
[[jobs.caches]]
name = "deps"
paths = ["deps"]
"#,
        "https://example.com/org/partitions",
    );
    let output = env.run(&p, &["--json"]);
    success(&output);
    assert_eq!(env.entries().len(), 1);
    // Instance 1 ends a second before instance 2 finishes writing `deps`;
    // its save waits, so the one entry holds the finished tree.
    assert_eq!(
        archived(&env.entries()[0]),
        [
            "workdir/deps",
            "workdir/deps/f-1",
            "workdir/deps/f-2",
            "workdir/deps/late"
        ]
    );
    assert!(
        of_type(&output, "cache_warning").is_empty(),
        "{}",
        stdout(&output)
    );
    // Each instance either wrote the entry or found it already stored. An
    // instance that restores after the other passed finds the tree and its
    // key stamp in the shared workdir: an exact hit, so it skips as "hit".
    let saved = of_type(&output, "cache_saved");
    let skipped = of_type(&output, "cache_save_skipped");
    assert_eq!(saved.len() + skipped.len(), 2, "{}", stdout(&output));
    assert!(!saved.is_empty());
    assert!(
        skipped
            .iter()
            .all(|e| e["reason"] == "exists" || e["reason"] == "hit"),
        "{}",
        stdout(&output)
    );
    let mut partitions: Vec<_> = saved
        .iter()
        .chain(&skipped)
        .map(|e| e["partition"]["index"].as_u64().unwrap())
        .collect();
    partitions.sort();
    assert_eq!(partitions, [1, 2]);
}

/// The paths an entry holds, sorted, without the header.
fn archived(entry: &Path) -> Vec<String> {
    let file = std::fs::File::open(entry).unwrap();
    let decoded: Box<dyn std::io::Read> = if entry.to_string_lossy().ends_with(".tar.zst") {
        Box::new(zstd::stream::read::Decoder::new(file).unwrap())
    } else {
        Box::new(flate2::read::GzDecoder::new(file))
    };
    let mut names: Vec<_> = tar::Archive::new(decoded)
        .entries()
        .unwrap()
        .map(|e| e.unwrap().path().unwrap().to_string_lossy().into_owned())
        .filter(|name| name.starts_with("workdir/"))
        .collect();
    names.sort();
    names
}

#[test]
fn a_save_never_archives_while_a_dependent_writes_the_same_paths() {
    let env = Env::new();
    let p = checkout(
        r#"
[[jobs]]
name = "deps"
command = "mkdir -p _build && echo x > _build/deps"
[[jobs.caches]]
name = "build"
paths = ["_build"]
[[jobs]]
name = "test"
depends_on = ["deps"]
command = "sleep 1; echo x > _build/test"
"#,
        "https://example.com/org/dependent",
    );
    let output = env.run(&p, &["--json"]);
    success(&output);
    assert!(
        of_type(&output, "cache_warning").is_empty(),
        "{}",
        stdout(&output)
    );
    assert_eq!(of_type(&output, "cache_saved").len(), 1);
    // The dependent started right away and the save waited for it.
    assert_eq!(
        archived(&env.entries()[0]),
        [
            "workdir/_build",
            "workdir/_build/deps",
            "workdir/_build/test"
        ]
    );
}

#[test]
fn a_step_is_skipped_on_an_exact_hit() {
    let env = Env::new();
    let config = r#"
[[jobs]]
name = "build"
steps = [
  { id = "fetch", command = "mkdir -p deps && touch deps/f && touch fetched", condition = { expression = "!caches.deps.hit" } },
  { id = "test", command = "test -f deps/f" },
]
outputs = { hit = "caches.deps.hit" }
[[jobs.caches]]
name = "deps"
paths = ["deps"]
"#;
    let a = checkout(config, "https://example.com/org/steps");
    let output = env.run(&a, &["--json"]);
    success(&output);
    assert!(a.dir.join("fetched").exists());
    let b = checkout(config, "https://example.com/org/steps");
    let output = env.run(&b, &["--json"]);
    success(&output);
    assert!(!b.dir.join("fetched").exists());
    let finished = of_type(&output, "job_finished");
    assert_eq!(finished[0]["result"]["outputs"]["hit"], true);
    let steps = of_type(&output, "step_finished");
    assert_eq!(steps[0]["result"]["status"], "skipped");
    assert_eq!(steps[1]["result"]["status"], "passed");
}

#[test]
fn a_home_path_is_restored_into_a_fresh_home_and_kept_when_present() {
    let env = Env::new();
    let config = r#"
[[jobs]]
name = "tools"
command = "test -d $HOME/.toolcache || { mkdir -p $HOME/.toolcache/pkg && echo built > $HOME/.toolcache/pkg/f; }"
[[jobs.caches]]
name = "tools"
paths = ["~/.toolcache"]
"#;
    let a = checkout(config, "https://example.com/org/home");
    success(&env.run(&a, &[]));
    let b = checkout(config, "https://example.com/org/home");
    let home = env.fresh_home("home2");
    let output = env.run_in(&b, &home, &["--json"], &[]);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("exact", json!("local")));
    assert_eq!(
        std::fs::read_to_string(home.join(".toolcache/pkg/f")).unwrap(),
        "built\n"
    );
    std::fs::write(home.join(".toolcache/pkg/f"), "mine").unwrap();
    let c = checkout(config, "https://example.com/org/home");
    let output = env.run_in(&c, &home, &["--json"], &[]);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("present", json!("workdir")));
    assert_eq!(
        std::fs::read_to_string(home.join(".toolcache/pkg/f")).unwrap(),
        "mine"
    );
    // No staging directory is left in the home directory.
    let names: Vec<_> = std::fs::read_dir(&home)
        .unwrap()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    assert_eq!(names, [std::ffi::OsString::from(".toolcache")]);
}

/// Staging directories left anywhere under `dir`.
fn stages(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap().flatten() {
        if entry.file_name().to_string_lossy().starts_with(".stage-") {
            found.push(entry.path());
        } else if entry.file_type().unwrap().is_dir() {
            found.extend(stages(&entry.path()));
        }
    }
    found
}

/// Write `text` to `path`, creating its directory.
fn put(path: PathBuf, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

#[test]
fn a_restore_replaces_what_its_globs_match_and_keeps_other_files() {
    let env = Env::new();
    let config = "[[jobs]]\nname = 'build'\ncommand = 'true'\n[[jobs.caches]]\nname = 'build'\n\
         paths = ['out/**/pkg?', 'apps/[ab]*/**/lib', 'apps/a/lib', 'build/*.bin', '~/.tool/pkg']\n";
    let a = checkout(config, "https://example.com/org/trees");
    let built = [
        "out/x/y/pkg1",
        "apps/a/lib/x",
        "apps/beta/sub/lib/y",
        "build/a.bin",
    ];
    for file in built {
        put(a.dir.join(file), file);
    }
    put(env.home.join(".tool/pkg/tool"), "tool");
    success(&env.run(&a, &[]));

    let b = checkout(config, "https://example.com/org/trees");
    let home = env.fresh_home("home2");
    put(b.dir.join("build/obsolete.bin"), "stale");
    put(b.dir.join("build/keep.txt"), "mine");
    let output = env.run_in(&b, &home, &["--json"], &[]);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("exact", json!("local")));
    for file in built {
        assert_eq!(b.read(file), file);
    }
    assert_eq!(
        std::fs::read_to_string(home.join(".tool/pkg/tool")).unwrap(),
        "tool"
    );
    assert!(!b.dir.join("build/obsolete.bin").exists());
    assert_eq!(b.read("build/keep.txt"), "mine");
    assert!(stages(&b.dir).is_empty() && stages(&home).is_empty());
}

/// A checkout whose gzip entry holds `out/a/pkg1` and `~/.tool/pkg/tool`.
/// The workdir file is gone again and the home file was edited to `mine`.
fn saved_tool(env: &Env, remote: &str) -> Project {
    let p = checkout(
        "[[jobs]]\nname = 'tool'\ncommand = 'true'\n[[jobs.caches]]\nname = 'out'\n\
         paths = ['out/**/pkg?', '~/.tool/pkg']\n",
        remote,
    );
    put(p.dir.join("out/a/pkg1"), "cached");
    put(env.home.join(".tool/pkg/tool"), "tool");
    success(&env.run_in(&p, &env.home, &[], GZIP));
    std::fs::remove_dir_all(p.dir.join("out")).unwrap();
    put(env.home.join(".tool/pkg/tool"), "mine");
    p
}

/// A restore of [`saved_tool`]'s entry that is refused with `message` and
/// changes nothing.
fn assert_refused(env: &Env, p: &Project, message: &str) {
    let output = env.run_in(p, &env.home, &["--json"], GZIP);
    success(&output);
    // Where the archives of [`plant`] aim.
    assert!(!env.home.join(".other").exists());
    assert!(!p.dir.join("escaped").exists());
    assert_eq!(
        result_of(&restored(&output)),
        ("miss", Value::Null),
        "{message}"
    );
    let warnings = of_type(&output, "cache_warning");
    assert_eq!(warnings.len(), 1, "{}", stdout(&output));
    assert!(
        warnings[0]["message"].as_str().unwrap().contains(message),
        "{}",
        warnings[0]
    );
    let tool = std::fs::read_to_string(env.home.join(".tool/pkg/tool")).unwrap();
    assert_eq!(tool, "mine");
    assert!(stages(&p.dir).is_empty() && stages(&env.home).is_empty());
}

#[test]
fn a_symlinked_destination_is_refused_and_no_path_is_replaced() {
    let env = Env::new();
    let p = saved_tool(&env, "https://example.com/org/symlink");
    let outside = env.fresh_home("outside");
    std::os::unix::fs::symlink(&outside, p.dir.join("out")).unwrap();
    assert_refused(&env, &p, "symlink");
    assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 0);

    // The entry is intact. One missing path restores every path.
    std::fs::remove_file(p.dir.join("out")).unwrap();
    let output = env.run_in(&p, &env.home, &["--json"], GZIP);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("exact", json!("local")));
    assert_eq!(p.read("out/a/pkg1"), "cached");
    let tool = std::fs::read_to_string(env.home.join(".tool/pkg/tool")).unwrap();
    assert_eq!(tool, "tool");
}

/// Add an empty file named `name` to a gzip entry and record the new size
/// and checksum, as someone who can write to the store could.
fn plant(entry: &Path, name: &str) {
    use sha2::{Digest, Sha256};
    use std::io::Read;
    let file = std::fs::File::open(entry).unwrap();
    let mut source = tar::Archive::new(flate2::read::GzDecoder::new(file));
    let encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut target = tar::Builder::new(encoder);
    for item in source.entries().unwrap() {
        let mut item = item.unwrap();
        let mut data = Vec::new();
        item.read_to_end(&mut data).unwrap();
        target.append(item.header(), &data[..]).unwrap();
    }
    let mut header = tar::Header::new_gnu();
    // `set_path` refuses `..`.
    header.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
    header.set_entry_type(tar::EntryType::Regular);
    header.set_size(0);
    header.set_mode(0o644);
    header.set_cksum();
    target.append(&header, &[][..]).unwrap();
    let bytes = target.into_inner().unwrap().finish().unwrap();

    let sidecar = entry.with_extension("meta");
    let mut meta: Value =
        serde_json::from_str(&std::fs::read_to_string(&sidecar).unwrap()).unwrap();
    meta["size"] = json!(bytes.len());
    let sum: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    meta["sha256"] = json!(sum);
    std::fs::write(entry, bytes).unwrap();
    std::fs::write(sidecar, meta.to_string()).unwrap();
}

#[test]
fn an_archive_with_an_undeclared_path_is_refused_and_writes_nothing() {
    for (name, message) in [
        ("home/.other", "undeclared"),
        // From the staging directory this climbs to the workdir.
        ("workdir/../../../escaped", "unsafe cache path"),
    ] {
        let env = Env::new();
        let p = saved_tool(&env, "https://example.com/org/planted");
        plant(&env.entries()[0], name);
        assert_refused(&env, &p, message);
        assert!(!p.dir.join("out").exists());
    }
}

#[test]
fn a_rolling_cache_restores_the_previous_entry_and_saves_a_new_one() {
    let env = Env::new();
    let config = r#"
[[jobs]]
name = "build"
command = "mkdir -p ccache && echo $GITHUB_SHA >> ccache/log"
[[jobs.caches]]
name = "ccache"
paths = ["ccache"]
key.unique = ["env.GITHUB_SHA"]
"#;
    let a = checkout(config, "https://example.com/org/rolling");
    let output = env.run_in(&a, &env.home, &["--json"], &[("GITHUB_SHA", "one")]);
    success(&output);
    assert_eq!(of_type(&output, "cache_saved").len(), 1);
    let b = checkout(config, "https://example.com/org/rolling");
    let output = env.run_in(&b, &env.home, &["--json"], &[("GITHUB_SHA", "two")]);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("fallback", json!("local")));
    assert_eq!(of_type(&output, "cache_saved").len(), 1);
    assert_eq!(b.read("ccache/log"), "one\ntwo\n");
    assert_eq!(env.entries().len(), 2);
}

#[test]
fn a_corrupt_entry_leaves_the_job_passing_with_a_warning() {
    let fresh = || {
        let p = checkout(DEPS, "https://example.com/org/corrupt");
        std::fs::write(p.dir.join("mix.lock"), "v1").unwrap();
        p
    };
    for same_length in [false, true] {
        let env = Env::new();
        success(&env.run(&fresh(), &[]));
        let entry = env.entries().pop().unwrap();
        let mut bytes = std::fs::read(&entry).unwrap();
        if same_length {
            *bytes.last_mut().unwrap() ^= 1;
        } else {
            bytes = b"not a gzip archive".to_vec();
        }
        std::fs::write(&entry, bytes).unwrap();
        let b = fresh();
        let output = env.run(&b, &["--json"]);
        success(&output);
        assert_eq!(result_of(&restored(&output)), ("miss", Value::Null));
        let warnings = of_type(&output, "cache_warning");
        assert_eq!(warnings.len(), 1, "{}", stdout(&output));
        assert!(warnings[0]["message"].as_str().unwrap().contains("sha256"));
        // The job rebuilt deps and saved a good entry in place of the bad one.
        assert_eq!(b.read("deps/built"), "v1");
        assert_eq!(of_type(&output, "cache_saved").len(), 1);
        let c = fresh();
        let output = env.run(&c, &["--json"]);
        success(&output);
        assert_eq!(result_of(&restored(&output)), ("exact", json!("local")));
        assert_eq!(c.read("deps/built"), "v1");
    }
}

#[test]
fn pruning_removes_the_least_recently_used_entry_that_no_run_is_reading() {
    use std::os::fd::AsRawFd;
    let env = Env::new();
    // Incompressible, so two entries fit in 70000 bytes and three do not.
    let p = checkout(
        r#"
[cache]
local_bytes = 1
[workflows.build.cache]
local_bytes = 70000
[environments.tiny.cache]
local_bytes = 2
[[workflows.build.jobs]]
name = "deps"
command = "test -d deps || { mkdir deps && head -c 32768 /dev/urandom > deps/data; }"
[[workflows.build.jobs.caches]]
name = "deps"
paths = ["deps"]
key.files = ["mix.lock"]
fallback = false
"#,
        "https://example.com/org/prune",
    );
    // Run with one lockfile and no tree, and return the key's archive.
    let run = |lock: &str, result: &str, args: &[&str]| {
        let _ = std::fs::remove_dir_all(p.dir.join("deps"));
        std::fs::write(p.dir.join("mix.lock"), lock).unwrap();
        let output = env.run(&p, &[&["run", "build", "--json"], args].concat());
        success(&output);
        assert_eq!(restored(&output)["result"], result, "{lock}");
        let key = p.read(".goodflows/cache-stamps/deps");
        let name = format!("{}.tar.zst", key.trim());
        env.entries()
            .into_iter()
            .find(|e| e.ends_with(&name))
            .expect("the entry this run used is kept")
    };
    let holds = |expected: &[&PathBuf]| {
        let mut expected: Vec<_> = expected.iter().map(|e| e.to_path_buf()).collect();
        expected.sort();
        assert_eq!(env.entries(), expected);
    };
    let a = run("a", "miss", &[]);
    let b = run("b", "miss", &[]);
    holds(&[&a, &b]);
    run("a", "exact", &[]);
    let c = run("c", "miss", &[]);
    holds(&[&a, &c]);

    // Another run is extracting `a`.
    let reader = std::fs::File::open(&a).unwrap();
    // SAFETY: flock takes a descriptor this test owns.
    assert_eq!(unsafe { libc::flock(reader.as_raw_fd(), libc::LOCK_SH) }, 0);
    let d = run("d", "miss", &["--env", "tiny"]);
    holds(&[&a, &d]);
    drop(reader);
    // The entry just saved stays, although it alone is over the cap.
    let e = run("e", "miss", &["--env", "tiny"]);
    holds(&[&e]);
}

#[test]
fn a_failed_save_never_changes_the_result() {
    let env = Env::new();
    let p = checkout(
        r#"
[[jobs]]
name = "deps"
command = "mkdir -p deps && mkfifo deps/pipe"
[[jobs.caches]]
name = "deps"
paths = ["deps"]
"#,
        "https://example.com/org/special",
    );
    let output = env.run(&p, &["--json"]);
    success(&output);
    assert!(of_type(&output, "cache_warning")[0]["message"]
        .as_str()
        .unwrap()
        .contains("special file"));
    assert_eq!(of_type(&output, "cache_save_skipped")[0]["reason"], "error");
}

#[test]
fn a_bad_key_value_misses_with_a_warning() {
    let env = Env::new();
    let p = checkout(
        r#"
[[jobs]]
name = "deps"
command = "true"
[[jobs.caches]]
name = "deps"
paths = ["deps"]
key.values = ["env.OTP_VERSION < 26"]
"#,
        "https://example.com/org/badvalue",
    );
    let output = env.run_in(&p, &env.home, &["--json"], &[("OTP_VERSION", "26.1")]);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("miss", Value::Null));
    assert_eq!(of_type(&output, "cache_warning").len(), 1);
    assert_eq!(of_type(&output, "cache_save_skipped")[0]["reason"], "error");
}

#[test]
fn a_skipped_job_neither_restores_nor_saves() {
    let env = Env::new();
    let p = checkout(
        r#"
[[jobs]]
name = "deps"
command = "mkdir deps"
condition = { expression = "false" }
[[jobs.caches]]
name = "deps"
paths = ["deps"]
[[jobs]]
name = "fails"
command = "exit 1"
[[jobs]]
name = "after"
command = "mkdir deps"
depends_on = ["fails"]
[[jobs.caches]]
name = "after"
paths = ["deps"]
"#,
        "https://example.com/org/skipped",
    );
    let output = env.run(&p, &["--json", "--no-fail-fast"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stdout(&output).lines().all(|l| !l.contains("\"cache_")));
    assert!(!env.cache_home.exists() || env.entries().is_empty());
}

#[test]
fn summary_output_and_history_include_cache_results() {
    let env = Env::new();
    let p = checkout(DEPS, "https://example.com/org/summary");
    std::fs::write(p.dir.join("mix.lock"), "v1").unwrap();
    let output = env.run(&p, &["--json=summary", "--history"]);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("miss", Value::Null));
    assert_eq!(of_type(&output, "cache_saved").len(), 1);
    let summary = of_type(&output, "summary").pop().unwrap();
    let caches = &summary["results"][0]["caches"];
    assert_eq!(
        caches,
        &json!([{"name": "deps", "result": "miss", "tier": null, "saved": ["local"]}])
    );
    let history: Value = serde_json::from_str(
        &std::fs::read_to_string(summary["history_file"].as_str().unwrap()).unwrap(),
    )
    .unwrap();
    assert_eq!(&history["results"][0]["caches"], caches);
}

#[test]
fn outside_git_the_store_is_keyed_by_the_config_directory() {
    let env = Env::new();
    let p = Project::new(DEPS);
    std::fs::write(p.dir.join("mix.lock"), "v1").unwrap();
    success(&env.run(&p, &[]));
    std::fs::remove_dir_all(p.dir.join("deps")).unwrap();
    let output = env.run(&p, &["--json"]);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("exact", json!("local")));
}

#[test]
fn local_false_without_a_remote_writes_nothing_under_the_cache_directory() {
    let env = Env::new();
    let config = format!("{DEPS}[cache]\nlocal = false\n");
    let p = checkout(&config, "https://example.com/org/nolocal");
    std::fs::write(p.dir.join("mix.lock"), "v1").unwrap();
    let output = env.run(&p, &["--json"]);
    success(&output);
    assert!(!env.cache_home.exists());
    assert!(of_type(&output, "cache_saved").is_empty());
    assert_eq!(of_type(&output, "cache_save_skipped")[0]["reason"], "error");
    // One warning names the cause.
    let warnings = of_type(&output, "cache_warning");
    assert_eq!(warnings.len(), 1, "{}", stdout(&output));
    assert!(warnings[0]["message"]
        .as_str()
        .unwrap()
        .contains("local = false"));
}

#[test]
fn hashing_key_files_is_bounded_by_the_caches_timeout() {
    let env = Env::new();
    let p = checkout(
        r#"
[[jobs]]
name = "deps"
command = "touch ran"
[[jobs.caches]]
name = "deps"
paths = ["deps"]
key.files = ["big"]
timeout_secs = 1
"#,
        "https://example.com/org/hashing",
    );
    // Sparse: minutes of hashing, no disk.
    let big = std::fs::File::create(p.dir.join("big")).unwrap();
    big.set_len(200 << 30).unwrap();
    let started = std::time::Instant::now();
    let output = env.run(&p, &["--json"]);
    success(&output);
    assert!(
        started.elapsed() < std::time::Duration::from_secs(15),
        "{:?}",
        started.elapsed()
    );
    assert!(p.dir.join("ran").exists());
    let restored = of_type(&output, "cache_restored");
    assert_eq!(restored[0]["result"], "miss");
    let warning = &of_type(&output, "cache_warning")[0]["message"];
    assert!(
        warning.as_str().unwrap().contains("timeout_secs"),
        "{warning}"
    );
}

/// A command that runs until `file` appears, and fails when it has not
/// appeared within about 20 seconds. A job that runs until another job
/// starts proves that the other did not wait for it, however slow the
/// machine is.
fn wait_for(file: &str) -> String {
    format!(
        "i=0; while [ ! -f {file} ] && [ $i -lt 200 ]; do sleep 0.1; i=$((i+1)); done; test -f {file}"
    )
}

#[test]
fn a_save_waiting_for_a_quiet_run_frees_its_slot() {
    let env = Env::new();
    let p = checkout(
        &r#"
[[jobs]]
name = "deps"
command = "mkdir -p deps && echo x > deps/f"
[[jobs.caches]]
name = "deps"
paths = ["deps"]
[[jobs]]
name = "lint"
command = "{lint}"
[[jobs]]
name = "test"
depends_on = ["deps"]
command = "touch test-start; sleep 1"
"#
        .replace("{lint}", &wait_for("test-start")),
        "https://example.com/org/slots",
    );
    let output = env.run(&p, &["--json", "-p", "2"]);
    // deps's save waits for lint, but test gets deps's slot meanwhile. lint
    // runs until test starts, so a save that kept the slot fails lint.
    success(&output);
    assert!(
        of_type(&output, "cache_warning").is_empty(),
        "{}",
        stdout(&output)
    );
    assert_eq!(of_type(&output, "cache_saved").len(), 1);
}

#[test]
fn a_save_in_a_called_workflow_does_not_hold_back_the_calls_dependents() {
    let env = Env::new();
    let p = checkout(
        &r#"
[[workflows.ci.jobs]]
name = "lint"
command = "{lint}"
[[workflows.ci.jobs]]
name = "call"
workflow = "child"
[[workflows.ci.jobs]]
name = "after"
depends_on = ["call"]
command = "echo x > x/late && touch after-start"
[[workflows.child.jobs]]
name = "x"
command = "mkdir -p x && echo x > x/f"
[[workflows.child.jobs.caches]]
name = "x"
paths = ["x"]
"#
        .replace("{lint}", &wait_for("after-start")),
        "https://example.com/org/called",
    );
    let output = env.run(&p, &["run", "ci", "--json", "-p", "3"]);
    // x's save waits for lint, which runs until after starts, so a save
    // that held back the call's dependents fails lint.
    success(&output);
    // The child's save still finished, and its summary and the run's list it.
    let saved = of_type(&output, "cache_saved");
    assert_eq!(saved.len(), 1, "{}", stdout(&output));
    assert_eq!(saved[0]["job"], "x");
    assert_eq!(env.entries().len(), 1);
    // The save waited for the caller's job that writes the same path.
    assert_eq!(
        archived(&env.entries()[0]),
        ["workdir/x", "workdir/x/f", "workdir/x/late"]
    );
    let summaries = of_type(&output, "summary");
    assert_eq!(summaries.len(), 2);
    assert_eq!(summaries[0]["workflow"], "child");
    assert_eq!(
        summaries[0]["results"][0]["caches"][0]["saved"],
        json!(["local"])
    );
    assert_eq!(summaries[1]["workflow"], "ci");
    assert_eq!(summaries[1]["outcome"], "passed", "{}", summaries[1]);
}

#[test]
fn a_stale_aside_is_removed_before_the_job_runs() {
    use sha2::{Digest, Sha256};
    let tag = |text: &[u8]| {
        Sha256::digest(text)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>()[..8]
            .to_owned()
    };
    let mut host = [0u8; 256];
    // SAFETY: a valid buffer of its length.
    assert_eq!(
        unsafe { libc::gethostname(host.as_mut_ptr().cast(), host.len()) },
        0
    );
    let host = &host[..host.iter().position(|b| *b == 0).unwrap()];
    let boot = std::fs::read("/proc/sys/kernel/random/boot_id").unwrap_or_default();
    let mut child = std::process::Command::new("true").spawn().unwrap();
    let dead = child.id();
    child.wait().unwrap();
    let aside = format!(
        ".deps.goodflows-aside-{}-{}-{dead}-0123abcd",
        tag(host),
        tag(boot.trim_ascii())
    );
    let env = Env::new();
    let p = checkout(
        &format!(
            "[[jobs]]\nname = 'deps'\ncommand = 'test ! -e {aside} && mkdir -p deps'\n\
             [[jobs.caches]]\nname = 'deps'\npaths = ['deps']\n"
        ),
        "https://example.com/org/aside",
    );
    std::fs::create_dir_all(p.dir.join(&aside).join("old")).unwrap();
    let output = env.run(&p, &["--json"]);
    success(&output);
    assert!(!p.dir.join(&aside).exists());
}

const ZSTD: &[(&str, &str)] = &[("GOODFLOWS_CACHE_COMPRESSION", "zstd")];
/// The rollback override for servers that do not accept Zstandard.
const GZIP: &[(&str, &str)] = &[("GOODFLOWS_CACHE_COMPRESSION", "gzip")];

#[test]
fn an_unknown_compression_warns_once_and_saves_gzip() {
    let env = Env::new();
    let config = format!("{DEPS}{}", DEPS.replace("\"deps\"", "\"other\""));
    let p = checkout(&config, "https://example.com/org/unknown-compression");
    std::fs::write(p.dir.join("mix.lock"), "v1").unwrap();
    let output = env.run_in(
        &p,
        &env.home,
        &["--json"],
        &[("GOODFLOWS_CACHE_COMPRESSION", "brotli")],
    );
    success(&output);
    let warnings = of_type(&output, "cache_warning");
    assert_eq!(warnings.len(), 1, "{}", stdout(&output));
    let message = warnings[0]["message"].as_str().unwrap();
    assert!(
        message.contains("GOODFLOWS_CACHE_COMPRESSION")
            && message.contains("gzip")
            && message.contains("zstd"),
        "{message}"
    );
    assert!(warnings[0].get("job").is_none(), "a run-level warning");
    assert_eq!(of_type(&output, "cache_saved").len(), 2);
    assert_eq!(env.entries().len(), 2);
    assert!(env.archives(".tar.zst").is_empty());
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
/// A cache with no key inputs, whose keys are the frozen vectors on Linux
/// x86_64.
const GOLDEN: &str = r#"
[[jobs]]
name = "deps"
command = "test -d deps || { mkdir -p deps && echo built > deps/built; }"
[[jobs.caches]]
name = "deps"
paths = ["deps"]
"#;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const V1_PARTIAL: &str = "c6885ba2e932baba8e47c0f8d0db63523df28a88a48ad282f56a9a3fff752f74";
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const V1_KEY: &str = "9f01247cb0590515204404101310f24b9aa38830e3939f889dcf65b8149f18f4";
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const V2_KEY: &str = "5acb539a28873d844106ed0021e2c5e28113ec9ba0c0609a1b9dcd5020f026f0";

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const V2_PARTIAL: &str = "5d5b6279081a6f7bdf344aa9873a58ae3b947d712f1292767a1a1d221665d1d1";

/// By default a save writes the version 2 Zstandard entry; the gzip
/// override writes the version 1 entry that older goodflows releases read.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn a_save_writes_zstd_by_default_and_gzip_with_the_override() {
    for (vars, key, partial, suffix, other) in [
        (&[][..], V2_KEY, V2_PARTIAL, "tar.zst", ".tgz"),
        (GZIP, V1_KEY, V1_PARTIAL, "tgz", ".tar.zst"),
    ] {
        let env = Env::new();
        let p = checkout(GOLDEN, "https://example.com/org/golden");
        let output = env.run_in(&p, &env.home, &["--json"], vars);
        success(&output);
        assert_eq!(of_type(&output, "cache_saved").len(), 1, "{suffix}");
        let entries = env.entries();
        assert_eq!(entries.len(), 1, "{suffix}");
        assert_eq!(
            entries[0].file_name().unwrap().to_str().unwrap(),
            format!("{key}.{suffix}")
        );
        assert!(env.archives(other).is_empty(), "{suffix}");
        let meta = entries[0].parent().unwrap().join(format!("{key}.meta"));
        let sidecar: Value = serde_json::from_str(&std::fs::read_to_string(meta).unwrap()).unwrap();
        assert_eq!(sidecar["partial"], partial);
        assert_eq!(p.read(".goodflows/cache-stamps/deps").trim(), key);
    }
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[test]
fn a_tree_stamped_with_either_formats_key_is_exact() {
    let env = Env::new();
    let p = checkout(GOLDEN, "https://example.com/org/stamps");
    std::fs::create_dir(p.dir.join("deps")).unwrap();
    std::fs::create_dir_all(p.dir.join(".goodflows/cache-stamps")).unwrap();
    for (stamp, vars) in [(V2_KEY, GZIP), (V1_KEY, &[][..])] {
        std::fs::write(
            p.dir.join(".goodflows/cache-stamps/deps"),
            format!("{stamp}\n"),
        )
        .unwrap();
        let output = env.run_in(&p, &env.home, &["--json"], vars);
        success(&output);
        assert_eq!(result_of(&restored(&output)), ("exact", json!("workdir")));
        assert_eq!(
            of_type(&output, "cache_save_skipped")[0]["reason"],
            "hit",
            "{stamp}"
        );
        // The stamp keeps the key that hit.
        assert_eq!(p.read(".goodflows/cache-stamps/deps").trim(), stamp);
    }
    assert!(env.entries().is_empty() && env.archives(".tar.zst").is_empty());
}

#[test]
fn a_stamp_with_the_version_1_key_is_exact_with_zstd_writes() {
    let env = Env::new();
    let p = checkout(DEPS, "https://example.com/org/v1-stamp");
    std::fs::write(p.dir.join("mix.lock"), "v1").unwrap();
    success(&env.run_in(&p, &env.home, &[], GZIP));
    let output = env.run(&p, &["--json"]);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("exact", json!("workdir")));
    assert_eq!(of_type(&output, "cache_save_skipped")[0]["reason"], "hit");
    assert!(env.archives(".tar.zst").is_empty());
}

#[test]
fn a_version_1_entry_restores_exact_with_zstd_writes_and_is_not_repacked() {
    let env = Env::new();
    let a = checkout(DEPS, "https://example.com/org/v1-hit");
    std::fs::write(a.dir.join("mix.lock"), "v1").unwrap();
    success(&env.run_in(&a, &env.home, &[], GZIP));
    assert_eq!(env.archives(".tgz").len(), 1);
    let b = checkout(DEPS, "https://example.com/org/v1-hit");
    std::fs::write(b.dir.join("mix.lock"), "v1").unwrap();
    let output = env.run(&b, &["--json"]);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("exact", json!("local")));
    assert_eq!(b.read("deps/built"), "v1");
    assert_eq!(of_type(&output, "cache_save_skipped")[0]["reason"], "hit");
    assert!(of_type(&output, "cache_saved").is_empty());
    assert!(env.archives(".tar.zst").is_empty());
    assert_eq!(env.entries().len(), 1);
}

#[test]
fn without_fallback_a_partial_entry_misses() {
    let env = Env::new();
    let config = format!("{DEPS}fallback = false\n");
    let a = checkout(&config, "https://example.com/org/no-fallback");
    std::fs::write(a.dir.join("mix.lock"), "v1").unwrap();
    success(&env.run(&a, &[]));
    let b = checkout(&config, "https://example.com/org/no-fallback");
    std::fs::write(b.dir.join("mix.lock"), "v2").unwrap();
    let output = env.run(&b, &["--json"]);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("miss", Value::Null));
    assert_eq!(b.read("deps/built"), "v2");
}

#[test]
fn a_zstd_save_writes_a_version_2_entry_that_a_fresh_checkout_restores() {
    let env = Env::new();
    let a = checkout(DEPS, "https://example.com/org/zstd");
    std::fs::write(a.dir.join("mix.lock"), "v1").unwrap();
    let output = env.run_in(&a, &env.home, &["--json"], ZSTD);
    success(&output);
    assert_eq!(
        of_type(&output, "cache_saved").len(),
        1,
        "{}",
        stdout(&output)
    );
    assert_eq!(env.archives(".tar.zst").len(), 1);
    assert!(env.archives(".tgz").is_empty(), "no gzip entry");
    let b = checkout(DEPS, "https://example.com/org/zstd");
    std::fs::write(b.dir.join("mix.lock"), "v1").unwrap();
    let output = env.run_in(&b, &env.home, &["--json"], ZSTD);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("exact", json!("local")));
    assert_eq!(b.read("deps/built"), "v1");
    assert_eq!(of_type(&output, "cache_save_skipped")[0]["reason"], "hit");
    // A run with the gzip override reads the Zstandard entry too.
    let c = checkout(DEPS, "https://example.com/org/zstd");
    std::fs::write(c.dir.join("mix.lock"), "v1").unwrap();
    let output = env.run_in(&c, &env.home, &["--json"], GZIP);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("exact", json!("local")));
}

#[test]
fn a_tree_over_one_archive_chunk_round_trips_compressed_in_both_formats() {
    use sha2::{Digest, Sha256};
    // 2 MiB of noise that changes every 16 KiB, so compressed blocks end at
    // different bit offsets, and a partial tar block.
    let noise = |block: u8| (0..32u8).flat_map(move |i| Sha256::digest([block, i]));
    let mut data: Vec<u8> = (0..128u8)
        .flat_map(|block| noise(block).collect::<Vec<u8>>().repeat(16))
        .collect();
    data.extend_from_slice(b"last partial block");
    for vars in [ZSTD, GZIP] {
        let env = Env::new();
        let fresh = || {
            let p = checkout(DEPS, "https://example.com/org/large");
            std::fs::write(p.dir.join("mix.lock"), &data).unwrap();
            p
        };
        let output = env.run_in(&fresh(), &env.home, &["--json"], vars);
        success(&output);
        let saved = of_type(&output, "cache_saved");
        assert_eq!(saved.len(), 1, "{}", stdout(&output));
        assert!(saved[0]["bytes"].as_u64().unwrap() < 1 << 20, "{saved:?}");
        // Another tar reader accepts the archive too.
        assert_eq!(
            archived(&env.entries()[0]),
            ["workdir/deps", "workdir/deps/built"]
        );
        let b = fresh();
        let output = env.run_in(&b, &env.home, &["--json"], vars);
        success(&output);
        assert_eq!(result_of(&restored(&output)), ("exact", json!("local")));
        assert!(std::fs::read(b.dir.join("deps/built")).unwrap() == data);
    }
}

#[test]
fn a_fallback_prefers_the_version_2_entry() {
    let env = Env::new();
    let saved = |lock: &str, vars: &[(&str, &str)]| {
        let p = checkout(DEPS, "https://example.com/org/mixed");
        std::fs::write(p.dir.join("mix.lock"), lock).unwrap();
        let output = env.run_in(&p, &env.home, &["--json"], vars);
        success(&output);
        assert_eq!(
            of_type(&output, "cache_saved").len(),
            1,
            "{}",
            stdout(&output)
        );
    };
    // The gzip entry is the newer one; the Zstandard lineage still wins.
    saved("zstd", &[]);
    saved("gzip", GZIP);
    assert_eq!(env.archives(".tar.zst").len(), 1);
    assert_eq!(env.archives(".tgz").len(), 1);
    let p = checkout(DEPS, "https://example.com/org/mixed");
    std::fs::write(p.dir.join("mix.lock"), "new").unwrap();
    let output = env.run(&p, &["--json"]);
    success(&output);
    assert_eq!(result_of(&restored(&output)), ("fallback", json!("local")));
    assert_eq!(p.read("deps/built"), "zstd");
}
