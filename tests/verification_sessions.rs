//! The gf-verify operations behind `goodflows skills run verify`, with
//! scripted controls in throwaway Git repositories and a loopback index.

mod common;
use common::*;
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::ops::Deref;
use std::os::unix::fs::symlink;
use std::path::Path;

const SKILLS: &str = ".agents/skills";
const DRIVER: &str = ".agents/skills/verify-kv/SKILL.md";
const STORE: &str = ".verify/store";

/// A project with the skills installed and two controls: `kv.sh` puts and
/// gets the store, `reader.sh` reads it.
struct Lab(SkillRepo);

impl Deref for Lab {
    type Target = SkillRepo;
    fn deref(&self) -> &SkillRepo {
        &self.0
    }
}

impl Lab {
    fn new() -> Self {
        let lab = Self(SkillRepo::new());
        lab.write(".gitignore", ".verify/\n");
        std::fs::create_dir(lab.path(".verify")).unwrap();
        lab.write(
            "kv.sh",
            "if [ \"$1\" = put ]; then printf blue > .verify/store; echo stored; fi\n\
             if [ \"$1\" = get ]; then cat .verify/store; fi\n",
        );
        lab.write("reader.sh", "cat .verify/store\n");
        lab.goodflows(&["skills", "install", "--harness", "codex"]);
        lab.commit();
        lab
    }

    fn verify(&self, action: &str, data: Value) -> Result<Value, String> {
        let output = self.skill(
            "verify",
            &json!({"version":1, "action":action, "data":data}),
        );
        let event: Value = serde_json::from_str(&stdout(&output)).unwrap();
        if output.status.success() {
            return Ok(event);
        }
        Err(event["message"].as_str().unwrap().to_owned())
    }

    fn adopt(&self, driver: &str, addition: &str, consent: bool) -> Result<String, String> {
        let data = json!({"driver":driver, "addition":addition, "consent":consent});
        let event = self.verify("adopt", data)?;
        Ok(event["result"].as_str().unwrap().to_owned())
    }

    fn start(&self, scope: &str, environment: &str) -> Session<'_> {
        self.try_start(scope, environment, None, None).unwrap()
    }

    fn resume(&self, old: &Session, environment: &str, scenarios: Option<&str>) -> Session<'_> {
        self.try_start(&old.scope, environment, scenarios, Some(&old.folder))
            .unwrap()
    }

    fn try_start(
        &self,
        scope: &str,
        environment: &str,
        scenarios: Option<&str>,
        resume: Option<&str>,
    ) -> Result<Session<'_>, String> {
        let data = json!({"scope":scope, "environment":environment, "scenarios":scenarios, "resume":resume});
        let start = self.verify("start", data)?;
        let field = |name: &str| start[name].as_str().unwrap().to_owned();
        Ok(Session {
            lab: self,
            scope: scope.to_owned(),
            folder: field("folder"),
            owner: field("owner"),
            commit: field("commit"),
            dirty: start["changed"] != json!([]),
            results: vec![],
        })
    }

    fn drive(&self, command: &str) -> String {
        let script = if command == "read" {
            "reader.sh"
        } else {
            "kv.sh"
        };
        let output = std::process::Command::new("sh")
            .args([script, command])
            .current_dir(&self.project.dir)
            .output()
            .unwrap();
        success(&output);
        stdout(&output).trim().to_owned()
    }

    /// Adopt a driver for each app and map its actions; the reader's maps
    /// live outside its skill. Returns the map directories.
    fn maps(&self, commands: &[&str]) -> [&'static str; 3] {
        let dirs = [
            ".agents/skills/verify-kv/features",
            "external",
            ".agents/skills/verify-ios/features",
        ];
        let apps = [
            ("kv", commands),
            ("reader", &["read"]),
            ("ios", &["launch"]),
        ];
        for (dir, (app, actions)) in dirs.into_iter().zip(apps) {
            let addition = format!(
                "---\nname: verify-{app}\ndescription: Drive {app}\n---\nRun gf-verify with {dir}."
            );
            self.adopt(&format!("{SKILLS}/verify-{app}/SKILL.md"), &addition, true)
                .unwrap();
            for action in actions {
                self.write(
                    format!("{dir}/{action}.md"),
                    format!(
                        "---\nid: \"{action}\"\npaths: [\"{app}.sh\"]\n---\n# {action}\n\
                         Drive {action} using disposable store.\n"
                    ),
                );
            }
        }
        dirs
    }

    fn inventory(&self, dirs: &[&str]) -> Result<BTreeSet<String>, String> {
        let event = self.verify("inventory", json!({"dirs":dirs}))?;
        let features = event["features"].as_array().unwrap().iter();
        Ok(features.map(|id| id.as_str().unwrap().to_owned()).collect())
    }
}

/// The IDs of a list of features.
fn ids(rows: &Value) -> BTreeSet<String> {
    let rows = rows.as_array().unwrap();
    rows.iter()
        .map(|row| row["id"].as_str().unwrap().to_owned())
        .collect()
}

fn set(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|id| id.to_string()).collect()
}

struct Session<'a> {
    lab: &'a Lab,
    scope: String,
    folder: String,
    owner: String,
    commit: String,
    dirty: bool,
    /// The last row of each journey, in the order they were first reported.
    results: Vec<Value>,
}

impl Session<'_> {
    fn send(&mut self, action: &str, data: Value) -> Result<Value, String> {
        let owned = json!({"folder":self.folder, "owner":self.owner});
        let event = self.lab.verify(action, with(&data, owned))?;
        if let Some(row) = event.get("row") {
            match self.results.iter_mut().find(|old| old["id"] == row["id"]) {
                Some(old) => *old = row.clone(),
                None => self.results.push(row.clone()),
            }
        }
        Ok(event)
    }

    /// Check a journey through an approved isolated control. `state_ok` says
    /// its prerequisites still hold, so proof from a resumed run may be
    /// reused. Returns whether `observe` had to run.
    fn check_with(
        &mut self,
        id: impl Into<Value>,
        expected: &str,
        state_ok: bool,
        observe: impl FnOnce() -> String,
    ) -> Result<bool, String> {
        let data =
            json!({"id":id.into(), "expected":expected, "isolated":true, "state_ok":state_ok});
        if self.send("check", data.clone())?["observe"] != true {
            return Ok(false);
        }
        self.send("record", with(&data, json!({"actual":observe()})))?;
        Ok(true)
    }

    fn check(&mut self, id: impl Into<Value>, expected: &str, observe: impl FnOnce() -> String) {
        assert!(self.check_with(id, expected, false, observe).unwrap());
    }

    /// Check a journey whose saved proof must be reused.
    fn reuse(&mut self, id: impl Into<Value>, expected: &str) {
        let observe = || panic!("observed instead of reusing the proof");
        assert!(!self.check_with(id, expected, true, observe).unwrap());
    }

    fn skip(&mut self, id: impl Into<Value>, reason: &str) -> Result<(), String> {
        self.send("skip", json!({"id":id.into(), "reason":reason}))
            .map(drop)
    }

    fn finish(&mut self, data: Value) -> Result<(), String> {
        self.send("finish", data).map(drop)
    }

    fn close(&mut self) {
        self.send("close", json!({})).unwrap();
    }

    fn reusable(&mut self, environment: &str, scenarios: &str) -> bool {
        let data = json!({"environment":environment, "scenarios":scenarios});
        self.send("reusable", data).unwrap()["reusable"]
            .as_bool()
            .unwrap()
    }

    fn blocked(&mut self, id: impl Into<Value>) -> bool {
        let event = self
            .send("blocked", json!({"required":[id.into()]}))
            .unwrap();
        event["blocked"].as_bool().unwrap()
    }

    fn row(&self, id: impl Into<Value>) -> &Value {
        let id = id.into();
        self.results.iter().find(|row| row["id"] == id).unwrap()
    }

    fn outcomes(&self) -> Vec<&Value> {
        self.results.iter().map(|row| &row["result"]).collect()
    }

    fn file(&self, name: &str) -> String {
        format!("{}/{name}", self.folder)
    }

    /// The file holding a journey's proof.
    fn proof(&self, id: impl Into<Value>) -> String {
        self.file(self.row(id)["evidence"][0].as_str().unwrap())
    }

    fn checkpoint(&self) -> Value {
        self.lab.json(self.file("progress.json"))
    }
}

fn refused<T>(result: Result<T, String>, says: &str) -> String {
    let message = result.err().expect("a refusal");
    assert!(message.contains(says), "{says:?} not in {message:?}");
    message
}

fn blue() -> String {
    "blue".into()
}

const LINKED: &str = "Choose an unlinked project verify-<app>/SKILL.md";
const UNTRUSTED: &str = "Select the trusted project skills root";

#[test]
fn adoption_previews_then_appends_in_every_harness_directory() {
    let lab = Lab::new();
    for (harness, root) in [
        ("codex", ".agents/skills"),
        ("claude", ".claude/skills"),
        ("grok", ".grok/skills"),
    ] {
        let driver = format!("{root}/verify-kv/SKILL.md");
        let other = format!("{root}/gs-extra/SKILL.md");
        lab.write(&driver, "custom");
        lab.write(&other, "custom");
        lab.goodflows(&["skills", "install", "--harness", harness]);
        lab.goodflows(&["skills", "update"]);
        for name in [
            "gf-verify",
            "gf-create-verification",
            "gf-maintain-verification",
        ] {
            assert!(lab.path(format!("{root}/{name}/SKILL.md")).is_file());
        }
        let addition = "Run via gf-verify.";
        assert_eq!(lab.adopt(&driver, "", true).unwrap(), "compatible");
        assert_eq!(lab.adopt(&driver, addition, false).unwrap(), addition);
        assert_eq!(lab.read(&driver), "custom");
        assert_eq!(lab.adopt(&driver, addition, true).unwrap(), "installed");
        assert_eq!(lab.read(&driver), format!("custom\n\n{addition}\n"));
        assert_eq!(lab.read(&other), "custom");
    }
}

#[test]
fn concurrent_adoptions_append_each_addition_once() {
    let lab = Lab::new();
    let original = "custom instructions\n".repeat(50000);
    lab.write(DRIVER, &original);
    let additions: Vec<_> = (0..8).map(|i| format!("Addition {i}.")).collect();
    let results: Vec<_> = std::thread::scope(|scope| {
        let runs: Vec<_> = [&additions, &additions]
            .into_iter()
            .flatten()
            .map(|addition| scope.spawn(|| lab.adopt(DRIVER, addition, true).unwrap()))
            .collect();
        runs.into_iter().map(|run| run.join().unwrap()).collect()
    });
    assert_eq!(results.iter().filter(|r| *r == "installed").count(), 8);
    let content = lab.read(DRIVER);
    let added = content.strip_prefix(&original).unwrap();
    let mut added: Vec<_> = added.trim().split("\n\n\n").collect();
    added.sort();
    assert_eq!(added, additions);
}

#[test]
fn adoption_under_a_custom_root_needs_its_own_unlinked_gf_verify() {
    let lab = Lab::new();
    let root = "tools/.custom/skills";
    let driver = format!("{root}/verify-kv/SKILL.md");
    let data = json!({"skills":root, "driver":driver, "addition":"new controls", "consent":true});
    let adopt = |changes: Value| {
        let event = lab.verify("adopt", with(&data, changes))?;
        Ok(event["result"].as_str().unwrap().to_owned())
    };
    refused(adopt(json!({})), UNTRUSTED);
    let marker = format!("{root}/gf-verify/SKILL.md");
    lab.write(&marker, lab.read(format!("{SKILLS}/gf-verify/SKILL.md")));
    assert_eq!(adopt(json!({"consent":false})).unwrap(), "new controls");
    assert!(!lab.path(&driver).exists());
    assert_eq!(adopt(json!({})).unwrap(), "installed");
    assert_eq!(lab.read(&driver), "new controls\n");
    refused(adopt(json!({"skills":SKILLS})), UNTRUSTED);
    symlink(root, lab.path("alias")).unwrap();
    let absolute = lab.path(root);
    for (other, says) in [
        ("alias", UNTRUSTED),
        (absolute.to_str().unwrap(), LINKED),
        ("tools/../tools/.custom/skills", LINKED),
    ] {
        let driver = format!("{other}/verify-kv/SKILL.md");
        refused(adopt(json!({"skills":other, "driver":driver})), says);
    }
    std::fs::hard_link(lab.path(&marker), lab.path(root).join("linked")).unwrap();
    refused(adopt(json!({})), UNTRUSTED);
    assert_eq!(lab.read(&driver), "new controls\n");
}

#[test]
fn adoption_never_writes_outside_the_projects_driver() {
    let lab = Lab::new();
    let outside = "outside/SKILL.md";
    lab.write(outside, "unchanged");
    let directory = Path::new(DRIVER).parent().unwrap().to_str().unwrap();
    let adopt = |driver: &str| refused(lab.adopt(driver, "addition", true), LINKED);
    symlink(lab.path("outside"), lab.path(directory)).unwrap();
    adopt(DRIVER);
    std::fs::remove_file(lab.path(directory)).unwrap();
    std::fs::create_dir(lab.path(directory)).unwrap();
    symlink(lab.path(outside), lab.path(DRIVER)).unwrap();
    for driver in [DRIVER, outside, directory] {
        adopt(driver);
    }
    std::fs::remove_file(lab.path(DRIVER)).unwrap();
    std::fs::hard_link(lab.path(outside), lab.path(DRIVER)).unwrap();
    adopt(DRIVER);
    assert_eq!(lab.read(outside), "unchanged");
}

#[test]
fn an_audit_drives_every_mapped_journey() {
    let lab = Lab::new();
    for actions in [&["put", "get"][..], &["put", "get", "list"]] {
        if actions.contains(&"list") {
            lab.append("kv.sh", "if [ \"$1\" = list ]; then echo key; fi\n");
        }
        let dirs = lab.maps(actions);
        let found = lab.inventory(&dirs).unwrap();
        assert_eq!(found, set(&[actions, &["read", "launch"]].concat()));
        let mut run = lab.start("audit", "seed");
        for command in [actions, &["read"]].concat() {
            let expected = match command {
                "put" => "stored",
                "list" => "key",
                _ => "blue",
            };
            run.check(command, expected, || lab.drive(command));
        }
        run.skip("launch", "missing iOS simulator").unwrap();
        let mut expected = vec!["passed"; actions.len() + 1];
        expected.push("not_run");
        assert_eq!(run.outcomes(), expected);
        assert!(lab.path(".agents/skills/verify-ios/SKILL.md").exists());
    }
}

#[test]
fn unapproved_controls_never_run_and_unsafe_text_is_never_saved() {
    let lab = Lab::new();
    let mut run = lab.start("mobile", "seed");
    for target in [
        "production",
        "unknown",
        "unapproved provision",
        "raw logger",
    ] {
        let data = json!({"id":target, "expected":"stored", "isolated":false, "state_ok":false});
        assert!(run.send("check", data).unwrap().get("observe").is_none());
        assert_eq!(run.row(target)["result"], "not_run");
    }
    let raw = "token=syntheticCanary42 address=privateCanary99";
    run.check("safe", "blue", blue);
    assert_eq!(run.row("safe")["result"], "passed");
    run.check("unsafe", "blue", || raw.into());
    run.check("empty", " ", || " ".into());
    assert!(!run.check_with("expectation", raw, false, blue).unwrap());
    for (id, says) in [
        ("unsafe", "select a safe field"),
        ("empty", "capture nonempty"),
        ("expectation", "placeholder"),
    ] {
        assert_eq!(run.row(id)["result"], "not_run", "{id}");
        assert!(
            run.row(id)["reason"].as_str().unwrap().contains(says),
            "{id}"
        );
    }
    let screen = |text: &str| lab.verify("screen", json!({"scenarios":text}));
    screen("Assert token=REDACTED is displayed.").unwrap();
    for text in [
        "token=REDACTED&mode=test",
        "token=REDACTED, status=ok",
        "token=REDACTED",
    ] {
        screen(text).unwrap();
        run.check("fields", text, || text.into());
        assert_eq!(run.row("fields")["result"], "passed", "{text}");
    }
    refused(screen("token=REDACTED.canary"), "safe replacement");

    let runs = || {
        std::fs::read_dir(lab.path(".verify/shared"))
            .unwrap()
            .count()
    };
    let before = files_under(&lab.path(".verify"));
    refused(
        lab.try_start("secret", "seed", Some(raw), None),
        "safe replacement",
    );
    assert_eq!(
        (files_under(&lab.path(".verify")), runs()),
        (before.clone(), 1)
    );
    for file in before {
        assert!(!lab.read(&file).contains("Canary"), "{file:?}");
    }
}

#[test]
fn journey_ids_are_screened_before_the_checkpoint() {
    let lab = Lab::new();
    let mut run = lab.start("standalone", "seed");
    let before = lab.read(run.file("progress.json"));
    for id in [
        "token=\"syntheticCanary42\"",
        "\"password\": \"syntheticCanary42\"",
    ] {
        let message = refused(run.skip(id, "missing simulator"), "Input withheld");
        assert!(!message.contains("Canary"));
        assert_eq!(lab.read(run.file("progress.json")), before);
    }
    let ids = [json!(1), json!("mobile"), json!("token=\"REDACTED\"")];
    for id in &ids {
        run.skip(id.clone(), "missing simulator").unwrap();
    }
    let listed = |rows: &[Value]| -> Vec<Value> { rows.iter().map(|r| r["id"].clone()).collect() };
    assert_eq!(listed(&run.results), ids);
    assert_eq!(listed(run.checkpoint()["results"].as_array().unwrap()), ids);
}

#[test]
fn unsafe_or_long_diagnostics_are_replaced_before_the_checkpoint() {
    let lab = Lab::new();
    let mut run = lab.start("diagnostics", "seed");
    for reason in ["token=syntheticCanary42".to_owned(), "é".repeat(2049)] {
        run.skip(1, &reason).unwrap();
        run.skip(2, &reason).unwrap();
        let checkpoint = run.checkpoint();
        let rows = checkpoint["results"].as_array().unwrap();
        assert_eq!(rows.len(), 2);
        for row in rows {
            assert_eq!(row["result"], "not_run");
            let saved = row["reason"].as_str().unwrap();
            assert!(!saved.contains("Canary"));
            assert!((1..=4096).contains(&saved.len()), "{}", saved.len());
        }
    }
}

/// Three journeys as an intent or diff scenario set.
fn scenario_set(source: &str) -> String {
    let meta = if source == "intent" {
        "change: \"test\"\nspecs: uncommitted"
    } else {
        "branch: \"topic\"\nbase: \"main\"\nrevision: \"abcdef0\""
    };
    let mut head = format!(
        "---\nformat: qa-scenarios/2\nsource: {source}\n{meta}\nreview: null\nscenarios:\n"
    );
    let mut body = "---\n\n## Scenarios\n".to_owned();
    for (i, (name, expected)) in [
        ("Shared", "stored blue"),
        ("Wrong", "red"),
        ("Mobile", "mobile screen"),
    ]
    .into_iter()
    .enumerate()
    {
        let id = i + 1;
        head += &format!("  - id: {id}\n    name: \"{name}\"\n    priority: must\n");
        if source == "intent" {
            head += "    covers: [{capability: \"kv\", requirement: \"Read\", implied: true}]\n";
        }
        body +=
            &format!("\n### {id}. {name} (Must)\n\n1. Drive {name}.\n   - Expect: {expected}.\n");
    }
    head + &body
}

/// One run of a scenario set, from either source: its notes validate, and it
/// is reusable only from a clean checkout, with the same set and environment,
/// after a finish and with its proof intact.
#[test]
fn a_scenario_run_is_reusable_only_while_clean_finished_and_intact() {
    let lab = Lab::new();
    for source in ["intent", "diff"] {
        let data = scenario_set(source);
        let clean = source == "intent";
        if !clean {
            lab.write("dirty", "");
        }
        let mut run = lab.try_start("kv", "seed", Some(&data), None).unwrap();
        run.check(1, "stored blue", || {
            format!("{} {}", lab.drive("put"), lab.drive("read"))
        });
        run.check(2, "red", || lab.drive("get"));
        run.skip(3, "missing simulator").unwrap();
        let features = json!([{"id":"put", "entry_point":"put", "result":"passed"},
            {"id":"read", "entry_point":"read", "result":"passed"},
            {"id":"get", "entry_point":"get", "result":"failed"}]);
        let drift = json!(["get returned an unexpected value"]);
        run.finish(json!({"features":features, "drift":drift}))
            .unwrap();
        let notes = lab.read(run.file("run.md"));
        for (key, value) in [("features", &features), ("drift", &drift)] {
            let line = notes.split(&format!("\n{key}: ")).nth(1).unwrap();
            let saved: Value = serde_json::from_str(line.lines().next().unwrap()).unwrap();
            assert_eq!(&saved, value);
        }
        assert_eq!(lab.read(run.file("scenarios.md")), data);
        assert_eq!(run.outcomes(), ["passed", "failed", "not_run"]);
        assert_eq!(run.commit, lab.head());
        assert_eq!(run.dirty, !clean);
        lab.goodflows(&["cr", "validate", &run.folder]);
        assert_eq!(lab.read(run.proof(1)), "stored blue");

        if !clean {
            std::fs::remove_file(lab.path("dirty")).unwrap();
            assert!(!run.reusable("seed", &data));
            lab.write("dirty", "");
        }
        assert_eq!(run.reusable("seed", &data), clean);
        assert!(!run.reusable("seed", &(data.clone() + "\n")));
        assert!(!run.reusable("changed seed", &data));
        run.skip(1, "lost control").unwrap();
        assert!(!run.reusable("seed", &data));
        assert!(!lab.path(run.file("run.md")).exists());

        // A long observation stays whole in the proof, not in the reason.
        let long = "é".repeat(3000);
        run.check(1, "stored blue", || long.clone());
        assert!(run.row(1)["reason"].as_str().unwrap().len() <= 4096);
        assert!(lab.read(run.proof(1)).contains(&long));
        run.finish(json!({})).unwrap();
        assert_eq!(run.reusable("seed", &data), clean);
        lab.write(run.proof(1), "altered");
        assert!(!run.reusable("seed", &data));
    }
}

#[test]
fn the_first_available_preferred_driver_wins_and_current_is_the_fallback() {
    let lab = Lab::new();
    for (available, preferences, expected) in [
        (
            json!(["current", "preferred"]),
            json!(["unreachable", "preferred"]),
            "preferred",
        ),
        (json!(["current"]), json!([]), "current"),
    ] {
        let data = json!({"available":available, "preferences":preferences});
        assert_eq!(lab.verify("driver", data).unwrap()["driver"], expected);
    }
}

const READ_SET: &str = "---
format: qa-scenarios/2
source: intent
change: test
specs: uncommitted
review: null
scenarios:
  - id: 1
    name: Read
    priority: must
    covers: [{capability: kv, requirement: Read, implied: true}]
---

## Scenarios

### 1. Read (Must)

1. Read.
   - Expect: blue.
";

/// A run of [`READ_SET`] whose only journey passed.
fn read_run(lab: &Lab) -> Session<'_> {
    let mut run = lab.try_start("test", "seed", Some(READ_SET), None).unwrap();
    run.check(1, "blue", blue);
    run
}

#[test]
fn a_resumed_run_needs_a_new_finish() {
    let lab = Lab::new();
    let mut run = read_run(&lab);
    run.finish(json!({})).unwrap();
    run.close();
    let mut resumed = lab.resume(&run, "seed", Some(READ_SET));
    assert_eq!(resumed.folder, run.folder);
    assert!(!resumed.reusable("seed", READ_SET));
    resumed.reuse(1, "blue");
    assert!(!resumed.reusable("seed", READ_SET));
    resumed.finish(json!({})).unwrap();
    assert!(resumed.reusable("seed", READ_SET));
}

#[test]
fn a_refused_finish_keeps_the_earlier_notes() {
    let lab = Lab::new();
    let mut run = read_run(&lab);
    run.finish(json!({})).unwrap();
    let notes = lab.read(run.file("run.md"));
    refused(run.finish(json!({"features":"invalid"})), "validation");
    assert_eq!(lab.read(run.file("run.md")), notes);
    assert!(run.reusable("seed", READ_SET));
    run.finish(json!({"features":[]})).unwrap();
    assert!(run.reusable("seed", READ_SET));
}

const CHANGED: &str = "Owner or checkout changed; start a fresh run";

/// Proof belongs to one owner at a time and to the staged bytes as well as
/// the files: changing only the index makes the next run start over.
#[test]
fn proof_is_bound_to_the_index_and_its_owner() {
    let lab = Lab::new();
    let stage = |content: &str| {
        lab.write("tracked", content);
        lab.git(&["add", "tracked"]);
        lab.write("tracked", "disk");
    };
    stage("one");
    let mut run = read_run(&lab);
    run.close();
    let mut resumed = lab.resume(&run, "seed", Some(READ_SET));
    let second = lab.try_start("test", "seed", Some(READ_SET), Some(&run.folder));
    refused(second, "owned");
    refused(run.skip(1, "stale owner"), CHANGED);
    resumed.reuse(1, "blue");
    resumed.close();

    stage("two");
    let mut fresh = lab.resume(&run, "seed", Some(READ_SET));
    assert_ne!(fresh.folder, run.folder);
    assert!(fresh.check_with(1, "blue", true, || "red".into()).unwrap());
    fresh.finish(json!({})).unwrap();
    lab.goodflows(&["cr", "validate", &fresh.folder]);
    assert_eq!(fresh.row(1)["result"], "failed");
    assert!(lab.read(fresh.file("run.md")).contains("red"));
    assert_eq!(lab.read(run.proof(1)), "blue");
    stage("three");
    refused(fresh.finish(json!({})), CHANGED);
}

#[test]
fn a_damaged_checkpoint_is_driven_again() {
    let lab = Lab::new();
    let set = Some("reviewed");
    for damage in [
        "missing hashes",
        "wrong expectation",
        "missing set",
        "wrong path",
        "legacy",
    ] {
        let mut run = lab.try_start("put", "seed", set, None).unwrap();
        run.check(1, "stored", || "stored".into());
        refused(
            lab.try_start("put", "seed", set, Some(&run.folder)),
            "owned",
        );
        run.close();
        let mut checkpoint = run.checkpoint();
        let hashes = checkpoint["hashes"].as_object_mut().unwrap();
        match damage {
            "missing hashes" => hashes.clear(),
            "missing set" => drop(hashes.remove("scenarios.md").unwrap()),
            "wrong path" => checkpoint["results"][0]["evidence"] = json!(["scenarios.md"]),
            "legacy" => drop(checkpoint.as_object_mut().unwrap().remove("index").unwrap()),
            _ => {}
        }
        lab.write(run.file("progress.json"), checkpoint.to_string());
        let mut resumed = lab.resume(&run, "seed", set);
        if damage == "legacy" {
            assert_ne!(run.folder, resumed.folder);
        }
        assert!(resumed.blocked(1), "{damage}");
        let wrong = damage == "wrong expectation";
        let expected = if wrong { "wrong" } else { "stored" };
        let drive = || lab.drive("put");
        assert!(
            resumed.check_with(1, expected, true, drive).unwrap(),
            "{damage}"
        );
        assert_eq!(resumed.blocked(1), wrong, "{damage}");
    }
}

#[test]
fn a_run_needs_an_ignored_folder_and_a_checkout_it_can_fingerprint() {
    let lab = Lab::new();
    lab.write(".gitignore", "");
    refused(lab.try_start("put", "seed", None, None), ".gitignore");
    assert!(!lab.path(".verify/shared").exists());
    lab.git(&["restore", ".gitignore"]);
    symlink("kv.sh", lab.path("link")).unwrap();
    refused(lab.try_start("put", "seed", None, None), "fingerprint");
}

#[test]
fn a_change_around_a_check_or_to_its_proof_ends_the_run() {
    let lab = Lab::new();
    let edit = lab.path("edit");
    for moment in ["before", "during", "after", "proof"] {
        let mut run = lab.start("put", "seed");
        let touch = |at: &str| {
            if moment == at {
                std::fs::write(&edit, "").unwrap();
            }
        };
        touch("before");
        let result = run.check_with(1, "stored", false, || {
            assert_ne!(moment, "before", "observed a changed checkout");
            touch("during");
            "stored".into()
        });
        if matches!(moment, "before" | "during") {
            refused(result, CHANGED);
            assert_eq!(run.checkpoint()["results"], json!([]), "{moment}");
        } else {
            result.unwrap();
            touch("after");
            if moment == "proof" {
                lab.write(run.proof(1), "wrong");
            }
            refused(run.finish(json!({})), CHANGED);
        }
        let _ = std::fs::remove_file(&edit);
    }
}

#[test]
fn a_run_without_scenarios_saves_none() {
    let lab = Lab::new();
    lab.write(STORE, "blue");
    let mut run = lab.start("get", "seed");
    run.check("get", "blue", || lab.drive("get"));
    assert_eq!(run.outcomes(), ["passed"]);
    assert!(!lab.path(run.file("scenarios.md")).exists());
}

/// A resumed success is reused only when nothing it depended on changed.
#[test]
fn a_resume_drives_again_after_any_change() {
    let lab = Lab::new();
    for change in ["none", "code", "untracked", "seed", "proof", "store"] {
        if change == "untracked" {
            lab.write("config", "one");
        }
        let mut run = lab.start("regression", "seed");
        run.check("put", "stored", || lab.drive("put"));
        run.close();
        match change {
            "code" => lab.append("kv.sh", "# new implementation\n"),
            "untracked" => lab.write("config", "two"),
            "proof" => std::fs::remove_file(lab.path(run.proof("put"))).unwrap(),
            "store" => std::fs::remove_file(lab.path(STORE)).unwrap(),
            _ => {}
        }
        let environment = if change == "seed" { "new" } else { "seed" };
        let mut resumed = lab.resume(&run, environment, None);
        let state_ok = lab.path(STORE).exists();
        let put = || lab.drive("put");
        let driven = resumed.check_with("put", "stored", state_ok, put).unwrap();
        assert_eq!(driven, change != "none", "{change}");
        resumed.check("get", "blue", || lab.drive("get"));
        let rows: Vec<_> = resumed.results.iter().map(|row| &row["id"]).collect();
        assert_eq!(rows, ["put", "get"]);
    }
}

#[test]
fn affected_journeys_and_unmapped_files_follow_the_diff() {
    let lab = Lab::new();
    let dirs = lab.maps(&["put", "get"]);
    lab.commit();
    lab.write("utility", "");
    lab.append("kv.sh", "# refactor\n");
    let report = lab
        .verify("affected", json!({"base":"HEAD", "dirs":dirs}))
        .unwrap();
    assert_eq!(report["unmapped"], json!(["utility"]));
    assert_eq!(ids(&report["affected"]), set(&["put", "get"]));
}

/// Maps are published only when every directory is readable, and a commit
/// made since a run makes its proof stale.
#[test]
fn publishing_maps_needs_every_directory_and_sends_every_feature() {
    let server = mock::Mock::start(|_, _| {
        mock::Reply::Status(201, vec![], r#"{"data":{"version":1}}"#.into())
    });
    let mut lab = Lab::new();
    lab.0.env = vec![
        ("GOODFLOWS_API_KEY", "synthetic-token".into()),
        ("GOODFLOWS_URL", server.url.clone()),
    ];
    let dirs = lab.maps(&["put", "get"]);
    lab.commit();
    lab.append("kv.sh", "if [ \"$1\" = list ]; then echo key; fi\n");
    assert!(!lab.inventory(&dirs).unwrap().contains("list"));
    lab.maps(&["put", "get", "list"]);
    let status = lab.git(&["status", "--short", "-uall"]);
    assert!(status.contains("list.md"), "{status}");
    let mut run = lab.start("targeted", "seed");
    run.check("list", "key", || lab.drive("list"));

    let config = "[reporting]\nproject=\"demo\"\n[[jobs]]\nname=\"ci\"\ncommand=\"false\"\n";
    lab.write("goodflows.toml", config);
    lab.commit();
    assert_ne!(run.commit, lab.head());
    std::fs::rename(lab.path(dirs[1]), lab.path("away")).unwrap();
    refused(lab.inventory(&dirs), "external");
    std::fs::rename(lab.path("away"), lab.path(dirs[1])).unwrap();
    let all = set(&["list", "put", "get", "read", "launch"]);
    assert_eq!(lab.inventory(&dirs).unwrap(), all);
    assert!(server.requests().is_empty(), "an inventory is local");
    let mut sync = vec!["features", "sync"];
    sync.extend(dirs.iter().flat_map(|dir| ["--dir", dir]));
    lab.goodflows(&sync);
    let requests = server.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(ids(&requests[0].json()["features"]), all);

    run.close();
    let mut fresh = lab.resume(&run, "seed", None);
    let drive = || lab.drive("list");
    assert!(fresh.check_with("list", "key", true, drive).unwrap());
}

#[test]
fn a_broken_map_names_itself_and_the_files_to_inspect() {
    let lab = Lab::new();
    let dirs = lab.maps(&["put", "get"]);
    lab.commit();
    lab.write(format!("{}/get.md", dirs[0]), "---\nid: []\n---\n");
    lab.write("kv.sh", "echo wrong\n");
    let report = lab
        .verify("affected", json!({"base":"HEAD", "dirs":dirs}))
        .unwrap();
    assert!(report["error"].as_str().unwrap().contains("get.md"));
    let inspect = report["inspect"].as_array().unwrap();
    assert!(inspect.contains(&json!("kv.sh")), "{report}");

    let mut run = lab.start("get", "seed");
    run.check("get", "blue", || lab.drive("get"));
    run.skip("mobile", "missing simulator").unwrap();
    assert_eq!(run.outcomes(), ["failed", "not_run"]);
    assert!(run.blocked("get"));
    lab.git(&["restore", "kv.sh", dirs[0]]);
    lab.write(STORE, "blue");
    let mut run = lab.start("get", "seed");
    run.check("get", "blue", || lab.drive("get"));
    run.skip("mobile", "missing simulator").unwrap();
    assert!(!run.blocked("get"));
    assert_eq!(run.outcomes(), ["passed", "not_run"]);
}
