mod common;
use common::mock::{Mock, Reply, Request};
use common::*;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::process::Output;

const CONFIG: &str =
    "[reporting]\nproject = 'goodcases'\n\n[[jobs]]\nname = 'test'\ncommand = 'true'\n";

fn git(p: &Project, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(&p.dir)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {}", stderr(&output));
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

/// A checkout on `feat/login` two commits ahead of `main`: one adds and
/// edits files, one renames a file.
fn checkout() -> Project {
    let p = Project::new(CONFIG);
    git(&p, &["init", "-q", "-b", "main"]);
    std::fs::write(p.dir.join("old.txt"), "one\ntwo\nthree\nfour\n").unwrap();
    std::fs::write(p.dir.join(".gitignore"), ".goodflows/\n.verify/\n").unwrap();
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "base"]);
    git(&p, &["checkout", "-q", "-b", "feat/login"]);
    std::fs::create_dir_all(p.dir.join("lib")).unwrap();
    std::fs::write(p.dir.join("lib/login.ex"), "a\nb\n").unwrap();
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "add login"]);
    std::fs::create_dir_all(p.dir.join("docs")).unwrap();
    git(&p, &["mv", "old.txt", "docs/new.txt"]);
    git(&p, &["commit", "-q", "-m", "move"]);
    p
}

fn run(p: &Project, mock: &Mock, args: &[&str]) -> Output {
    p.command()
        .env("GOODFLOWS_URL", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .args(args)
        .output()
        .unwrap()
}

fn last_event(output: &Output) -> Value {
    serde_json::from_str(stdout(output).lines().last().unwrap()).unwrap()
}

fn ok(body: Value) -> Reply {
    Reply::Status(200, vec![], body.to_string())
}

fn created(body: Value) -> Reply {
    Reply::Status(201, vec![], body.to_string())
}

fn cr(number: u64, state: &str, change: Option<&str>) -> Value {
    json!({"number": number, "title": "Add login", "state": state, "source_branch": "feat/login",
           "target_branch": "main", "change_id": change, "head": null, "merge": null})
}

/// A change request as POST create, git-facts and claims return it: with
/// its verdict, description and history.
fn full(mut cr: Value, head: Value) -> Value {
    cr["head"] = head.clone();
    cr["verdict"] = json!({"state": "pending", "head": head, "policy_version": 0, "reasons": []});
    cr["description"] = Value::Null;
    cr["history"] = json!([]);
    cr
}

/// Routes the change request API of project goodcases, with `existing` as
/// the change requests listed for the branch.
fn server(existing: Vec<Value>) -> Mock {
    Mock::start(move |r: &Request, _| {
        let path = r.path.strip_prefix("/api/v1/projects/goodcases").unwrap();
        match (r.method.as_str(), path.split('?').next().unwrap()) {
            ("GET", "/change-requests") => {
                let state = ["draft", "open", "closed"]
                    .into_iter()
                    .find(|s| path.contains(&format!("state={s}")))
                    .unwrap();
                let rows: Vec<_> = existing
                    .iter()
                    .filter(|c| c["state"] == state)
                    .cloned()
                    .collect();
                ok(json!({"data": rows, "next_cursor": null}))
            }
            ("POST", "/change-requests") => {
                let mut body = r.json();
                body["number"] = json!(7);
                body["state"] = json!("draft");
                body["target_branch"] = json!("main");
                created(json!({"data": full(body, Value::Null)}))
            }
            ("GET", p) if p.starts_with("/change-requests/") && !p.ends_with("/verdict") => ok(
                json!({"data": existing.first().cloned().unwrap_or_else(|| cr(7, "draft", None))}),
            ),
            ("POST", p) if p.ends_with("/git-facts") => {
                let head = r.json()["head"].clone();
                let stored = existing
                    .first()
                    .cloned()
                    .unwrap_or_else(|| cr(7, "draft", None));
                created(json!({"data": full(stored, head)}))
            }
            ("PUT", p) if p.ends_with("/dependencies") => {
                let mut stored = existing
                    .first()
                    .cloned()
                    .unwrap_or_else(|| cr(7, "draft", Some("add-login")));
                stored["dependencies"] = r.json()["change_ids"].clone();
                ok(json!({"data": full(stored, Value::Null)}))
            }
            ("POST", p) if p.ends_with("/claims") => {
                let head = git_head(&r.body);
                // The claims add a reason, so this verdict differs from the git-facts one.
                let mut stored = full(cr(7, "draft", None), json!(head));
                stored["verdict"]["state"] = json!("needs_review");
                stored["description"] = json!(String::from_utf8_lossy(&r.body));
                created(json!({"data": stored}))
            }
            _ => Reply::Status(404, vec![], String::new()),
        }
    })
}

/// The `head` of a claims file body.
fn git_head(body: &[u8]) -> String {
    let text = String::from_utf8_lossy(body);
    text.lines()
        .find_map(|l| l.strip_prefix("head: "))
        .unwrap_or_default()
        .to_owned()
}

fn claims_file(head: &str) -> String {
    format!(
        "---\nformat: change-claims/2\ncr: null\nhead: {head}\ndoor: two_way\ndoor_reason: \"Easy to revert\"\nreach: \"Login page\"\nsafe_because:\n  - {{fact: Tested, location: \"lib/login.ex:1\", proof: stated}}\nleft_open: []\nquestions: []\ndecisions: []\n---\n\n# Add login\n\n## What changed\n\nA login page.\n"
    )
}

#[test]
fn open_creates_a_draft_reports_facts_and_uploads_claims_with_its_number() {
    let p = checkout();
    let head = git(&p, &["rev-parse", "HEAD"]);
    let base = git(&p, &["rev-parse", "main"]);
    let first = git(&p, &["rev-parse", "HEAD~1"]);
    let path = run(&p, &server(vec![]), &["cr", "path"]);
    success(&path);
    let file = stdout(&path).trim().to_owned();
    assert_eq!(
        file,
        p.dir
            .join(".goodflows/change-requests/feat/login/cr.md")
            .to_str()
            .unwrap()
    );
    std::fs::create_dir_all(std::path::Path::new(&file).parent().unwrap()).unwrap();
    std::fs::write(&file, claims_file(&head)).unwrap();

    let mock = server(vec![]);
    let output = run(&p, &mock, &["cr", "open", "--json"]);
    success(&output);
    let requests = mock.requests();
    let calls: Vec<_> = requests
        .iter()
        .map(|r| format!("{} {}", r.method, r.path))
        .collect();
    let prefix = "/api/v1/projects/goodcases/change-requests";
    assert_eq!(
        calls,
        [
            format!("GET {prefix}?state=draft&source_branch=feat%2Flogin&limit=200"),
            format!("GET {prefix}?state=open&source_branch=feat%2Flogin&limit=200"),
            format!("POST {prefix}"),
            format!("POST {prefix}/7/git-facts"),
            format!("POST {prefix}/7/claims"),
        ]
    );
    assert_eq!(requests[0].headers["authorization"], "Bearer sk_test");
    // The title comes from the claims file's heading.
    assert_eq!(
        requests[2].json(),
        json!({"title": "Add login", "source_branch": "feat/login"})
    );
    let facts = requests[3].json();
    assert_eq!(facts["format"], "git-facts/1");
    assert_eq!(facts["head"], head);
    assert_eq!(
        facts["target"],
        json!({"branch": "main", "merge_base": base})
    );
    let login = git(&p, &["rev-parse", "HEAD:lib/login.ex"]);
    let moved = git(&p, &["rev-parse", "HEAD:docs/new.txt"]);
    assert_eq!(
        facts["commits"],
        json!([
            {"sha": first, "parents": [base], "changed_files": [
                {"path": "lib/login.ex", "status": "added", "additions": 2, "deletions": 0, "blob": login}]},
            {"sha": head, "parents": [first], "changed_files": [
                {"path": "docs/new.txt", "status": "renamed", "additions": 0, "deletions": 0, "old_path": "old.txt", "blob": moved}]},
        ])
    );
    assert_eq!(
        facts["diff"]["files"],
        json!([
            {"path": "docs/new.txt", "status": "renamed", "additions": 0, "deletions": 0, "old_path": "old.txt", "blob": moved},
            {"path": "lib/login.ex", "status": "added", "additions": 2, "deletions": 0, "blob": login},
        ])
    );
    // The number is written into the file before the upload, so the
    // stored claims and the file stay equal.
    let written = std::fs::read_to_string(&file).unwrap();
    assert_eq!(written, claims_file(&head).replacen("cr: null", "cr: 7", 1));
    assert_eq!(
        requests[4].headers["content-type"],
        "text/markdown; charset=utf-8"
    );
    assert_eq!(requests[4].body, written.as_bytes());
    let event = last_event(&output);
    assert_eq!(event["type"], "change_request");
    assert_eq!(event["created"], true);
    assert_eq!(event["claims"]["wrote_cr"], true);
    assert_eq!(event["git_facts"]["status"], "reported");
    // The verdict and head come from the responses, not another read.
    assert_eq!(event["verdict"]["state"], "needs_review");
    assert_eq!(event["verdict"]["head"], head);
    assert_eq!(event["change_request"]["head"], head);
    assert_eq!(event["change_request"]["verdict"]["state"], "needs_review");
    assert_eq!(event["change_request"]["description"], written.as_str());

    // Text output says what happened.
    let again = server(vec![cr(7, "draft", None)]);
    let text = run(&p, &again, &["cr", "claims"]);
    success(&text);
    let text = stdout(&text);
    assert!(
        text.contains("#7 draft  feat/login -> main  Add login"),
        "{text}"
    );
    assert!(text.contains("Claims: uploaded from"), "{text}");
    assert!(text.contains("Verdict: needs_review"), "{text}");

    // --claims names another file: only its front matter gets the number,
    // and its line endings stay.
    let custom = format!("{}\ncr: null\n", claims_file(&head)).replace('\n', "\r\n");
    let numbered = custom.replacen("cr: null", "cr: 7", 1);
    std::fs::write(p.dir.join("custom.md"), custom).unwrap();
    success(&p.run(&["cr", "validate", "custom.md"]));
    let mock = server(vec![cr(7, "draft", None)]);
    let output = run(
        &p,
        &mock,
        &["cr", "open", "--claims", "custom.md", "--json"],
    );
    success(&output);
    assert_eq!(last_event(&output)["created"], false);
    assert_eq!(p.read("custom.md"), numbered);
    assert_eq!(mock.requests().pop().unwrap().body, numbered.as_bytes());
}

#[test]
fn facts_fingerprint_the_diff_whatever_the_git_config_and_go_without_it_on_old_git_or_server() {
    let p = checkout();
    // An edited file whose patch text the diff algorithm, context, blank
    // line and path quoting settings each change.
    let notes = p.dir.join("notes é.txt");
    git(&p, &["checkout", "-q", "main"]);
    std::fs::write(&notes, "{\n{\nc\nh\ng\n{\nf\n\np\nq\nr\ns\nt\n").unwrap();
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "notes"]);
    git(&p, &["checkout", "-q", "feat/login"]);
    git(&p, &["rebase", "-q", "main"]);
    std::fs::write(&notes, "}\nf\nf\nh\nc\ng\nh\n\np\nq\nr\nS\nt\n").unwrap();
    git(&p, &["commit", "-q", "-am", "edit notes"]);
    let head = git(&p, &["rev-parse", "HEAD"]);
    let base = git(&p, &["rev-parse", "main"]);
    std::fs::write(
        p.dir.join("cr.md"),
        claims_file(&head).replacen("cr: null", "cr: 7", 1),
    )
    .unwrap();
    // The D1 command under git's defaults, with renames off as the CLI pins.
    let clean = |args: &[&str], input: &[u8]| {
        let mut child = std::process::Command::new("git")
            .args(args)
            .current_dir(&p.dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        child.stdin.take().unwrap().write_all(input).unwrap();
        child.wait_with_output().unwrap().stdout
    };
    let patch = clean(&["diff", "--binary", "--no-renames", &base, &head], b"");
    let expected = String::from_utf8(clean(&["patch-id", "--verbatim"], &patch)).unwrap();
    let expected = expected.split(' ').next().unwrap();
    assert_eq!(expected.len(), 40);
    // Config and worktree attributes that each change the patch text or
    // its patch id when not pinned.
    let attributes = p.dir.join(".goodflows/attributes");
    std::fs::create_dir_all(attributes.parent().unwrap()).unwrap();
    std::fs::write(&attributes, "*.ex binary\n").unwrap();
    std::fs::write(p.dir.join(".gitattributes"), "*.txt binary\n").unwrap();
    let hostile = p.dir.join(".goodflows/gitconfig");
    std::fs::write(
        &hostile,
        format!(
            "[diff]\n\tnoprefix = true\n\talgorithm = patience\n\tcontext = 1\n\trenames = copies\n\
             \texternal = /bin/false\n\tsuppressBlankEmpty = true\n\tindentHeuristic = false\n\
             [core]\n\tattributesFile = {}\n\tquotePath = false\n[patchid]\n\tstable = false\n",
            attributes.display()
        ),
    )
    .unwrap();

    let server = |accepts: bool| {
        Mock::start(move |r: &Request, _| {
            let path = r.path.strip_prefix("/api/v1/projects/goodcases").unwrap();
            match (r.method.as_str(), path) {
                ("GET", "/change-requests/7") => ok(json!({"data": cr(7, "draft", None)})),
                ("POST", "/change-requests/7/git-facts") => {
                    let facts = r.json();
                    if !accepts && facts["diff"].get("patch_id").is_some() {
                        return Reply::Status(
                            422,
                            vec![],
                            json!({"errors": {"diff": ["has an unknown field"]}}).to_string(),
                        );
                    }
                    created(json!({"data": full(cr(7, "draft", None), facts["head"].clone())}))
                }
                ("POST", "/change-requests/7/claims") => {
                    created(json!({"data": full(cr(7, "draft", None), json!(git_head(&r.body)))}))
                }
                _ => Reply::Status(404, vec![], String::new()),
            }
        })
    };
    // A git older than 2.41, which refuses --attr-source.
    let old_git = p.dir.join(".goodflows/old-git");
    std::fs::create_dir_all(&old_git).unwrap();
    let real = std::process::Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    let real = String::from_utf8(real.stdout).unwrap();
    std::fs::write(
        old_git.join("git"),
        format!(
            "#!/bin/sh\nfor a in \"$@\"; do case \"$a\" in --attr-source=*) echo \"unknown option: $a\" >&2; exit 129;; esac; done\nexec {} \"$@\"\n",
            real.trim()
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(old_git.join("git"), std::fs::Permissions::from_mode(0o755))
            .unwrap();
    }
    let path = format!(
        "{}:{}",
        old_git.display(),
        std::env::var("PATH").unwrap_or_default()
    );

    let reported = |accepts: bool, old: bool| {
        let mock = server(accepts);
        let mut command = p.command();
        if old {
            command.env("PATH", &path);
        }
        let output = command
            .env("GOODFLOWS_URL", &mock.url)
            .env("GOODFLOWS_API_KEY", "sk_test")
            .env("GIT_CONFIG_GLOBAL", &hostile)
            .args(["cr", "claims", "cr.md", "--json"])
            .output()
            .unwrap();
        success(&output);
        let sent: Vec<Value> = mock
            .requests()
            .iter()
            .filter(|r| r.path.ends_with("/git-facts"))
            .map(|r| r.json()["diff"]["patch_id"].clone())
            .collect();
        let warning = "goodflows: warning: could not fingerprint the diff";
        let warnings: Vec<String> = stderr(&output)
            .lines()
            .filter(|l| l.starts_with(warning))
            .map(str::to_owned)
            .collect();
        // Every live entry of the last body sent names its content.
        let last = mock
            .requests()
            .iter()
            .rfind(|r| r.path.ends_with("/git-facts"))
            .unwrap()
            .json();
        assert!(
            last["diff"]["files"]
                .as_array()
                .unwrap()
                .iter()
                .all(|f| f["blob"].as_str().is_some_and(|b| b.len() == 40)),
            "{last}"
        );
        (
            sent,
            last_event(&output)["git_facts"]["patch_id"].clone(),
            warnings,
        )
    };

    assert_eq!(
        reported(true, false),
        (vec![json!(expected)], json!(expected), vec![])
    );
    // A server that refuses the field gets the report again without it.
    assert_eq!(
        reported(false, false),
        (vec![json!(expected), Value::Null], Value::Null, vec![])
    );
    // Old git: one warning, and the facts go without the field but with
    // blobs. The warning says only identical-diff carry is lost.
    let (sent, patch_id, warnings) = reported(true, true);
    assert_eq!((sent, patch_id), (vec![Value::Null], Value::Null));
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(
        warnings[0],
        "goodflows: warning: could not fingerprint the diff (git 2.41 or later computes it); \
         reporting git facts without diff.patch_id, so this head's review answers do not carry on an identical diff"
    );
}

/// A checkout of `main` holding `files`, on a new branch `feat/login`, with
/// `cr.md` naming change request 7 at whatever HEAD will be.
fn branch_off(init: &[&str], files: &[(&str, &[u8])]) -> Project {
    let p = Project::new(CONFIG);
    let mut args = vec!["init", "-q", "-b", "main"];
    args.extend(init);
    git(&p, &args);
    std::fs::write(p.dir.join(".gitignore"), ".goodflows/\ncr.md\n").unwrap();
    for (path, content) in files {
        let path = p.dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "base"]);
    git(&p, &["checkout", "-q", "-b", "feat/login"]);
    p
}

/// Runs `cr claims cr.md --json` against `mock` at the current HEAD, with
/// `env` added, and returns the output and every git-facts body sent.
fn claims_facts(p: &Project, mock: &Mock, env: &[(&str, &str)]) -> (Output, Vec<Value>) {
    let head = git(p, &["rev-parse", "HEAD"]);
    std::fs::write(
        p.dir.join("cr.md"),
        claims_file(&head).replacen("cr: null", "cr: 7", 1),
    )
    .unwrap();
    let mut command = p.command();
    for (name, value) in env {
        command.env(name, value);
    }
    let output = command
        .env("GOODFLOWS_URL", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .args(["cr", "claims", "cr.md", "--json"])
        .output()
        .unwrap();
    let sent = mock
        .requests()
        .iter()
        .filter(|r| r.path.ends_with("/git-facts"))
        .map(Request::json)
        .collect();
    (output, sent)
}

fn entry<'a>(files: &'a Value, path: &str) -> &'a Value {
    files
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"] == path)
        .unwrap_or_else(|| panic!("no entry for {path} in {files}"))
}

fn is_hex(blob: &Value, len: usize) -> bool {
    blob.as_str().is_some_and(|b| {
        b.len() == len && b.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
    })
}

#[test]
fn facts_name_each_live_file_content_at_the_head_whatever_core_abbrev() {
    let old = (1..=12).map(|n| format!("line {n}\n")).collect::<String>();
    let p = branch_off(
        &[],
        &[("README.md", b"hello\n"), ("old.txt", old.as_bytes())],
    );
    std::fs::create_dir_all(p.dir.join("src")).unwrap();
    std::fs::write(p.dir.join("src/a.rs"), "fn a() {}\n").unwrap();
    std::fs::write(p.dir.join("README.md"), "hello\nworld\n").unwrap();
    std::fs::write(p.dir.join("img.png"), b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR").unwrap();
    std::os::unix::fs::symlink("src/a.rs", p.dir.join("link")).unwrap();
    git(&p, &["mv", "old.txt", "docs-new.txt"]);
    std::fs::create_dir_all(p.dir.join("docs")).unwrap();
    git(&p, &["mv", "docs-new.txt", "docs/new.txt"]);
    std::fs::write(
        p.dir.join("docs/new.txt"),
        old.replace("line 12", "line twelve"),
    )
    .unwrap();
    git(&p, &["add", "-A"]);
    git(&p, &["commit", "-q", "-m", "change"]);

    let config = p.dir.join(".goodflows/gitconfig");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(&config, "[core]\n\tabbrev = 12\n").unwrap();
    for env in [
        vec![],
        vec![("GIT_CONFIG_GLOBAL", config.to_str().unwrap())],
    ] {
        let mock = server(vec![cr(7, "draft", None)]);
        let (output, sent) = claims_facts(&p, &mock, &env);
        success(&output);
        let files = &sent[0]["diff"]["files"];
        assert_eq!(entry(files, "docs/new.txt")["status"], "renamed", "{files}");
        assert_eq!(entry(files, "docs/new.txt")["old_path"], "old.txt");
        assert_eq!(entry(files, "img.png")["additions"], 0);
        for path in ["src/a.rs", "README.md", "img.png", "link", "docs/new.txt"] {
            let blob = &entry(files, path)["blob"];
            assert!(is_hex(blob, 40), "{path}: {blob}");
            assert_eq!(
                blob,
                &json!(git(&p, &["rev-parse", &format!("HEAD:{path}")]))
            );
        }
        assert_eq!(files.as_array().unwrap().len(), 5, "{files}");
    }
}

#[test]
fn facts_leave_blob_out_of_deleted_files_and_submodules() {
    let p = branch_off(&[], &[("gone.txt", b"bye\n"), ("keep.txt", b"keep\n")]);
    let base = git(&p, &["rev-parse", "HEAD"]);
    git(&p, &["rm", "-q", "gone.txt"]);
    std::fs::write(
        p.dir.join(".gitmodules"),
        "[submodule \"vendor/lib\"]\n\tpath = vendor/lib\n\turl = ../lib\n",
    )
    .unwrap();
    git(&p, &["add", ".gitmodules"]);
    git(
        &p,
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("160000,{base},vendor/lib"),
        ],
    );
    git(&p, &["commit", "-q", "-m", "vendor lib"]);

    let mock = server(vec![cr(7, "draft", None)]);
    let (output, sent) = claims_facts(&p, &mock, &[]);
    success(&output);
    let facts = &sent[0];
    for files in [
        &facts["diff"]["files"],
        &facts["commits"][0]["changed_files"],
    ] {
        assert_eq!(files.as_array().unwrap().len(), 3, "{files}");
        let gone = entry(files, "gone.txt");
        assert_eq!(gone["status"], "deleted");
        assert!(gone.get("blob").is_none(), "{gone}");
        let lib = entry(files, "vendor/lib");
        assert!(lib.get("blob").is_none(), "{lib}");
        assert_eq!(
            entry(files, ".gitmodules")["blob"],
            json!(git(&p, &["rev-parse", "HEAD:.gitmodules"]))
        );
    }
}

#[test]
fn facts_name_each_commit_file_content_at_that_commit() {
    let p = branch_off(&[], &[("base.txt", b"base\n")]);
    std::fs::write(p.dir.join("a.txt"), "one\n").unwrap();
    git(&p, &["add", "a.txt"]);
    git(&p, &["commit", "-q", "-m", "one"]);
    std::fs::write(p.dir.join("a.txt"), "two\n").unwrap();
    git(&p, &["commit", "-q", "-am", "two"]);
    let one = git(&p, &["rev-parse", "HEAD~1:a.txt"]);
    let two = git(&p, &["rev-parse", "HEAD:a.txt"]);
    assert_ne!(one, two);

    let mock = server(vec![cr(7, "draft", None)]);
    let (output, sent) = claims_facts(&p, &mock, &[]);
    success(&output);
    let facts = &sent[0];
    assert_eq!(
        entry(&facts["commits"][0]["changed_files"], "a.txt")["blob"],
        one
    );
    assert_eq!(
        entry(&facts["commits"][1]["changed_files"], "a.txt")["blob"],
        two
    );
    assert_eq!(entry(&facts["diff"]["files"], "a.txt")["blob"], two);
}

#[test]
fn facts_in_a_sha256_repository_have_64_character_blobs() {
    let p = branch_off(
        &["--object-format=sha256"],
        &[("a.txt", b"a\n"), ("b.txt", b"b\n")],
    );
    std::fs::write(p.dir.join("a.txt"), "aa\n").unwrap();
    std::fs::write(p.dir.join("b.txt"), "bb\n").unwrap();
    git(&p, &["commit", "-q", "-am", "edit"]);

    let mock = server(vec![cr(7, "draft", None)]);
    let (output, sent) = claims_facts(&p, &mock, &[]);
    success(&output);
    for path in ["a.txt", "b.txt"] {
        let blob = &entry(&sent[0]["diff"]["files"], path)["blob"];
        assert!(is_hex(blob, 64), "{path}: {blob}");
        assert_eq!(
            blob,
            &json!(git(&p, &["rev-parse", &format!("HEAD:{path}")]))
        );
    }
}

/// A git-facts server older than `blob`: it answers 422 with `has an
/// unknown field` on each file entry that has one, and on `diff` when it
/// also refuses `patch_id`. `at_once` names both kinds in one answer;
/// otherwise it names file entries first and `diff` only once they pass.
fn old_server(refuses_patch_id: bool, at_once: bool) -> Mock {
    Mock::start(move |r: &Request, _| {
        let path = r.path.strip_prefix("/api/v1/projects/goodcases").unwrap();
        match (r.method.as_str(), path) {
            ("GET", "/change-requests/7") => ok(json!({"data": cr(7, "draft", None)})),
            ("POST", "/change-requests/7/git-facts") => {
                let facts = r.json();
                let mut errors = serde_json::Map::new();
                let unknown = json!(["has an unknown field"]);
                for (i, file) in facts["diff"]["files"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .enumerate()
                {
                    if file.get("blob").is_some() {
                        errors.insert(format!("diff.files[{i}]"), unknown.clone());
                    }
                }
                for (i, commit) in facts["commits"].as_array().unwrap().iter().enumerate() {
                    for (j, file) in commit["changed_files"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .enumerate()
                    {
                        if file.get("blob").is_some() {
                            errors.insert(
                                format!("commits[{i}].changed_files[{j}]"),
                                unknown.clone(),
                            );
                        }
                    }
                }
                if refuses_patch_id
                    && facts["diff"].get("patch_id").is_some()
                    && (at_once || errors.is_empty())
                {
                    errors.insert("diff".into(), unknown.clone());
                }
                if errors.is_empty() {
                    created(json!({"data": full(cr(7, "draft", None), facts["head"].clone())}))
                } else {
                    Reply::Status(422, vec![], json!({"errors": errors}).to_string())
                }
            }
            ("POST", "/change-requests/7/claims") => {
                created(json!({"data": full(cr(7, "draft", None), json!(git_head(&r.body)))}))
            }
            _ => Reply::Status(404, vec![], String::new()),
        }
    })
}

fn without_blobs(mut facts: Value) -> Value {
    let strip = |files: &mut Value| {
        for file in files.as_array_mut().unwrap() {
            file.as_object_mut().unwrap().remove("blob");
        }
    };
    strip(&mut facts["diff"]["files"]);
    for commit in facts["commits"].as_array_mut().unwrap() {
        strip(&mut commit["changed_files"]);
    }
    facts
}

#[test]
fn facts_go_again_without_blob_to_a_server_that_refuses_it() {
    let p = checkout();
    let no_blob = |facts: &Value| !facts.to_string().contains("\"blob\"");

    // Refuses blob, accepts patch_id: two requests, the second the same
    // body without blob, and nothing said about blob.
    let mock = old_server(false, true);
    let (output, sent) = claims_facts(&p, &mock, &[]);
    success(&output);
    assert_eq!(sent.len(), 2);
    assert!(!no_blob(&sent[0]));
    assert!(sent[0]["diff"]["patch_id"].is_string());
    assert_eq!(sent[1], without_blobs(sent[0].clone()));
    assert!(!stderr(&output).contains("blob"), "{}", stderr(&output));
    assert_eq!(last_event(&output)["git_facts"]["status"], "reported");

    // Refuses both in one answer: one retry drops both.
    let mock = old_server(true, true);
    let (output, sent) = claims_facts(&p, &mock, &[]);
    success(&output);
    assert_eq!(sent.len(), 2);
    let mut expected = without_blobs(sent[0].clone());
    expected["diff"].as_object_mut().unwrap().remove("patch_id");
    assert_eq!(sent[1], expected);
    assert_eq!(last_event(&output)["git_facts"]["status"], "reported");
    assert!(stderr(&output).is_empty(), "{}", stderr(&output));

    // Refuses blob first and patch_id next: three requests at most.
    let mock = old_server(true, false);
    let (output, sent) = claims_facts(&p, &mock, &[]);
    success(&output);
    assert_eq!(sent.len(), 3);
    assert_eq!(sent[1], without_blobs(sent[0].clone()));
    assert!(no_blob(&sent[2]) && sent[2]["diff"].get("patch_id").is_none());
    let mut expected = sent[1].clone();
    expected["diff"].as_object_mut().unwrap().remove("patch_id");
    assert_eq!(sent[2], expected);
    assert_eq!(last_event(&output)["git_facts"]["status"], "reported");
}

#[test]
fn facts_are_not_retried_on_other_refusals() {
    let p = checkout();
    let unknown = json!(["has an unknown field"]);
    let refusals = [
        (422, json!({"errors": {"head": unknown}})),
        (
            422,
            json!({"errors": {"diff.files[0]": unknown, "head": ["is invalid"]}}),
        ),
        (422, json!({"errors": {"diff.files[0]": ["is invalid"]}})),
        (422, json!({"errors": {"diff.files[0].blob": unknown}})),
        (422, json!({"errors": {"diff.files[x]": unknown}})),
        (
            422,
            json!({"errors": {"commits[0].changed_files[]": unknown}}),
        ),
        (
            413,
            json!({"errors": {"detail": "Request Entity Too Large"}}),
        ),
    ];
    for (code, body) in refusals {
        let reply = body.to_string();
        let mock = Mock::start(move |r: &Request, _| match r.method.as_str() {
            "POST" => Reply::Status(code, vec![], reply.clone()),
            _ => ok(json!({"data": cr(7, "draft", None)})),
        });
        let (output, sent) = claims_facts(&p, &mock, &[]);
        assert_eq!(output.status.code(), Some(1), "{body}");
        assert_eq!(sent.len(), 1, "{body}");
    }
}

#[test]
fn reopen_finds_the_closed_change_request_of_the_branch() {
    let p = checkout();
    let mock = Mock::start(|r: &Request, _| {
        let path = r.path.strip_prefix("/api/v1/projects/goodcases").unwrap();
        match (r.method.as_str(), path.split('?').next().unwrap()) {
            ("GET", "/change-requests") if path.contains("state=closed") => {
                ok(json!({"data": [cr(4, "closed", None)], "next_cursor": null}))
            }
            ("GET", "/change-requests") => ok(json!({"data": [], "next_cursor": null})),
            ("POST", "/change-requests/4/reopen") => ok(json!({"data": cr(4, "draft", None)})),
            _ => Reply::Status(404, vec![], String::new()),
        }
    });
    let output = run(&p, &mock, &["cr", "reopen"]);
    success(&output);
    assert!(stdout(&output).contains("#4 draft"), "{}", stdout(&output));
    // Ready still looks only at draft and open change requests.
    let output = run(&p, &mock, &["cr", "ready"]);
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn state_changes_post_their_own_route() {
    let p = checkout();
    for (action, state) in [
        ("ready", "open"),
        ("draft", "draft"),
        ("close", "closed"),
        ("reopen", "draft"),
    ] {
        let mut row = cr(7, state, None);
        row["url"] = Value::Null;
        let reply = row.clone();
        let mock = Mock::start(move |_, _| ok(json!({"data": reply})));
        let output = run(&p, &mock, &["cr", action, "-n", "7", "--json"]);
        success(&output);
        assert_eq!(calls(&mock), [format!("POST {QUEUE}/7/{action}")]);
        assert_eq!(
            last_event(&output),
            json!({"type": "change_request", "schema_version": 1, "action": action,
                   "change_request": row})
        );
    }
}

/// gf-change-land replaces a chore's change request: it closes the old one,
/// moves the claims file that names it away, and opens a new one with the
/// same target branch and parent. Ship then writes new claims with
/// `cr: null` at the same head.
#[test]
fn a_replaced_change_request_gets_the_claims_once_the_old_file_is_moved() {
    let p = checkout();
    let head = git(&p, &["rev-parse", "HEAD"]);
    git(&p, &["branch", "release", "main"]);
    let mut replaced = cr(4, "open", Some("my-chore"));
    replaced["target_branch"] = json!("release");
    replaced["parent"] = json!(3);
    let rows = std::sync::Arc::new(std::sync::Mutex::new(vec![replaced]));
    let stored = rows.clone();
    let mock = Mock::start(move |r: &Request, _| {
        let path = r.path.strip_prefix("/api/v1/projects/goodcases").unwrap();
        let mut rows = rows.lock().unwrap();
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        if path == "/change-requests" && r.method == "GET" {
            let of_state =
                |c: &&Value| query.contains(&format!("state={}", c["state"].as_str().unwrap()));
            let found: Vec<_> = rows.iter().filter(of_state).cloned().collect();
            return ok(json!({"data": found, "next_cursor": null}));
        }
        if path == "/change-requests" {
            let body = r.json();
            let mut new = cr(5, "draft", body["change_id"].as_str());
            new["target_branch"] = json!(body["target_branch"].as_str().unwrap_or("main"));
            new["parent"] = Value::Null;
            rows.push(new);
            return created(json!({"data": full(rows[1].clone(), Value::Null)}));
        }
        let mut parts = path.trim_start_matches("/change-requests/").split('/');
        let number: u64 = parts.next().unwrap().parse().unwrap();
        let row = rows.iter_mut().find(|c| c["number"] == number).unwrap();
        match parts.next() {
            Some("close") => row["state"] = json!("closed"),
            Some("git-facts") => row["head"] = r.json()["head"].clone(),
            Some("parent") => row["parent"] = r.json()["number"].clone(),
            Some("claims") => row["head"] = json!(git_head(&r.body)),
            _ => {}
        }
        ok(json!({"data": full(row.clone(), row["head"].clone())}))
    });
    let dir = p.dir.join(".goodflows/change-requests/feat/login");
    std::fs::create_dir_all(&dir).unwrap();
    let old = claims_file(&head).replace("cr: null", "cr: 4");
    std::fs::write(dir.join("cr.md"), &old).unwrap();
    let status = run(&p, &mock, &["cr", "status", "--json", "-n", "4"]);
    success(&status);
    let old_request = last_event(&status)["change_request"].clone();
    let target = old_request["target_branch"].as_str().unwrap();
    let parent = old_request["parent"].to_string();
    success(&run(&p, &mock, &["cr", "close", "-n", "4"]));

    let open = [
        "cr", "open", "--change", "my-chore", "--title", "Reword", "--target", target,
    ];
    let output = run(&p, &mock, &open);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("no matching live change request"));

    std::fs::rename(dir.join("cr.md"), dir.join("cr-4.md")).unwrap();
    success(&run(&p, &mock, &open));
    success(&run(&p, &mock, &["cr", "parent", &parent, "-n", "5"]));
    std::fs::write(dir.join("cr.md"), claims_file(&head)).unwrap();
    success(&run(&p, &mock, &["cr", "open"]));
    let text = std::fs::read_to_string(dir.join("cr.md")).unwrap();
    assert!(text.contains("\ncr: 5\n"), "{text}");
    success(&run(&p, &mock, &["cr", "claims"]));

    let new = stored.lock().unwrap()[1].clone();
    assert_eq!(new["target_branch"], "release");
    assert_eq!(new["parent"], 3);
    let requests = mock.requests();
    let sent = |path: &str| {
        let path = format!("/api/v1/projects/goodcases{path}");
        requests
            .iter()
            .filter(|r| r.method == "POST" && r.path == path)
            .count()
    };
    assert_eq!(sent("/change-requests"), 1);
    assert_eq!(sent("/change-requests/5/claims"), 2);
    assert_eq!(sent("/change-requests/4/claims"), 0);
    assert_eq!(std::fs::read_to_string(dir.join("cr-4.md")).unwrap(), old);
}

/// A server whose branch has no change request and that answers the
/// create with `status` and `{"errors": errors}`.
fn refuses_create(status: u16, errors: Value) -> Mock {
    let body = json!({ "errors": errors }).to_string();
    Mock::start(move |r: &Request, _| {
        let path = r.path.strip_prefix("/api/v1/projects/goodcases").unwrap();
        match (r.method.as_str(), path.split('?').next().unwrap()) {
            ("GET", "/change-requests") => ok(json!({"data": [], "next_cursor": null})),
            ("POST", "/change-requests") => Reply::Status(status, vec![], body.clone()),
            _ => Reply::Status(404, vec![], String::new()),
        }
    })
}

// QA scenario 7 steps 1 and 5, and "Known 409 conflicts are rewritten into
// next steps": cr open --change refused for its stored change names the
// change, its state and what to do, and opens nothing.
#[test]
fn open_with_an_unapproved_missing_or_done_change_says_what_to_do() {
    let p = checkout();
    let open = |mock: &Mock, id: &str, json: bool| {
        let mut args = vec!["cr", "open", "--change", id, "--title", "Draft"];
        if json {
            args.push("--json");
        }
        let output = run(&p, mock, &args);
        let creates = mock
            .requests()
            .iter()
            .filter(|r| r.method == "POST")
            .count();
        assert_eq!(creates, 1, "{id}: one create and nothing after it");
        output
    };
    let cases = [
        (
            409,
            json!({"error": "change_not_approved", "state": "backlog",
                   "detail": "draft-only is backlog, so no one approved it"}),
            "draft-only",
            vec![
                "cr open failed: change draft-only is backlog",
                "approve the change first",
                "goodflows change move draft-only ready_for_agent",
                "no change request was opened",
            ],
        ),
        (
            409,
            json!({"error": "change_not_approved", "state": "abandoned", "detail": "x"}),
            "old-plan",
            vec![
                "change old-plan is abandoned",
                "approve the change first",
                "goodflows change move old-plan backlog",
            ],
        ),
        (
            409,
            json!({"error": "change_done", "detail": "pair is done"}),
            "pair",
            vec![
                "cr open failed: change pair is done",
                "no change request was opened",
                "new id",
            ],
        ),
        (
            404,
            json!({"error": "change_not_found", "detail": "no ghost"}),
            "ghost",
            vec![
                "cr open failed: the project has no stored change ghost",
                "goodflows change push ghost",
                "no change request was opened",
            ],
        ),
    ];
    for (status, errors, id, wanted) in cases {
        let output = open(&refuses_create(status, errors.clone()), id, false);
        assert_eq!(output.status.code(), Some(1), "{errors}");
        let text = stderr(&output);
        for want in &wanted {
            assert!(text.contains(want), "{errors}: wanted {want:?} in {text}");
        }
        assert!(!text.contains("(HTTP "), "{errors}: {text}");

        let output = open(&refuses_create(status, errors.clone()), id, true);
        assert_eq!(output.status.code(), Some(1), "{errors}");
        let event = last_event(&output);
        assert_eq!(event["type"], "error");
        assert!(
            event["message"].as_str().unwrap().contains(wanted[0]),
            "{event}"
        );
    }

    // The server's state is escaped.
    let output = open(
        &refuses_create(
            409,
            json!({"error": "change_not_approved", "state": "back\u{1b}[2J\u{9b}2J\u{85}log"}),
        ),
        "draft-only",
        false,
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        !stderr(&output).chars().any(|c| c.is_control() && c != '\n'),
        "{:?}",
        stderr(&output)
    );
    assert!(
        stderr(&output).contains("back\\u{1b}[2J\\u{9b}2J\\u{85}log"),
        "{}",
        stderr(&output)
    );

    // Other 409s and a 404 without change_not_found keep the generic message.
    for (status, errors) in [
        (409, json!({"detail": "something else"})),
        (409, json!({"error": "unknown_reason", "detail": "x"})),
        (404, json!({"detail": "Not Found"})),
    ] {
        let output = open(&refuses_create(status, errors.clone()), "add-login", false);
        assert_eq!(output.status.code(), Some(1), "{errors}");
        assert!(
            stderr(&output).contains("cr open failed: "),
            "{}",
            stderr(&output)
        );
        assert!(
            stderr(&output).contains(&format!("(HTTP {status})")),
            "{errors}: {}",
            stderr(&output)
        );
    }
}

// "Known 409 conflicts are rewritten into next steps": a reopen refused
// because the linked change is not approved names the change and its state.
#[test]
fn reopen_of_a_change_request_whose_change_is_not_approved_says_to_approve_it() {
    let p = checkout();
    let server = |errors: Value| {
        let body = json!({ "errors": errors }).to_string();
        Mock::start(move |r: &Request, _| {
            let path = r.path.strip_prefix("/api/v1/projects/goodcases").unwrap();
            match (r.method.as_str(), path.split('?').next().unwrap()) {
                ("GET", "/change-requests") if path.contains("state=closed") => {
                    ok(json!({"data": [cr(4, "closed", Some("close-me"))], "next_cursor": null}))
                }
                ("GET", "/change-requests") => ok(json!({"data": [], "next_cursor": null})),
                ("GET", "/change-requests/4") => {
                    ok(json!({"data": cr(4, "closed", Some("close-me"))}))
                }
                ("POST", "/change-requests/4/reopen") => Reply::Status(409, vec![], body.clone()),
                _ => Reply::Status(404, vec![], String::new()),
            }
        })
    };
    let refused = json!({"error": "change_not_approved", "state": "ready_for_human", "detail": "close-me is ready_for_human"});
    for args in [&["cr", "reopen"][..], &["cr", "reopen", "-n", "4"][..]] {
        let mock = server(refused.clone());
        let output = run(&p, &mock, args);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        let text = stderr(&output);
        for want in [
            "cr reopen failed: change request #4 links change close-me, which is ready_for_human",
            "stays closed",
            "approve the change first",
            "goodflows change move close-me ready_for_agent",
        ] {
            assert!(text.contains(want), "{args:?}: wanted {want:?} in {text}");
        }
        let reopens = mock
            .requests()
            .iter()
            .filter(|r| r.method == "POST")
            .count();
        assert_eq!(reopens, 1, "{args:?}");
    }

    // A reopen the change request's own state refuses keeps the generic message.
    let output = run(
        &p,
        &server(json!({"detail": "The change request's state does not allow this"})),
        &["cr", "reopen", "-n", "4"],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("(HTTP 409)"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn open_without_claims_creates_a_linked_draft_before_code() {
    let p = checkout();
    let mock = server(vec![]);
    let output = run(
        &p,
        &mock,
        &[
            "cr",
            "open",
            "--change",
            "add-login",
            "--title",
            "Add login",
            "--json",
        ],
    );
    success(&output);
    let requests = mock.requests();
    assert_eq!(
        requests.len(),
        3,
        "no facts or claims without a claims file"
    );
    assert_eq!(
        requests[2].json(),
        json!({"title": "Add login", "source_branch": "feat/login", "change_id": "add-login"})
    );
    let event = last_event(&output);
    assert_eq!(event["change_request"]["number"], 7);
    assert_eq!(event["claims"]["status"], "missing");

    // Without a claims file the title is required.
    let untitled = run(&p, &server(vec![]), &["cr", "open"]);
    assert_eq!(untitled.status.code(), Some(1));
    assert!(
        stderr(&untitled).contains("pass --title"),
        "{}",
        stderr(&untitled)
    );
}

#[test]
fn status_and_open_link_the_change_request_page_when_the_server_sends_one() {
    let p = checkout();
    let link = "https://goodflows.example/acme/goodcases/change-requests/7";
    let mut linked = cr(7, "draft", None);
    linked["url"] = json!(link);

    let json_status = run(
        &p,
        &server(vec![linked.clone()]),
        &["cr", "status", "-n", "7", "--json"],
    );
    success(&json_status);
    assert_eq!(last_event(&json_status)["change_request"]["url"], link);
    for args in [&["cr", "status", "-n", "7"][..], &["cr", "open"][..]] {
        let output = run(&p, &server(vec![linked.clone()]), args);
        success(&output);
        assert!(
            stdout(&output).contains(&format!("\n  {link}\n")),
            "{args:?}: {}",
            stdout(&output)
        );
    }

    // A server without the field, or with null, gets null in --json and no link.
    let mut null_url = cr(7, "draft", None);
    null_url["url"] = Value::Null;
    for record in [cr(7, "draft", None), null_url] {
        let json_status = run(
            &p,
            &server(vec![record.clone()]),
            &["cr", "status", "-n", "7", "--json"],
        );
        success(&json_status);
        let event = last_event(&json_status);
        assert!(event["change_request"]
            .as_object()
            .unwrap()
            .contains_key("url"));
        assert_eq!(event["change_request"]["url"], Value::Null);
        for args in [&["cr", "status", "-n", "7"][..], &["cr", "open"][..]] {
            let output = run(&p, &server(vec![record.clone()]), args);
            success(&output);
            assert!(
                !stdout(&output).contains("http"),
                "{args:?}: {}",
                stdout(&output)
            );
        }
    }
}

#[test]
fn open_reuses_the_branch_change_request_and_refuses_ambiguity() {
    let p = checkout();
    let reuse = server(vec![cr(3, "draft", Some("add-login"))]);
    let output = run(
        &p,
        &reuse,
        &["cr", "open", "--change", "add-login", "--json"],
    );
    success(&output);
    assert!(
        reuse.requests().iter().all(|r| r.method == "GET"),
        "nothing created"
    );
    assert_eq!(last_event(&output)["created"], false);
    assert_eq!(last_event(&output)["change_request"]["number"], 3);

    let other = run(
        &p,
        &server(vec![cr(3, "draft", Some("add-login"))]),
        &["cr", "open", "--change", "add-export"],
    );
    assert_eq!(other.status.code(), Some(1));
    assert!(
        stderr(&other).contains("links change add-login, not add-export"),
        "{}",
        stderr(&other)
    );

    let several = run(
        &p,
        &server(vec![cr(3, "draft", None), cr(5, "open", None)]),
        &["cr", "open", "--title", "x"],
    );
    assert_eq!(several.status.code(), Some(1));
    assert!(
        stderr(&several).contains("(#3, #5)"),
        "{}",
        stderr(&several)
    );

    // The branch name is encoded in the lookup and sent as it is.
    git(&p, &["checkout", "-q", "-b", "fix/a+b&c"]);
    let mock = server(vec![]);
    success(&run(&p, &mock, &["cr", "open", "--title", "x"]));
    let lookup =
        |state: &str| format!("GET {QUEUE}?state={state}&source_branch=fix%2Fa%2Bb%26c&limit=200");
    assert_eq!(
        calls(&mock),
        [lookup("draft"), lookup("open"), format!("POST {QUEUE}")]
    );
    assert_eq!(mock.requests()[2].json()["source_branch"], "fix/a+b&c");
}

#[test]
fn list_filters_by_state_and_returns_the_cursor() {
    let p = checkout();
    let rows = json!([cr(7, "draft", None)]);
    let reply = json!({"data": rows, "next_cursor": "more"});
    let mock = Mock::start(move |_, _| ok(reply.clone()));
    let output = run(&p, &mock, &["cr", "list", "--state=draft", "--json"]);
    success(&output);
    assert_eq!(
        last_event(&output),
        json!({"type": "change_requests", "schema_version": 1, "change_requests": rows,
               "next_cursor": "more"})
    );
    let text = run(&p, &mock, &["cr", "list", "--cursor", "a+b&c"]);
    success(&text);
    assert!(
        stdout(&text).contains("#7 draft  feat/login -> main  Add login")
            && stdout(&text).contains("--cursor more"),
        "{}",
        stdout(&text)
    );
    assert_eq!(
        calls(&mock),
        [
            format!("GET {QUEUE}?state=draft"),
            format!("GET {QUEUE}?cursor=a%2Bb%26c"),
        ]
    );
}

#[test]
fn claims_for_another_head_are_refused_before_anything_is_sent() {
    let p = checkout();
    std::fs::write(
        p.dir.join("cr.md"),
        claims_file(&"a".repeat(40)).replacen("cr: null", "cr: 7", 1),
    )
    .unwrap();
    let mock = server(vec![cr(7, "draft", None)]);
    let output = run(&p, &mock, &["cr", "claims", "cr.md"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("but HEAD is"),
        "{}",
        stderr(&output)
    );
    // Nor are claims that name another change request than -n.
    let head = git(&p, &["rev-parse", "HEAD"]);
    std::fs::write(
        p.dir.join("cr.md"),
        claims_file(&head).replacen("cr: null", "cr: 7", 1),
    )
    .unwrap();
    let output = run(&p, &mock, &["--json", "cr", "claims", "cr.md", "-n", "8"]);
    assert_eq!(output.status.code(), Some(1));
    let event = last_event(&output);
    assert_eq!(event["code"], "runtime");
    assert_eq!(event["message"], "claims name #7, not #8");
    assert!(mock.requests().is_empty(), "nothing was sent");
}

#[test]
fn server_errors_name_the_command_and_status() {
    let p = checkout();
    let mock = Mock::start(|_, _| {
        Reply::Status(
            409,
            vec![],
            r#"{"errors":{"detail":"invalid transition"}}"#.into(),
        )
    });
    let output = run(&p, &mock, &["cr", "ready", "-n", "4", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let event = last_event(&output);
    assert_eq!(
        event["message"],
        r#"cr ready failed: conflict (HTTP 409): {"errors":{"detail":"invalid transition"}}"#
    );
    assert_eq!(
        mock.requests()[0].path,
        "/api/v1/projects/goodcases/change-requests/4/ready"
    );

    let empty = Mock::start(|_, _| Reply::Status(404, vec![], String::new()));
    assert_eq!(
        failure_message(&p, &empty, &["cr", "ready", "-n", "4"]),
        "cr ready failed: not found (HTTP 404)"
    );
    let echo = Mock::start(|r, _| {
        let url = format!("http://{}{}", r.headers["host"], r.path);
        Reply::Status(
            502,
            vec![],
            json!({"detail":url}).to_string().replace('/', "\\/"),
        )
    });
    assert_eq!(
        failure_message(&p, &echo, &["cr", "ready", "-n", "4"]),
        "cr ready failed: server error (HTTP 502)"
    );
    let normalized = Mock::start(|r, _| {
        Reply::Status(
            502,
            vec![],
            json!({"detail":r.headers["authorization"]}).to_string(),
        )
    });
    let output = p
        .command()
        .env("GOODFLOWS_URL", &normalized.url)
        .env("GOODFLOWS_API_KEY", "sk_test ")
        .args(["cr", "ready", "-n", "4", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        last_event(&output)["message"],
        "cr ready failed: server error (HTTP 502)"
    );
    assert!(!format!("{}{}", stdout(&output), stderr(&output)).contains("sk_test"));
    let lost = Mock::start(|_, _| Reply::Close);
    assert_eq!(
        failure_message(&p, &lost, &["cr", "status", "-n", "4"]),
        "cr status failed: could not reach the server"
    );
    assert_eq!(lost.connections(), 1);
    // A redirect is not followed, so the key goes nowhere else.
    let elsewhere = Mock::start(|_, _| ok(json!({"data": cr(4, "open", None)})));
    let location = format!("{}/x", elsewhere.url);
    let redirect = Mock::start(move |_, _| {
        Reply::Status(
            302,
            vec![("location".into(), location.clone())],
            String::new(),
        )
    });
    assert_eq!(
        failure_message(&p, &redirect, &["cr", "status", "-n", "4"]),
        "cr status failed: redirect not followed (HTTP 302)"
    );
    assert_eq!(elsewhere.connections(), 0);

    let missing = p
        .command()
        .args(["cr", "status", "-n", "4"])
        .output()
        .unwrap();
    assert_eq!(missing.status.code(), Some(1));
    assert!(
        stderr(&missing).contains("GOODFLOWS_URL and GOODFLOWS_API_KEY"),
        "{}",
        stderr(&missing)
    );
}

#[test]
fn an_unauthorized_key_points_at_a_rotated_key_in_the_env_file() {
    let p = checkout();
    let home = p.dir.join("home");
    std::fs::create_dir_all(&home).unwrap();
    let mock = Mock::start(|r: &Request, _| {
        let status = if r.path.ends_with("/ready") { 403 } else { 401 };
        Reply::Status(
            status,
            vec![],
            r#"{"errors":{"detail":"Unauthorized"}}"#.into(),
        )
    });
    let cr_status = |args: &[&str]| {
        p.command()
            .env("GOODFLOWS_URL", &mock.url)
            .env("GOODFLOWS_API_KEY", "sk_sent")
            .env("HOME", &home)
            .args(args)
            .output()
            .unwrap()
    };
    let env =
        |line: &str| std::fs::write(home.join(".env"), format!("# Amp\nA=1\n{line}\n")).unwrap();

    env("GOODFLOWS_API_KEY='new'\\''key'");
    let output = cr_status(&["cr", "status", "-n", "4", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let event = last_event(&output);
    assert_eq!(
        event["message"],
        r#"cr status failed: unauthorized (HTTP 401): {"errors":{"detail":"Unauthorized"}}"#
    );
    assert_eq!(event["code"], "runtime");
    let hint = event["hint"].as_str().unwrap();
    for part in [
        "different GOODFLOWS_API_KEY",
        "amp orb restart-processes",
        "source ~/.env",
    ] {
        assert!(hint.contains(part), "{part}: {hint}");
    }
    let text = cr_status(&["cr", "status", "-n", "4"]);
    assert_eq!(text.status.code(), Some(1));
    assert_eq!(
        stderr(&text),
        format!(
            "Error: {}\nHint: {hint}\n",
            event["message"].as_str().unwrap()
        )
    );
    for out in [&output, &text] {
        let all = format!("{}{}", stdout(out), stderr(out));
        assert!(
            !all.contains("sk_sent") && !all.contains("new'key") && !all.contains("newkey"),
            "{all}"
        );
    }

    // The same key, a 403, and no assignment in the file give no hint.
    for (line, args) in [
        (
            "export GOODFLOWS_API_KEY=\"sk_sent\"",
            ["cr", "status", "-n", "4", "--json"],
        ),
        (
            "GOODFLOWS_API_KEY=other",
            ["cr", "ready", "-n", "4", "--json"],
        ),
        (
            "OTHER_GOODFLOWS_API_KEY=other",
            ["cr", "status", "-n", "4", "--json"],
        ),
    ] {
        env(line);
        let event = last_event(&cr_status(&args));
        assert!(
            event["message"].as_str().unwrap().contains("(HTTP 40"),
            "{event}"
        );
        assert_eq!(event.get("hint"), None, "{line}: {event}");
    }

    // A file over 1 MiB, one that is not UTF-8, an empty HOME, and a
    // ~/.env that is not a regular file are not read.
    let rotated = "GOODFLOWS_API_KEY=other\n";
    let no_hint = |output: Output| {
        let event = last_event(&output);
        assert_eq!(output.status.code(), Some(1));
        assert_eq!(event.get("hint"), None, "{event}");
    };
    std::fs::write(
        home.join(".env"),
        format!("{}{rotated}", "#\n".repeat(600_000)),
    )
    .unwrap();
    no_hint(cr_status(&["cr", "status", "-n", "4", "--json"]));
    std::fs::write(
        home.join(".env"),
        [b"# \xff\n".as_slice(), rotated.as_bytes()].concat(),
    )
    .unwrap();
    no_hint(cr_status(&["cr", "status", "-n", "4", "--json"]));
    std::fs::write(home.join(".env"), rotated).unwrap();
    no_hint(
        p.command()
            .env("GOODFLOWS_URL", &mock.url)
            .env("GOODFLOWS_API_KEY", "sk_sent")
            .env("HOME", "")
            .args(["cr", "status", "-n", "4", "--json"])
            .output()
            .unwrap(),
    );
    std::fs::remove_file(home.join(".env")).unwrap();
    std::fs::create_dir(home.join(".env")).unwrap();
    no_hint(cr_status(&["cr", "status", "-n", "4", "--json"]));
}

const SET: &str = "---\r\nformat: qa-scenarios/2\r\nsource: intent\r\nchange: add-login\r\nspecs: uncommitted\r\nreview: null\r\nscenarios:\r\n  - {id: 1, name: Sign in, priority: must}\r\n  - {id: 2, name: Wrong password, priority: should}\r\n---\r\n# QA: add-login  \r\n\r\n## Scenarios\r\n\r\n### 1. Sign in (Must)\r\n\r\n1. Click **Sign in**.\r\n\r\n### 2. Wrong password (Should)\r\n\r\n1. Enter `x`.\r\n";

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn scenario_sets_are_uploaded_byte_for_byte_with_section_digests() {
    let p = checkout();
    std::fs::write(p.dir.join("qa.md"), SET).unwrap();
    let digest = sha256(SET.as_bytes());
    let reply = json!({"data": {"version": 1, "digest": digest, "source": "intent"}});
    let mock = Mock::start(move |r, _| {
        if r.method == "GET" && r.path.contains("state=draft") {
            ok(json!({"data": [cr(7, "draft", Some("add-login"))], "next_cursor": null}))
        } else if r.method == "GET" {
            ok(json!({"data": [], "next_cursor": null}))
        } else {
            created(reply.clone())
        }
    });
    let output = run(&p, &mock, &["cr", "scenarios", "upload", "qa.md", "--json"]);
    success(&output);
    let upload = mock.requests().pop().unwrap();
    assert_eq!(
        upload.path,
        "/api/v1/projects/goodcases/change-requests/7/scenario-sets"
    );
    let body = upload.json();
    assert_eq!(
        body["content"].as_str().unwrap(),
        SET,
        "CRLF and trailing spaces kept"
    );
    let one = &SET[SET.find("### 1.").unwrap()..SET.find("### 2.").unwrap()];
    let two = &SET[SET.find("### 2.").unwrap()..];
    assert_eq!(
        body["sections"],
        json!([{"id": "1", "sha256": sha256(one.as_bytes())}, {"id": "2", "sha256": sha256(two.as_bytes())}])
    );
    assert_eq!(last_event(&output)["digest"], digest);

    // Approving a file approves its digest.
    let approve = Mock::start(|_, _| created(json!({"data": {"decision": "approve"}})));
    success(&run(
        &p,
        &approve,
        &["cr", "scenarios", "approve", "qa.md", "-n", "7"],
    ));
    let request = approve.requests().pop().unwrap();
    assert_eq!(
        request.path,
        "/api/v1/projects/goodcases/change-requests/7/scenario-sets/intent/approvals"
    );
    assert_eq!(request.json(), json!({"digest": sha256(SET.as_bytes())}));

    // --digest approves that digest; 200 is a decision already recorded.
    let digest = "ab".repeat(32);
    let args = ["cr", "scenarios", "approve", "--digest", &digest];
    for (status, repeated) in [(201, false), (200, true)] {
        let decision = json!({"decision": "approve", "digest": digest, "note": null});
        let reply = json!({"data": decision}).to_string();
        let mock = Mock::start(move |_, _| Reply::Status(status, vec![], reply.clone()));
        let output = run(&p, &mock, &[&args[..], &["-n", "7", "--json"]].concat());
        success(&output);
        assert_eq!(
            calls(&mock),
            [format!("POST {QUEUE}/7/scenario-sets/intent/approvals")]
        );
        assert_eq!(mock.requests()[0].json(), json!({"digest": digest}));
        assert_eq!(
            last_event(&output),
            json!({"type": "scenario_decision", "schema_version": 1, "number": 7,
                   "digest": digest, "decision": decision, "repeated": repeated})
        );
    }
}

/// QA scenario 7 steps 2-4 (D10): an intent upload to a change request
/// linked to a change asks for the change's approval; one to a change
/// request with no change, and any diff set, does not. A change approval
/// the server does not record still exits 0 and names its reason.
#[test]
fn an_intent_upload_to_a_linked_change_request_asks_for_the_change_approval() {
    let p = checkout();
    let edited = SET.replace("Click **Sign in**.", "Click **Log in**.");
    let head = git(&p, &["rev-parse", "--short", "HEAD"]);
    let diff_set = format!("---\nformat: qa-scenarios/2\nsource: diff\nbranch: \"feat/login\"\nbase: \"main\"\nrevision: \"{head}\"\nreview: \"7\"\nscenarios:\n  - {{id: 1, name: Sign in, priority: must}}\nregressions: []\n---\n# QA: feat/login\n\n## Scenarios\n\n### 1. Sign in (Must)\n\n1. Click **Sign in**.\n");
    std::fs::write(p.dir.join("qa.md"), SET).unwrap();
    std::fs::write(p.dir.join("edited.md"), &edited).unwrap();
    std::fs::write(p.dir.join("qa-diff.md"), &diff_set).unwrap();
    let mock = Mock::start(move |r, _| {
        let path = r
            .path
            .strip_prefix("/api/v1/projects/goodcases/change-requests")
            .unwrap();
        match (r.method.as_str(), path.split('?').next().unwrap()) {
            ("GET", "") if path.contains("state=draft") => {
                ok(json!({"data": [cr(7, "draft", Some("add-login"))], "next_cursor": null}))
            }
            ("GET", "") => ok(json!({"data": [], "next_cursor": null})),
            ("GET", "/7") => {
                ok(json!({"data": full(cr(7, "draft", Some("add-login")), Value::Null)}))
            }
            ("GET", "/8") => ok(json!({"data": full(cr(8, "draft", None), Value::Null)})),
            ("POST", "/7/scenario-sets") | ("POST", "/8/scenario-sets") => {
                let body = r.json();
                let content = body["content"].as_str().unwrap().to_owned();
                let mut data = json!({"version": if content == SET { 1 } else { 2 },
                    "digest": sha256(content.as_bytes()), "source": "intent"});
                if body.get("approval").is_some() {
                    data["change_approval"] = if content == SET {
                        json!({"recorded": true})
                    } else if content.contains("Log in") {
                        json!({"recorded": false, "reason": "content_differs"})
                    } else {
                        json!({"recorded": false, "reason": "odd\u{1b}[31m\u{9b}31m\u{85}"})
                    };
                }
                created(json!({"data": data}))
            }
            _ => Reply::Status(404, vec![], String::new()),
        }
    });
    let keys = |request: &Request| {
        let mut keys: Vec<String> = request
            .json()
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        keys.sort();
        keys
    };

    // Step 2: picked from the branch, linked to add-login.
    let output = run(&p, &mock, &["cr", "scenarios", "upload", "qa.md", "--json"]);
    success(&output);
    let upload = mock.requests().pop().unwrap();
    assert_eq!(
        upload.path,
        "/api/v1/projects/goodcases/change-requests/7/scenario-sets"
    );
    assert_eq!(keys(&upload), ["approval", "content", "sections"]);
    assert_eq!(upload.json()["approval"], "change");
    assert_eq!(
        upload.json()["content"].as_str().unwrap(),
        SET,
        "the bytes are still sent as they are"
    );
    let event = last_event(&output);
    assert_eq!(event["change_approval"], json!({"recorded": true}));
    assert_eq!(event["version"], 1);
    assert_eq!(event["duplicate"], false);
    let text = run(
        &p,
        &mock,
        &["cr", "scenarios", "upload", "qa.md", "-n", "7"],
    );
    success(&text);
    assert_eq!(
        stdout(&text),
        format!(
            "Uploaded intent set of change request #7 as version 1 (digest {})\n",
            sha256(SET.as_bytes())
        ),
        "a recorded change approval adds no line"
    );
    assert_eq!(
        mock.requests().pop().unwrap().json()["approval"],
        "change",
        "--number reads the change request's change_id"
    );

    // Step 3: a file the change's approved version does not hold.
    let output = run(
        &p,
        &mock,
        &["cr", "scenarios", "upload", "edited.md", "--json"],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(mock.requests().pop().unwrap().json()["approval"], "change");
    assert_eq!(
        last_event(&output)["change_approval"],
        json!({"recorded": false, "reason": "content_differs"}),
        "as the server sent it"
    );
    let text = run(&p, &mock, &["cr", "scenarios", "upload", "edited.md"]);
    assert_eq!(text.status.code(), Some(0), "{}", stderr(&text));
    let shown = stdout(&text);
    assert!(
        shown.starts_with(&format!(
            "Uploaded intent set of change request #7 as version 2 (digest {})\n",
            sha256(edited.as_bytes())
        )),
        "{shown}"
    );
    assert!(shown.contains("content_differs"), "{shown}");
    assert!(shown.contains("not recorded"), "{shown}");
    assert!(
        shown.contains("moving it to ready_for_agent with goodflows change move"),
        "{shown}"
    );
    assert!(
        !shown.contains("<id>"),
        "no placeholder in the hint: {shown}"
    );
    // The server's reason is escaped, and an unknown reason still gets a next step.
    let odd = SET.replace("Wrong password", "Odd");
    std::fs::write(p.dir.join("odd.md"), &odd).unwrap();
    let text = run(&p, &mock, &["cr", "scenarios", "upload", "odd.md"]);
    assert_eq!(text.status.code(), Some(0), "{}", stderr(&text));
    let shown = stdout(&text);
    assert!(
        !shown.chars().any(|c| c.is_control() && c != '\n'),
        "{shown:?}"
    );
    assert!(shown.contains("odd"), "{shown}");
    assert!(
        shown.contains("approve it with goodflows cr scenarios approve"),
        "{shown}"
    );

    // The same bytes again: version 1, a duplicate, and the approval as sent.
    let digest = sha256(SET.as_bytes());
    let again = Mock::start(move |r, _| match r.method.as_str() {
        "GET" => ok(json!({"data": full(cr(7, "draft", Some("add-login")), Value::Null)})),
        _ => ok(
            json!({"data": {"version": 1, "digest": digest, "source": "intent",
            "duplicate": true, "change_approval": {"recorded": true}}}),
        ),
    });
    let output = run(
        &p,
        &again,
        &["cr", "scenarios", "upload", "qa.md", "-n", "7", "--json"],
    );
    success(&output);
    assert_eq!(again.requests().pop().unwrap().json()["approval"], "change");
    let event = last_event(&output);
    assert_eq!(event["version"], 1);
    assert_eq!(event["duplicate"], true);
    assert_eq!(event["change_approval"], json!({"recorded": true}));
    let text = run(
        &p,
        &again,
        &["cr", "scenarios", "upload", "qa.md", "-n", "7"],
    );
    assert_eq!(
        stdout(&text),
        format!(
            "Already stored: intent set of change request #7 as version 1 (digest {})\n",
            sha256(SET.as_bytes())
        )
    );

    // A change request with no linked change: no approval is asked for.
    let output = run(
        &p,
        &mock,
        &["cr", "scenarios", "upload", "qa.md", "-n", "8", "--json"],
    );
    success(&output);
    let upload = mock.requests().pop().unwrap();
    assert!(upload.path.ends_with("/8/scenario-sets"), "{}", upload.path);
    assert_eq!(keys(&upload), ["content", "sections"]);
    assert_eq!(last_event(&output).get("change_approval"), None);

    // Step 4: a diff set never asks, even on a linked change request.
    let before = mock.requests().len();
    let output = run(
        &p,
        &mock,
        &["cr", "scenarios", "upload", "qa-diff.md", "--json"],
    );
    success(&output);
    let sent = mock.requests();
    let upload = sent.last().unwrap();
    assert!(upload.path.ends_with("/7/scenario-sets"), "{}", upload.path);
    assert_eq!(keys(upload), ["content", "sections"]);
    assert_eq!(last_event(&output).get("change_approval"), None);
    assert!(
        sent[before..]
            .iter()
            .all(|r| r.method != "GET" || r.path.contains('?')),
        "a diff set reads no change request: {:?}",
        sent[before..].iter().map(|r| &r.path).collect::<Vec<_>>()
    );
}

fn approval_server(with: u16, without: u16) -> Mock {
    Mock::start(move |r, _| {
        let path = r
            .path
            .strip_prefix("/api/v1/projects/goodcases/change-requests")
            .unwrap();
        match (r.method.as_str(), path.split('?').next().unwrap()) {
            ("GET", "") if path.contains("state=draft") => {
                ok(json!({"data": [cr(7, "draft", Some("add-login"))], "next_cursor": null}))
            }
            ("GET", "") => ok(json!({"data": [], "next_cursor": null})),
            ("GET", "/8") => ok(json!({"data": full(cr(8, "draft", None), Value::Null)})),
            ("POST", "/7/scenario-sets") | ("POST", "/8/scenario-sets") => {
                let body = r.json();
                let carried = body.get("approval").is_some();
                let status = if carried { with } else { without };
                if status < 300 {
                    let content = body["content"].as_str().unwrap();
                    Reply::Status(
                        status,
                        vec![],
                        json!({"data": {"version": 3, "digest": sha256(content.as_bytes()),
                            "source": "intent"}})
                        .to_string(),
                    )
                } else {
                    let field = if carried { "approval" } else { "content" };
                    Reply::Status(
                        status,
                        vec![],
                        json!({"errors": {field: [format!("refused {status}")]}}).to_string(),
                    )
                }
            }
            _ => Reply::Status(404, vec![], String::new()),
        }
    })
}

fn uploads(mock: &Mock) -> Vec<Value> {
    mock.requests()
        .iter()
        .filter(|r| r.method == "POST")
        .map(Request::json)
        .collect()
}

/// QA scenario 1: a server that refuses `approval` with 422 or 400 gets
/// the same upload once more without it, and the upload reports the change
/// approval as not recorded with reason server_unsupported.
#[test]
fn an_intent_upload_refused_for_approval_goes_again_without_it() {
    let p = checkout();
    std::fs::write(p.dir.join("qa.md"), SET).unwrap();

    let mock = approval_server(422, 201);
    let output = run(&p, &mock, &["cr", "scenarios", "upload", "qa.md", "--json"]);
    success(&output);
    let sent = uploads(&mock);
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0]["approval"], "change");
    assert_eq!(sent[1].get("approval"), None);
    assert_eq!(sent[1]["content"].as_str().unwrap(), SET, "byte for byte");
    assert_eq!(sent[0]["content"], sent[1]["content"]);
    assert_eq!(sent[0]["sections"], sent[1]["sections"]);
    let paths: Vec<_> = mock
        .requests()
        .into_iter()
        .filter(|r| r.method == "POST")
        .map(|r| r.path)
        .collect();
    assert_eq!(
        paths,
        ["/api/v1/projects/goodcases/change-requests/7/scenario-sets"; 2]
    );
    let event = last_event(&output);
    assert_eq!(
        event["change_approval"],
        json!({"recorded": false, "reason": "server_unsupported"})
    );
    assert_eq!(event["version"], 3);
    assert_eq!(event["duplicate"], false);
    assert!(stderr(&output).is_empty(), "{}", stderr(&output));

    let mock = approval_server(400, 201);
    let text = run(&p, &mock, &["cr", "scenarios", "upload", "qa.md"]);
    success(&text);
    assert_eq!(uploads(&mock).len(), 2);
    let shown = stdout(&text);
    let lines: Vec<_> = shown.lines().collect();
    assert_eq!(lines.len(), 2, "{shown}");
    assert_eq!(
        lines[0],
        format!(
            "Uploaded intent set of change request #7 as version 3 (digest {})",
            sha256(SET.as_bytes())
        )
    );
    assert!(lines[1].contains("server_unsupported"), "{shown}");
    assert!(
        lines[1].contains("goodflows cr scenarios approve"),
        "{shown}"
    );
    assert!(
        lines[1].contains("this server cannot record a change's approval of a set"),
        "{shown}"
    );
    assert!(
        !lines[1].contains("fix the cause and upload again"),
        "{shown}"
    );
}

/// QA scenario 2 (D3): a server that accepts `approval` is not asked again,
/// and its own answer, or none, is what the upload reports.
#[test]
fn an_accepted_intent_upload_reports_the_server_change_approval_answer() {
    let p = checkout();
    std::fs::write(p.dir.join("qa.md"), SET).unwrap();
    let digest = sha256(SET.as_bytes());
    for answer in [
        Some(json!({"recorded": false, "reason": "content_differs"})),
        Some(Value::Null),
        None,
    ] {
        let mut reply = json!({"data": {"version": 2, "digest": digest, "source": "intent"}});
        if let Some(answer) = &answer {
            reply["data"]["change_approval"] = answer.clone();
        }
        let answer = answer.unwrap_or(Value::Null);
        let mock = Mock::start(move |r, _| match r.method.as_str() {
            "GET" => ok(json!({"data": full(cr(7, "draft", Some("add-login")), Value::Null)})),
            _ => created(reply.clone()),
        });
        let output = run(
            &p,
            &mock,
            &["cr", "scenarios", "upload", "qa.md", "-n", "7", "--json"],
        );
        success(&output);
        assert_eq!(uploads(&mock).len(), 1, "{answer}");
        let event = last_event(&output);
        assert_eq!(event.get("change_approval"), Some(&answer), "{event}");
        assert!(!stdout(&output).contains("server_unsupported"));
    }
}

/// add-covering-scenarios-during-build QA scenarios 1, 2 and 9: a recorded
/// change approval that lists added scenarios names each one, escaped, on a
/// second line; `content_differs`, from an edited set or under
/// `other_member`, names none and gives a next step for both cases.
#[test]
fn an_intent_upload_names_the_scenarios_added_after_approval() {
    let p = checkout();
    let added = SET.replace(
        "\r\n---\r\n# QA",
        "\r\n  - {id: 3, name: Retry, priority: must}\r\n---\r\n# QA",
    ) + "\r\n### 3. Retry (Must)\r\n\r\n1. Retry.\r\n";
    std::fs::write(p.dir.join("added.md"), &added).unwrap();
    let upload = |answer: Value| {
        let digest = sha256(added.as_bytes());
        let mock = Mock::start(move |r, _| match r.method.as_str() {
            "GET" => ok(json!({"data": full(cr(7, "draft", Some("add-login")), Value::Null)})),
            _ => created(
                json!({"data": {"version": 2, "digest": digest, "source": "intent",
                "change_approval": answer.clone()}}),
            ),
        });
        let json = run(
            &p,
            &mock,
            &["cr", "scenarios", "upload", "added.md", "-n", "7", "--json"],
        );
        success(&json);
        let text = run(
            &p,
            &mock,
            &["cr", "scenarios", "upload", "added.md", "-n", "7"],
        );
        success(&text);
        (last_event(&json), stdout(&text))
    };

    // Scenario 1: the server recorded the approval and lists scenario 3.
    let (event, shown) = upload(json!({"recorded": true, "added": ["3"]}));
    assert_eq!(
        event["change_approval"],
        json!({"recorded": true, "added": ["3"]})
    );
    let lines: Vec<&str> = shown.lines().collect();
    assert_eq!(lines.len(), 2, "{shown}");
    assert!(lines[0].starts_with("Uploaded intent set of change request #7 as version 2"));
    assert!(lines[1].contains("added after approval"), "{shown}");
    assert!(lines[1].ends_with(": 3"), "{shown}");

    // Every added id is named, escaped.
    let (_, shown) = upload(json!({"recorded": true, "added": ["3", "4\u{1b}[31m\u{9b}\u{85}"]}));
    assert!(
        !shown.chars().any(|c| c.is_control() && c != '\n'),
        "{shown:?}"
    );
    assert_eq!(shown.lines().count(), 2, "{shown}");
    assert!(shown.contains(": 3, 4"), "{shown}");

    // Scenarios 2 and 9: an edited set, or any addition under other_member.
    let (event, shown) = upload(json!({"recorded": false, "reason": "content_differs"}));
    assert_eq!(
        event["change_approval"],
        json!({"recorded": false, "reason": "content_differs"})
    );
    assert!(shown.contains("content_differs"), "{shown}");
    assert!(!shown.contains("added after approval"), "{shown}");
    assert!(
        shown.contains("only adds scenarios") && shown.contains("goodflows cr scenarios approve"),
        "a next step for an added set: {shown}"
    );
    assert!(
        shown.contains("moving it to ready_for_agent with goodflows change move"),
        "a next step for an edited set: {shown}"
    );

    // Additions the server lists without recording the approval are not
    // named as added after approval.
    let (event, shown) =
        upload(json!({"recorded": false, "reason": "content_differs", "added": ["3"]}));
    assert_eq!(
        event["change_approval"],
        json!({"recorded": false, "reason": "content_differs", "added": ["3"]})
    );
    assert!(shown.contains("content_differs"), "{shown}");
    assert!(!shown.contains("added after approval"), "{shown}");
}

/// QA scenario 3: a refusal other than 400 or 422 is not retried, a failed
/// retry is the command's error, and an upload without `approval` is never
/// retried.
#[test]
fn other_refusals_and_a_failed_retry_fail_the_intent_upload() {
    let p = checkout();
    std::fs::write(p.dir.join("qa.md"), SET).unwrap();

    for status in [401, 403, 404, 409, 413, 500] {
        let mock = approval_server(status, 201);
        let output = run(&p, &mock, &["cr", "scenarios", "upload", "qa.md"]);
        assert_eq!(output.status.code(), Some(1), "{status}");
        assert_eq!(uploads(&mock).len(), 1, "{status}");
        assert!(
            stderr(&output).contains(&format!("HTTP {status}")),
            "{status}: {}",
            stderr(&output)
        );
        assert!(stdout(&output).is_empty(), "{}", stdout(&output));
    }

    for status in [400, 422] {
        let mock = approval_server(422, status);
        let output = run(&p, &mock, &["cr", "scenarios", "upload", "qa.md", "--json"]);
        assert_eq!(output.status.code(), Some(1), "{status}");
        assert_eq!(uploads(&mock).len(), 2, "{status}");
        let shown = format!("{}{}", stdout(&output), stderr(&output));
        let error = last_event(&output);
        assert_eq!(error["type"], "error", "{shown}");
        let message = error["message"].as_str().unwrap();
        assert!(message.contains(&format!("HTTP {status}")), "{message}");
        assert!(
            message.contains(&format!("{{\"content\":[\"refused {status}\"]}}")),
            "the second refusal is the error: {message}"
        );
        assert!(
            message.starts_with(
                "the server refused qa.md with approval \"change\" and again without it, so the set is not stored; fix what the server's errors name and upload it again: "
            ),
            "{message}"
        );
        assert!(!shown.contains("server_unsupported"), "{shown}");
    }

    let mock = approval_server(422, 503);
    let output = run(&p, &mock, &["cr", "scenarios", "upload", "qa.md", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(uploads(&mock).len(), 2);
    let message = last_event(&output)["message"].as_str().unwrap().to_owned();
    assert!(message.contains("HTTP 503"), "{message}");
    assert!(
        !message.contains("not stored"),
        "a retry that did not get a refusal may have stored the set: {message}"
    );

    let mock = approval_server(201, 422);
    let output = run(
        &p,
        &mock,
        &["cr", "scenarios", "upload", "qa.md", "-n", "8"],
    );
    assert_eq!(output.status.code(), Some(1));
    let sent = uploads(&mock);
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].get("approval"), None);

    // A diff set to a change request linked to a change sends no approval,
    // so its 400 or 422 is not retried either.
    let head = git(&p, &["rev-parse", "--short", "HEAD"]);
    let diff_set = format!("---\nformat: qa-scenarios/2\nsource: diff\nbranch: \"feat/login\"\nbase: \"main\"\nrevision: \"{head}\"\nreview: \"7\"\nscenarios:\n  - {{id: 1, name: Sign in, priority: must}}\nregressions: []\n---\n# QA: feat/login\n\n## Scenarios\n\n### 1. Sign in (Must)\n\n1. Click **Sign in**.\n");
    std::fs::write(p.dir.join("qa-diff.md"), &diff_set).unwrap();
    for status in [400, 422] {
        let mock = approval_server(201, status);
        let output = run(&p, &mock, &["cr", "scenarios", "upload", "qa-diff.md"]);
        assert_eq!(output.status.code(), Some(1), "{status}");
        let posts: Vec<_> = mock
            .requests()
            .into_iter()
            .filter(|r| r.method == "POST")
            .collect();
        assert_eq!(posts.len(), 1, "{status}");
        assert!(
            posts[0].path.ends_with("/7/scenario-sets"),
            "{}",
            posts[0].path
        );
        assert_eq!(posts[0].json().get("approval"), None, "{status}");
        assert!(
            stderr(&output).contains(&format!("HTTP {status}")),
            "{status}: {}",
            stderr(&output)
        );
    }
}

/// A change request with only a diff set: the default set file, versions
/// with the baseline, a comparison from the baseline, and approve pointing
/// at the review.
#[test]
fn a_diff_only_change_request_uses_the_default_set_and_its_baseline() {
    let p = checkout();
    let head = git(&p, &["rev-parse", "--short", "HEAD"]);
    let set = format!("---\nformat: qa-scenarios/2\nsource: diff\nbranch: \"feat/login\"\nbase: \"main\"\nrevision: \"{head}\"\nreview: \"7\"\nscenarios:\n  - {{id: 1, name: Sign in, priority: must}}\nregressions: []\n---\n# QA: feat/login\n\n## Scenarios\n\n### 1. Sign in (Must)\n\n1. Click **Sign in**.\n");
    let dir = p.dir.join(".goodflows/change-requests/feat/login");
    let digest = sha256(set.as_bytes());
    let version = |n: u64, accepted: bool| {
        json!({"version": n, "digest": format!("{n}").repeat(64), "inserted_at": "2026-11-21T10:00:00Z",
               "approved": false, "accepted": accepted})
    };
    // v2 is accepted and v3 current: the baseline is v2, not v1 or v3.
    let sets = json!({"intent": {"current": null, "versions": []},
        "diff": {"current": {"source": "diff", "version": 3, "content": set}, "versions": [version(3, false), version(2, true), version(1, false)]}});
    let mut shown = sets.clone();
    shown["diff"]["baseline_version"] = json!(2);
    let mock = Mock::start(move |r, _| {
        let path = r
            .path
            .strip_prefix("/api/v1/projects/goodcases/change-requests")
            .unwrap();
        match (r.method.as_str(), path.split('?').next().unwrap()) {
            ("GET", "") if path.contains("state=draft") => {
                ok(json!({"data": [cr(7, "draft", None)], "next_cursor": null}))
            }
            ("GET", "") => ok(json!({"data": [], "next_cursor": null})),
            ("GET", "/7/scenario-sets") => ok(json!({"data": sets})),
            ("GET", "/7/verdict") => ok(json!({"data": {"state": "needs_review",
                "scenarios": {"intent": null, "diff": {"version": 3, "baseline_version": 2}}}})),
            ("GET", "/7/scenario-sets/diff/compare") => ok(json!({"data": {"source": "diff",
                "from": if path.contains("from=1") { 1 } else if path.contains("from=2") { 2 } else { 0 },
                "to": 3, "changes": []}})),
            ("POST", "/7/scenario-sets") => created(
                json!({"data": {"version": 3, "digest": r.json()["content"].as_str().map(|c| sha256(c.as_bytes()))}}),
            ),
            _ => Reply::Status(404, vec![], String::new()),
        }
    });

    let path = last_event(&p.run(&["cr", "path", "--json"]));
    assert_eq!(
        path["scenarios_path"],
        ".goodflows/change-requests/feat/login/qa-scenarios.md"
    );
    assert_eq!(path["scenarios_exists"], false);
    let missing = run(&p, &mock, &["cr", "scenarios", "upload"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(
        stderr(&missing).contains("qa-scenarios.md"),
        "{}",
        stderr(&missing)
    );

    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("qa-scenarios.md"), &set).unwrap();
    let output = run(&p, &mock, &["cr", "scenarios", "upload", "--json"]);
    success(&output);
    assert_eq!(last_event(&output)["source"], "diff");
    assert_eq!(last_event(&output)["digest"], digest);
    let upload = mock.requests().pop().unwrap();
    assert_eq!(upload.json()["content"].as_str().unwrap(), set);

    let listed = stdout(&run(
        &p,
        &mock,
        &["cr", "scenarios", "list", "--source", "diff"],
    ));
    assert_eq!(
        listed,
        format!(
            "diff set of change request #7:\n  v3  {}  2026-11-21T10:00:00Z  current\n  v2  {}  2026-11-21T10:00:00Z  accepted, baseline\n  v1  {}  2026-11-21T10:00:00Z\n",
            "3".repeat(12),
            "2".repeat(12),
            "1".repeat(12)
        )
    );
    let listed = run(&p, &mock, &["cr", "scenarios", "list", "--json"]);
    success(&listed);
    assert_eq!(
        last_event(&listed),
        json!({"type": "scenario_sets", "schema_version": 1, "number": 7,
               "sources": ["intent", "diff"], "sets": shown})
    );

    let compared = run(&p, &mock, &["cr", "scenarios", "diff", "--source", "diff"]);
    success(&compared);
    assert!(mock
        .requests()
        .pop()
        .unwrap()
        .path
        .ends_with("/diff/compare?from=2"));
    assert!(stdout(&compared)
        .starts_with("diff set of change request #7: version 3 against 2 (the baseline)\n"));
    success(&run(
        &p,
        &mock,
        &["cr", "scenarios", "diff", "--source", "diff", "--from", "1"],
    ));
    assert!(mock
        .requests()
        .pop()
        .unwrap()
        .path
        .ends_with("/diff/compare?from=1"));

    let approve = run(&p, &mock, &["cr", "scenarios", "approve"]);
    assert_eq!(approve.status.code(), Some(1));
    assert!(
        stderr(&approve).contains("has only a diff set")
            && stderr(&approve).contains("goodflows cr review"),
        "{}",
        stderr(&approve)
    );
}

#[test]
fn a_run_folder_uploads_as_verify_run_with_its_artifacts() {
    let p = checkout();
    let head = git(&p, &["rev-parse", "HEAD"]);
    let set_sha = sha256(SET.as_bytes());
    let folder = p.dir.join(".verify/web/20261119T143000Z-a1b2c3d");
    std::fs::create_dir_all(folder.join("shots")).unwrap();
    std::fs::write(folder.join("scenarios.md"), SET).unwrap();
    std::fs::write(folder.join("shots/01.png"), b"png bytes").unwrap();
    std::fs::write(
        folder.join("run.md"),
        format!("---\nformat: \"verify-run-notes/1\"\nset: {{path: qa.md, sha256: {set_sha}}}\ncommit: {head}\nbranch: feat/login\ndirty: false\nstarted_at: 2026-11-19T14:30:00Z\nfinished_at: 2026-11-19T14:35:00Z\nresults:\n  - {{id: 1, result: passed, evidence: [.verify/web/20261119T143000Z-a1b2c3d/shots/01.png]}}\n  - {{id: 2, result: not_run, reason: No seed data}}\nfeatures:\n  - {{id: sign-in, entry_point: /login, result: passed}}\n---\n# Run\n"),
    )
    .unwrap();
    let url = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
    let base = url.clone();
    let mock = Mock::start(move |r, _| match (r.method.as_str(), r.path.as_str()) {
        ("POST", "/api/v1/projects/goodcases/verify-runs") => {
            let body = r.json();
            created(
                json!({"data": {"run_id": body["run_id"], "status": "uploading", "uploads": [{
                    "artifact_id": body["artifacts"][0]["id"],
                    "upload_url": format!("{}/bucket/obj-1?sig=x", base.lock().unwrap()),
                    "upload_headers": {"content-type": "image/png", "x-amz-checksum-sha256": "abc"},
                }]}}),
            )
        }
        ("PUT", _) => Reply::Status(200, vec![], String::new()),
        ("POST", p) if p.ends_with("/commit") => ok(json!({"data": {"status": "final"}})),
        _ => ok(json!({"data": [], "next_cursor": null})),
    });
    *url.lock().unwrap() = mock.url.clone();
    let output = run(
        &p,
        &mock,
        &[
            "cr",
            "runs",
            "upload",
            ".verify/web/20261119T143000Z-a1b2c3d",
            "--json",
        ],
    );
    success(&output);
    let requests = mock.requests();
    let document = requests[0].json();
    assert_eq!(document["format"], "verify-run/1");
    assert_eq!(
        document["scenario_set"],
        json!({"digest": sha256(SET.as_bytes()), "source": "intent"})
    );
    assert_eq!(
        document["source"],
        json!({"commit": head, "branch": "feat/login", "dirty": false, "changed_files": []})
    );
    assert_eq!(
        document["results"],
        json!([
            {"id": "1", "result": "passed", "failed_step": null, "reason": null, "evidence": ["shots-01.png"]},
            {"id": "2", "result": "not_run", "failed_step": null, "reason": "No seed data", "evidence": []},
        ])
    );
    assert_eq!(
        document["artifacts"],
        json!([{"id": "shots-01.png", "path": "shots/01.png", "content_type": "image/png", "size": 9, "sha256": sha256(b"png bytes")}])
    );
    assert_eq!(
        document["features"],
        json!([{"id": "sign-in", "entry_point": "/login", "result": "passed"}])
    );
    let run_id = document["run_id"].as_str().unwrap();
    let put = &requests[1];
    assert_eq!(
        (put.method.as_str(), put.path.as_str()),
        ("PUT", "/bucket/obj-1?sig=x")
    );
    assert_eq!(put.body, b"png bytes");
    assert_eq!(put.headers["x-amz-checksum-sha256"], "abc");
    assert!(
        !put.headers.contains_key("authorization"),
        "the API key never goes to the object store"
    );
    assert_eq!(
        requests[2].path,
        format!("/api/v1/projects/goodcases/verify-runs/{run_id}/commit")
    );
    let event = last_event(&output);
    assert_eq!(event["status"], "final");
    assert_eq!(
        event["results"],
        json!({"passed": 1, "failed": 0, "not_run": 1})
    );

    // The same folder is the same run.
    let again = run(
        &p,
        &Mock::start(|r, _| match r.method.as_str() {
            "GET" => ok(json!({"data": [], "next_cursor": null})),
            _ => ok(json!({"data": {"status": "final"}})),
        }),
        &[
            "cr",
            "runs",
            "upload",
            ".verify/web/20261119T143000Z-a1b2c3d",
            "--json",
        ],
    );
    success(&again);
    assert_eq!(last_event(&again)["run_id"], run_id);

    // A result missing for a scenario of the set is refused locally.
    std::fs::write(folder.join("run.md"), format!("---\nformat: \"verify-run-notes/1\"\nset: {{path: qa.md, sha256: {set_sha}}}\ncommit: {head}\ndirty: false\nstarted_at: 2026-11-19T14:30:00Z\nfinished_at: 2026-11-19T14:35:00Z\nresults:\n  - {{id: 1, result: passed}}\n---\n")).unwrap();
    let partial = run(
        &p,
        &mock,
        &[
            "cr",
            "runs",
            "upload",
            ".verify/web/20261119T143000Z-a1b2c3d",
        ],
    );
    assert_eq!(partial.status.code(), Some(1));
    assert!(
        stderr(&partial).contains("missing: 2"),
        "{}",
        stderr(&partial)
    );

    // A stated set digest must be scenarios.md's.
    let notes = std::fs::read_to_string(folder.join("run.md")).unwrap();
    std::fs::write(
        folder.join("run.md"),
        notes.replace(&set_sha, &"0".repeat(64)),
    )
    .unwrap();
    let changed = run(
        &p,
        &mock,
        &[
            "cr",
            "runs",
            "upload",
            ".verify/web/20261119T143000Z-a1b2c3d",
        ],
    );
    assert_eq!(changed.status.code(), Some(1));
    assert!(
        stderr(&changed).contains("copy of the set changed"),
        "{}",
        stderr(&changed)
    );
}

#[test]
fn features_affected_combines_maps_and_all_local_changes_since_the_merge_base() {
    use std::fs::{create_dir_all, remove_file, write};
    let p = Project::new("");
    remove_file(p.dir.join("goodflows.toml")).unwrap();
    git(&p, &["init", "-q", "-b", "main"]);
    for dir in ["one", "two", "src/sub", "lib"] {
        create_dir_all(p.dir.join(dir)).unwrap();
    }
    write(
        p.dir.join("one/a.md"),
        "---\npaths: ['src/**/*.js', 'src/a.js']\n---\n",
    )
    .unwrap();
    write(p.dir.join("two/b.md"), "---\npaths: ['src/?.js']\n---\n").unwrap();
    write(p.dir.join(".gitignore"), "cache.tmp\n").unwrap();
    for path in ["src/a.js", "src/b.js", "src/sub/d.js"] {
        write(p.dir.join(path), path).unwrap();
    }
    git(&p, &["add", "."]);
    git(&p, &["commit", "-qm", "base"]);
    git(&p, &["branch", "topic"]);
    write(p.dir.join("src/z.js"), "main only").unwrap();
    git(&p, &["add", "."]);
    git(&p, &["commit", "-qm", "advance main"]);
    git(&p, &["checkout", "-q", "topic"]);
    write(p.dir.join("src/a.js"), "changed").unwrap();
    git(&p, &["commit", "-qam", "topic only"]);
    git(&p, &["mv", "src/b.js", "lib/b.js"]);
    remove_file(p.dir.join("src/sub/d.js")).unwrap();
    write(p.dir.join("src/.js"), "zero").unwrap();
    write(p.dir.join("src/ab.js"), "two").unwrap();
    write(p.dir.join("new.txt"), "new").unwrap();
    write(p.dir.join("cache.tmp"), "ignored").unwrap();

    let args = [
        "features", "affected", "--base", "main", "--dir", "one", "--dir", "two",
    ];
    let result = p.command().args(args).arg("--json").output().unwrap();
    success(&result);
    let event = last_event(&result);
    assert_eq!(event["type"], "features_affected");
    assert_eq!(
        event["affected"],
        json!([
            {"id":"a", "file":"one/a.md", "paths":["src/.js", "src/a.js", "src/ab.js", "src/b.js", "src/sub/d.js"]},
            {"id":"b", "file":"two/b.md", "paths":["src/a.js", "src/b.js"]}
        ])
    );
    assert_eq!(event["unmapped"], json!(["lib/b.js", "new.txt"]));
    let result = p.run(&args);
    success(&result);
    assert_eq!(
        stdout(&result).trim(),
        "Affected features:
a (one/a.md)
  src/.js
  src/a.js
  src/ab.js
  src/b.js
  src/sub/d.js
b (two/b.md)
  src/a.js
  src/b.js
Unmapped paths:
  lib/b.js
  new.txt"
    );
}

#[test]
fn features_affected_distinguishes_empty_and_unmapped_from_failed_analysis() {
    let p = Project::new("");
    std::fs::remove_file(p.dir.join("goodflows.toml")).unwrap();
    git(&p, &["init", "-q", "-b", "main"]);
    let dir = p.dir.join(".agents/skills/verify-web/features");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.md"), "---\npaths: ['src/*.js']\n---\n").unwrap();
    git(&p, &["add", "."]);
    git(&p, &["commit", "-qm", "map"]);
    let affected = |args: &[&str], code| {
        let result = p
            .command()
            .args(["features", "affected", "--json"])
            .args(args)
            .output()
            .unwrap();
        assert_eq!(result.status.code(), Some(code), "{result:?}");
        let event: Value = serde_json::from_str(&stdout(&result)).unwrap();
        assert_eq!(
            event["type"],
            if code == 0 {
                "features_affected"
            } else {
                "error"
            }
        );
        event
    };
    let head = &["--base", "HEAD"];
    let clean = affected(head, 0);
    assert_eq!(clean["affected"], json!([]));
    assert_eq!(clean["unmapped"], json!([]));
    std::fs::write(p.dir.join("new.txt"), "new").unwrap();
    let unmatched = affected(head, 0);
    assert_eq!(unmatched["affected"], json!([]));
    assert_eq!(unmatched["unmapped"], json!(["new.txt"]));
    assert!(affected(&[], 2)["message"]
        .as_str()
        .unwrap()
        .contains("pass --base REF"));
    let absent = affected(&["--base", "absent"], 1);
    let message = absent["message"].as_str().unwrap();
    assert!(message.contains("absent") && message.contains("fetch it or pass a local commit"));
    let extra = dir.join("extra.md");
    std::fs::write(&extra, "---\nid: a\npaths: [other/**]\n---\n").unwrap();
    assert!(affected(head, 1)["message"]
        .as_str()
        .unwrap()
        .contains("give each file its own id"));
    for glob in ["a**", "src/[ab]", "/absolute", ""] {
        std::fs::write(&extra, format!("---\npaths: ['{glob}']\n---\n")).unwrap();
        let error = affected(head, 1);
        let message = error["message"].as_str().unwrap();
        assert!(
            message.contains("extra.md")
                && message.contains(&format!("unsupported glob '{glob}'"))
                && message.contains("use a relative path"),
            "{message}"
        );
    }
}

#[test]
fn features_sync_uploads_feature_files_with_paths() {
    let p = checkout();
    let dir = p.dir.join(".agents/skills/verify-web/features");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("README.md"), "# Features\n").unwrap();
    std::fs::write(
        dir.join("sign-in.md"),
        "---\npaths: [\"lib/login/**\", \"lib/session.ex\"]\n---\n# Sign in\n",
    )
    .unwrap();
    std::fs::write(dir.join("api-keys.md"), "# API keys\n").unwrap();
    // Anchors and aliases are plain YAML here.
    std::fs::write(
        dir.join("mobile.md"),
        "---\nmetadata: {1: &name app, false: &label \"  App  \", globs: &paths [app/**]}\nid: *name\ntitle: *label\npaths: *paths\n---\n# Ignored\n",
    )
    .unwrap();
    let mock = Mock::start(|_, _| created(json!({"data": {"version": 4}})));
    let output = run(&p, &mock, &["features", "sync", "--json"]);
    success(&output);
    let request = mock.requests().pop().unwrap();
    assert_eq!(request.path, "/api/v1/projects/goodcases/feature-index");
    assert_eq!(
        request.json(),
        json!({"features": [
            {"id": "app", "title": "App", "paths": ["app/**"]},
            {"id": "sign-in", "title": "Sign in", "paths": ["lib/login/**", "lib/session.ex"]}]})
    );
    let event = last_event(&output);
    assert_eq!(event["version"], 4);
    assert_eq!(event["skipped"], json!(["api-keys"]));
    assert_eq!(event["dir"], dir.display().to_string());
    assert_eq!(event["dirs"], json!([dir.display().to_string()]));

    std::fs::create_dir_all(p.dir.join(".claude/skills/verify-api/features")).unwrap();
    let several = run(&p, &mock, &["features", "sync"]);
    assert_eq!(several.status.code(), Some(1));
    assert!(
        stderr(&several).contains("found several feature directories"),
        "{}",
        stderr(&several)
    );
    assert_eq!(mock.requests().len(), 1, "the refused sync sent a request");
}

#[test]
fn features_sync_reads_every_dir_as_one_index() {
    let p = checkout();
    let upstream = p.dir.join(".claude/skills/verify-goodbase/features");
    let product = p.dir.join("app/apps/shop/verify");
    std::fs::create_dir_all(&upstream).unwrap();
    std::fs::create_dir_all(&product).unwrap();
    std::fs::write(
        product.join("orders.md"),
        "---\npaths: [lib/orders/**]\n---\n# Orders\n",
    )
    .unwrap();
    std::fs::write(
        upstream.join("members.md"),
        "---\npaths: [lib/members/**]\n---\n# Members\n",
    )
    .unwrap();
    let mock = Mock::start(|_, _| created(json!({"data": {"version": 2}})));
    let (u, s) = (
        upstream.display().to_string(),
        product.display().to_string(),
    );
    let s_again = p
        .dir
        .join("app/apps/shop/../shop/verify")
        .display()
        .to_string();
    let both = [
        "features", "sync", "--json", "--dir", &s, "--dir", &u, "--dir", &s_again,
    ];
    let output = run(&p, &mock, &both);
    success(&output);
    assert_eq!(
        mock.requests().pop().unwrap().json(),
        json!({"features": [
            {"id": "orders", "title": "Orders", "paths": ["lib/orders/**"]},
            {"id": "members", "title": "Members", "paths": ["lib/members/**"]}
        ]})
    );
    let event = last_event(&output);
    assert_eq!(event["dirs"], json!([s, u]));
    assert!(event.get("dir").is_none(), "{event}");

    std::fs::write(
        product.join("members.md"),
        "---\npaths: [lib/shop/members/**]\n---\n",
    )
    .unwrap();
    let validate = run(
        &p,
        &mock,
        &["features", "validate", "--json", "--dir", &u, "--dir", &s],
    );
    assert_eq!(validate.status.code(), Some(1), "{}", stderr(&validate));
    assert_eq!(
        last_event(&validate)["errors"],
        json!([format!(
            "feature id members is used by {} and {}; give each file its own id",
            upstream.join("members.md").display(),
            product.join("members.md").display()
        )])
    );
    let reversed = run(
        &p,
        &mock,
        &["features", "validate", "--json", "--dir", &s, "--dir", &u],
    );
    assert_eq!(
        last_event(&reversed)["errors"],
        json!([format!(
            "feature id members is used by {} and {}; give each file its own id",
            product.join("members.md").display(),
            upstream.join("members.md").display()
        )])
    );
    let sync = run(&p, &mock, &["features", "sync", "--dir", &u, "--dir", &s]);
    assert_eq!(sync.status.code(), Some(1));
    assert!(
        stderr(&sync).contains("feature id members is used by"),
        "{}",
        stderr(&sync)
    );
    assert_eq!(mock.requests().len(), 1, "the refused sync sent a request");
}

#[cfg(unix)]
#[test]
fn features_sync_refuses_an_unreadable_file_in_another_dir() {
    let p = checkout();
    let good = p.dir.join("good");
    let product = p.dir.join("product");
    std::fs::create_dir_all(&good).unwrap();
    std::fs::create_dir_all(&product).unwrap();
    std::fs::write(good.join("orders.md"), "---\npaths: [lib/orders/**]\n---\n").unwrap();
    std::os::unix::fs::symlink(p.dir.join("gone.md"), product.join("shop.md")).unwrap();
    let mock = Mock::start(|_, _| created(json!({"data": {"version": 1}})));
    let (g, s) = (good.display().to_string(), product.display().to_string());
    let sync = run(&p, &mock, &["features", "sync", "--dir", &g, "--dir", &s]);
    assert_eq!(sync.status.code(), Some(1), "{}", stderr(&sync));
    let shop = product.join("shop.md").display().to_string();
    assert!(
        stderr(&sync).contains(&format!("could not read {shop}: ")),
        "{}",
        stderr(&sync)
    );
    assert!(
        stderr(&sync).contains("; fix or remove the file"),
        "{}",
        stderr(&sync)
    );
    assert!(
        mock.requests().is_empty(),
        "the refused sync sent a request"
    );

    std::fs::remove_file(product.join("shop.md")).unwrap();
    let socket = product.join("s.md");
    let _listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let sync = run(&p, &mock, &["features", "sync", "--dir", &g, "--dir", &s]);
    assert_eq!(sync.status.code(), Some(1), "{}", stderr(&sync));
    assert!(
        stderr(&sync).contains(&format!(
            "could not read {}: not a regular file; fix or remove the file",
            socket.display()
        )),
        "{}",
        stderr(&sync)
    );
    assert!(
        mock.requests().is_empty(),
        "the refused sync sent a request"
    );
}

#[test]
fn features_validate_lists_a_missing_dir_with_the_other_problems() {
    let p = checkout();
    let good = p.dir.join("good");
    std::fs::create_dir_all(&good).unwrap();
    std::fs::write(good.join("orders.md"), "---\npaths: [lib/orders/**]\n---\n").unwrap();
    std::fs::write(good.join("bad.md"), "---\nid: [x]\n---\n").unwrap();
    let missing = p.dir.join("missing");
    let mock = Mock::start(|_, _| created(json!({"data": {"version": 1}})));
    let (g, m) = (good.display().to_string(), missing.display().to_string());
    let validate = run(
        &p,
        &mock,
        &["features", "validate", "--json", "--dir", &g, "--dir", &m],
    );
    assert_eq!(validate.status.code(), Some(1), "{}", stderr(&validate));
    let event = last_event(&validate);
    let errors = event["errors"].as_array().unwrap();
    assert_eq!(errors.len(), 1, "{event}");
    assert!(
        errors[0]
            .as_str()
            .unwrap()
            .starts_with(&format!("could not read {m}: ")),
        "{event}"
    );
    assert!(
        errors[0]
            .as_str()
            .unwrap()
            .ends_with("; check that the directory exists and can be read"),
        "{event}"
    );
    assert_eq!(
        event["files"][0]["file"],
        good.join("bad.md").display().to_string()
    );
    assert_eq!(event["files"][0]["ok"], false);
    let text = run(
        &p,
        &mock,
        &["features", "validate", "--dir", &g, "--dir", &m],
    );
    assert_eq!(text.status.code(), Some(1));
    let out = String::from_utf8_lossy(&text.stdout);
    assert!(
        out.contains(&format!("error: could not read {m}: ")),
        "{out}"
    );
    assert!(
        out.contains("2 checked: 1 ok, 1 failed; the files together have errors"),
        "{out}"
    );
    let sync = run(&p, &mock, &["features", "sync", "--dir", &g, "--dir", &m]);
    assert_eq!(sync.status.code(), Some(1));
    assert!(
        mock.requests().is_empty(),
        "the refused sync sent a request"
    );

    // Only a missing directory: its problem alone, no "has paths" problem.
    let only = run(&p, &mock, &["features", "validate", "--json", "--dir", &m]);
    assert_eq!(only.status.code(), Some(1), "{}", stderr(&only));
    let errors = last_event(&only)["errors"].clone();
    assert_eq!(errors.as_array().unwrap().len(), 1, "{errors}");
    assert!(
        errors[0]
            .as_str()
            .unwrap()
            .starts_with(&format!("could not read {m}: ")),
        "{errors}"
    );

    // sync reports the problems without an API key.
    let sync = p
        .command()
        .args(["features", "sync", "--dir", &g, "--dir", &m])
        .env_remove("GOODFLOWS_API_KEY")
        .output()
        .unwrap();
    assert_eq!(sync.status.code(), Some(1), "{}", stderr(&sync));
    assert!(
        stderr(&sync).contains(&format!("could not read {m}: ")),
        "{}",
        stderr(&sync)
    );
}

#[test]
fn defect_sends_its_ticket_and_severity() {
    let p = checkout();
    let mock = Mock::start(|_, _| created(json!({"data": {"id": "d1"}})));
    let output = run(
        &p,
        &mock,
        &[
            "cr",
            "defect",
            "--commit",
            "HEAD",
            "--ticket",
            "GOO-400",
            "--severity",
            "high",
        ],
    );
    success(&output);
    let request = mock.requests().pop().unwrap();
    assert_eq!(request.path, "/api/v1/projects/goodcases/defects");
    assert_eq!(
        request.json(),
        json!({"commit": git(&p, &["rev-parse", "HEAD"]), "ticket": "GOO-400", "severity": "high"})
    );

    // A defect of a change request.
    let args = ["cr", "defect", "--number=7"];
    let text = run(&p, &mock, &args);
    success(&text);
    assert_eq!(stdout(&text), "id: d1\n");
    assert_eq!(
        mock.requests().pop().unwrap().json(),
        json!({"change_request": 7})
    );
    let output = run(&p, &mock, &[&args[..], &["--json"]].concat());
    assert_eq!(
        last_event(&output),
        json!({"type": "defect", "schema_version": 1, "defect": {"id": "d1"}})
    );
}

#[test]
fn parent_clear_deletes_the_parent() {
    let p = checkout();
    let mock = Mock::start(|_, _| ok(json!({"data": cr(7, "open", None)})));
    let output = run(&p, &mock, &["cr", "parent", "--clear", "-n", "7"]);
    success(&output);
    assert!(
        stdout(&output).starts_with("#7 open"),
        "{}",
        stdout(&output)
    );
    assert_eq!(calls(&mock), [format!("DELETE {QUEUE}/7/parent")]);
}

#[test]
fn tasks_done_marks_a_task_of_the_given_change_request() {
    let p = checkout();
    for args in [
        &["cr", "tasks", "done", "5b1f", "-n", "42"][..],
        &["cr", "tasks", "-n", "42", "done", "5b1f"],
    ] {
        let mock = Mock::start(|_, _| ok(json!({"data": {"id": "5b1f", "state": "done"}})));
        success(&run(&p, &mock, args));
        let requests = mock.requests();
        assert_eq!(requests.len(), 1, "{args:?}: no branch lookup with -n");
        assert_eq!(requests[0].method, "POST");
        assert_eq!(
            requests[0].path, "/api/v1/projects/goodcases/change-requests/42/tasks/5b1f/done",
            "{args:?}"
        );
    }

    let task = json!({"id": "5b1f", "number": 42, "item_id": "one_way_door:3f2a", "kind": "one_way_door",
        "answer": "request_change", "note": "Check rollback", "state": "open"});
    let mut done = task.clone();
    done["state"] = json!("done");
    let (listed, marked) = (task.clone(), done.clone());
    let mock = Mock::start(move |r: &Request, _| match r.method.as_str() {
        "GET" => ok(json!({"data": [listed]})),
        _ => ok(json!({"data": marked})),
    });
    let output = run(&p, &mock, &["cr", "tasks", "-n", "42", "--json"]);
    success(&output);
    assert_eq!(calls(&mock), [format!("GET {QUEUE}/42/tasks")]);
    assert_eq!(
        last_event(&output),
        json!({"type": "change_request_tasks", "schema_version": 1, "number": 42, "tasks": [task]})
    );
    let text = stdout(&run(&p, &mock, &["cr", "tasks", "-n", "42"]));
    assert!(
        text.contains("[open] 5b1f") && text.contains("Check rollback"),
        "{text}"
    );
    let args = ["cr", "tasks", "done", "5b1f", "-n", "42", "--json"];
    assert_eq!(
        last_event(&run(&p, &mock, &args)),
        json!({"type": "change_request_task", "schema_version": 1, "task": done})
    );
}

#[test]
fn cr_validate_lists_every_problem_in_each_file_without_config_or_server() {
    let p = checkout();
    std::fs::remove_file(p.dir.join("goodflows.toml")).unwrap();
    let head = git(&p, &["rev-parse", "HEAD"]);
    let validate = |args: &[&str]| {
        p.command()
            .args(["cr", "validate", "--json"])
            .args(args)
            .output()
            .unwrap()
    };
    let dir = p.dir.join(".goodflows/change-requests/feat/login");
    std::fs::create_dir_all(&dir).unwrap();
    // Three problems in the claims file, and a set whose scenarios are
    // both listed twice and missing a section.
    std::fs::write(
        dir.join("cr.md"),
        "---\nformat: change-claims/1\ncr: 0\n---\n# Add login\n",
    )
    .unwrap();
    let change = p.dir.join("goodflows/changes/add-login");
    std::fs::create_dir_all(&change).unwrap();
    std::fs::write(
        change.join("qa-scenarios.md"),
        "---\nformat: qa-scenarios/2\nsource: intent\nscenarios:\n  - {id: 1}\n  - {id: 2}\n---\n## Scenarios\n### 1. A\n### 1. Again\n",
    )
    .unwrap();
    let output = validate(&[]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let event = last_event(&output);
    assert_eq!(
        event["files"][0]["file"],
        ".goodflows/change-requests/feat/login/cr.md"
    );
    assert_eq!(event["files"][0]["kind"], "claims");
    assert_eq!(
        event["files"][0]["errors"],
        json!([
            ".goodflows/change-requests/feat/login/cr.md: format must be change-claims/2",
            ".goodflows/change-requests/feat/login/cr.md: cr must be a change request number or null",
            ".goodflows/change-requests/feat/login/cr.md: head must be the commit the claims describe",
        ])
    );
    assert_eq!(
        event["files"][1]["errors"],
        json!([
            "goodflows/changes/add-login/qa-scenarios.md: scenario 1 has more than one heading",
            "goodflows/changes/add-login/qa-scenarios.md: scenario 2 has no \"### 2. <name>\" heading under ## Scenarios",
        ])
    );

    // Valid claims for another head pass with a warning; cr open could not
    // fill in claims without a cr: line.
    std::fs::write(
        dir.join("cr.md"),
        "---\nformat: change-claims/2\ncr: 4\nhead: abc\ndoor: two_way\ndoor_reason: r\nreach: r\nsafe_because:\n  - {fact: f, location: a:1, proof: stated}\nleft_open: []\nquestions: []\ndecisions: []\n---\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("other.md"),
        format!("---\nformat: change-claims/2\nhead: {head}\n---\n# T\n"),
    )
    .unwrap();
    let output = validate(&[
        ".goodflows/change-requests/feat/login/cr.md",
        ".goodflows/change-requests/feat/login/other.md",
    ]);
    assert_eq!(output.status.code(), Some(1));
    let files = last_event(&output)["files"].clone();
    assert_eq!(files[0]["ok"], true);
    assert_eq!(
        files[0]["warnings"],
        json!([format!(".goodflows/change-requests/feat/login/cr.md: head is abc but HEAD is {head}; cr claims uploads claims only for HEAD")])
    );
    assert_eq!(
        files[1]["errors"],
        json!([".goodflows/change-requests/feat/login/other.md: the front matter needs a top-level cr: null line for cr open to fill in"])
    );
    let output = validate(&[".goodflows/change-requests/feat/login/cr.md"]);
    success(&output);
}

#[test]
fn features_validate_and_sync_refuse_the_same_files() {
    let p = checkout();
    let dir = p.dir.join(".agents/skills/verify-web/features");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.md"), "---\nid: login\npaths: [lib/a]\n---\n").unwrap();
    std::fs::write(dir.join("b.md"), "---\nid: login\npaths: [lib/b]\n---\n").unwrap();
    std::fs::write(
        dir.join("c.md"),
        "---\nid: [x]\ntitle: 7\npaths: lib/**\n---\n",
    )
    .unwrap();
    std::fs::write(dir.join("d.md"), "# No paths\n").unwrap();
    std::fs::write(dir.join("e.md"), "---\n- not a mapping\n---\n").unwrap();
    std::fs::write(dir.join("f.md"), "---\npaths: [1.5]\n---\n").unwrap();
    let mock = Mock::start(|_, _| created(json!({"data": {"version": 1}})));
    let output = run(&p, &mock, &["features", "validate", "--json"]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let event = last_event(&output);
    let c = dir.join("c.md").display().to_string();
    assert_eq!(
        event["files"][2]["errors"],
        json!([
            format!("{c}: id must be a nonempty string"),
            format!("{c}: title must be a string"),
            format!("{c}: paths must be a list of globs")
        ])
    );
    let text = stdout(&run(&p, &mock, &["features", "validate"]));
    for (name, error) in [
        ("c.md", "id must be a nonempty string"),
        ("e.md", "the front matter is not a YAML mapping"),
        (
            "f.md",
            "unsupported front matter: only integer numbers are supported",
        ),
    ] {
        let file = dir.join(name).display().to_string();
        let lines = format!("failed {file}\n  error: {file}: {error}\n");
        assert!(text.contains(&lines), "{lines}: {text}");
    }
    assert_eq!(event["files"][3]["ok"], true);
    assert_eq!(event["skipped"], json!(["d"]));
    assert_eq!(
        event["errors"],
        json!([format!(
            "feature id login is used by {} and {}; give each file its own id",
            dir.join("a.md").display(),
            dir.join("b.md").display()
        )])
    );
    let sync = run(&p, &mock, &["features", "sync"]);
    assert_eq!(sync.status.code(), Some(1));
    assert!(
        stderr(&sync).contains("feature id login is used by"),
        "{}",
        stderr(&sync)
    );
    assert!(mock.requests().is_empty());

    std::fs::write(dir.join("b.md"), "---\nid: 007\npaths: [lib/b]\n---\n").unwrap();
    for name in ["c.md", "e.md", "f.md"] {
        std::fs::remove_file(dir.join(name)).unwrap();
    }
    success(&run(&p, &mock, &["features", "sync"]));
    assert_eq!(mock.requests().len(), 1);
    // Validation needs no goodflows.toml.
    std::fs::remove_file(p.dir.join("goodflows.toml")).unwrap();
    let output = p.run(&["features", "validate", "--json"]);
    success(&output);
    let event = last_event(&output);
    assert_eq!(event["type"], "feature_validation");
    assert_eq!(event["ok"], true);
    assert_eq!(event["features"], json!(["login", "007"]));
    assert_eq!(event["skipped"], json!(["d"]));
    assert_eq!(event["files"][0]["warnings"], json!([]));
    assert_eq!(event["files"][2]["warnings"].as_array().unwrap().len(), 1);

    // With no paths left, sync must not replace the index with an empty one.
    std::fs::write(p.dir.join("goodflows.toml"), CONFIG).unwrap();
    for name in ["a.md", "b.md"] {
        std::fs::remove_file(dir.join(name)).unwrap();
    }
    for command in ["sync", "validate"] {
        let output = run(&p, &mock, &["features", command, "--json"]);
        assert_eq!(output.status.code(), Some(1), "{command}");
        assert!(
            stdout(&output).contains("nothing to sync"),
            "{command}: {}",
            stdout(&output)
        );
    }
    assert_eq!(mock.requests().len(), 1, "the refused sync sent a request");
}

#[test]
fn features_sync_refuses_unsafe_yaml_without_quoting_it() {
    let p = checkout();
    let dir = p.dir.join(".agents/skills/verify-web/features");
    std::fs::create_dir_all(&dir).unwrap();
    let mock = Mock::start(|_, _| created(json!({"data": {"version": 1}})));
    let bomb = format!("&item x\nagain: [{}]", "*item,".repeat(10001));
    for (links, problem) in [
        ("[unfinished", "not valid YAML"),
        ("*missing", "unknown anchor"),
        ("{x: 1, \"x\": 2}", "duplicate"),
        ("{true: 1, \"true\": 2}", "duplicate key"),
        ("&loop [*loop]", "expansion limit"),
        (bomb.as_str(), "expansion limit"),
        ("!custom value", "YAML tags are not supported"),
        (
            "{threads: [{\"sig=private\": 1, \"sig=private\": 2}]}",
            "duplicate",
        ),
    ] {
        let text = format!("---\npaths: [lib/**]\nlinks: {links}\n---\n");
        std::fs::write(dir.join("a.md"), text).unwrap();
        let message = failure_message(&p, &mock, &["features", "sync"]);
        assert!(message.contains(problem), "{problem}: {message}");
        assert!(!message.contains("sig=private"), "{message}");
    }
    assert!(mock.requests().is_empty());
}

#[test]
fn policy_set_sends_the_toml_file_as_json_after_the_current_version() {
    let p = checkout();
    std::fs::write(
        p.dir.join("policy.toml"),
        "[evidence]\nrequired_workflows = [\"ci\"]\n\n[[paths]]\nglob = \"app/priv/**\"\noutcome = \"needs_review\"\n",
    )
    .unwrap();
    let mock = Mock::start(|r, _| match r.method.as_str() {
        "GET" => ok(json!({"data": {"version": 3}})),
        _ => created(
            json!({"data": {"version": 4, "previous_version": 3, "policy": r.json()["policy"]}}),
        ),
    });
    let output = run(
        &p,
        &mock,
        &[
            "policy",
            "set",
            "policy.toml",
            "--note",
            "Require ci",
            "--json",
        ],
    );
    success(&output);
    let write = mock.requests().pop().unwrap();
    assert_eq!(
        (write.method.as_str(), write.path.as_str()),
        ("PUT", "/api/v1/projects/goodcases/review-policy")
    );
    assert_eq!(
        write.json(),
        json!({"previous_version": 3, "note": "Require ci", "policy": {
            "format": "review-policy/1",
            "evidence": {"required_workflows": ["ci"]},
            "paths": [{"glob": "app/priv/**", "outcome": "needs_review"}]}})
    );
    assert_eq!(last_event(&output)["written"], true);

    let sent = mock.requests().len();
    std::fs::write(p.dir.join("policy.toml"), "[invalid").unwrap();
    let message = failure_message(&p, &mock, &["policy", "set", "policy.toml"]);
    assert!(
        message.contains("policy.toml is not valid TOML"),
        "{message}"
    );
    assert_eq!(mock.requests().len(), sent, "nothing was sent");
}

#[test]
fn policy_history_pages_and_lists_versions() {
    let p = checkout();
    let versions = json!([{"version": 3, "previous_version": 2, "note": "Require ci",
        "inserted_at": "2026-12-28T00:00:00Z", "written_by": {"user_id": "u1"}}]);
    let reply = json!({"data": versions, "next_cursor": "next"});
    let mock = Mock::start(move |_, _| ok(reply.clone()));
    let history = ["policy", "history", "--limit"];
    let args = [&history[..], &["5", "--cursor=a+b&c", "--json"]].concat();
    let output = run(&p, &mock, &args);
    success(&output);
    assert_eq!(
        last_event(&output),
        json!({"type": "review_policy_versions", "schema_version": 1, "versions": versions,
               "next_cursor": "next"})
    );
    assert_eq!(
        calls(&mock),
        ["GET /api/v1/projects/goodcases/review-policy/versions?limit=5&cursor=a%2Bb%26c"]
    );
    assert_eq!(
        stdout(&run(&p, &mock, &["policy", "history"])),
        "v3  2026-12-28T00:00:00Z  u1  Require ci\nnext cursor: next\n"
    );
    let over = run(&p, &mock, &[&history[..], &["201"]].concat());
    assert_eq!(over.status.code(), Some(2));
    assert_eq!(mock.requests().len(), 2);
}

#[test]
fn claims_path_follows_the_branch_or_the_detached_head() {
    let p = checkout();
    let output = p.run(&["cr", "path", "--json"]);
    success(&output);
    assert_eq!(
        last_event(&output)["path"],
        ".goodflows/change-requests/feat/login/cr.md"
    );
    git(&p, &["checkout", "-q", "--detach"]);
    let short = git(&p, &["rev-parse", "--short", "HEAD"]);
    let output = p.run(&["cr", "path", "--json"]);
    success(&output);
    assert_eq!(
        last_event(&output)["path"],
        format!(".goodflows/change-requests/.detached/{short}/cr.md")
    );
    assert_eq!(last_event(&output)["branch"], Value::Null);
}

#[test]
fn help_says_which_command_creates_and_which_updates() {
    let p = checkout();
    let top = stdout(&p.run(&["--help"]));
    assert!(top.contains("cr open"), "{top}");
    let help = stdout(&p.run(&["cr", "--help"]));
    assert!(
        help.contains("CREATE a change request from a claims (description) file"),
        "{help}"
    );
    assert!(
        help.contains("UPDATE a change request's description"),
        "{help}"
    );
}

#[test]
fn events_follow_advances_an_integer_cursor_and_restarts_after_410() {
    let p = checkout();
    let mock = Mock::start(|_, index| {
        match index {
        0 => ok(json!({"data": [{"id": 5, "type": "change_request_opened", "number": 7,
            "data": {}, "actor": null, "inserted_at": "2026-11-21T00:00:00Z"}], "next_cursor": 5})),
        1 => Reply::Status(
            410,
            vec![],
            json!({"errors": {"detail": "Events after this cursor were deleted; resync from current state"},
                   "latest_cursor": 90})
            .to_string(),
        ),
        // Ends the otherwise endless --follow.
        _ => Reply::Status(401, vec![], r#"{"errors":{"detail":"Unauthorized"}}"#.into()),
    }
    });
    let output = run(&p, &mock, &["events", "--after", "3", "--follow", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let paths: Vec<_> = mock.requests().into_iter().map(|r| r.path).collect();
    let prefix = "/api/v1/projects/goodcases/events";
    assert_eq!(
        paths,
        [
            format!("{prefix}?after=3&wait=30"),
            format!("{prefix}?after=5&wait=30"),
            format!("{prefix}?after=90&wait=30"),
        ]
    );
    let events: Vec<Value> = stdout(&output)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(events[0]["events"][0]["id"], 5);
    assert_eq!(events[1]["skipped"], true);
    assert_eq!(events[1]["next_cursor"], 90);
    assert!(
        events[1]["note"].as_str().unwrap().contains("skipped"),
        "{}",
        events[1]
    );

    // Without --follow, a deleted cursor fails naming latest_cursor.
    let gone = Mock::start(|_, _| {
        Reply::Status(
            410,
            vec![],
            r#"{"errors":{"detail":"gone"},"latest_cursor":90}"#.into(),
        )
    });
    let once = run(&p, &gone, &["events", "--after", "3"]);
    assert_eq!(once.status.code(), Some(1));
    assert!(
        stderr(&once).contains("--after 90 (latest_cursor)"),
        "{}",
        stderr(&once)
    );
    assert_eq!(gone.requests().len(), 1);
}

#[test]
fn policy_set_skips_writing_the_current_document_again() {
    let p = checkout();
    std::fs::write(
        p.dir.join("policy.toml"),
        "[evidence]\nrequired_workflows = [\"ci\"]\n",
    )
    .unwrap();
    let current = json!({"data": {"version": 3, "previous_version": 2, "note": "Require ci",
        "policy": {"format": "review-policy/1", "evidence": {"required_workflows": ["ci"]}}}});
    let reply = current.clone();
    let mock = Mock::start(move |r, _| match r.method.as_str() {
        "GET" => ok(reply.clone()),
        _ => created(json!({"data": {"version": 4, "previous_version": 3}})),
    });
    let output = run(&p, &mock, &["policy", "set", "policy.toml", "--json"]);
    success(&output);
    assert_eq!(mock.requests().len(), 1, "no PUT");
    let event = last_event(&output);
    assert_eq!(event["written"], false);
    assert_eq!(event["policy"]["version"], 3);

    let text = run(
        &p,
        &mock,
        &["policy", "set", "policy.toml", "--note", "Require ci"],
    );
    success(&text);
    assert!(
        stdout(&text).contains("version 3 was already written"),
        "{}",
        stdout(&text)
    );
    assert_eq!(mock.requests().len(), 2, "still no PUT");

    // Another note is a new version.
    let noted = run(
        &p,
        &mock,
        &["policy", "set", "policy.toml", "--note", "Other"],
    );
    success(&noted);
    let write = mock.requests().pop().unwrap();
    assert_eq!(write.method, "PUT");
    assert_eq!(write.json()["previous_version"], 3);
}

#[test]
fn policy_set_with_a_previous_version_writes_once_and_explains_a_conflict() {
    let p = checkout();
    std::fs::write(
        p.dir.join("policy.toml"),
        "[evidence]\nrequired_workflows = [\"ci\"]\n",
    )
    .unwrap();
    let set = |status: u16, body: Value| {
        let mock = Mock::start(move |_, _| Reply::Status(status, vec![], body.to_string()));
        let args = ["policy", "set", "policy.toml", "--previous-version", "3"];
        let output = run(&p, &mock, &[&args[..], &["--json"]].concat());
        // The version given is the one sent: the current one is not read.
        assert_eq!(
            calls(&mock),
            ["PUT /api/v1/projects/goodcases/review-policy"]
        );
        assert_eq!(
            mock.requests()[0].json(),
            json!({"previous_version": 3, "policy": {
                "format": "review-policy/1", "evidence": {"required_workflows": ["ci"]}}})
        );
        (output.status.code(), last_event(&output))
    };
    for (status, version, written) in [(201, 4, true), (200, 3, false)] {
        let (code, event) = set(status, json!({"data": {"version": version}}));
        assert_eq!(code, Some(0), "{event}");
        assert_eq!(event["written"], written);
        assert_eq!(event["policy"]["version"], version);
    }
    let (code, event) = set(
        409,
        json!({"errors": {"detail": "previous_version is not the current policy version"}}),
    );
    assert_eq!(code, Some(1));
    let message = event["message"].as_str().unwrap();
    assert!(
        message.contains("version 3 is no longer the current policy version")
            && message.contains("goodflows policy get"),
        "{message}"
    );
}

#[test]
fn policy_get_then_set_adds_no_goodflows_toml_entry() {
    // The server lists the built-in goodflows.toml rule in builtin_paths,
    // outside both documents, or, when older, not at all. Either way the
    // authored document round-trips as written, with or without an exact
    // entry replacing the rule.
    let builtin = json!([{"glob": "goodflows.toml", "outcome": "needs_review"}]);
    let plain = json!({"format": "review-policy/1", "size": {"max_changed_files": 20}});
    let exact = json!({"format": "review-policy/1", "paths": [
        {"glob": "goodflows.toml", "outcome": "ignore"},
        {"glob": "*.toml", "outcome": "needs_review"}]});
    for (authored, builtin_paths) in [
        (plain.clone(), Some(builtin.clone())),
        (plain, None),
        (exact.clone(), Some(builtin)),
        (exact, None),
    ] {
        let p = checkout();
        let effective = json!({"format": "review-policy/1",
            "size": {"max_changed_files": 20, "max_changed_lines": 1500},
            "paths": authored.get("paths").cloned().unwrap_or(json!([]))});
        let mut data = json!({"version": 3, "previous_version": 2, "inserted_at": "2026-12-28T00:00:00Z",
            "written_by": {"user_id": "u1"}, "active_settings": ["paths"],
            "policy": authored, "effective": effective});
        if let Some(rules) = &builtin_paths {
            data["builtin_paths"] = rules.clone();
        }
        let reply = json!({ "data": data });
        let mock = Mock::start(move |r, _| match r.method.as_str() {
            "GET" => ok(reply.clone()),
            _ => created(json!({"data": {"version": 4, "previous_version": 3}})),
        });
        let header = if authored.get("paths").is_some() {
            "# built-in paths, not in this document: goodflows.toml (needs_review, replaced by an entry)\n"
        } else {
            "# built-in paths, not in this document: goodflows.toml (needs_review)\n"
        };
        for (args, document) in [
            (&["policy", "get"][..], &authored),
            (&["policy", "get", "--effective"][..], &effective),
        ] {
            let got = run(&p, &mock, args);
            success(&got);
            let text = stdout(&got);
            assert_eq!(text.contains(header), builtin_paths.is_some(), "{text}");
            assert!(text.contains("# active settings: paths\n"), "{text}");
            let printed: toml::Value = toml::from_str(&text).unwrap();
            assert_eq!(&serde_json::to_value(&printed).unwrap(), document);
        }
        let json = run(&p, &mock, &["policy", "get", "--json"]);
        success(&json);
        assert_eq!(
            last_event(&json)["policy"].get("builtin_paths"),
            builtin_paths.as_ref()
        );
        let args = ["policy", "get", "--version=3", "--effective", "--json"];
        let version = run(&p, &mock, &args);
        success(&version);
        assert_eq!(
            last_event(&version),
            json!({"type": "review_policy", "schema_version": 1, "effective": true, "policy": data})
        );
        assert_eq!(
            mock.requests().pop().unwrap().path,
            "/api/v1/projects/goodcases/review-policy/versions/3"
        );
        std::fs::write(
            p.dir.join("policy.toml"),
            stdout(&run(&p, &mock, &["policy", "get"])),
        )
        .unwrap();
        let set = run(&p, &mock, &["policy", "set", "policy.toml", "--json"]);
        success(&set);
        assert_eq!(last_event(&set)["written"], false, "{authored}");
        assert!(mock.requests().iter().all(|r| r.method == "GET"), "no PUT");
    }
}

#[test]
fn lease_acquire_names_the_holder_of_a_taken_slot() {
    let p = checkout();
    let mock = Mock::start(|_, _| {
        Reply::Status(
            409,
            vec![],
            json!({"errors": {"detail": "Another lease holds the merge slot", "error": "slot_taken",
                "holder": {"change_request": 3, "expires_at": "2026-11-21T10:10:00Z"}}})
            .to_string(),
        )
    });
    let output = run(
        &p,
        &mock,
        &["cr", "lease", "acquire", "-n", "7", "--base", "main"],
    );
    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(
        error.contains("cr lease acquire failed: another lease holds the merge slot")
            && error.contains(
                "change request #3 holds it until 2026-11-21T10:10:00Z; wait for it to merge or expire, then acquire again"
            ),
        "{error}"
    );
    let request = mock.requests().pop().unwrap();
    assert_eq!(
        request.path,
        "/api/v1/projects/goodcases/change-requests/7/merge-lease"
    );
    assert_eq!(request.json()["base"], git(&p, &["rev-parse", "main"]));
}

#[test]
fn runs_upload_retries_a_commit_the_server_cannot_check_yet() {
    let p = checkout();
    let head = git(&p, &["rev-parse", "HEAD"]);
    let folder = p.dir.join(".verify/web/20261119T143000Z-a1b2c3d");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("scenarios.md"), SET).unwrap();
    std::fs::write(
        folder.join("run.md"),
        format!("---\nformat: \"verify-run-notes/1\"\ncommit: {head}\nbranch: feat/login\ndirty: false\nstarted_at: 2026-11-19T14:30:00Z\nfinished_at: 2026-11-19T14:35:00Z\nresults:\n  - {{id: 1, result: passed}}\n  - {{id: 2, result: passed}}\n---\n"),
    )
    .unwrap();
    let commits = std::sync::Arc::new(std::sync::Mutex::new(0));
    let seen = commits.clone();
    let mock = Mock::start(move |r, _| match (r.method.as_str(), r.path.as_str()) {
        ("POST", "/api/v1/projects/goodcases/verify-runs") => created(
            json!({"data": {"run_id": r.json()["run_id"], "status": "uploading", "uploads": []}}),
        ),
        ("POST", p) if p.ends_with("/commit") => {
            let mut seen = seen.lock().unwrap();
            *seen += 1;
            if *seen < 3 {
                Reply::Status(
                    503,
                    vec![("retry-after".into(), "0".into())],
                    r#"{"errors":{"detail":"The object store is unavailable"}}"#.into(),
                )
            } else {
                ok(json!({"data": {"status": "final"}}))
            }
        }
        _ => ok(json!({"data": [], "next_cursor": null})),
    });
    let output = run(
        &p,
        &mock,
        &[
            "cr",
            "runs",
            "upload",
            ".verify/web/20261119T143000Z-a1b2c3d",
            "--json",
        ],
    );
    success(&output);
    assert_eq!(*commits.lock().unwrap(), 3);
    assert_eq!(last_event(&output)["status"], "final");

    // Past five retries the 503 is the failure.
    let down = Mock::start(|r, _| match r.method.as_str() {
        "POST" if r.path.ends_with("/commit") => Reply::Status(
            503,
            vec![("retry-after".into(), "0".into())],
            r#"{"errors":{"detail":"down"}}"#.into(),
        ),
        "POST" => created(
            json!({"data": {"run_id": r.json()["run_id"], "status": "uploading", "uploads": []}}),
        ),
        _ => ok(json!({"data": [], "next_cursor": null})),
    });
    let failed = run(
        &p,
        &down,
        &[
            "cr",
            "runs",
            "upload",
            ".verify/web/20261119T143000Z-a1b2c3d",
        ],
    );
    assert_eq!(failed.status.code(), Some(1));
    assert!(stderr(&failed).contains("HTTP 503"), "{}", stderr(&failed));
    let tries = down
        .requests()
        .iter()
        .filter(|r| r.path.ends_with("/commit"))
        .count();
    assert_eq!(tries, 6, "one try and five retries");
}

#[test]
fn claims_fetch_the_target_into_origin_in_a_single_branch_clone() {
    let p = checkout();
    let head = git(&p, &["rev-parse", "HEAD"]);
    let base = git(&p, &["rev-parse", "main"]);
    let origin = p.dir.join(".goodflows/origin.git");
    git(
        &p,
        &["clone", "-q", "--bare", ".", origin.to_str().unwrap()],
    );
    git(&p, &["remote", "add", "origin", origin.to_str().unwrap()]);
    // A single-branch clone fetches only its own branch by default, and has
    // neither main nor origin/main.
    git(
        &p,
        &[
            "config",
            "remote.origin.fetch",
            "+refs/heads/feat/login:refs/remotes/origin/feat/login",
        ],
    );
    git(&p, &["branch", "-q", "-D", "main"]);
    std::fs::write(
        p.dir.join("cr.md"),
        claims_file(&head).replacen("cr: null", "cr: 7", 1),
    )
    .unwrap();
    let mock = server(vec![cr(7, "draft", None)]);
    let output = run(&p, &mock, &["cr", "claims", "cr.md", "--json"]);
    success(&output);
    let facts = mock
        .requests()
        .into_iter()
        .find(|r| r.path.ends_with("/git-facts"))
        .unwrap()
        .json();
    assert_eq!(facts["target"]["merge_base"], base);
}

#[test]
fn claims_fetch_the_target_first_and_explain_a_moved_merge_base() {
    let p = checkout();
    let head = git(&p, &["rev-parse", "HEAD"]);
    std::fs::write(
        p.dir.join("cr.md"),
        claims_file(&head).replacen("cr: null", "cr: 7", 1),
    )
    .unwrap();
    git(
        &p,
        &["remote", "add", "origin", "/nonexistent/goodflows-origin"],
    );
    let mock = server(vec![cr(7, "draft", None)]);
    let failed = run(&p, &mock, &["cr", "claims", "cr.md"]);
    assert_eq!(failed.status.code(), Some(1));
    assert!(
        stderr(&failed).contains("git fetch origin main failed")
            && stderr(&failed).contains("pass --no-fetch"),
        "{}",
        stderr(&failed)
    );
    assert!(
        mock.requests().iter().all(|r| r.method == "GET"),
        "no facts sent"
    );
    success(&run(&p, &mock, &["cr", "claims", "cr.md", "--no-fetch"]));

    let conflict = Mock::start(|r, _| match r.method.as_str() {
        "POST" => Reply::Status(
            409,
            vec![],
            r#"{"errors":{"detail":"Different Git facts are stored for this head and target"}}"#
                .into(),
        ),
        _ => ok(json!({"data": cr(7, "draft", None)})),
    });
    let output = run(&p, &conflict, &["cr", "claims", "cr.md", "--no-fetch"]);
    assert_eq!(output.status.code(), Some(1));
    // A conflict is not retried.
    assert_eq!(
        conflict
            .requests()
            .iter()
            .filter(|r| r.path.ends_with("/git-facts"))
            .count(),
        1
    );
    assert!(
        stderr(&output).contains(&format!(
            "cr claims failed: Git facts for HEAD {} against main were already reported with a different merge base; make a new commit (or retarget) and report again",
            &head[..12]
        )),
        "{}",
        stderr(&output)
    );
}

/// Commits `goodflows/changes/add-login/change.md` with `depends_on`.
fn commit_change(p: &Project, depends_on: &str) {
    let dir = p.dir.join("goodflows/changes/add-login");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("change.md"),
        format!("---\nformat: goodflows-change/2\nid: add-login\ndepends_on: {depends_on}\n---\n"),
    )
    .unwrap();
    git(p, &["add", "."]);
    git(p, &["commit", "-q", "-m", "change"]);
}

fn dependency_puts(mock: &Mock) -> Vec<Value> {
    mock.requests()
        .iter()
        .filter(|r| r.method == "PUT" && r.path.ends_with("/change-requests/7/dependencies"))
        .map(|r| r.json())
        .collect()
}

#[test]
fn open_sets_dependencies_from_the_committed_change_without_archived_ones() {
    let p = checkout();
    let archived = p.dir.join("goodflows/changes/archive/2026-11-01-add-roles");
    std::fs::create_dir_all(&archived).unwrap();
    std::fs::write(archived.join("change.md"), "x\n").unwrap();
    commit_change(&p, "[add-users, add-roles, add-users]");
    // Only the committed change.md counts, not an edit in the working tree.
    std::fs::write(
        p.dir.join("goodflows/changes/add-login/change.md"),
        "---\nformat: goodflows-change/2\nid: add-login\ndepends_on: [other]\n---\n",
    )
    .unwrap();
    let mock = server(vec![]);
    let output = run(
        &p,
        &mock,
        &[
            "cr",
            "open",
            "--change",
            "add-login",
            "--title",
            "Add login",
            "--json",
        ],
    );
    success(&output);
    assert_eq!(
        dependency_puts(&mock),
        vec![json!({"change_ids": ["add-users"]})]
    );
    let event = last_event(&output);
    assert_eq!(event["dependencies"]["status"], "updated");
    assert_eq!(
        event["change_request"]["dependencies"],
        json!(["add-users"])
    );

    // A change request linking no change sends nothing.
    let unlinked = server(vec![]);
    success(&run(
        &p,
        &unlinked,
        &["cr", "open", "--title", "Add login", "--json"],
    ));
    assert!(dependency_puts(&unlinked).is_empty());
}

#[test]
fn dependencies_leave_out_changes_archived_as_summaries() {
    let p = checkout();
    let archive = p.dir.join("goodflows/changes/archive");
    std::fs::create_dir_all(archive.join("2026-11-01-add-roles")).unwrap();
    std::fs::write(archive.join("2026-11-01-add-roles/change.md"), "x\n").unwrap();
    // add-users is archived both as a directory and as a summary: one id.
    std::fs::create_dir_all(archive.join("2026-10-01-add-users")).unwrap();
    std::fs::write(archive.join("2026-10-01-add-users/change.md"), "x\n").unwrap();
    for id in ["add-users", "add-login-base"] {
        std::fs::write(archive.join(format!("2026-11-02-{id}.md")), "summary\n").unwrap();
    }
    // A .md file without a date names no change.
    std::fs::write(archive.join("add-session.md"), "x\n").unwrap();
    commit_change(
        &p,
        "[add-login-base, add-session, add-users, add-roles, add-logout]",
    );
    // A summary not committed at the head does not count.
    std::fs::write(archive.join("2026-11-03-add-logout.md"), "summary\n").unwrap();
    let mock = server(vec![]);
    let output = run(
        &p,
        &mock,
        &[
            "cr",
            "open",
            "--change",
            "add-login",
            "--title",
            "Add login",
            "--json",
        ],
    );
    success(&output);
    assert_eq!(
        dependency_puts(&mock),
        vec![json!({"change_ids": ["add-session", "add-logout"]})]
    );

    // cr push reads the archive at its head the same way.
    let remote = tempfile::tempdir().unwrap();
    git(
        &p,
        &["init", "-q", "--bare", remote.path().to_str().unwrap()],
    );
    git(
        &p,
        &["remote", "add", "origin", remote.path().to_str().unwrap()],
    );
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "archive add-logout"]);
    let mut stored = cr(7, "draft", Some("add-login"));
    stored["dependencies"] = json!(["add-session", "add-logout"]);
    let mock = server(vec![stored]);
    let output = run(
        &p,
        &mock,
        &[
            "cr",
            "push",
            "-n",
            "7",
            "--no-fetch",
            "--json",
            "--",
            "-q",
            "origin",
            "HEAD",
        ],
    );
    success(&output);
    assert_eq!(
        dependency_puts(&mock),
        vec![json!({"change_ids": ["add-session"]})]
    );
}

#[test]
fn cr_validate_finds_summaries_under_the_archive() {
    let p = checkout();
    std::fs::remove_file(p.dir.join("goodflows.toml")).unwrap();
    let summary = |id: &str, date: &str, version: u32| {
        format!(
            "---\nformat: goodflows-change-summary/1\nid: \"{id}\"\ntitle: \"T\"\nproject: \"goodcases\"\nversion: {version}\narchived_at: \"{date}T10:00:00Z\"\ncapabilities: [\"auth\"]\n---\n\nRead the archived change with goodflows change show {id} --version {version}.\n"
        )
    };
    let archive = p.dir.join("goodflows/changes/archive");
    std::fs::create_dir_all(archive.join("2026-01-01-old")).unwrap();
    std::fs::write(archive.join("2026-01-01-old/qa-scenarios.md"), "x\n").unwrap();
    std::fs::write(
        archive.join("2026-01-02-filled.md"),
        summary("filled", "2026-01-02", 3),
    )
    .unwrap();
    std::fs::write(
        archive.join("2026-01-03-bad.md"),
        summary("bad", "2026-01-03", 0),
    )
    .unwrap();
    std::fs::write(
        archive.join("2026-01-04-filled.md"),
        summary("filled", "2026-01-02", 3),
    )
    .unwrap();
    std::fs::write(archive.join("README.md"), "not a summary\n").unwrap();
    let run_dir = p.dir.join(".verify/web/20261119T143000Z-a1b2c3d");
    std::fs::create_dir_all(&run_dir).unwrap();
    std::fs::write(run_dir.join("run.md"), "x\n").unwrap();

    let output = p
        .command()
        .args(["cr", "validate", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let files = last_event(&output)["files"].as_array().unwrap().clone();
    let names: Vec<&str> = files.iter().map(|f| f["file"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        [
            ".verify/web/20261119T143000Z-a1b2c3d",
            "goodflows/changes/archive/2026-01-02-filled.md",
            "goodflows/changes/archive/2026-01-03-bad.md",
            "goodflows/changes/archive/2026-01-04-filled.md",
        ]
    );
    for file in &files[1..] {
        assert_eq!(file["kind"], "change_summary", "{file}");
    }
    assert_eq!(files[1]["ok"], true, "{}", files[1]);
    let errors = |i: usize| files[i]["errors"].to_string();
    assert_eq!(files[2]["ok"], false);
    assert!(errors(2).contains("version"), "{}", errors(2));
    assert_eq!(files[3]["ok"], false);
    assert!(errors(3).contains("2026-01-04-filled.md"), "{}", errors(3));

    // A summary alone is found.
    std::fs::remove_dir_all(p.dir.join(".verify")).unwrap();
    for name in ["2026-01-03-bad.md", "2026-01-04-filled.md"] {
        std::fs::remove_file(archive.join(name)).unwrap();
    }
    let output = p
        .command()
        .args(["cr", "validate", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        last_event(&output)["files"][0]["file"],
        "goodflows/changes/archive/2026-01-02-filled.md"
    );

    // A present archived_at: null is a problem, not a crash.
    std::fs::write(
        archive.join("2026-01-05-unset.md"),
        summary("unset", "2026-01-05", 3)
            .replace("archived_at: \"2026-01-05T10:00:00Z\"", "archived_at: null"),
    )
    .unwrap();
    let output = p
        .command()
        .args([
            "cr",
            "validate",
            "goodflows/changes/archive/2026-01-05-unset.md",
        ])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("archived_at must be an RFC 3339 UTC time"),
        "{}",
        stdout(&output)
    );
    std::fs::remove_file(archive.join("2026-01-05-unset.md")).unwrap();

    // A file without front matter names every format, the summary's too.
    std::fs::write(p.dir.join("n.txt"), "hi\n").unwrap();
    let output = p
        .command()
        .args(["cr", "validate", "n.txt"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        stdout(&output),
        "failed n.txt (unknown)\n  error: n.txt: the front matter's format must be change-claims/2, qa-scenarios/2, verify-run-notes/1 or goodflows-change-summary/1\n1 checked: 0 ok, 1 failed\n"
    );
}

#[test]
fn push_sends_dependencies_only_when_they_changed() {
    let p = checkout();
    let remote = tempfile::tempdir().unwrap();
    git(
        &p,
        &["init", "-q", "--bare", remote.path().to_str().unwrap()],
    );
    git(
        &p,
        &["remote", "add", "origin", remote.path().to_str().unwrap()],
    );
    let mut stored = cr(7, "draft", Some("add-login"));
    stored["dependencies"] = json!(["add-users", "add-roles"]);
    let push = [
        "cr",
        "push",
        "-n",
        "7",
        "--no-fetch",
        "--json",
        "--",
        "-q",
        "origin",
        "HEAD",
    ];

    // Same ids in another order: nothing is sent.
    commit_change(&p, "[add-roles, add-users]");
    let mock = server(vec![stored.clone()]);
    let output = run(&p, &mock, &push);
    success(&output);
    assert!(dependency_puts(&mock).is_empty());
    assert_eq!(last_event(&output)["dependencies"]["status"], "unchanged");
    assert_eq!(last_event(&output)["action"], "push");
    assert_eq!(
        git(&p, &["ls-remote", "origin"]),
        format!("{}\trefs/heads/feat/login", git(&p, &["rev-parse", "HEAD"]))
    );

    // A dependency removed at the new head is sent.
    commit_change(&p, "[add-users]");
    let mock = server(vec![stored]);
    let output = run(&p, &mock, &push);
    success(&output);
    assert_eq!(
        dependency_puts(&mock),
        vec![json!({"change_ids": ["add-users"]})]
    );
    assert_eq!(last_event(&output)["verdict"]["state"], "pending");
}

#[test]
fn failed_push_shows_gits_reason_without_url_credentials() {
    let p = checkout();
    let remote = tempfile::tempdir().unwrap();
    git(
        &p,
        &["init", "-q", "--bare", remote.path().to_str().unwrap()],
    );
    git(
        &p,
        &["remote", "add", "origin", remote.path().to_str().unwrap()],
    );
    let mock = server(vec![cr(7, "draft", None)]);
    let push = ["cr", "push", "-n", "7", "--no-fetch"];

    let output = run(&p, &mock, &push);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("fatal: The current branch feat/login has no upstream branch.\n")
    );
    assert!(stderr(&output).ends_with("\nError: git push failed; Git facts were not reported\n"));

    // Without a change request to report to, the branch is not published.
    let none = server(vec![]);
    let output = run(&p, &none, &["cr", "push", "--", "origin", "HEAD"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("no matching live change request on feat/login"),
        "{}",
        stderr(&output)
    );
    assert_eq!(git(&p, &["ls-remote", "origin"]), "");

    git(&p, &["config", "core.hooksPath", ".git/hooks"]);
    let hook = p.dir.join(".git/hooks/pre-push");
    std::fs::write(
        &hook,
        "#!/bin/sh\necho 'denied by https://alice:s3cret@example.com/x.git' >&2\nexit 1\n",
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let output = run(
        &p,
        &mock,
        &[&push[..], &["--json", "--", "origin", "HEAD"]].concat(),
    );
    assert_eq!(output.status.code(), Some(1));
    let event: Value = serde_json::from_str(stdout(&output).trim_end()).unwrap();
    assert!(event["message"].as_str().unwrap().starts_with(
        "git push failed; Git facts were not reported\ndenied by https://example.com/x.git\n"
    ));
    assert!(stderr(&output).starts_with("denied by https://example.com/x.git\n"));
    assert!(!stdout(&output).contains("s3cret") && !stderr(&output).contains("s3cret"));
    assert!(!mock.requests().iter().any(|r| r.method == "POST"));
}

#[test]
fn stamp_records_what_the_branch_changed_and_archive_checks_it() {
    let p = checkout();
    let dir = p.dir.join("goodflows/changes/add-login");
    std::fs::create_dir_all(dir.join("specs/auth")).unwrap();
    std::fs::write(
        dir.join("change.md"),
        "---\nformat: goodflows-change/2\nid: add-login\nsize: small\ndoor: two_way\ncapabilities: [auth]\ndepends_on: []\ngoals: [{id: G1, text: Sign in}]\nnon_goals: []\nanti_goals: []\ndecisions: []\nleft_to_builder: [The form]\n---\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("specs/auth/spec.md"),
        "## ADDED Requirements\n\n### Requirement: Sign in\nRefs: G1\nPeople SHALL sign in.\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("qa-scenarios.md"),
        "---\nformat: qa-scenarios/2\nsource: intent\nchange: add-login\nspecs: uncommitted\nscenarios:\n  - id: 1\n    name: Sign in\n    priority: must\n    covers:\n      - {capability: auth, requirement: Sign in, implied: true}\n---\n\n# QA\n\n## Scenarios\n\n### 1. Sign in (Must)\n\nSign in.\n\n- Expect: signed in.\n",
    )
    .unwrap();
    // Uncommitted, untracked and ignored files, on top of the branch's
    // commits that add lib/login.ex and move old.txt to docs/new.txt.
    std::fs::write(p.dir.join("lib/login.ex"), "a\nb\nc\n").unwrap();
    std::fs::write(p.dir.join("lib/new.ex"), "new\n").unwrap();
    std::fs::create_dir_all(p.dir.join(".verify")).unwrap();
    std::fs::write(p.dir.join(".verify/run.md"), "x\n").unwrap();
    let main = git(&p, &["rev-parse", "main"]);

    let stamp = p
        .command()
        .current_dir(p.dir.join("lib"))
        .args([
            "change",
            "verified",
            "add-login",
            "--base",
            "main",
            "--json",
        ])
        .output()
        .unwrap();
    success(&stamp);
    let event = last_event(&stamp);
    let sha = |text: &str| format!("{:x}", Sha256::digest(text.as_bytes()));
    assert_eq!(event["base"], main);
    assert_eq!(
        event["files"],
        json!({
            "docs/new.txt": sha("one\ntwo\nthree\nfour\n"),
            "lib/login.ex": sha("a\nb\nc\n"),
            "lib/new.ex": sha("new\n"),
            "old.txt": null,
        })
    );
    assert_eq!(
        event["deltas"]["auth"],
        sha("## ADDED Requirements\n\n### Requirement: Sign in\nRefs: G1\nPeople SHALL sign in.\n")
    );

    // A file added after the stamp makes it stale.
    std::fs::write(p.dir.join("lib/late.ex"), "late\n").unwrap();
    let archive = p
        .command()
        .args(["change", "archive", "add-login", "--local"])
        .output()
        .unwrap();
    assert_eq!(archive.status.code(), Some(1));
    assert!(
        stderr(&archive).contains("lib/late.ex changed after it was verified"),
        "{}",
        stderr(&archive)
    );
    assert!(dir.join("change.md").is_file());

    std::fs::remove_file(p.dir.join("lib/late.ex")).unwrap();
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "build add-login"]);
    // Committing what was verified keeps the stamp true.
    success(
        &p.command()
            .args(["change", "archive", "add-login", "--local"])
            .output()
            .unwrap(),
    );
    assert!(p.dir.join("goodflows/specs/auth/spec.md").is_file());
    assert!(!dir.exists());
}

/// Runs goodflows with `input` on stdin.
fn run_with_stdin(p: &Project, mock: &Mock, args: &[&str], input: &str) -> Output {
    run_with_stdin_bytes(p, mock, args, input.as_bytes())
}

/// Runs goodflows with `input` on stdin, which goodflows may stop reading
/// before its end.
fn run_with_stdin_bytes(p: &Project, mock: &Mock, args: &[&str], input: &[u8]) -> Output {
    use std::io::Write;
    let mut child = p
        .command()
        .env("GOODFLOWS_URL", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .args(args)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let written = child.stdin.take().unwrap().write_all(input);
    if let Err(e) = written {
        assert_eq!(e.kind(), std::io::ErrorKind::BrokenPipe, "{e}");
    }
    child.wait_with_output().unwrap()
}

/// The change request API for branch feat/login with #42 open, plus webhook
/// routes whose rows carry a `url` the CLI must never print.
fn webhook_server() -> Mock {
    Mock::start(|r: &Request, _| {
        let path = r.path.strip_prefix("/api/v1/projects/goodcases").unwrap();
        let row = json!({"id": "7c0e", "change_request": 42, "types": ["answer_recorded"],
            "url": "https://hooks.example/secret", "url_host": "hooks.example", "url_sha256": "ab",
            "state": "disabled", "disabled_reason": "HTTP 410", "inserted_at": "2026-11-29T00:00:00Z",
            "last_delivery": {"event_id": 1043, "at": "2026-11-29T00:01:00Z", "status": 410, "error": null}});
        match (r.method.as_str(), path.split('?').next().unwrap()) {
            ("GET", "/change-requests") => {
                let rows = if path.contains("state=open") {
                    vec![cr(42, "open", None)]
                } else {
                    vec![]
                };
                ok(json!({"data": rows, "next_cursor": null}))
            }
            ("POST", "/webhooks") => created(json!({"data": row})),
            ("GET", "/webhooks") => ok(json!({"data": [row]})),
            ("DELETE", "/webhooks/7c0e") => Reply::Status(204, vec![], String::new()),
            _ => Reply::Status(404, vec![], String::new()),
        }
    })
}

#[test]
fn webhooks_add_reads_the_url_from_stdin_and_never_prints_it() {
    let p = checkout();
    let mock = webhook_server();
    let args = [
        "cr",
        "webhooks",
        "add",
        "--type",
        "answer_recorded",
        "--type",
        "verdict_changed",
        "--json",
    ];
    let output = run_with_stdin(&p, &mock, &args, "  https://hooks.example/secret  \n\n");
    success(&output);
    let posts: Vec<_> = mock
        .requests()
        .into_iter()
        .filter(|r| r.method == "POST")
        .collect();
    assert_eq!(posts.len(), 1, "exactly one POST");
    let post = &posts[0];
    assert_eq!(post.path, "/api/v1/projects/goodcases/webhooks");
    assert_eq!(
        post.json(),
        json!({"url": "https://hooks.example/secret", "change_request": 42,
               "types": ["answer_recorded", "verdict_changed"]})
    );
    let event = last_event(&output);
    assert_eq!(
        (event["type"].as_str(), event["action"].as_str()),
        (Some("webhook"), Some("add"))
    );
    assert_eq!(event["webhook"]["id"], "7c0e");
    assert!(
        !stdout(&output).contains("hooks.example/secret"),
        "{}",
        stdout(&output)
    );

    // --all registers a project-wide webhook with every type.
    let all = run_with_stdin(
        &p,
        &mock,
        &["cr", "webhooks", "add", "--all"],
        "https://h.example/x\n",
    );
    success(&all);
    assert_eq!(
        mock.requests().pop().unwrap().json(),
        json!({"url": "https://h.example/x", "change_request": null, "types": []})
    );

    // Stdin of exactly 64 KiB, one URL and its newline, is sent whole.
    let url = format!("https://h.example/{}", "a".repeat(64 * 1024 - 19));
    let input = format!("{url}\n");
    assert_eq!(input.len(), 64 * 1024);
    let exact = run_with_stdin(&p, &mock, &["cr", "webhooks", "add", "-n", "42"], &input);
    success(&exact);
    let posts: Vec<_> = mock
        .requests()
        .into_iter()
        .filter(|r| r.method == "POST")
        .collect();
    assert_eq!(posts.len(), 3, "one more POST");
    assert_eq!(
        posts[2].json(),
        json!({"url": url, "change_request": 42, "types": []})
    );
}

#[test]
fn webhooks_add_without_one_url_on_stdin_sends_nothing() {
    let p = checkout();
    let mock = webhook_server();
    for input in ["", " \n\n", "https://a.example\nhttps://b.example\n"] {
        let output = run_with_stdin(&p, &mock, &["cr", "webhooks", "add", "-n", "42"], input);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{input:?}: {}",
            stderr(&output)
        );
        assert!(
            stderr(&output).contains("| goodflows cr webhooks add"),
            "{input:?} names the next step: {}",
            stderr(&output)
        );
    }
    // Stdin that is not UTF-8, or longer than 64 KiB, is refused, never cut
    // off and sent.
    let long = format!("https://h.example/{}\n", "a".repeat(64 * 1024));
    for (input, fault) in [
        (&b"https://h.example/\xff\n"[..], "not UTF-8"),
        (long.as_bytes(), "longer than 64 KiB"),
    ] {
        let output = run_with_stdin_bytes(&p, &mock, &["cr", "webhooks", "add", "-n", "42"], input);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{fault}: {}",
            stderr(&output)
        );
        assert!(
            stderr(&output).contains(fault)
                && stderr(&output).contains("| goodflows cr webhooks add"),
            "names the fault and the next step: {}",
            stderr(&output)
        );
    }
    let both = run_with_stdin(
        &p,
        &mock,
        &["cr", "webhooks", "add", "-n", "42", "--all"],
        "https://a.example\n",
    );
    assert_eq!(both.status.code(), Some(2));
    let list = run(&p, &mock, &["cr", "webhooks", "list", "-n", "42", "--all"]);
    assert_eq!(list.status.code(), Some(2));
    assert!(mock.requests().is_empty());
}

#[test]
fn webhooks_list_and_delete() {
    let p = checkout();
    let mock = webhook_server();
    let output = run(&p, &mock, &["cr", "webhooks", "list", "-n", "42"]);
    success(&output);
    let text = stdout(&output);
    for shown in [
        "7c0e",
        "#42",
        "answer_recorded",
        "hooks.example",
        "disabled",
        "HTTP 410",
    ] {
        assert!(text.contains(shown), "{shown}: {text}");
    }
    assert!(text.contains("event 1043"), "{text}");
    assert!(!text.contains("secret"), "{text}");
    assert_eq!(
        mock.requests().pop().unwrap().path,
        "/api/v1/projects/goodcases/webhooks?change_request=42"
    );

    let all = run(&p, &mock, &["cr", "webhooks", "list", "--all", "--json"]);
    success(&all);
    assert_eq!(
        mock.requests().pop().unwrap().path,
        "/api/v1/projects/goodcases/webhooks"
    );
    assert_eq!(last_event(&all)["type"], "webhooks");
    assert!(!stdout(&all).contains("secret"), "{}", stdout(&all));

    let before = mock.requests().len();
    let deleted = run(&p, &mock, &["cr", "webhooks", "delete", "7c0e", "--json"]);
    success(&deleted);
    let requests = mock.requests();
    assert_eq!(requests.len(), before + 1, "no change request lookup");
    assert_eq!(
        (
            requests[before].method.as_str(),
            requests[before].path.as_str()
        ),
        ("DELETE", "/api/v1/projects/goodcases/webhooks/7c0e")
    );
    assert_eq!(last_event(&deleted)["action"], "delete");
    assert_eq!(last_event(&deleted)["webhook"], json!({"id": "7c0e"}));

    // A project-wide webhook whose URL is quoted in other fields too.
    let url = "https://hooks.example/secret";
    let row = json!({"id": "9d1f", "change_request": null, "types": [], "url": url,
        "url_host": "hooks.example", "state": "disabled", "disabled_reason": format!("refused {url}"),
        "last_delivery": {"event_id": 12, "at": "now", "status": 410, "error": "failed", "url": url}});
    let shown = json!({"id": "9d1f", "change_request": null, "types": [],
        "url_host": "hooks.example", "state": "disabled", "disabled_reason": "refused <webhook URL>",
        "last_delivery": {"event_id": 12, "at": "now", "status": 410, "error": "failed"}});
    let mock = Mock::start(move |r: &Request, _| match r.method.as_str() {
        "GET" => ok(json!({"data": [row]})),
        _ => created(json!({"data": row})),
    });
    let list = ["cr", "webhooks", "list", "--all"];
    let add = ["cr", "webhooks", "add", "--all"];
    let listed = run(&p, &mock, &[&list[..], &["--json"]].concat());
    let added = run_with_stdin(&p, &mock, &[&add[..], &["--json"]].concat(), url);
    assert_eq!(last_event(&listed)["webhooks"], json!([shown]));
    assert_eq!(last_event(&added)["webhook"], shown);
    for output in [run(&p, &mock, &list), run_with_stdin(&p, &mock, &add, url)] {
        success(&output);
        assert_eq!(
            stdout(&output),
            "9d1f  all change requests  all types  hooks.example  disabled (refused <webhook URL>)\n  last delivery: event 12 at now, status 410, failed\n"
        );
    }
}

#[test]
fn webhooks_list_refuses_a_non_list_and_delete_escapes_the_id() {
    let p = checkout();
    let mock = Mock::start(|r: &Request, _| match r.method.as_str() {
        "GET" => ok(json!({"data": {"id": "7c0e"}})),
        _ => Reply::Status(204, vec![], String::new()),
    });
    let list = run(&p, &mock, &["cr", "webhooks", "list", "-n", "42"]);
    assert_eq!(list.status.code(), Some(1), "{}", stderr(&list));
    assert!(stderr(&list).contains("GOODFLOWS_URL"), "{}", stderr(&list));
    // The hint names the variable [reporting] url_env names.
    let other = Project::new(
        "[reporting]\nproject = 'goodcases'\nurl_env = 'GF_SERVER'\n\n[[jobs]]\nname = 'test'\ncommand = 'true'\n",
    );
    let list = other
        .command()
        .env("GF_SERVER", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .args(["cr", "webhooks", "list", "-n", "42"])
        .output()
        .unwrap();
    assert_eq!(list.status.code(), Some(1), "{}", stderr(&list));
    assert!(
        stderr(&list).contains("check that GF_SERVER points"),
        "{}",
        stderr(&list)
    );
    let deleted = run(&p, &mock, &["cr", "webhooks", "delete", "a/b?c"]);
    success(&deleted);
    assert_eq!(
        mock.requests().pop().unwrap().path,
        "/api/v1/projects/goodcases/webhooks/a%2Fb%3Fc"
    );
}

#[cfg(unix)]
#[test]
fn webhooks_add_refuses_a_terminal_stdin_before_reading_it() {
    use std::fs::File;
    use std::io::Write;
    use std::os::fd::FromRawFd;
    use std::process::Stdio;
    let p = checkout();
    let mock = webhook_server();
    let (mut master, mut slave) = (-1, -1);
    // SAFETY: openpty initializes both descriptor outputs; optional arguments are null.
    assert_eq!(
        unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        },
        0
    );
    let mut master = unsafe { File::from_raw_fd(master) };
    let slave = unsafe { File::from_raw_fd(slave) };
    // A typed URL and end of input: a CLI that read the terminal would send it.
    let _ = master.write_all(b"https://hooks.example/secret\n\x04");
    let output = p
        .command()
        .env("GOODFLOWS_URL", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .args(["cr", "webhooks", "add", "-n", "42"])
        .stdin(Stdio::from(slave))
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(stderr(&output).contains("stdin"), "{}", stderr(&output));
    assert!(mock.requests().is_empty());
}

/// A harness that leaves stdin open and never writes: an interrupt still ends
/// the read with 128+signal, and nothing is sent.
#[cfg(unix)]
#[test]
fn webhooks_add_waiting_on_stdin_exits_on_an_interrupt() {
    use std::os::unix::process::CommandExt;
    use std::process::Stdio;
    use std::time::{Duration, Instant};
    let p = checkout();
    let mock = webhook_server();
    for (signal, code) in [(libc::SIGINT, 130), (libc::SIGTERM, 143)] {
        let mut command = p.command();
        command
            .env("GOODFLOWS_URL", &mock.url)
            .env("GOODFLOWS_API_KEY", "sk_test")
            .args(["cr", "webhooks", "add", "-n", "42"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        // The child starts with the signal ignored, so one sent before it
        // installs its handlers is lost instead of killing it; the handlers
        // replace the ignore, and the signal is sent again until it exits.
        // SAFETY: signal is async-signal-safe, as pre_exec requires.
        unsafe {
            command.pre_exec(move || {
                libc::signal(signal, libc::SIG_IGN);
                Ok(())
            });
        }
        let mut child = command.spawn().unwrap();
        let _open = child.stdin.take().unwrap();
        let deadline = Instant::now() + Duration::from_secs(10);
        let status = loop {
            if let Some(status) = child.try_wait().unwrap() {
                break status;
            }
            if Instant::now() > deadline {
                let _ = child.kill();
                panic!("signal {signal} did not stop cr webhooks add");
            }
            // SAFETY: kill only sends a signal to the child this test spawned.
            assert_eq!(unsafe { libc::kill(child.id() as i32, signal) }, 0);
            std::thread::sleep(Duration::from_millis(100));
        };
        assert_eq!(status.code(), Some(code), "{status:?}");
    }
    assert!(mock.requests().is_empty());
}

/// Scenario 8: the server's 422 is shown, with the URL read from stdin
/// replaced wherever the error quotes it, before the error is bounded.
#[test]
fn webhooks_add_shows_the_server_error_without_the_url() {
    let p = checkout();
    // Quotes and backslashes are escaped in the JSON body the error quotes.
    let url = r#"https://hooks.example/s3cr3t\path"q"#;
    let mock = Mock::start(move |_, index| {
        let body = if index == 0 {
            json!({"errors": {"url": [format!("{url} is not https")], "detail": url}})
        } else {
            // The URL straddles the bound on the quoted error body.
            json!(format!("{}{url} refused", "x".repeat(2020)))
        };
        Reply::Status(422, vec![], body.to_string())
    });
    let args = ["cr", "webhooks", "add", "-n", "42"];
    let text = run_with_stdin(&p, &mock, &args, &format!("{url}\n"));
    assert_eq!(text.status.code(), Some(1));
    let shown = stderr(&text);
    assert!(
        shown.contains("HTTP 422") && shown.contains("is not https"),
        "{shown}"
    );
    assert_eq!(shown.matches("<webhook URL>").count(), 2, "{shown}");
    let json_args = ["cr", "webhooks", "add", "-n", "42", "--json"];
    let json = run_with_stdin(&p, &mock, &json_args, &format!("{url}\n"));
    assert_eq!(json.status.code(), Some(1));
    let message = last_event(&json)["message"].as_str().unwrap().to_owned();
    assert!(message.contains("<webhook URL> refused"), "{message}");
    assert_eq!(
        mock.requests()[0].json()["url"],
        url,
        "the CLI sends the URL as given"
    );
    for output in [&text, &json] {
        for stream in [stdout(output), stderr(output)] {
            assert!(!stream.contains("https:"), "{stream}");
        }
    }
}

#[test]
fn events_number_filters_every_request_of_a_follow() {
    let p = checkout();
    let mock = Mock::start(|_, index| match index {
        // Only other change requests' events arrived: no events, but the cursor moved.
        0 => ok(json!({"data": [], "next_cursor": 9})),
        _ => Reply::Status(
            401,
            vec![],
            r#"{"errors":{"detail":"Unauthorized"}}"#.into(),
        ),
    });
    let output = run(
        &p,
        &mock,
        &["events", "-n", "42", "--after", "3", "--follow", "--json"],
    );
    assert_eq!(output.status.code(), Some(1));
    let paths: Vec<_> = mock.requests().into_iter().map(|r| r.path).collect();
    let prefix = "/api/v1/projects/goodcases/events";
    assert_eq!(
        paths,
        [
            format!("{prefix}?after=3&wait=30&change_request=42"),
            format!("{prefix}?after=9&wait=30&change_request=42"),
        ]
    );
    let zero = run(&p, &mock, &["events", "-n", "0"]);
    assert_eq!(zero.status.code(), Some(2));
}

#[test]
fn events_number_refuses_a_page_of_another_change_request() {
    let p = checkout();
    let event = |id: u64, number: Value| {
        json!({"id": id, "type": "answer_recorded", "number": number, "data": {"note": format!("event-{id}")},
            "actor": null, "inserted_at": "2026-11-21T00:00:00Z"})
    };

    // A server that ignores the filter: 42's event and 43's on one page.
    let (e5, e6) = (event(5, json!(42)), event(6, json!(43)));
    let unfiltered = Mock::start(move |_, _| ok(json!({"data": [e5, e6], "next_cursor": 6})));
    let once = run(&p, &unfiltered, &["events", "-n", "42"]);
    assert_eq!(once.status.code(), Some(1));
    assert!(
        stderr(&once).contains("does not support the change request filter"),
        "{}",
        stderr(&once)
    );
    assert!(!stdout(&once).contains("event-"), "{}", stdout(&once));
    assert_eq!(unfiltered.requests().len(), 1);

    // A project-wide event, number null, is not 42's either.
    let wide = event(7, Value::Null);
    let project_wide = Mock::start(move |_, _| ok(json!({"data": [wide], "next_cursor": 7})));
    let null = run(&p, &project_wide, &["events", "-n", "42", "--json"]);
    assert_eq!(null.status.code(), Some(1));
    assert!(!stdout(&null).contains("event-7"), "{}", stdout(&null));
    assert!(
        stdout(&null).contains("does not support the change request filter"),
        "{}",
        stdout(&null)
    );

    // Under --follow: 42's page prints, the next page holding 43's ends the follow unprinted.
    let (e5, e6) = (event(5, json!(42)), event(6, json!(43)));
    let follow = Mock::start(move |_, index| match index {
        0 => ok(json!({"data": [e5.clone()], "next_cursor": 5})),
        1 => ok(json!({"data": [e6.clone()], "next_cursor": 6})),
        // Ends the follow if the page of 43 were let through.
        _ => Reply::Status(
            401,
            vec![],
            r#"{"errors":{"detail":"Unauthorized"}}"#.into(),
        ),
    });
    let output = run(&p, &follow, &["events", "-n", "42", "--follow", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(follow.requests().len(), 2);
    let lines: Vec<Value> = stdout(&output)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let pages: Vec<_> = lines
        .iter()
        .filter(|l| l["type"] == "project_events")
        .collect();
    assert_eq!(pages.len(), 1, "{lines:?}");
    assert_eq!(pages[0]["events"][0]["id"], 5);
    assert!(!stdout(&output).contains("event-6"), "{}", stdout(&output));
    assert!(
        stdout(&output).contains("does not support the change request filter"),
        "{}",
        stdout(&output)
    );
}

#[test]
fn answer_posts_the_decision_at_the_reviewed_head() {
    let p = checkout();
    // Neither head is this checkout's HEAD.
    let (reported, given) = ("c".repeat(40), "d".repeat(40));
    let note = "Keep \"a\"\nand b";
    let approve = [
        "cr",
        "answer",
        "path_match:77de",
        "approve",
        "-n",
        "7",
        "--head",
        &given,
    ];
    let choose = [
        "cr",
        "answer",
        "question:9c1b",
        "choose",
        "-n",
        "7",
        "--option",
        "keep",
        "--note",
        note,
    ];
    let approved = json!({"head": given, "answer": "approve"});
    let chosen = json!({"head": reported, "answer": "choose", "option": "keep", "note": note});
    let answer = |args: &[&str], stored: &Value| {
        let (mut data, mut row) = (stored.clone(), cr(7, "open", None));
        data["item_id"] = json!(args[2]);
        row["head"] = json!(reported);
        let reply = data.clone();
        let mock = Mock::start(move |r: &Request, _| match r.method.as_str() {
            "GET" => ok(json!({"data": row})),
            _ => created(json!({"data": reply})),
        });
        (run(&p, &mock, &[args, &["--json"]].concat()), mock, data)
    };
    // Without --head, the head is the one the server reports.
    let read = format!("GET {QUEUE}/7");
    for (args, body, reads) in [
        (&approve[..], &approved, &[][..]),
        (&choose, &chosen, &[read]),
    ] {
        let (output, mock, data) = answer(args, body);
        success(&output);
        let post = format!("POST {QUEUE}/7/review/items/{}/answers", args[2]);
        assert_eq!(calls(&mock), [reads, &[post]].concat());
        assert_eq!(&mock.requests().pop().unwrap().json(), body);
        assert_eq!(
            last_event(&output),
            json!({"type": "review_answer", "schema_version": 1, "number": 7,
                   "item_id": args[2], "answer": data})
        );
    }
    // A stored answer other than the one sent is not reported as recorded.
    for (key, value) in [
        ("head", given.as_str()),
        ("answer", "reject"),
        ("option", "drop"),
    ] {
        let mut other = chosen.clone();
        other[key] = json!(value);
        let (output, ..) = answer(&choose, &other);
        assert_eq!(output.status.code(), Some(1), "{key}");
        assert_eq!(last_event(&output)["type"], "error", "{key}");
    }

    let latest = "f".repeat(40);
    let body = json!({"errors": {"detail": "stale", "head": latest}}).to_string();
    let moved = Mock::start(move |_, _| Reply::Status(409, vec![], body.clone()));
    let message = failure_message(&p, &moved, &approve);
    assert!(
        message.starts_with("cr answer failed: conflict (HTTP 409)") && message.contains(&latest),
        "{message}"
    );
    assert_eq!(moved.requests().len(), 1);
}

/// A server for `cr reapply` on change request 42 at head `cccc…`: the
/// OpenAPI describes the route when `describes`, the review packet holds
/// `items` at head `aaaa…`, and the reapply route answers with `post`.
fn reapply_server(
    describes: bool,
    items: Value,
    post: impl Fn(&Request) -> Reply + Send + Sync + 'static,
) -> Mock {
    Mock::start(
        move |r: &Request, _| match (r.method.as_str(), r.path.as_str()) {
            ("GET", "/api/v1/openapi") => {
                let mut paths = json!({"/api/v1/projects/{project}/change-requests/{number}/review/items/{item_id}/answers": {"post": {}}});
                if describes {
                    paths["/api/v1/projects/{project}/change-requests/{number}/review/reapply"] =
                        json!({"post": {}});
                }
                ok(json!({"paths": paths}))
            }
            ("GET", "/api/v1/projects/goodcases/change-requests/42") => {
                let mut row = cr(42, "open", None);
                row["head"] = json!("c".repeat(40));
                ok(json!({"data": row}))
            }
            ("GET", "/api/v1/projects/goodcases/change-requests/42/review") => ok(json!({"data": {
                "verdict": "needs_review", "head": "a".repeat(40), "items": items.clone()}})),
            ("POST", "/api/v1/projects/goodcases/change-requests/42/review/reapply") => post(r),
            (method, path) => panic!("unexpected {method} {path}"),
        },
    )
}

/// Stores each posted id's approval, re-applied from head `eeee…`.
fn store_all(r: &Request) -> Reply {
    let body = r.json();
    let answers: Vec<_> = body["item_ids"]
        .as_array()
        .unwrap()
        .iter()
        .map(|id| json!({"answer": "approve", "note": id, "head": body["head"],
                         "reapplied_from": {"answer_id": 1, "head": "e".repeat(40),
                             "answered_by": {"user_id": 7, "key_id": null}, "answered_at": "2026-11-30T10:00:00Z"}}))
        .collect();
    created(json!({"data": answers}))
}

fn earlier_item(id: &str, reapplicable: bool, since: Value, content: Value) -> Value {
    json!({"id": id, "kind": "path_match", "message": id, "answers": ["approve"], "answer": null,
           "earlier_answer": {"answer": {"answer": "approve", "head": "e".repeat(40)},
               "reapplicable": reapplicable,
               "not_reapplicable_reason": if reapplicable { Value::Null } else { json!("answer") },
               "changed_since": since, "content_changed": content}})
}

fn since(changed: Value) -> Value {
    json!({"commits": 1, "item_paths": ["lib/x.ex"], "item_paths_changed": changed})
}

#[test]
fn reapply_usage_errors_send_nothing() {
    let p = checkout();
    let mock = reapply_server(true, json!([]), store_all);
    let many: Vec<String> = (0..201).map(|i| format!("q:{i}")).collect();
    let mut many_args = vec!["cr", "reapply"];
    many_args.extend(many.iter().map(String::as_str));
    for args in [
        vec!["cr", "reapply"],
        vec!["cr", "reapply", "q:1", "--untouched"],
        vec!["cr", "reapply", "q:1", "q:2", "q:1"],
        many_args,
    ] {
        let output = run(&p, &mock, &args);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{args:?}: {}",
            stderr(&output)
        );
        if args.len() == 5 {
            assert!(
                stderr(&output).contains("names item q:1 twice"),
                "{}",
                stderr(&output)
            );
        }
    }
    assert!(
        mock.requests().is_empty(),
        "nothing was sent, not even the branch lookup"
    );
}

#[test]
fn reapply_posts_named_ids_at_the_change_requests_head() {
    let p = checkout();
    let mock = reapply_server(true, json!([]), store_all);
    let output = run(
        &p,
        &mock,
        &[
            "cr",
            "reapply",
            "-n",
            "42",
            "path_match:77de",
            "q:9",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let requests = mock.requests();
    let paths: Vec<_> = requests
        .iter()
        .map(|r| format!("{} {}", r.method, r.path))
        .collect();
    assert_eq!(
        paths,
        [
            "GET /api/v1/openapi",
            "GET /api/v1/projects/goodcases/change-requests/42",
            "POST /api/v1/projects/goodcases/change-requests/42/review/reapply"
        ]
    );
    assert_eq!(
        requests[2].json(),
        json!({"head": "c".repeat(40), "item_ids": ["path_match:77de", "q:9"]})
    );
    let event = last_event(&output);
    assert_eq!(event["type"], "review_reapply");
    assert_eq!(event["number"], 42);
    assert_eq!(event["head"], "c".repeat(40));
    assert_eq!(event["answers"][1]["item_id"], "q:9");
    assert_eq!(event["answers"][1]["answer"]["note"], "q:9");
    assert_eq!(event["skipped"], json!([]));

    let text = run(
        &p,
        &mock,
        &[
            "cr",
            "reapply",
            "-n",
            "42",
            "q:9",
            "--head",
            &"d".repeat(40),
        ],
    );
    assert_eq!(text.status.code(), Some(0), "{}", stderr(&text));
    assert_eq!(
        mock.requests().len(),
        5,
        "--head skips the change request lookup"
    );
    assert_eq!(mock.requests()[4].json()["head"], "d".repeat(40));
    assert!(
        stdout(&text).contains("Re-applied 1 answer at head `dddddddddddd`:\n- `q:9`: approve; re-applied from head `eeeeeeeeeeee`, first answered by user 7 at 2026-11-30T10:00:00Z"),
        "{}",
        stdout(&text)
    );
}

#[test]
fn reapply_untouched_picks_only_items_whose_paths_and_content_did_not_change() {
    let p = checkout();
    let items = json!([
        earlier_item("a:1", true, since(json!(false)), json!(false)),
        earlier_item("b:2", true, since(json!(true)), json!(false)),
        earlier_item(
            "q:3",
            true,
            json!({"commits": 1, "item_paths": null, "item_paths_changed": null}),
            json!(false)
        ),
        earlier_item("c:4", true, since(json!(false)), json!(true)),
        earlier_item("u:5", true, since(json!(false)), Value::Null),
        earlier_item("h:6", true, Value::Null, json!(false)),
        earlier_item("r:7", false, since(json!(false)), json!(false)),
        earlier_item(
            "m:8",
            true,
            json!({"commits": 1, "item_paths": ["x"]}),
            json!(false)
        ),
        earlier_item("a:9", true, since(json!(false)), json!(false)),
    ]);
    let mock = reapply_server(true, items.clone(), store_all);
    let output = run(
        &p,
        &mock,
        &["cr", "reapply", "-n", "42", "--untouched", "--json"],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let post = mock
        .requests()
        .into_iter()
        .find(|r| r.method == "POST")
        .unwrap();
    assert_eq!(
        post.json(),
        json!({"head": "a".repeat(40), "item_ids": ["a:1", "a:9"]})
    );
    let event = last_event(&output);
    assert_eq!(event["head"], "a".repeat(40));
    assert_eq!(
        event["skipped"],
        json!([
            {"item_id": "b:2", "reason": "item_paths_changed"},
            {"item_id": "q:3", "reason": "item_paths_unknown"},
            {"item_id": "c:4", "reason": "content_changed"},
            {"item_id": "u:5", "reason": "content_unknown"},
            {"item_id": "h:6", "reason": "history_rewritten"},
            {"item_id": "m:8", "reason": "item_paths_unknown"},
        ])
    );

    // The count cr review shows is the number --untouched posted.
    let review = run(&p, &mock, &["cr", "review", "-n", "42"]);
    assert!(
        stdout(&review).contains(&format!(
            "2 items are untouched since their earlier answer (same paths, same content): `goodflows cr reapply -n 42 --untouched --head {}`",
            "a".repeat(40)
        )),
        "{}",
        stdout(&review)
    );
    assert!(
        stdout(&review).contains("6 more items have"),
        "{}",
        stdout(&review)
    );
    assert!(
        stdout(&review).contains("\nr:7 (path_match): r:7\n"),
        "{}",
        stdout(&review)
    );
    let review = run(&p, &mock, &["cr", "review", "-n", "42", "--json"]);
    success(&review);
    assert_eq!(
        last_event(&review),
        json!({"type": "review_packet", "schema_version": 1, "number": 42, "packet": {
            "verdict": "needs_review", "head": "a".repeat(40), "items": items}})
    );

    let before = mock.requests().len();
    let mismatch = run(
        &p,
        &mock,
        &[
            "cr",
            "reapply",
            "-n",
            "42",
            "--untouched",
            "--head",
            &"b".repeat(40),
        ],
    );
    assert_eq!(mismatch.status.code(), Some(1));
    let message = stderr(&mismatch);
    assert!(
        message.contains(&"b".repeat(40)) && message.contains(&"a".repeat(40)),
        "{message}"
    );
    assert!(
        mock.requests()[before..].iter().all(|r| r.method == "GET"),
        "nothing posted"
    );
}

#[test]
fn reapply_untouched_with_nothing_untouched_only_reads() {
    let p = checkout();
    // As from a server without re-apply: no earlier_answer at all.
    let items = json!([{"id": "q:1", "kind": "question", "message": "q", "answers": ["choose"], "answer": null}]);
    let mock = reapply_server(false, items, |_| panic!("no POST"));
    let output = run(&p, &mock, &["cr", "reapply", "-n", "42", "--untouched"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("Nothing re-applied"),
        "{}",
        stdout(&output)
    );
    assert!(mock.requests().iter().all(|r| r.method == "GET"));
}

#[test]
fn reapply_says_when_the_server_does_not_describe_the_route() {
    let p = checkout();
    let mock = reapply_server(false, json!([]), |_| panic!("no POST"));
    let output = run(&p, &mock, &["cr", "reapply", "-n", "42", "q:1"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("the server does not support re-apply yet"),
        "{}",
        stderr(&output)
    );
    let paths: Vec<_> = mock.requests().iter().map(|r| r.path.clone()).collect();
    assert_eq!(paths, ["/api/v1/openapi"]);
}

#[test]
fn reapply_names_refused_items_and_the_new_head() {
    let p = checkout();
    let refused = reapply_server(true, json!([]), |_| {
        Reply::Status(
            422,
            vec![],
            json!({"errors": {"item_ids[1]": ["is not reapplicable: answer"]}}).to_string(),
        )
    });
    let output = run(&p, &refused, &["cr", "reapply", "-n", "42", "a:1", "b:2"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("cr reapply failed: nothing was re-applied; the server refused b:2: is not reapplicable: answer"),
        "{}",
        stderr(&output)
    );
    assert!(!stderr(&output).contains("a:1"), "{}", stderr(&output));

    let stale = reapply_server(true, json!([]), |_| {
        Reply::Status(
            409,
            vec![],
            json!({"errors": {"detail": "stale", "head": "f".repeat(40)}}).to_string(),
        )
    });
    let output = run(
        &p,
        &stale,
        &[
            "cr",
            "reapply",
            "-n",
            "42",
            "a:1",
            "--head",
            &"0".repeat(40),
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains(&format!(
            "cr reapply failed: change request #42 moved to head {}; nothing was re-applied; read goodflows cr review again",
            "f".repeat(40)
        )),
        "{}",
        stderr(&output)
    );

    let merged = reapply_server(true, json!([]), |_| {
        Reply::Status(
            409,
            vec![],
            json!({"errors": {"detail": "merged"}}).to_string(),
        )
    });
    let output = run(&p, &merged, &["cr", "reapply", "-n", "42", "a:1"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output)
            .contains(r#"cr reapply failed: conflict (HTTP 409): {"errors":{"detail":"merged"}}"#),
        "{}",
        stderr(&output)
    );
}

/// A git that reports `version` as 2.37.1, older than `merge-tree
/// --write-tree`, and runs the real git for everything else.
fn git_older_than_2_38(p: &Project) -> String {
    let dir = p.dir.join(".goodflows/old-git");
    std::fs::create_dir_all(&dir).unwrap();
    let real = std::process::Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    let real = String::from_utf8(real.stdout).unwrap();
    std::fs::write(
        dir.join("git"),
        format!(
            "#!/bin/sh\ncase \"$1\" in version|--version) echo 'git version 2.37.1'; exit 0;; esac\nexec {} \"$@\"\n",
            real.trim()
        ),
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir.join("git"), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    format!(
        "{}:{}",
        dir.display(),
        std::env::var("PATH").unwrap_or_default()
    )
}

/// The resolution of `notes/plan.txt` the merge commits below share.
const RESOLVED_PLAN: &str = "one\ntwo (branch and main)\nthree\nfour\nfive\n";

/// `main` and `feat/login` changed the same line of `notes/plan.txt`.
/// `.gitattributes` names a merge driver only a user's config defines.
fn conflicting_branches() -> Project {
    let p = Project::new(CONFIG);
    git(&p, &["init", "-q", "-b", "main"]);
    std::fs::create_dir_all(p.dir.join("notes")).unwrap();
    std::fs::write(
        p.dir.join("notes/plan.txt"),
        "one\ntwo\nthree\nfour\nfive\n",
    )
    .unwrap();
    std::fs::write(p.dir.join("other.txt"), "a\n").unwrap();
    std::fs::write(p.dir.join(".gitattributes"), "*.txt merge=keepours\n").unwrap();
    std::fs::write(p.dir.join(".gitignore"), ".goodflows/\n").unwrap();
    git(&p, &["add", "."]);
    git(&p, &["commit", "-q", "-m", "base"]);
    git(&p, &["checkout", "-q", "-b", "feat/login"]);
    std::fs::write(
        p.dir.join("notes/plan.txt"),
        "one\ntwo (branch)\nthree\nfour\nfive\n",
    )
    .unwrap();
    git(&p, &["commit", "-q", "-am", "branch"]);
    git(&p, &["checkout", "-q", "main"]);
    std::fs::write(
        p.dir.join("notes/plan.txt"),
        "one\ntwo (main)\nthree\nfour\nfive\n",
    )
    .unwrap();
    git(&p, &["commit", "-q", "-am", "main"]);
    p
}

/// Merges `feat/login` onto `base` on a detached HEAD, resolves the
/// conflict as [`RESOLVED_PLAN`] and returns the merge commit.
fn resolve_merge(p: &Project, base: &str, date: &str) -> String {
    git(p, &["checkout", "-q", "--detach", base]);
    let merged = std::process::Command::new("git")
        .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
        .args(["merge", "-q", "--no-ff", "-m", "merge", "feat/login"])
        .current_dir(&p.dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(!merged.status.success(), "the merge conflicts");
    std::fs::write(p.dir.join("notes/plan.txt"), RESOLVED_PLAN).unwrap();
    git(p, &["add", "notes/plan.txt"]);
    let committed = std::process::Command::new("git")
        .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
        .args(["commit", "-q", "--no-edit"])
        .current_dir(&p.dir)
        .env("GIT_AUTHOR_DATE", date)
        .env("GIT_COMMITTER_DATE", date)
        .output()
        .unwrap();
    assert!(committed.status.success(), "{}", stderr(&committed));
    git(p, &["rev-parse", "HEAD"])
}

/// The patch_id of qa-scenarios' hand pipeline, under git's defaults.
fn hand_patch_id(p: &Project, merged: &str) -> String {
    let script = r#"set -e
M=$1
P1=$(git rev-parse "$M^1"); P2=$(git rev-parse "$M^2")
T=$(git -c merge.conflictStyle=merge merge-tree --write-tree $P1 $P2 | head -1)
git -c diff.noprefix=false diff --no-color --no-ext-diff --no-textconv --no-renames --src-prefix=a/ --dst-prefix=b/ $T $M | LC_ALL=C sed -E 's/^-(<<<<<<<|>>>>>>>) .*/-\1/' | git patch-id --stable"#;
    let output = std::process::Command::new("sh")
        .args(["-c", script, "sh", merged])
        .current_dir(&p.dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", stderr(&output));
    let id = String::from_utf8(output.stdout).unwrap();
    let id = id.split(' ').next().unwrap().to_owned();
    assert_eq!(id.len(), 40, "{id}");
    id
}

/// A server that describes the resolution route when `describes`, and
/// answers each report with `reply`.
fn resolution_server(
    describes: bool,
    reply: impl Fn(&Request) -> Reply + Send + Sync + 'static,
) -> Mock {
    Mock::start(
        move |r: &Request, _| match (r.method.as_str(), r.path.as_str()) {
            ("GET", "/api/v1/openapi") => {
                let mut paths = json!({"/api/v1/projects/{project}/merge-leases/{lease_id}/heartbeat": {"post": {}}});
                if describes {
                    paths["/api/v1/projects/{project}/merge-leases/{lease_id}/resolution"] =
                        json!({"put": {}});
                }
                ok(json!({"paths": paths}))
            }
            ("PUT", "/api/v1/projects/goodcases/merge-leases/7c0e/resolution") => reply(r),
            (method, path) => panic!("unexpected {method} {path}"),
        },
    )
}

/// Stores the report as the server does and returns it.
fn store_resolution(r: &Request) -> Reply {
    let body = r.json();
    ok(json!({"data": {
        "lease_id": "7c0e", "change_request": 7, "head": "a".repeat(40), "base": "b".repeat(40),
        "commit": body["commit"], "paths": body["paths"], "patch_id": body["patch_id"],
        "reported_at": "2026-12-06T10:00:00Z"}}))
}

/// Reports the resolution `commit` holds, and checks that the scratch
/// repository the CLI computes it in is gone afterwards.
fn report_resolution(p: &Project, mock: &Mock, commit: &str, env: &[(&str, &str)]) -> Output {
    let tmp = tempfile::tempdir().unwrap();
    let mut command = p.command();
    for (name, value) in env {
        command.env(name, value);
    }
    let output = command
        .env("TMPDIR", tmp.path())
        .env("GOODFLOWS_URL", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .args([
            "cr",
            "lease",
            "resolution",
            "7c0e",
            "--commit",
            commit,
            "--json",
        ])
        .output()
        .unwrap();
    let left: Vec<_> = std::fs::read_dir(tmp.path()).unwrap().collect();
    assert!(left.is_empty(), "left behind: {left:?}");
    output
}

#[test]
fn lease_resolution_reports_the_paths_and_patch_id_of_the_hand_pipeline_whatever_the_config() {
    let p = conflicting_branches();
    let base = git(&p, &["rev-parse", "main"]);
    let merged = resolve_merge(&p, &base, "2026-12-01T10:00:00Z");
    let expected = hand_patch_id(&p, &merged);
    let mock = resolution_server(true, store_resolution);

    let output = report_resolution(&p, &mock, &merged[..12], &[]);
    success(&output);
    let event = last_event(&output);
    assert_eq!(event["type"], "merge_resolution");
    let resolution = &event["resolution"];
    assert_eq!(resolution["commit"], merged);
    assert_eq!(resolution["paths"], json!(["notes/plan.txt"]));
    assert_eq!(resolution["patch_id"], expected);
    for key in ["lease_id", "change_request", "head", "base", "reported_at"] {
        assert!(!resolution[key].is_null(), "{key}: {event}");
    }
    let put = mock.requests().pop().unwrap();
    assert_eq!(
        put.json(),
        json!({"commit": merged, "paths": ["notes/plan.txt"], "patch_id": expected})
    );

    // A user config that changes every part of the pipeline when not
    // pinned, and a merge driver that would keep one side.
    let hostile = p.dir.join(".goodflows/gitconfig");
    std::fs::create_dir_all(hostile.parent().unwrap()).unwrap();
    std::fs::write(
        &hostile,
        "[merge]\n\tconflictStyle = zdiff3\n[merge \"keepours\"]\n\tdriver = true\n\
         [diff]\n\tnoprefix = true\n\talgorithm = patience\n\tcontext = 1\n\texternal = /bin/false\n\
         \tmnemonicPrefix = true\n\tinterHunkContext = 5\n\
         [color]\n\tdiff = always\n[core]\n\tquotePath = true\n[patchid]\n\tverbatim = true\n",
    )
    .unwrap();
    let hostile = hostile.to_str().unwrap();
    let output = report_resolution(&p, &mock, &merged, &[("GIT_CONFIG_GLOBAL", hostile)]);
    success(&output);
    assert_eq!(last_event(&output)["resolution"]["patch_id"], expected);
    // The same settings in the repository's own config, which every git
    // command reads, are pinned too.
    let local = p.dir.join(".goodflows/local-gitconfig");
    let attributes = p.dir.join(".goodflows/attributes");
    std::fs::write(&attributes, "*.txt binary\n").unwrap();
    std::fs::write(
        &local,
        format!(
            "[merge]\n\tconflictStyle = diff3\n\trenormalize = true\n\
             [diff]\n\tnoprefix = true\n\talgorithm = histogram\n\tcontext = 0\n\texternal = /bin/false\n\
             \tmnemonicPrefix = true\n\tinterHunkContext = 5\n\tsuppressBlankEmpty = true\n\
             [color]\n\tdiff = always\n[core]\n\tquotePath = false\n\tattributesFile = {}\n\
             [patchid]\n\tverbatim = true\n",
            attributes.display()
        ),
    )
    .unwrap();
    git(&p, &["config", "include.path", local.to_str().unwrap()]);
    let output = report_resolution(&p, &mock, &merged, &[("GIT_CONFIG_GLOBAL", hostile)]);
    git(&p, &["config", "--unset", "include.path"]);
    success(&output);
    assert_eq!(last_event(&output)["resolution"]["patch_id"], expected);

    // Settings no flag pins: drivers in the repository's config, which the
    // committed `*.txt merge=keepours` or info/attributes select, the big
    // file threshold, info/attributes itself, and git's environment.
    let info = p.dir.join(".git/info");
    std::fs::create_dir_all(&info).unwrap();
    type Pairs<'a> = &'a [(&'a str, &'a str)];
    let cases: [(Pairs, &str, Pairs); 7] = [
        (&[("merge.keepours.driver", "true")], "", &[]),
        (&[("diff.foo.binary", "true")], "*.txt diff=foo\n", &[]),
        (&[], "*.txt -diff\n", &[]),
        (&[("core.bigFileThreshold", "1")], "", &[]),
        (
            &[],
            "",
            &[("GIT_CONFIG_PARAMETERS", "'merge.keepours.driver'='true'")],
        ),
        // attr.tree applies the committed .gitattributes in any repository.
        (
            &[],
            "",
            &[
                ("GIT_CONFIG_COUNT", "2"),
                ("GIT_CONFIG_KEY_0", "attr.tree"),
                ("GIT_CONFIG_VALUE_0", &merged),
                ("GIT_CONFIG_KEY_1", "merge.keepours.driver"),
                ("GIT_CONFIG_VALUE_1", "true"),
            ],
        ),
        (&[], "", &[("GIT_DIFF_OPTS", "--unified=0")]),
    ];
    for (config, attributes, env) in cases {
        for (key, value) in config {
            git(&p, &["config", key, value]);
        }
        std::fs::write(info.join("attributes"), attributes).unwrap();
        let output = report_resolution(&p, &mock, &merged, env);
        for (key, _) in config {
            git(&p, &["config", "--unset", key]);
        }
        success(&output);
        assert_eq!(
            last_event(&output)["resolution"]["patch_id"],
            expected,
            "{config:?} {attributes:?} {env:?}"
        );
    }
    std::fs::remove_file(info.join("attributes")).unwrap();

    // The same resolution rebuilt at another time, and on a newer base
    // that leaves the resolved file alone, gets the same patch_id.
    let again = resolve_merge(&p, &base, "2026-12-03T12:00:00Z");
    assert_ne!(again, merged);
    git(&p, &["checkout", "-q", "main"]);
    std::fs::write(p.dir.join("other.txt"), "b\n").unwrap();
    git(&p, &["commit", "-q", "-am", "other"]);
    let newer = git(&p, &["rev-parse", "main"]);
    let rebased = resolve_merge(&p, &newer, "2026-12-04T12:00:00Z");
    for commit in [&again, &rebased] {
        let output = report_resolution(&p, &mock, commit, &[]);
        success(&output);
        let resolution = &last_event(&output)["resolution"];
        assert_eq!(resolution["commit"], **commit);
        assert_eq!(resolution["patch_id"], expected);
    }
    assert_eq!(hand_patch_id(&p, &rebased), expected);
}

#[test]
fn lease_resolution_handles_non_utf8_content_and_a_non_ascii_path() {
    let path = "résolution notes.txt";
    let p = branch_off(&[], &[(path, b"caf\xe9\n")]);
    let commit = |text: &[u8]| {
        std::fs::write(p.dir.join(path), text).unwrap();
        git(&p, &["commit", "-q", "-am", "edit"]);
    };
    commit(b"caf\xe9 left\n");
    git(&p, &["checkout", "-q", "main"]);
    commit(b"caf\xe9 right\n");
    // `-s ours` stops before the commit without a conflict to clear.
    let merge = ["merge", "-q", "--no-commit", "-s", "ours", "feat/login"];
    git(&p, &merge);
    commit(b"caf\xe9 left and right\n");
    let merged = git(&p, &["rev-parse", "HEAD"]);
    let mock = resolution_server(true, store_resolution);
    success(&report_resolution(&p, &mock, &merged, &[]));
    assert_eq!(
        mock.requests().pop().unwrap().json(),
        json!({"commit": merged, "paths": [path], "patch_id": hand_patch_id(&p, &merged)})
    );
}

#[test]
fn lease_resolution_fetches_the_blobs_a_partial_clone_lacks() {
    let p = conflicting_branches();
    // The target also changed a file the branch left alone, which the
    // merge never reads.
    let untouched = git(&p, &["rev-parse", "main:other.txt"]);
    std::fs::write(p.dir.join("other.txt"), "b\n").unwrap();
    git(&p, &["commit", "-q", "-am", "other"]);
    let base = git(&p, &["rev-parse", "main"]);
    let merged = resolve_merge(&p, &base, "2026-12-01T10:00:00Z");
    let expected = hand_patch_id(&p, &merged);
    git(&p, &["branch", "merged", &merged]);
    git(&p, &["config", "uploadpack.allowFilter", "true"]);
    git(&p, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
    let clone = Project::new(CONFIG);
    let dir = clone.dir.join("clone");
    let url = format!("file://{}", p.dir.display());
    let cloned = std::process::Command::new("git")
        .args(["clone", "-q", "--no-checkout", "--filter=blob:none", &url])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(cloned.status.success(), "{}", stderr(&cloned));
    let clone = Project { dir };
    std::fs::write(clone.dir.join("goodflows.toml"), CONFIG).unwrap();
    let missing = git(
        &clone,
        &["rev-list", "--objects", "--missing=print", "--all"],
    );
    assert!(missing.lines().any(|l| l.starts_with('?')), "{missing}");

    let mock = resolution_server(true, store_resolution);
    let output = report_resolution(&clone, &mock, &merged, &[]);
    success(&output);
    let resolution = &last_event(&output)["resolution"];
    assert_eq!(resolution["paths"], json!(["notes/plan.txt"]));
    assert_eq!(resolution["patch_id"], expected);
    let missing = git(
        &clone,
        &["rev-list", "--objects", "--missing=print", "--all"],
    );
    assert!(
        missing.lines().any(|l| l == format!("?{untouched}")),
        "only the blobs the merge reads are fetched:\n{missing}"
    );
}

#[test]
fn lease_resolution_in_a_treeless_clone_of_a_criss_cross_merge_says_to_fetch_the_trees() {
    let p = conflicting_branches();
    let commit = |message: &str, path: &str, text: &str| {
        std::fs::write(p.dir.join(path), text).unwrap();
        git(&p, &["add", path]);
        git(&p, &["commit", "-q", "-m", message]);
    };
    // Two branches that merge each other give the final merge two merge
    // bases, so merge-tree first merges the bases against their own base.
    git(&p, &["checkout", "-q", "-b", "cc1", "main"]);
    git(&p, &["branch", "cc2"]);
    commit("y1", "y.txt", "p\nq\nr\n");
    git(&p, &["checkout", "-q", "cc2"]);
    commit("z2", "z.txt", "p\nQ2\nr\n");
    let first = git(&p, &["rev-parse", "cc1"]);
    git(&p, &["checkout", "-q", "cc1"]);
    git(&p, &["merge", "-q", "--no-edit", "cc2"]);
    git(&p, &["checkout", "-q", "cc2"]);
    git(&p, &["merge", "-q", "--no-edit", &first]);
    git(&p, &["checkout", "-q", "cc1"]);
    commit("one", "y.txt", "p\nONE\nr\n");
    git(&p, &["checkout", "-q", "cc2"]);
    commit("two", "y.txt", "p\nTWO\nr\n");
    let conflicted = std::process::Command::new("git")
        .args(["-c", "user.name=T", "-c", "user.email=t@example.com"])
        .args(["merge", "-q", "cc1"])
        .current_dir(&p.dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .output()
        .unwrap();
    assert!(!conflicted.status.success(), "the merge conflicts");
    commit("merged", "y.txt", "p\nONETWO\nr\n");
    let merged = git(&p, &["rev-parse", "HEAD"]);
    let bases = git(&p, &["merge-base", "--all", "HEAD^1", "HEAD^2"]);
    assert_eq!(bases.lines().count(), 2, "{bases}");
    git(&p, &["config", "uploadpack.allowFilter", "true"]);
    git(&p, &["config", "uploadpack.allowAnySHA1InWant", "true"]);

    let clone = Project::new(CONFIG);
    let dir = clone.dir.join("clone");
    let url = format!("file://{}", p.dir.display());
    let cloned = std::process::Command::new("git")
        .args(["clone", "-q", "--no-checkout", "--filter=tree:0", &url])
        .arg(&dir)
        .output()
        .unwrap();
    assert!(cloned.status.success(), "{}", stderr(&cloned));
    let clone = Project { dir };
    std::fs::write(clone.dir.join("goodflows.toml"), CONFIG).unwrap();

    let mock = resolution_server(true, |_| panic!("no report"));
    let output = report_resolution(&clone, &mock, &merged, &[]);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    let event = last_event(&output);
    assert_eq!(event["code"], "runtime");
    let message = event["message"].as_str().unwrap();
    assert!(
        message.contains("merge-tree")
            && message.contains("nothing was sent")
            && message
                .ends_with("run git fetch --refetch --filter=blob:none origin, then report again"),
        "{message}"
    );
    assert!(mock.requests().is_empty());
}

#[test]
fn lease_resolution_refuses_what_is_not_a_resolution_and_sends_nothing() {
    let p = conflicting_branches();
    let base = git(&p, &["rev-parse", "main"]);
    let merged = resolve_merge(&p, &base, "2026-12-01T10:00:00Z");
    let mock = resolution_server(true, |_| panic!("no report"));

    let refused = |commit: &str, env: &[(&str, &str)]| {
        let output = report_resolution(&p, &mock, commit, env);
        assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
        let event = last_event(&output);
        assert_eq!(event["code"], "runtime");
        event["message"].as_str().unwrap().to_owned()
    };
    let one_parent = refused(&base, &[]);
    assert!(
        one_parent.contains("has 1 parent")
            && one_parent.contains("nothing was sent")
            && one_parent.contains("pass the full SHA of the merge commit"),
        "{one_parent}"
    );
    // A merge commit equal to the automatic merge holds no resolution.
    git(&p, &["checkout", "-q", "--detach", &base]);
    std::fs::write(p.dir.join(".gitattributes"), "").unwrap();
    git(&p, &["commit", "-q", "-am", "no driver"]);
    git(&p, &["checkout", "-q", "-b", "clean"]);
    std::fs::write(p.dir.join("other.txt"), "c\n").unwrap();
    git(&p, &["commit", "-q", "-am", "other"]);
    git(&p, &["checkout", "-q", "--detach", "HEAD~1"]);
    git(&p, &["merge", "-q", "--no-ff", "-m", "clean", "clean"]);
    let clean = git(&p, &["rev-parse", "HEAD"]);
    let message = refused(&clean, &[]);
    assert!(
        message.contains("holds no conflict resolution")
            && message.contains("nothing was sent")
            && message.contains("go on without reporting"),
        "{message}"
    );
    let message = refused(&merged, &[("PATH", &git_older_than_2_38(&p))]);
    assert!(
        message.contains("2.38") && message.contains("nothing was sent"),
        "{message}"
    );
    assert!(mock.requests().is_empty());
}

#[test]
fn lease_resolution_says_an_older_server_lacks_the_route_and_sends_nothing() {
    let p = conflicting_branches();
    let base = git(&p, &["rev-parse", "main"]);
    let merged = resolve_merge(&p, &base, "2026-12-01T10:00:00Z");
    // One server's document lacks the route; the other serves no document.
    let without_route = resolution_server(false, |_| panic!("no report"));
    let without_document =
        Mock::start(
            |r: &Request, _| match (r.method.as_str(), r.path.as_str()) {
                ("GET", "/api/v1/openapi") => Reply::Status(
                    404,
                    vec![],
                    json!({"errors": {"detail": "Not Found"}}).to_string(),
                ),
                (method, path) => panic!("unexpected {method} {path}"),
            },
        );
    for mock in [&without_route, &without_document] {
        let output = report_resolution(&p, mock, &merged, &[]);
        assert_eq!(output.status.code(), Some(1));
        let event = last_event(&output);
        assert_eq!(event["code"], "runtime");
        let message = event["message"].as_str().unwrap();
        assert!(
            message
                .starts_with("cr lease resolution failed: the server is older than this command")
                && message.contains("nothing was sent")
                && message.ends_with("or upgrade the server"),
            "{message}"
        );
        let sent: Vec<_> = mock
            .requests()
            .iter()
            .map(|r| format!("{} {}", r.method, r.path))
            .collect();
        assert_eq!(sent, ["GET /api/v1/openapi"]);
    }
}

#[test]
fn lease_resolution_names_each_refusal() {
    let p = conflicting_branches();
    let base = git(&p, &["rev-parse", "main"]);
    let merged = resolve_merge(&p, &base, "2026-12-01T10:00:00Z");
    let refusal = |status: u16, body: Value| {
        let mock = resolution_server(true, move |_| {
            Reply::Status(status, vec![], body.to_string())
        });
        let output = report_resolution(&p, &mock, &merged, &[]);
        assert_eq!(output.status.code(), Some(1));
        let event = last_event(&output);
        assert_eq!(event["code"], "runtime");
        event["message"].as_str().unwrap().to_owned()
    };
    assert_eq!(
        refusal(409, json!({"errors": {"error": "lease_not_active", "detail": "x"}})),
        "cr lease resolution failed: lease 7c0e is no longer active (unknown, released or expired); acquire a new one with goodflows cr lease acquire"
    );
    let head = "f".repeat(40);
    let stale = refusal(
        409,
        json!({"errors": {"error": "stale_head", "head": head, "detail": "x"}}),
    );
    assert!(
        stale.starts_with("cr lease resolution failed: lease 7c0e")
            && stale.contains(&format!("which is now {head}")),
        "{stale}"
    );
    let large = refusal(413, json!({"errors": {"detail": "Request body too large"}}));
    assert!(
        large.contains("larger than the server accepts")
            && large.contains(&merged)
            && large.contains("merge the target into the branch by hand"),
        "{large}"
    );
    let invalid = refusal(
        422,
        json!({"errors": {"patch_id": ["is invalid"], "paths[0]": ["has a control character"]}}),
    );
    assert!(
        invalid.contains("patch_id: is invalid")
            && invalid.contains("paths[0]: has a control character")
            && invalid.contains("merge the target into the branch by hand"),
        "{invalid}"
    );
}

#[test]
fn lease_heartbeat_refused_for_review_says_the_server_released_the_lease() {
    let p = checkout();
    let mock = Mock::start(|_, _| {
        Reply::Status(
            409,
            vec![],
            json!({"errors": {"error": "needs_review", "detail": "The verdict needs review"}})
                .to_string(),
        )
    });
    let output = run(&p, &mock, &["cr", "lease", "heartbeat", "7c0e", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let event = last_event(&output);
    assert_eq!(event["code"], "runtime");
    assert_eq!(
        event["message"],
        "cr lease heartbeat failed: the verdict of lease 7c0e's change request needs review (needs_review), so the server released the lease; answer the review (goodflows cr review), then acquire again with goodflows cr lease acquire"
    );
    // Only a 409 is the review refusal: a 503 that quotes needs_review stays a server error.
    let down = Mock::start(|_, _| {
        Reply::Status(
            503,
            vec![("retry-after".into(), "0".into())],
            json!({"errors": {"error": "needs_review", "detail": "The verdict needs review"}})
                .to_string(),
        )
    });
    let output = run(&p, &down, &["cr", "lease", "heartbeat", "7c0e", "--json"]);
    assert_eq!(output.status.code(), Some(1));
    let message = last_event(&output)["message"].as_str().unwrap().to_owned();
    assert!(
        message.starts_with("cr heartbeat failed: ") && message.contains("HTTP 503"),
        "{message}"
    );
    assert!(!message.contains("cr lease heartbeat failed"), "{message}");
}

#[test]
fn an_unset_project_env_fails_before_any_request() {
    let p =
        Project::new(&CONFIG.replace("project = 'goodcases'", "project_env = 'GOODFLOWS_PROJECT'"));
    let mock = Mock::start(|_, _| ok(json!({"data": []})));
    let output = run(&p, &mock, &["cr", "verdict", "-n", "42"]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("cr verdict requires a project: set GOODFLOWS_PROJECT (reporting project_env) or write [reporting] project = \"<slug>\""),
        "{}",
        stderr(&output)
    );
    assert!(mock.requests().is_empty());
}

fn verdict(state: &str) -> Value {
    json!({"state": state, "head": "c".repeat(40), "policy_version": 3, "reasons": [
        {"rule": "one_way_door", "outcome": state, "subject": [], "message": "Review this decision"}]})
}

#[test]
fn verdict_reports_the_state_and_local_head() {
    let p = checkout();
    let mock = Mock::start(|_, _| ok(json!({"data": verdict("needs_review")})));
    let output = run(&p, &mock, &["cr", "verdict", "-n", "7", "--json"]);
    success(&output);
    assert_eq!(calls(&mock), [format!("GET {QUEUE}/7/verdict")]);
    assert_eq!(
        last_event(&output),
        json!({"type": "change_request_verdict", "schema_version": 1, "number": 7,
               "verdict": verdict("needs_review"), "local_head": git(&p, &["rev-parse", "HEAD"])})
    );
}

#[test]
fn wait_polls_until_a_state_and_exits_75_on_timeout() {
    let p = checkout();
    for (until, options, code, reads, last) in [
        ("mergeable", ["--timeout", "0"], 75, 1, "needs_review"),
        ("mergeable,blocked", ["--interval", "1"], 0, 2, "blocked"),
    ] {
        let mock = Mock::start(|_, index| {
            let state = ["needs_review", "blocked"][index];
            ok(json!({"data": verdict(state)}))
        });
        let args = ["cr", "wait", "-n", "7", "--json", "--until", until];
        let output = run(&p, &mock, &[&args[..], &options].concat());
        assert_eq!(output.status.code(), Some(code), "{until}");
        assert_eq!(calls(&mock), vec![format!("GET {QUEUE}/7/verdict"); reads]);
        let states: Vec<_> = until.split(',').collect();
        assert_eq!(
            last_event(&output),
            json!({"type": "change_request_verdict", "schema_version": 1, "number": 7,
                   "verdict": verdict(last), "until": states, "timed_out": code == 75})
        );
    }
}

const QUEUE: &str = "/api/v1/projects/goodcases/change-requests";
const FUTURE: &str = "2999-01-01T00:00:00Z";

fn queue_entry(
    cr: u64,
    entry: &str,
    head: &str,
    target: &str,
    position: u64,
    claim_by: Option<&str>,
) -> Value {
    json!({"entry_id": entry, "change_request": cr, "head": head, "target_branch": target,
           "position": position, "state": if claim_by.is_some() { "ready" } else { "waiting" },
           "claim_by": claim_by})
}

fn queue_event(id: u64, kind: &str, cr: u64, data: Value) -> Value {
    json!({"id": id, "type": kind, "number": cr, "data": data, "actor": null,
           "inserted_at": "2026-12-01T00:00:00Z"})
}

/// A server whose `GET change-requests/2/merge-queue` answers `statuses` in
/// order and whose `GET events` answers `pages` in order (the last of
/// each repeats; events end with a 401 once `pages` runs out).
fn wait_server(statuses: Vec<Reply>, pages: Vec<Reply>) -> Mock {
    let statuses = std::sync::Mutex::new(std::collections::VecDeque::from(statuses));
    let pages = std::sync::Mutex::new(std::collections::VecDeque::from(pages));
    Mock::start(move |r: &Request, _| {
        let path = r.path.split('?').next().unwrap();
        let next = |queue: &std::sync::Mutex<std::collections::VecDeque<Reply>>| {
            queue.lock().unwrap().pop_front().unwrap_or_else(|| {
                Reply::Status(
                    401,
                    vec![],
                    r#"{"errors":{"detail":"Unauthorized"}}"#.into(),
                )
            })
        };
        match (r.method.as_str(), path) {
            ("GET", p) if p == format!("{QUEUE}/2/merge-queue") => next(&statuses),
            ("GET", "/api/v1/projects/goodcases/events") => next(&pages),
            _ => Reply::Status(404, vec![], String::new()),
        }
    })
}

fn page(events: Vec<Value>, next: Option<u64>) -> Reply {
    ok(json!({"data": events, "next_cursor": next}))
}

fn calls(mock: &Mock) -> Vec<String> {
    mock.requests()
        .iter()
        .map(|r| format!("{} {}", r.method, r.path))
        .collect()
}

#[test]
fn queue_join_posts_the_reported_revision_and_reports_new_and_duplicate_entries() {
    let p = checkout();
    // The change request's reported head is not this checkout's HEAD.
    let reported = "c".repeat(40);
    // Its target is not this checkout's default branch either.
    let entry = queue_entry(
        1,
        "e1",
        &reported,
        "release",
        1,
        Some("2026-12-29T10:05:00Z"),
    );
    let replies = std::sync::Mutex::new(vec![
        ok(json!({"data": entry})),
        created(json!({"data": entry})),
    ]);
    let head = reported.clone();
    let entry_reply = entry.clone();
    let mock = Mock::start(move |r: &Request, _| match r.method.as_str() {
        "GET" => {
            let mut stored = cr(1, "open", None);
            stored["head"] = json!(head);
            stored["target_branch"] = json!("release");
            ok(json!({"data": stored}))
        }
        _ => replies
            .lock()
            .unwrap()
            .pop()
            .unwrap_or_else(|| ok(json!({"data": entry_reply}))),
    });
    for _ in 0..2 {
        let output = run(&p, &mock, &["cr", "queue", "join", "-n", "1", "--json"]);
        success(&output);
        // The whole stdout is exactly one JSON event.
        let event: Value = serde_json::from_str(&stdout(&output)).unwrap();
        assert_eq!(event["type"], "merge_queue");
        assert_eq!(event["action"], "join");
        assert_eq!(event["data"], entry);
    }
    assert_eq!(
        calls(&mock),
        [
            format!("GET {QUEUE}/1"),
            format!("POST {QUEUE}/1/merge-queue"),
            format!("GET {QUEUE}/1"),
            format!("POST {QUEUE}/1/merge-queue"),
        ]
    );
    for request in mock.requests().iter().filter(|r| r.method == "POST") {
        assert_eq!(
            request.json(),
            json!({"head": reported, "target_branch": "release"})
        );
    }

    // Text output shows every field of the entry.
    let text = run(&p, &mock, &["cr", "queue", "join", "-n", "1"]);
    success(&text);
    for part in [
        "change_request: 1",
        "position: 1",
        "state: ready",
        "claim_by: 2026-12-29T10:05:00Z",
        "target_branch: release",
        "entry_id: e1",
    ] {
        assert!(stdout(&text).contains(part), "{part}: {}", stdout(&text));
    }
}

#[test]
fn queue_join_names_each_conflict_and_sends_one_request() {
    let p = checkout();
    for code in [
        "not_open",
        "stale_head",
        "target_changed",
        "not_mergeable",
        "already_leased",
    ] {
        let mock = Mock::start(move |r: &Request, _| {
            match r.method.as_str() {
            "GET" => {
                let mut stored = cr(1, "open", None);
                stored["head"] = json!("c".repeat(40));
                ok(json!({"data": stored}))
            }
            _ => Reply::Status(
                409,
                vec![],
                json!({"errors": {"error": code, "detail": "x", "head": "d".repeat(40), "state": "needs_review"}})
                    .to_string(),
            ),
        }
        });
        let output = run(&p, &mock, &["cr", "queue", "join", "-n", "1", "--json"]);
        assert_eq!(output.status.code(), Some(1), "{code}");
        let event = last_event(&output);
        assert_eq!(event["code"], "runtime", "{code}");
        let message = event["message"].as_str().unwrap();
        assert!(
            message.starts_with("cr queue join failed: ") && message.contains(code),
            "{code}: {message}"
        );
        assert!(!message.contains("HTTP 409"), "{code}: {message}");
        if code == "not_open" {
            assert!(message.contains("goodflows cr ready -n 1"), "{message}");
        }
        if code == "already_leased" {
            assert!(
                message.contains("goodflows cr lease release <lease_id>"),
                "{message}"
            );
        }
        assert_eq!(
            mock.requests()
                .iter()
                .filter(|r| r.method == "POST")
                .count(),
            1,
            "{code}"
        );
    }
}

#[test]
fn queue_join_without_a_reported_head_or_target_posts_nothing() {
    let p = checkout();
    for (field, part) in [
        ("head", "has no reported head"),
        ("target_branch", "has no target branch"),
    ] {
        let mock = Mock::start(move |r: &Request, _| match r.method.as_str() {
            "GET" => {
                let mut stored = cr(1, "open", None);
                stored["head"] = json!("c".repeat(40));
                stored["target_branch"] = json!("main");
                stored[field] = Value::Null;
                ok(json!({"data": stored}))
            }
            _ => created(json!({"data": queue_entry(1, "e1", "x", "main", 1, None)})),
        });
        let output = run(&p, &mock, &["cr", "queue", "join", "-n", "1", "--json"]);
        assert_eq!(output.status.code(), Some(1), "{field}");
        let event = last_event(&output);
        assert_eq!(event["type"], "error", "{field}");
        let message = event["message"].as_str().unwrap();
        assert!(
            message.starts_with("cr queue join failed: change request #1 ")
                && message.contains(part)
                && message.contains("-n 1")
                && message.contains("then join again"),
            "{field}: {message}"
        );
        assert_eq!(calls(&mock), [format!("GET {QUEUE}/1")], "{field}");
    }
}

#[test]
fn queue_list_status_and_leave_print_text() {
    let p = checkout();
    let queue = json!([
        queue_entry(1, "e1", &"a".repeat(40), "main", 1, Some(FUTURE)),
        queue_entry(3, "e3", &"c".repeat(40), "release", 1, None),
    ]);
    let lists = std::sync::Mutex::new(vec![ok(json!({"data": []})), ok(json!({"data": queue}))]);
    let mock = Mock::start(move |r: &Request, _| {
        let path = r.path.split('?').next().unwrap();
        match (r.method.as_str(), path) {
            ("GET", "/api/v1/projects/goodcases/merge-queue") => {
                lists.lock().unwrap().pop().unwrap()
            }
            ("GET", p) if p.ends_with("/2/merge-queue") => ok(json!({"data": null})),
            ("DELETE", p) if p.ends_with("/2/merge-queue") => {
                Reply::Status(204, vec![], String::new())
            }
            _ => Reply::Status(404, vec![], String::new()),
        }
    });

    let list = run(&p, &mock, &["cr", "queue", "list"]);
    success(&list);
    let text = stdout(&list);
    let lines: Vec<_> = text.lines().map(str::trim).collect();
    assert_eq!(lines.iter().filter(|l| **l == "-").count(), 2, "{text}");
    let first = text.find("change_request: 1").expect(&text);
    let second = text.find("change_request: 3").expect(&text);
    assert!(first < second, "{text}");
    for part in [
        "entry_id: e1",
        "target_branch: release",
        "state: waiting",
        "claim_by: 2999-01-01T00:00:00Z",
    ] {
        assert!(text.contains(part), "{part}: {text}");
    }

    let empty = run(&p, &mock, &["cr", "queue", "list"]);
    success(&empty);
    assert_eq!(stdout(&empty).trim(), "No change request is queued.");

    let leave = run(&p, &mock, &["cr", "queue", "leave", "-n", "2"]);
    success(&leave);
    assert_eq!(stdout(&leave).trim(), "Not in the merge queue.");

    let absent = run(&p, &mock, &["cr", "queue", "status", "-n", "2"]);
    success(&absent);
    assert_eq!(stdout(&absent).trim(), "Not in the merge queue.");
}

#[test]
fn queue_list_status_and_leave_report_the_server_queue() {
    let p = checkout();
    let queue = json!([
        queue_entry(1, "e1", &"a".repeat(40), "main", 1, Some(FUTURE)),
        queue_entry(2, "e2", &"b".repeat(40), "main", 2, None),
        queue_entry(3, "e3", &"c".repeat(40), "release", 1, Some(FUTURE)),
    ]);
    let listed = queue.clone();
    let statuses = std::sync::Mutex::new(vec![
        Reply::Status(500, vec![], r#"{"errors":{"detail":"boom"}}"#.into()),
        ok(json!({"data": null})),
        ok(json!({"data": queue[1]})),
    ]);
    let mock = Mock::start(move |r: &Request, _| {
        let path = r.path.split('?').next().unwrap();
        match (r.method.as_str(), path) {
            ("GET", "/api/v1/projects/goodcases/merge-queue") => ok(json!({"data": listed})),
            ("GET", p) if p.ends_with("/2/merge-queue") => statuses.lock().unwrap().pop().unwrap(),
            ("DELETE", p) if p.ends_with("/2/merge-queue") => {
                Reply::Status(204, vec![], String::new())
            }
            _ => Reply::Status(404, vec![], String::new()),
        }
    });

    let list = run(&p, &mock, &["cr", "queue", "list", "--json"]);
    success(&list);
    let event = last_event(&list);
    assert_eq!(
        (&event["type"], &event["action"]),
        (&json!("merge_queue"), &json!("list"))
    );
    assert_eq!(event["data"], queue);

    let status = run(&p, &mock, &["cr", "queue", "status", "-n", "2"]);
    success(&status);
    for part in [
        "change_request: 2",
        "position: 2",
        "state: waiting",
        "claim_by: -",
        "target_branch: main",
    ] {
        assert!(
            stdout(&status).contains(part),
            "{part}: {}",
            stdout(&status)
        );
    }

    for _ in 0..2 {
        let leave = run(&p, &mock, &["cr", "queue", "leave", "-n", "2", "--json"]);
        success(&leave);
        let event = last_event(&leave);
        assert_eq!(event["action"], "leave");
        assert!(event.get("data").is_some_and(Value::is_null), "{event}");
    }

    let absent = run(&p, &mock, &["cr", "queue", "status", "-n", "2", "--json"]);
    success(&absent);
    let event = last_event(&absent);
    assert_eq!(event["action"], "status");
    assert!(event.get("data").is_some_and(Value::is_null), "{event}");

    // A failed read is an error, not absence.
    let failed = run(&p, &mock, &["cr", "queue", "status", "-n", "2", "--json"]);
    assert_eq!(failed.status.code(), Some(1));
    let event = last_event(&failed);
    assert_eq!(event["type"], "error");
    assert_eq!(event["code"], "runtime");

    assert_eq!(
        calls(&mock),
        [
            "GET /api/v1/projects/goodcases/merge-queue".to_owned(),
            format!("GET {QUEUE}/2/merge-queue"),
            format!("DELETE {QUEUE}/2/merge-queue"),
            format!("DELETE {QUEUE}/2/merge-queue"),
            format!("GET {QUEUE}/2/merge-queue"),
            format!("GET {QUEUE}/2/merge-queue"),
        ]
    );
}

#[test]
fn queue_commands_without_a_number_use_the_current_branch_change_request() {
    let p = checkout();
    let head = "c".repeat(40);
    let entry = queue_entry(5, "e5", &head, "main", 1, Some(FUTURE));
    let (stored_head, stored_entry) = (head.clone(), entry.clone());
    let mock = Mock::start(move |r: &Request, _| {
        let path = r.path.split('?').next().unwrap();
        let mut stored = cr(5, "open", None);
        stored["head"] = json!(stored_head);
        match (r.method.as_str(), path) {
            ("GET", QUEUE) if r.path.contains("state=open") => ok(json!({"data": [stored]})),
            ("GET", QUEUE) => ok(json!({"data": []})),
            ("GET", p) if p == format!("{QUEUE}/5") => ok(json!({"data": stored})),
            ("DELETE", p) if p == format!("{QUEUE}/5/merge-queue") => {
                Reply::Status(204, vec![], String::new())
            }
            (_, p) if p == format!("{QUEUE}/5/merge-queue") => ok(json!({"data": stored_entry})),
            _ => Reply::Status(404, vec![], String::new()),
        }
    });
    for verb in ["join", "leave", "status", "wait"] {
        let output = run(&p, &mock, &["cr", "queue", verb, "--json"]);
        success(&output);
        let event = last_event(&output);
        assert_eq!(event["action"], verb);
        let expected = if verb == "leave" {
            Value::Null
        } else {
            entry.clone()
        };
        assert_eq!(event["data"], expected, "{verb}");
    }
    let branch =
        |state: &str| format!("GET {QUEUE}?state={state}&source_branch=feat%2Flogin&limit=200");
    let lookup = [branch("draft"), branch("open")];
    let after = |calls: &[&str]| {
        lookup
            .iter()
            .cloned()
            .chain(calls.iter().map(|c| c.to_string()))
            .collect::<Vec<_>>()
    };
    let expected: Vec<String> = [
        after(&[
            &format!("GET {QUEUE}/5"),
            &format!("POST {QUEUE}/5/merge-queue"),
        ]),
        after(&[&format!("DELETE {QUEUE}/5/merge-queue")]),
        after(&[&format!("GET {QUEUE}/5/merge-queue")]),
        after(&[&format!("GET {QUEUE}/5/merge-queue")]),
    ]
    .concat();
    assert_eq!(calls(&mock), expected);
}

#[test]
fn queue_commands_without_a_number_leave_a_draft_to_the_server() {
    let p = checkout();
    let mock = Mock::start(move |r: &Request, _| {
        let path = r.path.split('?').next().unwrap();
        let mut stored = cr(6, "draft", None);
        stored["head"] = json!("c".repeat(40));
        match (r.method.as_str(), path) {
            ("GET", QUEUE) if r.path.contains("state=draft") => ok(json!({"data": [stored]})),
            ("GET", QUEUE) => ok(json!({"data": []})),
            ("GET", p) if p == format!("{QUEUE}/6") => ok(json!({"data": stored})),
            ("POST", p) if p == format!("{QUEUE}/6/merge-queue") => Reply::Status(
                409,
                vec![],
                json!({"errors": {"error": "not_open", "detail": "x"}}).to_string(),
            ),
            ("DELETE", p) if p == format!("{QUEUE}/6/merge-queue") => {
                Reply::Status(204, vec![], String::new())
            }
            ("GET", p) if p == format!("{QUEUE}/6/merge-queue") => ok(json!({"data": null})),
            _ => Reply::Status(404, vec![], String::new()),
        }
    });

    let join = run(&p, &mock, &["cr", "queue", "join", "--json"]);
    assert_eq!(join.status.code(), Some(1), "{}", stdout(&join));
    let message = last_event(&join)["message"].as_str().unwrap().to_owned();
    assert!(
        message.contains("not_open") && message.contains("goodflows cr ready -n 6"),
        "{message}"
    );

    let leave = run(&p, &mock, &["cr", "queue", "leave", "--json"]);
    success(&leave);
    assert!(last_event(&leave)["data"].is_null());

    let status = run(&p, &mock, &["cr", "queue", "status", "--json"]);
    success(&status);
    let event = last_event(&status);
    assert_eq!(event["action"], "status");
    assert!(event.get("data").is_some_and(Value::is_null), "{event}");

    let wait = run(&p, &mock, &["cr", "queue", "wait", "--json"]);
    assert_eq!(wait.status.code(), Some(1), "{}", stdout(&wait));
    assert_eq!(last_event(&wait)["code"], "queue_absent");

    let queue_calls: Vec<String> = calls(&mock)
        .into_iter()
        .filter(|c| c.contains("/merge-queue"))
        .collect();
    assert_eq!(
        queue_calls,
        [
            format!("POST {QUEUE}/6/merge-queue"),
            format!("DELETE {QUEUE}/6/merge-queue"),
            format!("GET {QUEUE}/6/merge-queue"),
            format!("GET {QUEUE}/6/merge-queue"),
        ]
    );
}

#[test]
fn queue_wait_rechecks_status_after_a_promotion_event() {
    let p = checkout();
    let head = "b".repeat(40);
    let waiting = queue_entry(2, "e2", &head, "main", 2, None);
    let ready = queue_entry(2, "e2", &head, "main", 1, Some(FUTURE));
    let mock = wait_server(
        vec![ok(json!({"data": waiting})), ok(json!({"data": ready}))],
        vec![page(
            vec![queue_event(
                41,
                "merge_queue_ready",
                2,
                json!({"entry_id": "e2", "head": head, "target_branch": "main", "claim_by": FUTURE}),
            )],
            Some(41),
        )],
    );
    let output = run(&p, &mock, &["cr", "queue", "wait", "-n", "2", "--json"]);
    success(&output);
    let event = last_event(&output);
    assert_eq!(
        (&event["type"], &event["action"]),
        (&json!("merge_queue"), &json!("wait"))
    );
    assert_eq!(event["data"], ready);
    let requests = calls(&mock);
    assert_eq!(
        requests,
        [
            format!("GET {QUEUE}/2/merge-queue"),
            "GET /api/v1/projects/goodcases/events?wait=30&change_request=2".to_owned(),
            format!("GET {QUEUE}/2/merge-queue"),
        ]
    );

    // A ready entry at the start ends the wait at once.
    let at_once = wait_server(vec![ok(json!({"data": ready}))], vec![]);
    let output = run(&p, &at_once, &["cr", "queue", "wait", "-n", "2"]);
    success(&output);
    assert_eq!(calls(&at_once), [format!("GET {QUEUE}/2/merge-queue")]);
}

#[test]
fn queue_wait_rechecks_after_a_quiet_poll_and_a_retention_gap() {
    let p = checkout();
    let head = "b".repeat(40);
    let waiting = ok(json!({"data": queue_entry(2, "e2", &head, "main", 2, None)}));
    let again = ok(json!({"data": queue_entry(2, "e2", &head, "main", 2, None)}));
    let after_gap = ok(json!({"data": queue_entry(2, "e2", &head, "main", 2, None)}));
    let ready = ok(json!({"data": queue_entry(2, "e2", &head, "main", 1, Some(FUTURE))}));
    let mock = wait_server(
        vec![waiting, again, after_gap, ready],
        vec![
            page(vec![], Some(7)),
            Reply::Status(
                410,
                vec![],
                r#"{"errors":{"detail":"gone"},"latest_cursor":90}"#.into(),
            ),
            page(vec![], Some(90)),
        ],
    );
    let output = run(&p, &mock, &["cr", "queue", "wait", "-n", "2", "--json"]);
    success(&output);
    assert_eq!(
        calls(&mock),
        [
            format!("GET {QUEUE}/2/merge-queue"),
            "GET /api/v1/projects/goodcases/events?wait=30&change_request=2".to_owned(),
            format!("GET {QUEUE}/2/merge-queue"),
            "GET /api/v1/projects/goodcases/events?after=7&wait=30&change_request=2".to_owned(),
            format!("GET {QUEUE}/2/merge-queue"),
            "GET /api/v1/projects/goodcases/events?after=90&wait=30&change_request=2".to_owned(),
            format!("GET {QUEUE}/2/merge-queue"),
        ]
    );
}

#[test]
fn queue_wait_pauses_a_second_after_an_empty_page_that_returns_at_once() {
    let p = checkout();
    let head = "b".repeat(40);
    let waiting = queue_entry(2, "e2", &head, "main", 2, None);
    let ready = queue_entry(2, "e2", &head, "main", 1, Some(FUTURE));
    let statuses = std::sync::Mutex::new(vec![
        ok(json!({"data": ready})),
        ok(json!({"data": waiting})),
        ok(json!({"data": waiting})),
    ]);
    let polled = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let times = polled.clone();
    let mock = Mock::start(move |r: &Request, _| {
        let path = r.path.split('?').next().unwrap();
        match path {
            "/api/v1/projects/goodcases/events" => {
                times.lock().unwrap().push(std::time::Instant::now());
                page(vec![], Some(5))
            }
            p if p == format!("{QUEUE}/2/merge-queue") => statuses.lock().unwrap().pop().unwrap(),
            _ => Reply::Status(404, vec![], String::new()),
        }
    });
    let output = run(&p, &mock, &["cr", "queue", "wait", "-n", "2", "--json"]);
    success(&output);
    let polled = polled.lock().unwrap();
    assert_eq!(polled.len(), 2);
    let gap = polled[1] - polled[0];
    assert!(gap >= std::time::Duration::from_millis(950), "{gap:?}");
}

fn wait_error(p: &Project, mock: &Mock) -> Value {
    let output = run(p, mock, &["cr", "queue", "wait", "-n", "2", "--json"]);
    assert_eq!(output.status.code(), Some(1), "{}", stdout(&output));
    let event = last_event(&output);
    assert_eq!(event["type"], "error", "{event}");
    event
}

#[test]
fn queue_wait_ignores_old_events_and_ends_on_removal_absence_replacement_or_expiry() {
    let p = checkout();
    let head = "b".repeat(40);
    let waiting = || ok(json!({"data": queue_entry(2, "e2", &head, "main", 2, None)}));
    let old = vec![
        queue_event(
            3,
            "merge_queue_ready",
            2,
            json!({"entry_id": "e0", "head": head, "target_branch": "main", "claim_by": FUTURE}),
        ),
        queue_event(
            4,
            "merge_queue_removed",
            2,
            json!({"entry_id": "e0", "head": head, "target_branch": "main", "reason": "left"}),
        ),
    ];
    let removed = queue_event(
        9,
        "merge_queue_removed",
        2,
        json!({"entry_id": "e2", "head": head, "target_branch": "main", "reason": "left"}),
    );

    // Old events of an earlier entry do not end the wait; the removal does.
    let mock = wait_server(
        vec![waiting(), ok(json!({"data": null}))],
        vec![
            page(old.clone(), Some(4)),
            page(vec![removed.clone()], Some(9)),
        ],
    );
    let event = wait_error(&p, &mock);
    assert_eq!(event["code"], "queue_removed");
    assert_eq!(event["reason"], "left");
    assert!(
        mock.requests().iter().all(|r| r.method == "GET"),
        "no join, no lease"
    );
    assert!(
        calls(&mock).contains(
            &"GET /api/v1/projects/goodcases/events?after=4&wait=30&change_request=2".to_owned()
        ),
        "{:?}",
        calls(&mock)
    );

    // A removal event without a reason: the error event carries none.
    let mut no_reason = removed.clone();
    no_reason["data"].as_object_mut().unwrap().remove("reason");
    let unexplained = wait_server(
        vec![waiting(), ok(json!({"data": null}))],
        vec![page(vec![no_reason], Some(9))],
    );
    let event = wait_error(&p, &unexplained);
    assert_eq!(event["code"], "queue_removed");
    assert!(event.get("reason").is_none(), "{event}");
    assert!(
        !event["message"].as_str().unwrap().contains("unknown"),
        "{event}"
    );

    // Absent from the start.
    let absent = wait_server(vec![ok(json!({"data": null}))], vec![]);
    assert_eq!(wait_error(&p, &absent)["code"], "queue_absent");
    assert_eq!(absent.requests().len(), 1);

    // Absent after a quiet poll with no removal event for the entry.
    let vanished = wait_server(
        vec![waiting(), ok(json!({"data": null}))],
        vec![page(old.clone(), Some(4)), page(vec![], Some(4))],
    );
    assert_eq!(wait_error(&p, &vanished)["code"], "queue_absent");

    // Left and joined again at the same head: a new entry_id.
    let replaced = wait_server(
        vec![
            waiting(),
            ok(json!({"data": queue_entry(2, "e3", &head, "main", 2, None)})),
        ],
        vec![page(vec![removed.clone()], Some(9))],
    );
    assert_eq!(wait_error(&p, &replaced)["code"], "queue_replaced");
    assert!(replaced.requests().iter().all(|r| r.method == "GET"));

    // The same entry_id back at another head or target is a replacement too,
    // whether the moved entry is ready or still waiting.
    for (head, target) in [("d".repeat(40), "main"), (head.clone(), "release")] {
        for claim_by in [Some(FUTURE), None] {
            let moved = wait_server(
                vec![
                    waiting(),
                    ok(json!({"data": queue_entry(2, "e2", &head, target, 1, claim_by)})),
                ],
                vec![page(vec![], Some(4)), page(vec![], Some(4))],
            );
            assert_eq!(
                wait_error(&p, &moved)["code"],
                "queue_replaced",
                "{target} {claim_by:?}"
            );
            let polls = calls(&moved)
                .iter()
                .filter(|c| c.contains("/events"))
                .count();
            assert_eq!(polls, 1, "{target} {claim_by:?}: {:?}", calls(&moved));
        }
    }

    // A ready entry whose claim deadline passed.
    let expired = wait_server(
        vec![ok(
            json!({"data": queue_entry(2, "e2", &head, "main", 1, Some("2000-01-01T00:00:00Z"))}),
        )],
        vec![],
    );
    assert_eq!(wait_error(&p, &expired)["code"], "queue_expired");

    // A failed read is a runtime error.
    let down = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", down.local_addr().unwrap());
    drop(down);
    let output = p
        .command()
        .env("GOODFLOWS_URL", &url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .args(["cr", "queue", "wait", "-n", "2", "--json"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(last_event(&output)["code"], "runtime");
}

#[test]
fn lease_acquire_without_a_holder_names_the_next_turn() {
    let p = checkout();
    let refuse = |errors: Value| {
        Mock::start(move |_, _| Reply::Status(409, vec![], json!({"errors": errors}).to_string()))
    };
    let acquire = |mock: &Mock| {
        let output = run(
            &p,
            mock,
            &["cr", "lease", "acquire", "-n", "2", "--base", "main"],
        );
        assert_eq!(output.status.code(), Some(1));
        stderr(&output)
    };
    let both = acquire(&refuse(
        json!({"error": "slot_taken", "next_change_request": 7, "position": 2}),
    ));
    assert!(
        both.contains("cr lease acquire failed:")
            && both.contains("change request #7 is next")
            && both.contains("position 2")
            && both.contains("goodflows cr queue")
            && !both.contains("another lease holds"),
        "{both}"
    );
    let next_only = acquire(&refuse(
        json!({"error": "slot_taken", "next_change_request": 7}),
    ));
    assert!(
        next_only.contains("change request #7 is next") && !next_only.contains("position"),
        "{next_only}"
    );
    let position_only = acquire(&refuse(
        json!({"error": "slot_taken", "position": 2, "holder": null}),
    ));
    assert!(
        position_only.contains("position 2") && !position_only.contains("is next"),
        "{position_only}"
    );
    let neither = acquire(&refuse(json!({"error": "slot_taken"})));
    assert!(
        neither.contains("goodflows cr queue")
            && !neither.contains("another lease holds")
            && !neither.contains("until"),
        "{neither}"
    );
}

#[test]
fn lease_acquire_reports_other_refusals_as_server_errors() {
    let p = checkout();
    let acquire = |status: u16, errors: Value| {
        let body = json!({"errors": errors}).to_string();
        let reply = body.clone();
        let mock = Mock::start(move |_, _| Reply::Status(status, vec![], reply.clone()));
        let output = run(
            &p,
            &mock,
            &[
                "cr", "lease", "acquire", "-n", "42", "--base", "main", "--json",
            ],
        );
        assert_eq!(output.status.code(), Some(1), "{body}");
        assert_eq!(mock.requests().len(), 1, "{body}");
        let event = last_event(&output);
        assert_eq!(event["code"], "runtime", "{body}");
        (event["message"].as_str().unwrap().to_owned(), body)
    };
    let conflict = "cr acquire failed: conflict (HTTP 409): ";
    let head = "d".repeat(40);
    for (errors, parts) in [
        (json!({"error": "not_open"}), vec!["not_open"]),
        (
            json!({"error": "not_mergeable", "state": "needs_review"}),
            vec!["not_mergeable", "needs_review"],
        ),
        (
            json!({"error": "stale_head", "head": head}),
            vec!["stale_head", head.as_str()],
        ),
    ] {
        let (message, body) = acquire(409, errors);
        assert!(message.starts_with(conflict), "{message}");
        for part in parts {
            assert!(message.contains(part), "{part}: {message}");
        }
        assert!(
            !message.contains("lease acquire failed"),
            "{body}: {message}"
        );
    }
    let (message, body) = acquire(409, json!({"detail": "x", "error": "something_new"}));
    assert_eq!(message, format!("{conflict}{body}"));
    let (message, _) = acquire(413, json!({}));
    assert!(
        message.starts_with("cr acquire failed: body too large (HTTP 413)"),
        "{message}"
    );
    // Only a 409 names a taken slot: a 503 that quotes one stays a server error.
    let (message, _) = acquire(
        503,
        json!({"error": "slot_taken", "holder": {"change_request": 3, "expires_at": "2026-11-21T10:10:00Z"}}),
    );
    assert!(
        message.starts_with("cr acquire failed: server error (HTTP 503): "),
        "{message}"
    );
}

#[test]
fn lease_heartbeat_and_release_report_an_inactive_lease_as_a_conflict() {
    let p = checkout();
    for (verb, prefix) in [
        ("release", "cr release failed: conflict (HTTP 409): "),
        ("heartbeat", "cr heartbeat failed: conflict (HTTP 409): "),
    ] {
        let mock = Mock::start(|_, _| {
            Reply::Status(
                409,
                vec![],
                json!({"errors": {"error": "lease_not_active", "detail": "x"}}).to_string(),
            )
        });
        let output = run(&p, &mock, &["cr", "lease", verb, "7c0e", "--json"]);
        assert_eq!(output.status.code(), Some(1), "{verb}");
        assert_eq!(mock.requests().len(), 1, "{verb}");
        let event = last_event(&output);
        assert_eq!(event["code"], "runtime", "{verb}");
        let message = event["message"].as_str().unwrap();
        assert!(
            message.starts_with(prefix) && message.contains("lease_not_active"),
            "{verb}: {message}"
        );
    }

    let active = json!({"id": "7c0e", "change_request": 7, "state": "active"});
    let released = json!({"id": "7c0e", "state": "released"});
    let reply = active.clone();
    let mock = Mock::start(move |r: &Request, _| match r.method.as_str() {
        "DELETE" => Reply::Status(204, vec![], String::new()),
        _ => ok(json!({"data": reply})),
    });
    for (verb, lease) in [("heartbeat", active), ("release", released)] {
        let output = run(&p, &mock, &["cr", "lease", verb, "7c0e", "--json"]);
        success(&output);
        assert_eq!(
            last_event(&output),
            json!({"type": "merge_lease", "schema_version": 1, "action": verb, "lease": lease})
        );
    }
    let path = "/api/v1/projects/goodcases/merge-leases/7c0e";
    assert_eq!(
        calls(&mock),
        [format!("POST {path}/heartbeat"), format!("DELETE {path}")]
    );
}

#[test]
fn merged_reports_the_commit_target_and_lease() {
    let p = checkout();
    let commit = git(&p, &["rev-parse", "HEAD"]);
    let merged = |commit: &str| {
        let mut row = cr(7, "merged", None);
        row["url"] = Value::Null;
        row["merge"] = json!({"merged_commit": commit, "target_branch": "main"});
        row
    };
    let args = [
        "cr", "merged", "-n", "7", "--commit", &commit, "--target", "main", "--lease", "7c0e",
        "--json",
    ];
    let row = merged(&commit);
    let reply = row.clone();
    let mock = Mock::start(move |_, _| ok(json!({"data": reply})));
    let output = run(&p, &mock, &args);
    success(&output);
    assert_eq!(calls(&mock), [format!("POST {QUEUE}/7/merged")]);
    assert_eq!(
        mock.requests()[0].json(),
        json!({"merged_commit": commit, "target_branch": "main", "lease_id": "7c0e"})
    );
    assert_eq!(
        last_event(&output),
        json!({"type": "change_request", "schema_version": 1, "action": "merged",
               "change_request": row})
    );
    // A record of another commit is not this merge.
    let other = merged(&"d".repeat(40));
    let mock = Mock::start(move |_, _| ok(json!({"data": other})));
    assert_eq!(run(&p, &mock, &args).status.code(), Some(1));
}

#[test]
fn lease_acquire_sends_queue_entry_only_when_given_and_never_retries_without_it() {
    let p = checkout();
    let lease = Mock::start(|_, _| ok(json!({"data": {"id": "7c0e", "state": "active"}})));
    success(&run(
        &p,
        &lease,
        &["cr", "lease", "acquire", "-n", "1", "--base", "main"],
    ));
    success(&run(
        &p,
        &lease,
        &[
            "cr",
            "lease",
            "acquire",
            "-n",
            "1",
            "--base",
            "main",
            "--queue-entry",
            "e9",
        ],
    ));
    let bodies: Vec<Value> = lease.requests().iter().map(|r| r.json()).collect();
    assert!(bodies[0].get("queue_entry").is_none(), "{}", bodies[0]);
    assert_eq!(bodies[1]["queue_entry"], "e9");
    assert_eq!(bodies[1]["head"], git(&p, &["rev-parse", "HEAD"]));

    let stale = Mock::start(|_, _| {
        Reply::Status(
            409,
            vec![],
            json!({"errors": {"error": "stale_queue_entry", "detail": "x"}}).to_string(),
        )
    });
    let output = run(
        &p,
        &stale,
        &[
            "cr",
            "lease",
            "acquire",
            "-n",
            "1",
            "--base",
            "main",
            "--queue-entry",
            "old",
            "--json",
        ],
    );
    assert_eq!(output.status.code(), Some(1));
    let event = last_event(&output);
    assert_eq!(event["code"], "runtime");
    let message = event["message"].as_str().unwrap();
    assert!(
        message.starts_with("cr lease acquire failed: ")
            && message.contains("stale_queue_entry")
            && message.contains("goodflows cr queue wait -n 1")
            && message.contains("--queue-entry <entry_id>")
            && !message.contains("HTTP 409"),
        "{event}"
    );
    assert_eq!(stale.requests().len(), 1);
    assert_eq!(stale.requests()[0].json()["queue_entry"], "old");

    // Without --base, the base is the target as origin has it now, not the
    // older local main.
    let origin = p.dir.join(".goodflows/origin.git");
    let origin = origin.to_str().unwrap();
    git(&p, &["init", "-q", "--bare", origin]);
    git(&p, &["push", "-q", origin, "HEAD~1:refs/heads/main"]);
    git(&p, &["remote", "add", "origin", origin]);
    let head = git(&p, &["rev-parse", "HEAD"]);
    let base = git(&p, &["rev-parse", "HEAD~1"]);
    let old = git(&p, &["rev-parse", "main"]);
    let acquire = |lease: &Value| {
        let lease = lease.clone();
        let mock = Mock::start(move |r: &Request, _| match r.method.as_str() {
            "GET" => ok(json!({"data": cr(1, "open", None)})),
            _ => created(json!({"data": lease})),
        });
        let output = run(&p, &mock, &["cr", "lease", "acquire", "-n", "1", "--json"]);
        let posted = mock.requests().pop().unwrap().json();
        assert_eq!(posted, json!({"head": head, "base": base}));
        output
    };
    let lease =
        json!({"id": "7c0e", "change_request": 1, "state": "active", "head": head, "base": base});
    let output = acquire(&lease);
    success(&output);
    assert_eq!(
        last_event(&output),
        json!({"type": "merge_lease", "schema_version": 1, "action": "acquire", "lease": lease})
    );
    // A lease that covers another head or base is no permission to merge.
    for key in ["head", "base"] {
        let mut other = lease.clone();
        other[key] = json!(old);
        let output = acquire(&other);
        assert_eq!(output.status.code(), Some(1), "{key}");
        let message = last_event(&output)["message"].clone();
        assert!(
            message.as_str().unwrap().contains("do not merge"),
            "{key}: {message}"
        );
    }
}

/// ESC and two C1 controls, which text output prints escaped.
const CONTROLS: &str = "\u{1b}\u{9b}\u{85}";

fn question(id: &str, text: &str, risk: &str, answer: Value) -> Value {
    json!({"id": id, "question": text, "recommendation": null, "risk": risk,
           "state": if answer.is_null() { "open" } else { "answered" },
           "asked_by": {"user_id": "u1", "key_id": "k1"},
           "inserted_at": "2026-12-30T10:00:00Z", "answer": answer})
}

fn question_answer(by_orchestrator: bool) -> Value {
    json!({"answer": "Yes, keep it", "note": "Until 2.0", "by_orchestrator": by_orchestrator,
           "answered_by": {"user_id": "u2", "key_id": "k2"}, "answered_at": "2026-12-30T10:05:00Z"})
}

#[test]
fn questions_lists_every_question_in_the_servers_order() {
    let p = checkout();
    let mut first = question("9b1f", "", "ordinary", question_answer(true));
    first["question"] = json!(format!("Keep the\nold flag?{CONTROLS}"));
    first["recommendation"] = json!(format!("Yes{CONTROLS}"));
    first["answer"]["answer"] = json!(format!("Yes, keep it{CONTROLS}"));
    first["answer"]["note"] = json!(format!("Until 2.0{CONTROLS}"));
    let rows = json!([
        first,
        question("2c3d", "Drop the column?", "risky", Value::Null),
        question("7e8f", "Rename it?", "ordinary", question_answer(false)),
    ]);
    for (data, expected) in [(json!([]), json!([])), (rows.clone(), rows.clone())] {
        let mock = Mock::start(move |_, _| ok(json!({"data": data})));
        let output = run(&p, &mock, &["cr", "questions", "-n", "7", "--json"]);
        success(&output);
        let event: Value = serde_json::from_str(&stdout(&output)).unwrap();
        assert_eq!(
            event,
            json!({"type": "change_request_questions", "schema_version": 1, "number": 7,
                   "questions": expected})
        );
        assert_eq!(calls(&mock), [format!("GET {QUEUE}/7/questions")]);
    }

    let mock = Mock::start(move |_, _| ok(json!({"data": rows})));
    let output = run(&p, &mock, &["cr", "questions", "-n", "7"]);
    success(&output);
    let text = stdout(&output);
    let entries: Vec<_> = text.split("\n- ").skip(1).collect();
    assert_eq!(entries.len(), 3, "{text}");
    for (entry, parts) in entries.iter().zip([
        &[
            "9b1f",
            "answered",
            "ordinary",
            "Keep the\\nold flag?\\u{1b}\\u{9b}\\u{85}",
            "recommendation: Yes\\u{1b}\\u{9b}\\u{85}",
            "Yes, keep it\\u{1b}\\u{9b}\\u{85}",
            "Until 2.0\\u{1b}\\u{9b}\\u{85}",
        ][..],
        &["2c3d", "open", "risky", "Drop the column?"],
        &["7e8f", "answered", "ordinary", "Yes, keep it"],
    ]) {
        for part in parts {
            assert!(entry.contains(part), "{part}: {entry}");
        }
    }
    let by = "the project's orchestrator";
    assert!(
        entries[0].contains(by) && !entries[1].contains(by) && !entries[2].contains(by),
        "{text}"
    );
    assert!(!text.contains(['\u{1b}', '\u{9b}', '\u{85}']), "{text:?}");

    let mock = Mock::start(|_, _| ok(json!({"data": []})));
    let output = run(&p, &mock, &["cr", "questions", "-n", "7"]);
    assert_eq!(stdout(&output), "No questions.\n");
}

#[test]
fn questions_add_and_answer_send_only_what_is_given_and_print_the_question() {
    let p = checkout();
    let open = question("9b1f", "Keep \"it\"?\nOr not?", "risky", Value::Null);
    let answered = question("9b1f", "Keep it?", "ordinary", question_answer(true));
    let text = "Keep \"it\"?\nOr not?";
    for (args, path, body, data) in [
        (
            &["cr", "questions", "add", text, "-n", "7"][..],
            "questions",
            json!({"question": text}),
            &open,
        ),
        (
            &[
                "cr",
                "questions",
                "-n",
                "7",
                "add",
                text,
                "--recommendation",
                "Yes",
                "--risk",
                "ordinary",
            ],
            "questions",
            json!({"question": text, "recommendation": "Yes", "risk": "ordinary"}),
            &open,
        ),
        (
            &["cr", "questions", "-n", "7", "answer", "9b1f", "Yes"],
            "questions/9b1f/answer",
            json!({"answer": "Yes"}),
            &answered,
        ),
        (
            &[
                "cr",
                "questions",
                "answer",
                "9b1f",
                "Yes",
                "--note",
                "Until 2.0",
                "-n",
                "7",
            ],
            "questions/9b1f/answer",
            json!({"answer": "Yes", "note": "Until 2.0"}),
            &answered,
        ),
    ] {
        // 200 is the question or answer the server already had.
        for status in [201, 200] {
            let reply = json!({"data": data}).to_string();
            let mock = Mock::start(move |_, _| Reply::Status(status, vec![], reply.clone()));
            let output = run(&p, &mock, &[args, &["--json"]].concat());
            success(&output);
            let event: Value = serde_json::from_str(&stdout(&output)).unwrap();
            assert_eq!(
                event,
                json!({"type": "change_request_question", "schema_version": 1, "number": 7,
                       "question": data})
            );
            assert_eq!(calls(&mock), [format!("POST {QUEUE}/7/{path}")], "{args:?}");
            assert_eq!(mock.requests()[0].json(), body, "{args:?}");
        }
    }
}

#[test]
fn merge_approval_reads_and_records_the_approval() {
    let p = checkout();
    let approval = json!({"approved_by": {"user_id": "u2", "key_id": "k2"},
                          "approved_at": "2026-12-30T10:05:00Z",
                          "note": format!("Low risk{CONTROLS}")});
    for (args, call, body, status, data) in [
        (&[][..], "GET", None, 200, Value::Null),
        (&[], "GET", None, 200, approval.clone()),
        (&["record"], "POST", Some(json!({})), 201, approval.clone()),
        (
            &["record", "--note", "Low risk"],
            "POST",
            Some(json!({"note": "Low risk"})),
            200,
            approval.clone(),
        ),
    ] {
        for number_first in [true, false] {
            let number = &["-n", "7"][..];
            let command = &["cr", "merge-approval"][..];
            let args = if number_first {
                [command, number, args].concat()
            } else {
                [command, args, number].concat()
            };
            let reply = json!({"data": data}).to_string();
            let mock = Mock::start(move |_, _| Reply::Status(status, vec![], reply.clone()));
            let output = run(&p, &mock, &[&args[..], &["--json"]].concat());
            success(&output);
            let event: Value = serde_json::from_str(&stdout(&output)).unwrap();
            assert_eq!(
                event,
                json!({"type": "change_request_merge_approval", "schema_version": 1, "number": 7,
                       "merge_approval": data})
            );
            assert_eq!(calls(&mock), [format!("{call} {QUEUE}/7/merge-approval")]);
            if let Some(body) = &body {
                assert_eq!(&mock.requests()[0].json(), body, "{args:?}");
            }
            let text = stdout(&run(&p, &mock, &args));
            if data.is_null() {
                assert_eq!(text, "No merge approval.\n");
            } else {
                for part in [
                    "u2",
                    "2026-12-30T10:05:00Z",
                    "Low risk\\u{1b}\\u{9b}\\u{85}",
                ] {
                    assert!(text.contains(part), "{part}: {text}");
                }
                assert!(!text.contains(['\u{1b}', '\u{9b}', '\u{85}']), "{text:?}");
            }
        }
    }
}

#[test]
fn decision_commands_without_a_number_use_the_current_branch_change_request() {
    let p = checkout();
    let mock = Mock::start(|r: &Request, _| {
        if r.path.contains("source_branch=") {
            let rows = if r.path.contains("state=draft") {
                vec![cr(7, "draft", None)]
            } else {
                vec![]
            };
            return ok(json!({"data": rows, "next_cursor": null}));
        }
        let data = match r.path.rsplit('/').next().unwrap() {
            "7" => cr(7, "draft", None),
            "questions" => json!([]),
            _ => Value::Null,
        };
        ok(json!({ "data": data }))
    });
    success(&run(&p, &mock, &["cr", "status"]));
    success(&run(&p, &mock, &["cr", "questions"]));
    success(&run(&p, &mock, &["cr", "merge-approval"]));
    let sent: Vec<_> = calls(&mock)
        .into_iter()
        .filter(|call| !call.contains("source_branch="))
        .collect();
    assert_eq!(
        sent,
        [
            format!("GET {QUEUE}/7"),
            format!("GET {QUEUE}/7/questions"),
            format!("GET {QUEUE}/7/merge-approval")
        ]
    );
}

#[test]
fn decision_commands_refuse_bad_arguments_before_any_request() {
    let p = checkout();
    let mock = Mock::start(|r: &Request, _| panic!("unexpected {} {}", r.method, r.path));
    for (args, reason) in [
        (
            &["questions", "add"][..],
            "questions add takes one question in quotes; it got 0 of 1",
        ),
        (
            &["questions", "add", "One?", "Two?"],
            "questions add takes one question in quotes; Two? is one too many",
        ),
        (
            &["questions", "add", "-One?"],
            "-One? is not an option; a question or an answer cannot start with -",
        ),
        (
            &["questions", "add", "One?", "--risk", "high"],
            "--risk must be ordinary or risky, not high",
        ),
        (
            &["questions", "add", "One?", "--risk="],
            "--risk needs a value that is not empty",
        ),
        (
            &["questions", "add", "One?", "--recommendation", "-1"],
            "--recommendation needs a value that does not start with -",
        ),
        (
            &["questions", "add", "One?", "--note", "x"],
            "--note is not an option of cr questions add",
        ),
        (
            &["questions", "answer", "9b1f"],
            "questions answer takes a question id and one answer in quotes; it got 1 of 2",
        ),
        (
            &["questions", "answer", "../9b1f", "Yes"],
            "../9b1f is not a question id; list the ids with goodflows cr questions",
        ),
        (
            &["questions", "answer", "9b1f", "Yes", "--risk", "risky"],
            "--risk is not an option of cr questions answer",
        ),
        (
            &["questions", "remove", "9b1f"],
            "remove is not a subcommand; use add or answer",
        ),
        (
            &["questions", "--note", "x"],
            "--note is not an option of cr questions",
        ),
        (&["questions", "-n", "8"], "-n is given twice"),
        (
            &["merge-approval", "withdraw"],
            "withdraw is not a subcommand; use record",
        ),
        (
            &["merge-approval", "--note", "x"],
            "--note is not an option of cr merge-approval",
        ),
        (
            &["merge-approval", "record", "x"],
            "merge-approval record takes no arguments; x is one too many",
        ),
    ] {
        let output = run(&p, &mock, &[&["cr"], args, &["-n", "7", "--json"]].concat());
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        let event = last_event(&output);
        assert_eq!(event["code"], "usage", "{args:?}");
        assert_eq!(event["message"], format!("cr {}: {reason}", args[0]));
    }
    let output = run(&p, &mock, &["cr", "questions", "-n", "x", "--json"]);
    assert_eq!(
        last_event(&output)["message"],
        "cr questions: -n must be a change request number, not x"
    );
}

#[test]
fn bad_arguments_are_usage_errors_before_any_request() {
    let p = checkout();
    let mock = Mock::start(|r: &Request, _| panic!("unexpected {} {}", r.method, r.path));
    let head = "a".repeat(40);
    let approve_digest = |digest: &str| format!("scenarios approve -n 7 --digest {digest}");
    for args in [
        "status -n 0",
        "status -n -1",
        "status -n seven",
        "status -n 7 --unknown",
        "ready -n",
        &format!("answer q:1 maybe -n 7 --head {head}"),
        &format!("answer q:1 choose -n 7 --head {head}"),
        &format!("answer q:1 approve -n 7 --head {head} --option x"),
        &format!("answer ../bad approve -n 7 --head {head}"),
        "tasks done ../bad -n 7",
        &format!("scenarios list -n 7 --digest {}", "ab".repeat(32)),
        &approve_digest("ABC"),
        &approve_digest(&"AB".repeat(32)),
        "lease heartbeat ../bad",
        "lease release ../bad",
        "lease acquire -n 7 --base",
        "merged -n 7",
        "parent",
        "parent 0",
        "parent 5 --clear",
        "defect",
        "defect --commit HEAD -n 7",
        "defect -n 7 --severity urgent",
        "webhooks delete ..",
        "webhooks list --type nope",
        "reapply x -n 0",
        "reapply x -n 7 --number 8",
        // Arguments for git push go after --.
        "push origin feat/login",
    ] {
        let words: Vec<_> = args.split(' ').collect();
        let output = run(&p, &mock, &[&["--json", "cr"], &words[..]].concat());
        assert_eq!(output.status.code(), Some(2), "{args}");
        assert_eq!(last_event(&output)["code"], "usage", "{args}");
    }
    assert!(mock.requests().is_empty());
}

#[test]
fn config_errors_exit_2_and_other_failures_exit_1() {
    let p = checkout();
    let mock = Mock::start(|r: &Request, _| panic!("unexpected {} {}", r.method, r.path));
    let empty = run(&p, &mock, &["--json", "cr", "validate"]);
    assert_eq!(empty.status.code(), Some(1));
    assert_eq!(last_event(&empty)["code"], "runtime");

    let both = CONFIG.replacen("[reporting]", "[reporting]\nproject_env = 'PROJECT'", 1);
    for config in [Some(both), None] {
        let path = p.dir.join("goodflows.toml");
        match &config {
            Some(text) => std::fs::write(&path, text).unwrap(),
            None => std::fs::remove_file(&path).unwrap(),
        }
        for args in [
            &["cr", "push"][..],
            &["cr", "status", "-n", "7"],
            &["change", "push", "add-login"],
            &["change", "list"],
            &["features", "sync"],
            &["policy", "get"],
        ] {
            let output = run(&p, &mock, args);
            assert_eq!(output.status.code(), Some(2), "{args:?} {config:?}");
        }
    }
    assert!(mock.requests().is_empty());
}

const ANSWER: &[&str] = &["cr", "questions", "answer", "9b1f", "Yes", "-n", "7"];
const DECISIONS: [&[&str]; 5] = [
    &["cr", "questions", "-n", "7"],
    &["cr", "questions", "add", "Keep it?", "-n", "7"],
    ANSWER,
    &["cr", "merge-approval", "-n", "7"],
    &["cr", "merge-approval", "record", "-n", "7"],
];

fn failure_message(p: &Project, mock: &Mock, args: &[&str]) -> String {
    let output = run(p, mock, &[args, &["--json"]].concat());
    assert_eq!(output.status.code(), Some(1), "{args:?}");
    let event = last_event(&output);
    assert_eq!(event["code"], "runtime", "{event}");
    event["message"].as_str().unwrap().to_owned()
}

#[test]
fn refused_decisions_name_the_servers_code() {
    let p = checkout();
    for (args, status, code) in [
        (ANSWER, 403, "orchestrator_forbidden"),
        (ANSWER, 409, "already_answered"),
        (DECISIONS[1], 409, "too_many_questions"),
        (DECISIONS[4], 403, "not_orchestrator"),
        (DECISIONS[4], 403, "orchestrator_forbidden"),
    ] {
        let body = json!({"errors": {"error": code, "detail": "Ask another member"}}).to_string();
        let mock = Mock::start(move |_, _| Reply::Status(status, vec![], body.clone()));
        let message = failure_message(&p, &mock, args);
        assert!(
            message.starts_with(&format!("cr {}", args[1])) && message.contains(code),
            "{message}"
        );
        let next = if code == "already_answered" {
            "goodflows cr questions -n 7"
        } else {
            "Ask another member"
        };
        assert!(message.contains(next), "{message}");
        assert_eq!(mock.requests().len(), 1);
    }
}

/// A server that answers 404 to every decision route, with or without
/// change request 7 and with or without the routes in its API document.
fn decisions_not_found(change_request: bool, document: Reply) -> Mock {
    let document = std::sync::Mutex::new(document);
    Mock::start(move |r: &Request, _| {
        if r.path == "/api/v1/openapi" {
            let Reply::Status(status, _, body) = &*document.lock().unwrap() else {
                unreachable!()
            };
            return Reply::Status(*status, vec![], body.clone());
        }
        if change_request && r.method == "GET" && r.path == format!("{QUEUE}/7") {
            return ok(json!({"data": cr(7, "open", None)}));
        }
        Reply::Status(
            404,
            vec![],
            json!({"errors": {"detail": "Not Found"}}).to_string(),
        )
    })
}

fn decision_routes() -> Value {
    let base = "/api/v1/projects/{project}/change-requests/{number}";
    json!({"paths": {
        format!("{base}/questions"): {"get": {}, "post": {}},
        format!("{base}/questions/{{question_id}}/answer"): {"post": {}},
        format!("{base}/merge-approval"): {"get": {}, "post": {}},
    }})
}

#[test]
fn a_missing_decision_route_reads_as_an_older_server_only_when_the_change_request_exists() {
    let p = checkout();
    let older = "server is older than this command needs";
    let not_found = || Reply::Status(404, vec![], String::new());
    for args in DECISIONS {
        for document in [ok(json!({"paths": {}})), not_found()] {
            let message = failure_message(&p, &decisions_not_found(true, document), args);
            assert!(message.contains(older), "{args:?}: {message}");
        }
        for document in [ok(json!({"paths": {}})), ok(decision_routes())] {
            let message = failure_message(&p, &decisions_not_found(false, document), args);
            assert!(
                message.contains("no change request #7") && !message.contains(older),
                "{args:?}: {message}"
            );
        }
    }
    let message = failure_message(
        &p,
        &decisions_not_found(true, ok(decision_routes())),
        ANSWER,
    );
    assert!(
        message.contains("no question 9b1f") && message.contains("goodflows cr questions -n 7"),
        "{message}"
    );
    // A document that cannot be read now does not show an older server.
    let broken = Reply::Status(500, vec![], String::new());
    let message = failure_message(&p, &decisions_not_found(true, broken), ANSWER);
    assert!(
        message.contains("HTTP 404") && !message.contains(older),
        "{message}"
    );
}

const REVIEW_ID: &str = "a0123456-789a-4bcd-8123-456789abcdef";
const REVIEWS: &str = "/api/v1/projects/goodcases/change-requests/7/code-reviews";
const POST_REVIEW: &[&str] = &["cr", "code-reviews", "upload", "r.json", "-n", "7"];

fn review_doc() -> Value {
    json!({"format":"code-review/1", "review_id":REVIEW_ID, "commit":"a".repeat(40),
        "dirty":true, "reviewer":{"name":"Reviewer","model":"test"}, "outcome":"dont_ship",
        "findings":[{"severity":"blocker","confidence":"confirmed","title":"bug",
        "description":"escaped \"quote\"", "path":"lib/foo", "line":3}], "report":"private report"})
}

fn stored_review(mut doc: Value, full: bool) -> Value {
    doc.as_object_mut().unwrap().remove("format");
    doc["covers_head"] = json!(doc["dirty"] == false);
    doc["posted_by"] = json!({"user_id":null,"key_id":"key-1"});
    doc["finding_counts"] =
        json!({"blocker":doc["findings"].as_array().unwrap().len(),"note":0,"should_fix":0});
    doc["inserted_at"] = json!("2026-12-01T10:11:12Z");
    if !full {
        doc.as_object_mut().unwrap().remove("findings");
        doc.as_object_mut().unwrap().remove("report");
    }
    doc
}

#[test]
fn code_review_invalid_input_never_looks_up_a_branch() {
    let p = checkout();
    let mock = server(vec![]);
    let doc = review_doc();
    let mut invalid = vec![
        "{".to_owned(),
        format!("{{\"dirty\":false,{}", &doc.to_string()[1..]),
    ];
    for (key, value) in [
        ("private-marker", json!(true)),
        ("reviewer", json!({"name":"abc","model":null})),
        ("commit", json!("abc")),
        ("findings", json!(vec![doc["findings"][0].clone(); 201])),
        ("report", json!("x".repeat(1048577))),
    ] {
        let mut bad = doc.clone();
        bad[key] = value;
        invalid.push(bad.to_string());
    }
    let mut bad = doc.clone();
    for control in ['\t', '\u{7f}', '\u{85}', '\u{9b}'] {
        bad["findings"][0]["path"] = json!(format!("lib/{control}foo"));
        invalid.push(bad.to_string());
    }
    bad = doc.clone();
    bad["findings"][0]["title"] = json!(format!("{}a", "é".repeat(150)));
    invalid.push(bad.to_string());
    bad = doc;
    bad["findings"][0].as_object_mut().unwrap().remove("path");
    invalid.push(bad.to_string());
    for body in invalid {
        std::fs::write(p.dir.join("r.json"), body).unwrap();
        let msg = failure_message(&p, &mock, &POST_REVIEW[..4]);
        assert!(!msg.contains("private-marker") && !msg.contains("private report"));
    }
    let out = run(&p, &mock, &["cr", "code-reviews", "show", "BAD"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(mock.connections(), 0);
}

#[test]
fn code_review_maximum_snapshot_and_branch_selection() {
    let p = checkout();
    git(&p, &["tag", "feat/login"]);
    let mut doc = review_doc();
    doc["outcome"] = json!("fix_first");
    doc["findings"][0]["title"] = json!("é".repeat(150));
    doc["findings"] = json!(vec![doc["findings"][0].clone(); 200]);
    doc["report"] = json!("\"".repeat(900000) + &"x".repeat(148576));
    let mut bytes = format!("\t\r\n{doc}").into_bytes();
    bytes.resize(2097152, b' ');
    std::fs::write(p.dir.join("r.json"), &bytes).unwrap();
    let mock = Mock::start(|r, i| match i {
        0 => ok(json!({"data":[cr(7,"draft",None)],"next_cursor":null})),
        1 => ok(json!({"data":[],"next_cursor":null})),
        _ => created(json!({"data":stored_review(r.json(),true)})),
    });
    let args = &["cr", "code-reviews", "upload", "r.json", "--json"];
    let out = run(&p, &mock, args);
    success(&out);
    assert_eq!(
        last_event(&out),
        json!({"schema_version":1,"type":"code_review_uploaded","number":7,"review":stored_review(doc,false)})
    );
    let requests = mock.requests();
    assert!(requests[0].path.contains("source_branch=feat%2Flogin"));
    assert_eq!(requests[2].path, REVIEWS);
    assert!(requests[2].body == bytes);
    bytes.push(b' ');
    std::fs::write(p.dir.join("r.json"), &bytes).unwrap();
    assert_eq!(run(&p, &mock, args).status.code(), Some(1));
    assert_eq!(mock.connections(), 3);
    assert!(std::fs::read(p.dir.join("r.json")).unwrap() == bytes);
}

#[test]
fn code_review_reads_server_coverage_and_distinguishes_restricted_content() {
    let p = Project::new(CONFIG);
    let mut clean = review_doc();
    clean["dirty"] = json!(false);
    let mut dirty = review_doc();
    dirty["review_id"] = json!(REVIEW_ID.replace('a', "b"));
    let rows = json!([
        stored_review(clean.clone(), false),
        stored_review(dirty, false)
    ]);
    let expected = rows.clone();
    let mock = Mock::start(move |r, i| {
        assert_eq!(r.method, "GET");
        if r.path == REVIEWS {
            return ok(json!({"data":rows}));
        }
        assert_eq!(r.path, format!("{REVIEWS}/{REVIEW_ID}"));
        let mut row = stored_review(clean.clone(), true);
        if i >= 3 {
            row["covers_head"] = json!(false);
        }
        if i >= 4 {
            for field in ["report", "findings", "posted_by", "reviewer"] {
                row[field] = Value::Null;
            }
        }
        ok(json!({"data":row}))
    });
    let list = run(
        &p,
        &mock,
        &["cr", "code-reviews", "list", "--number", "7", "--json"],
    );
    success(&list);
    assert_eq!(
        last_event(&list),
        json!({"schema_version":1,"number":7,"type":"code_reviews","reviews":expected})
    );
    let show = &["cr", "code-reviews", "show", REVIEW_ID, "-n", "7", "--json"];
    let text = stdout(&run(&p, &mock, &show[..6]));
    for word in ["Reviewer", "key-1", "private report", "bug"] {
        assert!(text.contains(word), "{text}");
    }
    for covered in [true, false] {
        let event = last_event(&run(&p, &mock, show));
        assert_eq!(event["type"], "code_review");
        assert_eq!(event["review"]["covers_head"], covered);
        assert_eq!(event["review"]["findings"], review_doc()["findings"]);
    }
    let event = last_event(&run(&p, &mock, show));
    for key in ["report", "findings", "posted_by", "reviewer"] {
        assert_eq!(event["review"].get(key), Some(&Value::Null));
    }
    assert!(stdout(&run(&p, &mock, &show[..6])).contains("restricted"));

    let wrong = Mock::start(|_, _| {
        let mut row = stored_review(review_doc(), true);
        row["review_id"] = json!(REVIEW_ID.replace('a', "b"));
        ok(json!({"data":row}))
    });
    let out = run(&p, &wrong, show);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(last_event(&out)["code"], "runtime");
    assert!(!stdout(&out).contains("\"type\":\"code_review\""));
    assert!(!stdout(&out).contains("private report"));
}

#[test]
fn code_review_read_and_lookup_errors_offer_safe_next_steps() {
    let p = checkout();
    let mock = Mock::start(|_, _| {
        Reply::Status(404, vec![], json!({"detail":"private marker"}).to_string())
    });
    for (args, guidance) in [
        (
            &["cr", "code-reviews", "list", "-n", "7"][..],
            "check access to change request #7",
        ),
        (
            &["cr", "code-reviews", "show", REVIEW_ID, "-n", "7"][..],
            "goodflows cr code-reviews list -n 7",
        ),
        (
            &["cr", "code-reviews", "list"][..],
            "pass --number to skip branch lookup",
        ),
    ] {
        let text = run(&p, &mock, args);
        assert_eq!(text.status.code(), Some(1));
        for msg in [stderr(&text), failure_message(&p, &mock, args)] {
            assert!(
                msg.contains("HTTP 404") && msg.contains(guidance) && !msg.contains("private"),
                "{msg}"
            );
        }
    }
}

#[test]
fn code_review_race_and_permanent_refusals() {
    let p = checkout();
    std::fs::write(p.dir.join("r.json"), review_doc().to_string()).unwrap();
    let mock = Mock::start(|r, i| {
        assert_eq!(r.path, REVIEWS);
        assert_eq!(r.json(), review_doc());
        let mut row = stored_review(r.json(), true);
        row["extra"] = json!("private marker");
        Reply::Status(
            if i == 0 { 201 } else { 200 },
            vec![],
            json!({"data":row}).to_string(),
        )
    });
    std::thread::scope(|s| {
        for _ in 0..2 {
            s.spawn(|| {
                let out = run(&p, &mock, POST_REVIEW);
                success(&out);
                assert!(!stdout(&out).contains("private"));
            });
        }
    });
    assert_eq!(mock.connections(), 2);
    for (status, reason) in [
        (409, "review_id_conflict"),
        (409, "change_request_not_active"),
        (409, "code_review_limit"),
        (409, "project_archived"),
        (413, "body too large"),
        (403, "forbidden"),
        (404, "not found"),
    ] {
        let mock = Mock::start(move |_, _| {
            Reply::Status(
                status,
                vec![],
                json!({"errors":{"error":reason,"detail":"private marker sk_test"}}).to_string(),
            )
        });
        let msg = failure_message(&p, &mock, POST_REVIEW);
        assert!(
            msg.contains(reason) && !msg.contains("private") && !msg.contains("sk_test"),
            "{msg}"
        );
        let out = run(&p, &mock, &POST_REVIEW[..4]);
        assert_eq!(out.status.code(), Some(1));
        assert!(!stderr(&out).contains("private"));
        assert_eq!(mock.connections(), 2);
    }
}

fn retry_reply(status: u16, delay: &str) -> Reply {
    Reply::Status(
        status,
        vec![("Retry-After".into(), delay.into())],
        "private marker".into(),
    )
}

#[test]
fn code_review_chunked_upload_excludes_trailers() {
    let p = Project::new(CONFIG);
    std::fs::write(p.dir.join("r.json"), review_doc().to_string()).unwrap();
    let mock = Mock::start(|r, _| {
        let body = json!({"data":stored_review(r.json(),true)}).to_string();
        Reply::Raw(format!(
            "HTTP/1.1 201 Created\r\nTransfer-Encoding: chunked\r\nTrailer: Server-Timing\r\n\r\n\
             {:x}\r\n{body}\r\n0\r\nServer-Timing: db\r\n\r\n",
            body.len()
        ))
    });
    success(&run(&p, &mock, POST_REVIEW));
    assert_eq!(mock.connections(), 1);
}

#[test]
fn code_review_retry_after_uses_only_the_final_response() {
    let p = Project::new(CONFIG);
    std::fs::write(p.dir.join("r.json"), review_doc().to_string()).unwrap();
    for (interim, final_header, reason, requests) in [
        (0, "Retry-After: 11\r\n", "longer delay", 1),
        (11, "", "HTTP 403", 2),
    ] {
        let mock = Mock::start(move |_, i| {
            if i != 0 {
                return Reply::Status(403, vec![], String::new());
            }
            Reply::Raw(format!(
                "HTTP/1.1 100 Continue\r\nRetry-After: {interim}\r\n\r\n\
                 HTTP/1.1 429 Too Many Requests\r\n{final_header}Content-Length: 0\r\n\r\n"
            ))
        });
        assert!(failure_message(&p, &mock, POST_REVIEW).contains(reason));
        assert_eq!(mock.connections(), requests);
    }
}

#[test]
fn code_review_truncated_replies_preserve_refusals_but_cannot_confirm_success() {
    let p = Project::new(CONFIG);
    std::fs::write(p.dir.join("r.json"), review_doc().to_string()).unwrap();
    let mock = Mock::start(|_, _| {
        Reply::Status(
            429,
            vec![("rEtRy-AfTeR".into(), "11".into())],
            "Retry-After: 0\r\n".into(),
        )
    });
    assert!(failure_message(&p, &mock, POST_REVIEW).contains("longer delay"));
    assert_eq!(mock.connections(), 1);
    for (status, delay, reason, requests) in [
        (429, "11", "longer delay", 1),
        (403, "0", "forbidden", 1),
        (201, "0", "HTTP 403", 2),
    ] {
        let mock = Mock::start(move |_, i| {
            if i != 0 {
                return Reply::Status(403, vec![], String::new());
            }
            Reply::Truncated(
                status,
                vec![("Retry-After".into(), delay.into())],
                json!({"data":stored_review(review_doc(),true)}).to_string(),
            )
        });
        let msg = failure_message(&p, &mock, POST_REVIEW);
        assert!(msg.contains(reason) && !msg.contains("private"), "{msg}");
        assert_eq!(mock.connections(), requests);
    }
}

#[test]
fn code_review_lost_response_and_retry_use_the_original_snapshot() {
    let p = checkout();
    let path = p.dir.join("r.json");
    let original = format!("  {}\n", review_doc());
    std::fs::write(&path, &original).unwrap();
    let mock = Mock::start(|_, i| {
        if i == 0 {
            Reply::Close
        } else {
            ok(json!({"data":stored_review(review_doc(),true)}))
        }
    });
    success(&run(&p, &mock, POST_REVIEW));
    assert_eq!(mock.connections(), 2);
    assert_eq!(mock.requests()[1].path, format!("{REVIEWS}/{REVIEW_ID}"));
    let file = path.clone();
    let mock = Mock::start(move |r, i| match i {
        _ if r.path.contains("state=draft") => {
            ok(json!({"data":[cr(if i == 0 {7} else {8},"draft",None)],"next_cursor":null}))
        }
        _ if r.path.contains("state=open") => ok(json!({"data":[],"next_cursor":null})),
        2 => {
            std::fs::write(&file, "edited").unwrap();
            retry_reply(503, "1")
        }
        3 => Reply::Status(404, vec![], String::new()),
        4 => ok(json!({"data":[]})),
        _ => created(json!({"data":stored_review(r.json(),true)})),
    });
    let start = std::time::Instant::now();
    success(&run(&p, &mock, &POST_REVIEW[..4]));
    assert!(start.elapsed().as_secs() >= 1);
    let requests = mock.requests();
    assert_eq!(requests.len(), 6);
    assert!(requests[..2]
        .iter()
        .all(|r| r.method == "GET" && r.path.contains("source_branch=feat%2Flogin")));
    let req = &requests[2..];
    assert_eq!(req[0].path, REVIEWS);
    assert_eq!(req[3].path, REVIEWS);
    assert_eq!(
        req.iter().map(|r| r.method.as_str()).collect::<Vec<_>>(),
        ["POST", "GET", "GET", "POST"]
    );
    assert_eq!(req[1].path, format!("{REVIEWS}/{REVIEW_ID}"));
    assert_eq!(req[2].path, REVIEWS);
    assert_eq!(req[3].body, original.as_bytes());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "edited");
}

#[test]
fn code_review_reconciliation_stops_on_uncertainty_or_conflict() {
    let p = Project::new(CONFIG);
    std::fs::write(p.dir.join("r.json"), review_doc().to_string()).unwrap();
    for (mode, expected) in [
        ("limit", 9),
        ("missing", 3),
        ("conflict", 2),
        ("wrong", 1),
        ("listed", 3),
        ("restricted", 3),
        ("invalid", 3),
        ("long", 1),
        ("future", 1),
    ] {
        let mock = Mock::start(move |r, _| {
            let mut row = stored_review(review_doc(), true);
            if r.method == "POST" {
                return match mode {
                    "wrong" => {
                        row["review_id"] = json!(REVIEW_ID.replace('a', "c"));
                        created(json!({"data":row}))
                    }
                    "long" => retry_reply(429, "11"),
                    "future" => retry_reply(429, "Sun, 06 Nov 2095 08:49:37 GMT"),
                    _ => retry_reply(503, "Sun, 06 Nov 1994 08:49:37 GMT"),
                };
            }
            if mode == "conflict" {
                row["report"] = json!("private marker");
                return ok(json!({"data":row}));
            }
            if r.path != REVIEWS || mode == "missing" {
                return Reply::Status(404, vec![], String::new());
            }
            match mode {
                "invalid" => ok(json!({"data":[{}]})),
                "listed" => ok(json!({"data":[stored_review(review_doc(),false)]})),
                "restricted" => {
                    let mut other = stored_review(review_doc(), false);
                    other["review_id"] = json!(REVIEW_ID.replace('a', "b"));
                    other["reviewer"] = Value::Null;
                    other["posted_by"] = Value::Null;
                    ok(json!({"data":[other]}))
                }
                _ => ok(json!({"data":[]})),
            }
        });
        let msg = failure_message(&p, &mock, POST_REVIEW);
        assert!(
            msg.contains(REVIEW_ID) && !msg.contains("private"),
            "{mode}: {msg}"
        );
        if mode == "conflict" {
            assert!(msg.contains("conflict"));
        }
        if mode == "restricted" {
            assert_eq!(
                mock.requests()
                    .iter()
                    .filter(|r| r.method == "POST")
                    .count(),
                1
            );
        }
        assert_eq!(mock.connections(), expected, "{mode}: {msg}");
    }
}

#[test]
fn code_review_distinguishes_missing_malformed_and_empty_lists() {
    let p = Project::new(CONFIG);
    let mock = Mock::start(|_, i| match i {
        0 => Reply::Status(404, vec![], "private marker".into()),
        1 => Reply::Status(200, vec![], "private marker".into()),
        2 => ok(json!({"data":null})),
        3 => Reply::Status(200, vec![], r#"{"data":[],"data":[]}"#.into()),
        4 => Reply::Close,
        5 => {
            let mut row = stored_review(review_doc(), false);
            row["finding_counts"]["note"] = json!(200);
            ok(json!({"data":[row]}))
        }
        _ => ok(json!({"data":[]})),
    });
    let args = &["cr", "code-reviews", "list", "-n", "7"];
    for reason in [
        "not found (HTTP 404)",
        "the server's response is not JSON",
        "the server's response has no data",
        "invalid change request response",
        "could not reach the server",
        "invalid change request response",
    ] {
        let msg = failure_message(&p, &mock, args);
        assert!(msg.contains(reason) && !msg.contains("private"), "{msg}");
    }
    let out = run(&p, &mock, &[&args[..], &["--json"]].concat());
    success(&out);
    assert_eq!(last_event(&out)["reviews"], json!([]));
    assert_eq!(mock.connections(), 7);
}

#[test]
fn code_review_compares_ordered_findings_and_optional_fields_on_every_success() {
    let p = Project::new(CONFIG);
    let mut doc = review_doc();
    let mut second = doc["findings"][0].clone();
    second["title"] = json!("second");
    doc["findings"].as_array_mut().unwrap().push(second);
    std::fs::write(p.dir.join("r.json"), doc.to_string()).unwrap();
    for mode in [
        "reordered",
        "model",
        "path",
        "poster",
        "restricted",
        "count",
        "severity_counts",
    ] {
        let mut row = stored_review(doc.clone(), true);
        match mode {
            "reordered" => row["findings"].as_array_mut().unwrap().reverse(),
            "model" => row["reviewer"] = json!({"name":"Reviewer"}),
            "path" => row["findings"][0]["path"] = json!("other"),
            "poster" => row["posted_by"] = json!({"key_id":null}),
            "count" => row["finding_counts"]["note"] = json!("0"),
            "severity_counts" => {
                row["finding_counts"] = json!({"blocker":1,"should_fix":1,"note":0})
            }
            _ => {
                for key in ["report", "findings", "reviewer", "posted_by"] {
                    row[key] = Value::Null;
                }
            }
        }
        let mock = Mock::start(move |_, i| match i {
            1 => retry_reply(408, "0"),
            _ => ok(json!({"data":row})),
        });
        for _ in 0..2 {
            let msg = failure_message(&p, &mock, POST_REVIEW);
            assert!(msg.contains(REVIEW_ID) && !msg.contains("private"), "{msg}");
        }
        assert_eq!(mock.connections(), 3, "{mode}");
    }
}

#[test]
fn code_review_never_posts_to_an_ambiguous_branch() {
    let p = checkout();
    std::fs::write(p.dir.join("r.json"), review_doc().to_string()).unwrap();
    let mock = server(vec![cr(10, "draft", None), cr(3, "open", None)]);
    let msg = failure_message(&p, &mock, &POST_REVIEW[..4]);
    assert!(msg.contains("(#3, #10); pass --number"), "{msg}");
    assert!(mock.requests().iter().all(|r| r.method == "GET"));
}

#[cfg(unix)]
#[test]
fn code_review_interruption_stops_recovery() {
    use std::time::Duration;
    let p = Project::new(CONFIG);
    std::fs::write(p.dir.join("r.json"), review_doc().to_string()).unwrap();
    let (sent, received) = std::sync::mpsc::channel();
    let mock = Mock::start(move |_, _| {
        sent.send(()).unwrap();
        retry_reply(429, "5")
    });
    let mut child = p
        .command()
        .env("GOODFLOWS_URL", &mock.url)
        .env("GOODFLOWS_API_KEY", "sk_test")
        .args(POST_REVIEW)
        .spawn()
        .unwrap();
    received.recv_timeout(Duration::from_secs(5)).unwrap();
    std::thread::sleep(Duration::from_millis(250));
    // SAFETY: signal only the process this test spawned.
    assert_eq!(unsafe { libc::kill(child.id() as i32, libc::SIGINT) }, 0);
    assert_eq!(child.wait().unwrap().code(), Some(130));
    assert_eq!(mock.connections(), 1);
}
