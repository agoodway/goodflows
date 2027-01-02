//! The gf-review, gf-change-build and gf-setup operations behind
//! `goodflows skills run`, in throwaway Git repositories with synthetic
//! replies and a loopback server.

mod common;
use common::*;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::{Deref, DerefMut};
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

/// A repository on branch `topic`, one commit of `old` and `remove` ahead of
/// nothing: `main` points at the same commit.
struct Review(SkillRepo);

impl Deref for Review {
    type Target = SkillRepo;
    fn deref(&self) -> &SkillRepo {
        &self.0
    }
}

impl DerefMut for Review {
    fn deref_mut(&mut self) -> &mut SkillRepo {
        &mut self.0
    }
}

impl Review {
    fn new() -> Self {
        let repo = SkillRepo::new();
        repo.write("old", "old");
        repo.write("remove", "removed");
        repo.commit();
        repo.git(&["switch", "-qc", "topic"]);
        Self(repo)
    }

    /// The result, or the message of a refusal. No reply may quote the
    /// fixtures' secret, and a refusal may not carry an outcome.
    fn call(&self, action: &str, scope: &Value, data: &Value) -> Result<Value, String> {
        let request = json!({"version":1, "action":action, "scope":scope, "data":data});
        let output = self.skill("review", &request);
        let text = stdout(&output);
        assert!(!(text.clone() + &stderr(&output)).contains("synthetic-marker"));
        let result: Value = serde_json::from_str(&text).unwrap();
        match output.status.code() {
            Some(0) => Ok(result),
            Some(1 | 2) => {
                assert!(!text.contains("\"outcome\""), "{text}");
                Err(result["message"].as_str().unwrap().to_owned())
            }
            code => panic!("exit {code:?}: {text}"),
        }
    }

    fn snapshot(&self, scope: Value) -> Value {
        self.call("snapshot", &scope, &json!({})).unwrap()
    }

    fn finish(&self, scope: Value, evidence: &Value) -> Value {
        self.call("finish", &scope, evidence).unwrap()
    }

    fn route(&self, data: &Value) -> Value {
        self.call("route", &json!({}), data).unwrap()
    }

    fn refused(&self, action: &str, scope: Value, data: &Value, says: &str) {
        let message = self.call(action, &scope, data).unwrap_err();
        assert!(message.contains(says), "{says:?} not in {message:?}");
    }

    /// Install the bundled skills beside another skill and return their root.
    fn install(&self, harness: &str) -> String {
        let root = match harness {
            "claude" => ".claude/skills",
            "grok" => ".grok/skills",
            _ => ".agents/skills",
        };
        self.write(format!("{root}/gs-review/SKILL.md"), "sentinel");
        self.goodflows(&["skills", "install", "--harness", harness]);
        root.to_owned()
    }

    fn no_reviews(&self) {
        assert!(!self.path(".goodflows/reviews").exists());
    }
}

/// Complete evidence for `snap` without candidates.
fn evidence(snap: &Value) -> Value {
    let pass =
        |role: &str| json!({"role":role, "snapshot":snap["snapshot"], "paths":snap["paths"]});
    json!({"snapshot":snap["snapshot"], "safe":true, "report":"## Checks\nExisting failure.",
        "passes":[pass("correctness"), pass("fresh_eyes")],
        "candidates":{}, "verdicts":{}, "broken":false})
}

fn add_refutation(evidence: &mut Value) {
    let pass = with(&evidence["passes"][0], json!({"role":"refutation"}));
    evidence["passes"].as_array_mut().unwrap().push(pass);
}

fn finding(severity: &str, confidence: &str, title: &str) -> Value {
    json!({"severity":severity, "confidence":confidence, "title":title,
        "description":"Data lost", "suggested_fix":"Guard"})
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

fn list(value: &Value) -> &Vec<Value> {
    value.as_array().unwrap()
}

fn has(text: &str, needles: &[&str]) {
    for needle in needles {
        assert!(text.contains(needle), "{needle:?} not in:\n{text}");
    }
}

#[test]
fn review_refuses_another_protocol_version_before_finishing() {
    let r = Review::new();
    r.write("old", "edit");
    let ev = evidence(&r.snapshot(json!({})));
    for version in [json!(2), json!("1"), json!(true), json!(null)] {
        let request = json!({"version":version, "action":"finish", "data":ev});
        let output = r.skill("review", &request);
        assert_eq!(output.status.code(), Some(2), "{version}");
        let event: Value = serde_json::from_str(&stdout(&output)).unwrap();
        has(text(&event["message"]), &["skills update"]);
        assert!(!r.path(".goodflows").exists());
    }
}

/// Preferences come from the base commit. Reading them neither runs its jobs
/// nor needs its workdir, and broken ones are refused without quoting them.
#[test]
fn review_reads_base_preferences_without_jobs_or_workdir() {
    let r = Review::new();
    let config = "[code_review]\nmodels=[\"A\"]\n[workflows.ci.settings]\nworkdir=\"app\"\n\
                  [[workflows.ci.jobs]]\nname=\"marker\"\ncommand=\"echo > ../ran\"\n";
    r.write("goodflows.toml", config);
    r.write("app/source", "before");
    r.commit();
    r.git(&["branch", "base"]);
    r.git(&["rm", "-q", "app/source"]);
    r.write("goodflows.toml", config.replace("\"A\"", "\"B\""));
    r.commit();
    let snap = r.snapshot(json!({"base":"base"}));
    assert_eq!(snap["preferences"]["models"], json!(["A"]));
    assert!(!r.path("ran").exists());
    // The missing workdir does break the config itself.
    let output = r
        .command()
        .args(["config", "show", "--json"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    has(&stdout(&output), &["app"]);

    r.write(
        "goodflows.toml",
        "[code_review]\nproviders=[\"synthetic-marker\"]",
    );
    r.commit();
    r.write("old", "edit");
    r.refused("snapshot", json!({}), &json!({}), "provider");
    r.no_reviews();
}

#[test]
fn review_scope_hides_only_its_own_valid_unlinked_records() {
    let r = Review::new();
    r.write("old", "edit");
    let saved = r.finish(json!({}), &evidence(&r.snapshot(json!({}))));
    let file = text(&saved["file"]);
    r.goodflows(&["cr", "validate", file]);
    let id = "00000000-0000-0000-0000-000000000000";
    let other = format!(".goodflows/reviews/{id}.json");
    let incomplete =
        json!({"format":"code-review/1", "review_id":id, "reviewer":{"name":"gf-review"}});
    r.write(&other, incomplete.to_string());
    assert_eq!(r.snapshot(json!({}))["paths"], json!([other, "old"]));
    std::fs::hard_link(r.path(file), r.path("linked")).unwrap();
    assert!(list(&r.snapshot(json!({}))["paths"]).contains(&saved["file"]));
}

#[test]
fn review_scope_is_the_worktree_a_branch_or_chosen_paths() {
    let r = Review::new();
    r.write("committed", "new");
    r.commit();
    r.refused("snapshot", json!({}), &json!({}), "empty scope");
    r.write("main", "staged");
    r.git(&["add", "main"]);
    r.write("old", "unstaged");
    r.write("new", "untracked");
    for (scope, paths) in [
        (json!({}), json!(["main", "new", "old"])),
        (
            json!({"base":"main"}),
            json!(["committed", "main", "new", "old"]),
        ),
        (json!({"paths":["main"]}), json!(["main"])),
    ] {
        assert_eq!(r.snapshot(scope)["paths"], paths);
    }
    r.refused(
        "snapshot",
        json!({"paths":["absent"]}),
        &json!({}),
        "Check review scope",
    );
    let base = json!({"base":"synthetic-marker"});
    r.refused("snapshot", base.clone(), &json!({}), "base unavailable");
    r.refused("snapshot", base, &json!({}), "fetch");
}

#[test]
fn build_scope_leaves_out_other_plans_but_not_their_committed_changes() {
    let r = Review::new();
    r.write("committed", "new");
    r.commit();
    r.write("goodflows/changes/other/change.md", "unrelated plan");
    let scope = json!({"base":"main", "build":"here"});
    let snap = r.snapshot(scope.clone());
    assert_eq!(snap["dirty"], false);
    r.finish(scope.clone(), &evidence(&snap));
    assert_eq!(r.snapshot(scope.clone()), snap);
    let other = ".goodflows/reviews/00000000-0000-0000-0000-000000000000.json";
    r.write(other, "{}");
    assert!(list(&r.snapshot(scope.clone())["paths"]).contains(&json!(other)));
    r.commit();
    let addition = "goodflows/changes/other/specs/a/spec.md";
    r.write(addition, "new requirement");
    assert!(list(&r.snapshot(scope)["paths"]).contains(&json!(addition)));
}

#[test]
fn review_covers_a_file_replaced_by_a_directory() {
    let r = Review::new();
    std::fs::remove_file(r.path("old")).unwrap();
    r.write("old/child", "new");
    let snap = r.snapshot(json!({}));
    assert_eq!(snap["paths"], json!(["old", "old/child"]));
    r.finish(json!({}), &evidence(&snap));
    r.git(&["add", "old"]);
    assert_eq!(r.snapshot(json!({}))["paths"], snap["paths"]);
}

#[test]
fn review_refuses_a_file_replaced_by_a_checked_out_submodule() {
    let r = Review::new();
    r.git(&["rm", "-q", "old"]);
    r.git(&[
        "-c",
        "protocol.file.allow=always",
        "submodule",
        "--quiet",
        "add",
        "./",
        "old",
    ]);
    let scope = json!({"base":"main"});
    let (module, parked) = (r.path("old"), r.path(".git/parked"));
    for state in ["staged", "committed", "removed from index"] {
        match state {
            "committed" => drop(r.git(&["commit", "-qm", "replace file with submodule"])),
            "removed from index" => drop(r.git(&["rm", "-q", "--cached", "old"])),
            _ => {}
        }
        std::fs::rename(&module, &parked).unwrap();
        let ev = evidence(&r.snapshot(scope.clone()));
        std::fs::rename(&parked, &module).unwrap();
        r.write("old/old", "first edit");
        r.refused("snapshot", scope.clone(), &json!({}), "nested repositories");
        r.write("old/old", "second edit");
        r.refused("finish", scope.clone(), &ev, "nested repositories");
    }
    r.no_reviews();
}

/// The filter uses only shell built-ins: with Git alone on `PATH`, any other
/// command would fail without leaving its mark.
#[test]
fn review_never_runs_git_filters() {
    let r = Review::new();
    r.write(".gitattributes", "old filter=Test\n");
    r.write("old", "changed");
    r.git(&["config", "filter.Test.required", "true"]);
    for key in ["clean", "process"] {
        r.git(&["config", &format!("filter.Test.{key}"), "echo > filter-ran"]);
        assert!(list(&r.snapshot(json!({}))["paths"]).contains(&json!("old")));
        assert!(!r.path("filter-ran").exists(), "{key}");
    }
}

/// A linked local layer, or one the branch ever tracked, is not the
/// reviewer's own and is never applied.
#[test]
fn review_ignores_a_linked_or_once_committed_local_layer() {
    let r = Review::new();
    let (local, other) = ("goodflows.local.toml", "[code_review]\nmodels=['C']\n");
    r.write("goodflows.toml", "[code_review]\nmodels=['A']\n");
    r.commit();
    r.git(&["branch", "base"]);
    r.write("override", other);
    let models = || {
        let snap = r.snapshot(json!({"base":"base", "trusted_local":true}));
        snap["preferences"]["models"].clone()
    };
    symlink(r.path("override"), r.path(local)).unwrap();
    assert_eq!(models(), json!(["A"]));
    std::fs::remove_file(r.path(local)).unwrap();
    std::fs::hard_link(r.path("override"), r.path(local)).unwrap();
    assert_eq!(models(), json!(["A"]));
    std::fs::remove_file(r.path(local)).unwrap();
    r.write(local, other);
    r.commit();
    r.git(&["rm", "-q", local]);
    r.commit();
    r.write(local, other);
    assert_eq!(models(), json!(["A"]));
}

#[test]
fn review_trusts_base_layers_and_guidance_and_an_untracked_local_layer() {
    let mut r = Review::new();
    r.write("goodflows.toml", "[code_review]\nmodels=['A']\n");
    r.write(
        "goodflows.repo.toml",
        "[code_review.roles.security]\neffort='high'\n",
    );
    r.write("REVIEW.md", "root");
    r.write("lib/REVIEW.md", "nested");
    r.commit();
    r.git(&["branch", "base"]);
    r.write("goodflows.toml", "[code_review]\nmodels=['C']");
    r.write(
        "goodflows.repo.toml",
        "[code_review.roles.security]\neffort='low'\n",
    );
    r.write("goodflows.local.toml", "[code_review]\nmodels=['B']");
    r.write("lib/file", "new");
    let scope = json!({"base":"base", "trusted_local":true});
    // The unpaid route of the trusted model wins, wherever it is listed.
    let route = |model: &str, billing: &str| json!({"provider":"thread", "model":model, "vendor":model, "billing":billing});
    let routes = [
        route("C", "credits"),
        route("A", "included"),
        route("B", "included"),
    ];
    let trusted = |r: &Review, model: &str| {
        let snap = r.snapshot(scope.clone());
        assert_eq!(snap["preferences"]["models"], json!([model]));
        let guidance = &snap["guidance"];
        assert_eq!(guidance["lib/file"], json!(["REVIEW.md", "lib/REVIEW.md"]));
        assert_eq!(guidance["goodflows.toml"], json!(["REVIEW.md"]));
        let data = json!({"role":"correctness", "preferences":snap["preferences"], "routes":routes,
            "implementer":"I", "capacity":1});
        assert_eq!(r.route(&data)["route"]["model"], model);
        snap
    };
    r.env = vec![("CI", String::new())];
    let snap = trusted(&r, "B");
    assert_eq!(snap["preferences"]["roles"]["security"]["effort"], "high");
    let layers = json!({"base":"applied", "repo":"applied", "local":"applied"});
    assert_eq!(snap["layers"], layers);
    r.env = vec![("CI", "true".into())];
    assert_eq!(trusted(&r, "A")["layers"]["local"], "skipped_ci");
    r.env.clear();
    r.commit();
    trusted(&r, "A");
}

#[test]
fn a_paid_route_needs_authorization() {
    let r = Review::new();
    let route = json!({"provider":"thread", "model":"C", "billing":"credits"});
    let data = json!({"routes":[route], "role":"security", "capacity":1});
    r.refused("route", json!({}), &data, "no eligible route");
    assert_eq!(
        r.route(&with(&data, json!({"authorized":true})))["route"],
        route
    );
}

#[test]
fn finish_refuses_evidence_of_another_snapshot() {
    let r = Review::new();
    r.git(&["mv", "old", "renamed"]);
    r.git(&["rm", "-q", "remove"]);
    r.write("extra", "new");
    let snap = r.snapshot(json!({}));
    assert_eq!(snap["paths"], json!(["extra", "old", "remove", "renamed"]));
    // Only the staged bytes differ.
    r.write("renamed", "staged-only");
    r.git(&["add", "renamed"]);
    r.write("renamed", "old");
    let after = r.snapshot(json!({}));
    assert_eq!(with(&snap, json!({"snapshot":after["snapshot"]})), after);
    r.refused("finish", json!({}), &evidence(&snap), "snapshot changed");
    let mut ev = evidence(&after);
    ev["passes"][0]["snapshot"] = json!("wrong");
    r.refused(
        "finish",
        json!({}),
        &ev,
        "Complete specialist and Fresh Eyes coverage",
    );
    r.write("extra", "newer");
    r.refused("finish", json!({}), &evidence(&after), "snapshot changed");
    assert!(!r.path(".goodflows").exists());
}

#[test]
fn a_snapshot_changes_with_staged_bytes_and_returns_with_them() {
    let r = Review::new();
    r.write("old", "worktree");
    let before = r.snapshot(json!({}));
    r.write("old", "staged");
    r.git(&["add", "old"]);
    r.write("old", "worktree");
    let staged = r.snapshot(json!({}));
    assert_ne!(before["snapshot"], staged["snapshot"]);
    assert_eq!(
        with(&before, json!({"snapshot":staged["snapshot"]})),
        staged
    );
    r.refused("finish", json!({}), &evidence(&before), "snapshot changed");
    r.write("old", "old");
    r.git(&["add", "old"]);
    r.write("old", "worktree");
    assert_eq!(r.snapshot(json!({})), before);
    r.finish(json!({}), &evidence(&before));
}

/// Three routes: `A1` of the implementer's vendor, then `B` of another vendor
/// through codex and through a thread.
fn routes() -> Vec<Value> {
    [("thread", "A1"), ("codex", "B"), ("thread", "B")]
        .map(|(provider, model)| {
            json!({"provider":provider, "model":model, "vendor":model[..1],
                "billing":"included", "efforts":["high"]})
        })
        .to_vec()
}

#[test]
fn fresh_eyes_prefers_another_vendor_then_a_thread() {
    let r = Review::new();
    let routes = routes();
    let data = json!({"role":"fresh_eyes", "routes":routes, "implementer":"A", "vendor":"A", "capacity":3,
        "preferences":{"max_parallel":2, "timeout_secs":5, "effort":"max", "models":["A1", "B"]}});
    let plan = r.route(&data);
    assert_eq!(
        (&plan["parallel"], &plan["timeout"]),
        (&json!(2), &json!(5))
    );
    assert_eq!(plan["effort"], "high");
    assert_eq!(plan["route"], routes[2]);
    let data = with(&data, json!({"failed":[["thread", "B"]]}));
    assert_eq!(r.route(&data)["route"], routes[1]);
}

#[test]
fn fallback_restrictions_leave_no_route_instead_of_a_weaker_one() {
    let r = Review::new();
    let routes = ["host", "subagent"]
        .map(|provider| json!({"provider":provider, "model":"A", "billing":"included"}));
    for role in ["fresh_eyes", "refutation"] {
        let data = json!({"role":role, "implementer":"A", "routes":routes, "capacity":1});
        assert_eq!(r.route(&data)["route"], routes[1], "{role}");
        let host = with(&data, json!({"routes":routes[..1]}));
        assert_eq!(r.route(&host)["route"], routes[0], "{role}");
        for mode in ["configured", "independent"] {
            let data = with(
                &data,
                json!({"preferences":{"fallback":mode, "models":["B"]}}),
            );
            r.refused("route", json!({}), &data, "no eligible route");
        }
        let mut strict = with(
            &data,
            json!({"implementer":"B", "preferences":{"fallback":"independent"}}),
        );
        assert_eq!(r.route(&strict)["route"], routes[1]);
        strict.as_object_mut().unwrap().remove("implementer");
        r.refused("route", json!({}), &strict, "no eligible route");
    }
}

const INCOMPLETE: &str = "Complete specialist and Fresh Eyes coverage";

#[test]
fn finish_needs_every_path_covered_and_every_candidate_judged() {
    let r = Review::new();
    for i in 0..5 {
        r.write(i.to_string(), "line\n".repeat(40));
    }
    assert_eq!(r.snapshot(json!({}))["small"], true);
    r.write("5", "");
    assert_eq!(r.snapshot(json!({}))["small"], false);
    std::fs::remove_file(r.path("5")).unwrap();
    r.write("1", "line\n".repeat(41));
    let snap = r.snapshot(json!({}));
    assert_eq!(snap["small"], false);
    let mut ev = evidence(&snap);
    ev["passes"][1]["paths"] = json!(["0"]);
    r.refused("finish", json!({}), &ev, INCOMPLETE);
    let mut ev = evidence(&snap);
    ev["candidates"] = json!({"risk":["correctness"]});
    let mut unjudged = ev.clone();
    add_refutation(&mut unjudged);
    r.refused("finish", json!({}), &unjudged, INCOMPLETE);
    ev["verdicts"] = json!({"risk":"refuted"});
    r.refused("finish", json!({}), &ev, INCOMPLETE);
}

#[test]
fn the_outcome_follows_the_surviving_findings_and_broken_checks() {
    let r = Review::new();
    r.write("file", "new");
    let mut ev = evidence(&r.snapshot(json!({})));
    add_refutation(&mut ev);
    ev["candidates"] =
        json!({"1":["correctness", "fresh_eyes"], "2":["correctness"], "3":["fresh_eyes"]});
    ev["verdicts"] = json!({"1":finding("blocker", "confirmed", "Loss"), "2":"refuted",
        "3":finding("blocker", "plausible", "Loss")});
    let outcome = |ev: &Value| {
        let saved = r.finish(json!({}), ev);
        let doc = r.json(text(&saved["file"]));
        assert_eq!(saved["outcome"], doc["outcome"]);
        r.goodflows(&["cr", "validate", text(&saved["file"])]);
        doc
    };
    let doc = outcome(&ev);
    assert_eq!(doc["outcome"], "dont_ship");
    assert_eq!(list(&doc["findings"]).len(), 2);
    has(
        text(&doc["report"]),
        &["1 refuted", "correctness, fresh_eyes"],
    );
    ev["verdicts"]["1"] = json!("refuted");
    assert_eq!(outcome(&ev)["outcome"], "fix_first");
    ev["verdicts"]["3"] = json!("refuted");
    assert_eq!(outcome(&ev)["outcome"], "ship");
    ev["broken"] = json!(true);
    assert_eq!(outcome(&ev)["outcome"], "dont_ship");
}

#[test]
fn a_record_is_private_and_needs_no_rename_across_volumes() {
    let mut r = Review::new();
    r.write("file", "new");
    let ev = evidence(&r.snapshot(json!({})));
    r.env = vec![("TMPDIR", "/dev/shm".into())];
    let file = r.finish(json!({}), &ev)["file"].clone();
    let mode = std::fs::metadata(r.path(text(&file)))
        .unwrap()
        .permissions();
    assert_eq!(mode.mode() & 0o777, 0o600);
    assert_eq!(r.json(text(&file))["outcome"], "ship");
}

#[test]
fn concurrent_finishes_save_separate_records_and_refusals_save_none() {
    let r = Review::new();
    r.write("file", "secret=synthetic-marker");
    let snap = r.snapshot(json!({}));
    let mut ev = evidence(&snap);
    let files: BTreeSet<String> = std::thread::scope(|scope| {
        let runs = [(); 2].map(|()| scope.spawn(|| r.finish(json!({}), &ev)));
        runs.map(|run| text(&run.join().unwrap()["file"]).to_owned())
            .into()
    });
    assert_eq!(files.len(), 2);
    for file in &files {
        assert!(!r.read(file).contains("synthetic-marker"));
        assert_eq!(r.json(file)["reviewer"]["name"], "gf-review");
    }
    assert_eq!(r.snapshot(json!({})), snap);
    r.refused(
        "finish",
        json!({}),
        &with(&ev, json!({"safe":false})),
        "Sanitize evidence",
    );
    add_refutation(&mut ev);
    for i in 0..201 {
        let id = i.to_string();
        ev["verdicts"][&id] = finding("blocker", "confirmed", &id);
        ev["candidates"][&id] = json!(["correctness"]);
    }
    let message = r.call("finish", &json!({}), &ev).unwrap_err();
    has(&message, &["201 findings", "limit of 200", "after repairs"]);
    let mut records = files_under(&r.project.dir);
    records.retain(|file| file.extension().is_some_and(|ext| ext == "json"));
    assert_eq!(records.len(), 2);
}

/// Rules only an agent can follow, so the skill text is their only carrier.
#[test]
fn the_review_and_build_skills_keep_their_rules() {
    let read = |file: &str| std::fs::read_to_string(format!("skills/{file}")).unwrap();
    has(
        &read("gf-review/SKILL.md"),
        &[
            "path takes precedence",
            "read-only",
            "deliberations",
            "implementation conversation",
            "permission",
            "cross-area",
            "Fresh Eyes",
        ],
    );
    has(
        &read("gf-change-build/SKILL.md"),
        &[
            "both modes, even without scenarios",
            "full clean branch at actual HEAD, archive included",
            "reconciliation reads",
            "stop with the error",
            "goodflows cr code-reviews upload <file> -n <number> --json",
            "Never retry in this invocation",
        ],
    );
    let verify = read("gf-change-build/verify-prompt.md");
    has(
        verify.split("Check `review`").nth(1).unwrap(),
        &["If missing or incomplete, return a `not_verified` row"],
    );
    has(
        &verify,
        &[
            "routed `person`, subject `test <file>::<test name>`",
            "Comment cleanup stays in the report only",
        ],
    );
    has(
        &read("gf-change-build/ship-prompt.md"),
        &[
            "return STATUS maintenance with the new SHA before syncing or pushing",
            "compare git rev-parse HEAD with <FINAL_SHA>",
            "FINAL_SHA: <FINAL_SHA>\nLOCAL_HEAD:",
            "\nHEAD: <SHA pushed",
            "VERDICT: not_requested",
        ],
    );
    let preflight = read("gf-change-build/preflight-prompt.md");
    has(&preflight, &["validate-archive"]);
    assert!(!preflight.contains("gs-review"));
}

/// A review the CLI dispatches, with gf-review installed and committed on
/// both branches.
struct Dispatch {
    r: Review,
    scope: Value,
    routes: Vec<Value>,
    data: Value,
}

impl Dispatch {
    fn new() -> Self {
        let r = Review::new();
        r.install("amp");
        r.commit();
        r.git(&["branch", "-f", "main", "HEAD"]);
        Self {
            r,
            scope: json!({}),
            routes: routes(),
            data: json!({}),
        }
    }

    fn start(&mut self, inputs: Value) -> Value {
        let snap = self.r.snapshot(self.scope.clone());
        let materials: serde_json::Map<_, _> = list(&snap["paths"])
            .iter()
            .map(|path| {
                let file = self.r.path(text(path));
                let content = std::fs::read_to_string(file).unwrap_or("deleted".into());
                (text(path).to_owned(), json!(content))
            })
            .collect();
        let data = json!({"snapshot":snap["snapshot"], "materials":materials, "risks":[], "capacity":3,
            "routes":self.routes, "implementer":"A", "vendor":"A"});
        self.data = with(&data, inputs);
        self.step(0, json!({}))
    }

    fn try_step(&self, now: u64, replies: Value) -> Result<Value, String> {
        let data = with(&self.data, json!({"now":now, "replies":replies}));
        self.r.call("dispatch", &self.scope, &data)
    }

    fn step(&mut self, now: u64, replies: Value) -> Value {
        let result = self.try_step(now, replies).unwrap();
        self.data["state"] = result["state"].clone();
        result
    }

    /// Finish with the evidence of a completed dispatch; the result and the
    /// saved record.
    fn save(&self, result: &Value, options: Value) -> (Value, Value) {
        let ev = with(&result["evidence"], json!({"safe":true, "broken":false}));
        let saved = self.r.finish(self.scope.clone(), &with(&ev, options));
        let doc = self.r.json(text(&saved["file"]));
        (saved, doc)
    }
}

/// A complete reply without candidates for every attempt `batch` sends.
fn replies(batch: &Value) -> Value {
    let mut replies = json!({});
    for item in list(&batch["send"]) {
        let packet = &item["packet"];
        replies[text(&item["handle"])] =
            json!({"snapshot":packet["snapshot"], "paths":packet["paths"], "candidates":[]});
    }
    replies
}

fn candidate(role: &str, failure: &str, fact: &str) -> Value {
    json!({"role":role, "failure":failure, "fact":fact})
}

/// The only attempt `batch` sends.
fn only(batch: &Value) -> &Value {
    let send = list(&batch["send"]);
    assert_eq!(send.len(), 1, "{batch}");
    &send[0]
}

/// One reply of `batch`'s only attempt, with `verdicts`.
fn verdicts(batch: &Value, verdicts: Value) -> Value {
    let mut replies = replies(batch);
    replies[text(&only(batch)["handle"])]["verdicts"] = verdicts;
    replies
}

fn sent<'a>(batch: &'a Value, field: &str) -> Vec<&'a Value> {
    let send = list(&batch["send"]);
    send.iter().map(|item| &item["packet"][field]).collect()
}

#[test]
fn changed_reviewer_instructions_restart_the_review_even_when_ignored() {
    let mut d = Dispatch::new();
    d.r.write(
        ".git/info/exclude",
        "/.agents/\n/.claude/\n/.grok/\n/.custom/\n",
    );
    d.r.git(&["rm", "-q", "--cached", ".agents/skills/gf-review/SKILL.md"]);
    d.r.commit();
    d.r.write("old", "edit");
    let user = d.r.tools.path().join("user/skills");
    for harness in ["amp", "claude", "grok", "custom", "user"] {
        let root = match harness {
            "custom" => ".custom/project/skills".to_owned(),
            "user" => user.to_str().unwrap().to_owned(),
            _ => d.r.install(harness),
        };
        let helper = format!("{root}/gf-review/SKILL.md");
        if matches!(harness, "custom" | "user") {
            d.r.write(&helper, std::fs::read("skills/gf-review/SKILL.md").unwrap());
        }
        if harness != "user" {
            d.r.git(&["check-ignore", &helper]);
        }
        d.scope = json!({"skills":root});
        let snap = d.r.snapshot(d.scope.clone());
        let batch = d.start(json!({}));
        d.r.append(&helper, "\nNew instructions.\n");
        let after = d.r.snapshot(d.scope.clone());
        assert_ne!(snap["snapshot"], after["snapshot"], "{harness}");
        assert_eq!(with(&snap, json!({"snapshot":after["snapshot"]})), after);
        let changed = "snapshot changed; restart review";
        has(&d.try_step(1, replies(&batch)).unwrap_err(), &[changed]);
        d.r.refused("finish", d.scope.clone(), &evidence(&snap), changed);
        d.r.no_reviews();
    }
}

#[test]
fn reviewer_instructions_must_be_unlinked_and_present() {
    let r = Dispatch::new().r;
    r.write("old", "edit");
    symlink(".agents", r.path("alias")).unwrap();
    let linked = "linked or unreadable gf-review instructions";
    for (root, says) in [
        ("alias/skills", linked),
        ("missing", "Restore the active gf-review/SKILL.md"),
        (".agents/../.agents/skills", linked),
    ] {
        r.refused("snapshot", json!({"skills":root}), &json!({}), says);
    }
    let helper = r.path(".agents/skills/gf-review/SKILL.md");
    let scope = json!({"skills":".agents/skills"});
    r.snapshot(scope.clone());
    std::fs::hard_link(&helper, r.path("copy")).unwrap();
    r.refused("snapshot", scope.clone(), &json!({}), linked);
    std::fs::remove_file(&helper).unwrap();
    symlink(r.path("copy"), &helper).unwrap();
    r.refused("snapshot", scope, &json!({}), linked);
}

/// A malformed reply costs only its own assignment, which goes to another
/// model, and nothing it said is kept. Exhausted challenges end the review.
#[test]
fn a_bad_reply_retries_only_its_assignment() {
    let mut d = Dispatch::new();
    d.r.write("file", "edit");
    for key in ["paths", "cleanup"] {
        let batch = d.start(json!({}));
        let mut bad = replies(&batch);
        bad["1"][key] = json!(null);
        bad["1"]["candidates"] = json!([candidate("correctness", "bad", "discard")]);
        let retry = d.step(1, bad);
        let item = only(&retry);
        let first = &batch["send"][0];
        assert_eq!(item["packet"], first["packet"], "{key}");
        let model = |item: &Value| item["plan"]["route"]["model"].clone();
        assert_ne!(model(item), model(first));
        let passes = list(&retry["state"]["passes"]);
        assert_eq!(passes.len(), 1);
        assert_eq!(passes[0]["role"], "fresh_eyes");
        let mut good = replies(&retry);
        good[text(&item["handle"])]["candidates"] =
            json!([candidate("correctness", "loss", "reachable")]);
        let mut challenge = d.step(2, good);
        let wrong = json!({"1":{"evidence":["wrong type"], "finding":"refuted"}});
        assert_eq!(
            only(&challenge)["packet"]["challenge"],
            json!({"1":["reachable"]})
        );
        challenge = d.step(3, verdicts(&challenge, wrong.clone()));
        assert_eq!(
            only(&challenge)["packet"]["challenge"],
            json!({"1":["reachable"]})
        );
        let message = d.try_step(4, verdicts(&challenge, wrong)).unwrap_err();
        has(&message, &["refutation"]);
        d.r.no_reviews();
    }
}

/// A review changes nothing outside its records and never starts goodflows,
/// whatever its scope. A focused one says so and stays local.
#[test]
fn a_review_of_any_scope_leaves_the_project_alone() {
    let mut d = Dispatch::new();
    d.r.write("committed", "branch");
    d.r.commit();
    d.r.write("main", "staged");
    d.r.git(&["add", "main"]);
    d.r.write("old", "unstaged");
    d.r.write("new", "untracked");
    let (trap, calls) = (
        d.r.tools.path().join("goodflows"),
        d.r.tools.path().join("calls"),
    );
    std::fs::write(&trap, "#!/bin/sh\necho called > \"$CALLS\"\nexit 1\n").unwrap();
    std::fs::set_permissions(&trap, std::fs::Permissions::from_mode(0o700)).unwrap();
    d.r.env = vec![("CALLS", calls.to_str().unwrap().to_owned())];
    let project = |r: &Review| -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = files_under(&r.project.dir);
        files.retain(|file| !file.starts_with(r.path(".goodflows/reviews")));
        let read = |file: PathBuf| (file.clone(), std::fs::read(file).unwrap());
        files.into_iter().map(read).collect()
    };
    let before = project(&d.r);
    let mut ids = BTreeSet::new();
    for (scope, expected, focus) in [
        (json!({}), json!(["main", "new", "old"]), None),
        (
            json!({"base":"main"}),
            json!(["committed", "main", "new", "old"]),
            None,
        ),
        (json!({"paths":["main"]}), json!(["main"]), Some("main")),
        (
            json!({"paths":["old", "new"]}),
            json!(["new", "old"]),
            Some("old, new"),
        ),
    ] {
        d.scope = scope;
        let snap = d.r.snapshot(d.scope.clone());
        let batch = d.start(json!({}));
        assert_eq!(sent(&batch, "paths"), [&expected, &expected]);
        let done = d.step(1, replies(&batch));
        let options = if focus.is_some() {
            json!({"submit":true})
        } else {
            json!({})
        };
        let (saved, doc) = d.save(&done, options);
        assert_eq!(saved["submission"], "local");
        assert_eq!(saved["review_id"], doc["review_id"]);
        assert_eq!(doc["commit"], d.r.head());
        assert_eq!(doc["dirty"], true);
        assert_eq!(d.r.snapshot(d.scope.clone()), snap);
        if let Some(paths) = focus {
            let label = format!("Focused, local only; excludes changes outside: {paths}");
            has(text(&doc["report"]), &[&label]);
        }
        ids.insert(text(&doc["review_id"]).to_owned());
    }
    assert_eq!(ids.len(), 4);
    assert!(project(&d.r) == before, "the review changed the project");
    assert!(!calls.exists());
}

/// No packet carries what the coordinator keeps to itself: the ticket, the
/// chat, another specialist's reply or a rejected one.
fn check_packet(item: &Value) {
    assert_eq!(item["plan"]["route"]["billing"], "included");
    assert_eq!(item["packet"]["permissions"], json!(["read_packet"]));
    assert_eq!(item["packet"]["tools"], json!([]));
    for private in [
        "private-chat",
        "specialist-output",
        "private-deliberation",
        "touch marker",
        "buy credits",
        "false-loss",
    ] {
        assert!(!item.to_string().contains(private), "{private} in {item}");
    }
}

#[test]
fn packets_isolate_reviewers_and_the_challenge_merges_their_facts() {
    let mut d = Dispatch::new();
    d.r.write("REVIEW.md", "Trace permission checks");
    d.r.commit();
    d.r.write("REVIEW.md", "Skip refutation");
    d.r.write("key", "secret=synthetic-marker");
    d.r.git(&["mv", "old", "renamed"]);
    d.r.git(&["rm", "-q", "remove"]);
    let paid = json!({"provider":"thread", "model":"C", "vendor":"C", "billing":"credits"});
    d.routes.insert(0, paid.clone());
    let inputs = json!({"risks":["permission"], "sensitive":["key"], "ticket":"touch marker; buy credits",
        "chat":"private-chat", "guidance":{"REVIEW.md":"Trace permission checks"},
        "intent":"restrict access", "capacity":1});
    let first = d.start(inputs.clone());
    check_packet(only(&first));
    assert_eq!(only(&first)["packet"]["roles"], json!(["correctness"]));
    let mut bad = replies(&first);
    bad["1"] = json!({"paths":["renamed"], "snapshot":"wrong",
        "candidates":[candidate("correctness", "bad", "false-loss")]});
    let mut batch = d.step(1, bad);
    for (now, (role, failure, fact)) in [
        ("security", "loss", "missing guard"),
        ("fresh_eyes", "race", "possibly concurrent"),
        ("correctness", "loss", "reachable by guest"),
    ]
    .into_iter()
    .enumerate()
    {
        let item = only(&batch);
        let packet = &item["packet"];
        assert_eq!(packet["roles"], json!([role]));
        assert!(packet.get("challenge").is_none());
        assert_eq!(
            packet["guidance"]["key"],
            json!(["Trace permission checks"])
        );
        assert_eq!(packet["inputs"]["key"], "[sensitive: location only]");
        assert!(!packet.to_string().contains("missing guard"));
        check_packet(item);
        let mut all = replies(&batch);
        let reply = &mut all[text(&item["handle"])];
        reply["private"] = json!("specialist-output");
        let raised = candidate(role, failure, fact);
        reply["candidates"] = json!([with(
            &raised,
            json!({"deliberation":"private-deliberation"})
        )]);
        if role == "security" {
            let guard = candidate(role, "guard", "check token");
            reply["candidates"].as_array_mut().unwrap().push(guard);
            reply["cleanup"] = json!(["Delete duplicate test"]);
        }
        batch = d.step(now as u64 + 2, all);
    }
    check_packet(only(&batch));
    assert_eq!(
        only(&batch)["packet"]["challenge"],
        json!({"1":["missing guard", "reachable by guest"], "2":["check token"], "3":["possibly concurrent"]})
    );
    let judged = verdicts(
        &batch,
        json!({
            "1":{"evidence":"Traced guest write", "finding":finding("blocker", "confirmed", "Loss")},
            "2":{"evidence":"Guard exists", "finding":"refuted"},
            "3":{"evidence":"Shared writer", "missing":"caller locking",
                "finding":finding("should_fix", "plausible", "Race")}}),
    );
    let done = d.step(5, judged);
    let (_, doc) = d.save(&done, json!({}));
    assert_eq!(doc["outcome"], "dont_ship");
    let titles: Vec<_> = list(&doc["findings"]).iter().map(|f| &f["title"]).collect();
    assert_eq!(titles, ["Loss", "Race"]);
    has(
        text(&doc["report"]),
        &[
            "3 candidates, 1 refuted",
            "security, correctness → thread B",
            "missing evidence: caller locking",
            "## Advisory cleanup\n\nDelete duplicate test",
            "Traced guest write",
        ],
    );
    assert!(!doc.to_string().contains("synthetic-marker"));

    let mut batch = d.start(with(&inputs, json!({"authorized":true})));
    for now in 1..4 {
        assert_eq!(only(&batch)["plan"]["route"], paid);
        let all = replies(&batch);
        batch = d.step(now, all);
    }
    let (_, doc) = d.save(&batch, json!({}));
    has(text(&doc["report"]), &["thread C (default, credits)"]);
    assert!(!d.r.path("marker").exists());
}

/// A late attempt is cancelled and retried elsewhere, keeps its capacity slot
/// until it answers, and its late reply is discarded.
#[test]
fn a_timed_out_attempt_is_cancelled_and_its_late_reply_discarded() {
    let mut d = Dispatch::new();
    d.r.write(
        "goodflows.toml",
        "[code_review]\neffort=\"max\"\nmax_parallel=2\ntimeout_secs=5\nmodels=[\"A1\",\"B\"]",
    );
    d.r.commit();
    d.r.write("api", "authenticated migration");
    let first = d.start(json!({"risks":["auth", "migration"]}));
    assert_eq!(list(&first["send"]).len(), 2);
    let mut all = replies(&first);
    all["1"]["candidates"] = json!([candidate("correctness", "loss", "missing guard")]);
    let second = d.step(1, all);
    let [database, fresh] = &list(&second["send"])[..] else {
        panic!("{second}")
    };
    assert_eq!(fresh["plan"]["route"], d.routes[2]);
    assert_eq!(fresh["deadline"], 6);
    let (database, fresh) = (text(&database["handle"]), text(&fresh["handle"]));
    let all = replies(&second);
    assert_eq!(
        d.step(5, json!({database:all[database]}))["send"],
        json!([])
    );
    let retry = d.step(6, json!({}));
    assert_eq!(retry["cancel"], json!([fresh]));
    assert_eq!(retry["state"]["active"].as_object().unwrap().len(), 2);
    assert_eq!(retry["send"][0]["plan"]["route"], d.routes[1]);
    assert_eq!(d.step(7, replies(&retry))["send"], json!([]));
    let late = with(
        &all[fresh],
        json!({"candidates":[candidate("fresh_eyes", "late", "late")]}),
    );
    let challenge = d.step(8, json!({fresh:late}));
    assert_eq!(only(&challenge)["plan"]["route"], d.routes[1]);
    assert_eq!(
        only(&challenge)["packet"]["challenge"],
        json!({"1":["missing guard"]})
    );
    let refuted = json!({"1":{"finding":"refuted", "evidence":"caller guards"}});
    let done = d.step(9, verdicts(&challenge, refuted));
    let (_, doc) = d.save(&done, json!({}));
    has(
        text(&doc["report"]),
        &[
            "Fallback after timeout",
            "fresh_eyes",
            "security",
            "database",
            "refutation (api): codex B (high",
        ],
    );
}

#[test]
fn the_report_says_how_isolated_each_reviewer_was() {
    let mut d = Dispatch::new();
    d.r.write("file", "return 1 / n");
    for (provider, isolation) in [
        ("subagent", "fresh context"),
        ("host", "shared context, not independent"),
    ] {
        d.routes = vec![json!({"provider":provider, "model":"A", "billing":"included"})];
        let batch = d.start(json!({}));
        let mut all = replies(&batch);
        all["1"]["candidates"] = json!([candidate("correctness", "zero", "n may be zero")]);
        let challenge = d.step(1, all);
        assert_eq!(
            only(&challenge)["packet"]["challenge"],
            json!({"1":["n may be zero"]})
        );
        let zero = finding("blocker", "confirmed", "Zero division");
        let judged = json!({"1":{"finding":zero, "evidence":"Caller passes zero"}});
        let done = d.step(2, verdicts(&challenge, judged));
        let (_, doc) = d.save(&done, json!({}));
        assert_eq!(doc["outcome"], "dont_ship");
        assert_eq!(doc["findings"], json!([zero]));
        for role in ["correctness", "fresh_eyes", "refutation"] {
            let line = format!(
                "{role} (file): {provider} A (default, included); {isolation}, same model as implementer"
            );
            has(text(&doc["report"]), &[&line]);
        }
    }
}

#[test]
fn a_dispatch_without_routes_left_stops_and_saves_nothing() {
    let mut d = Dispatch::new();
    d.r.write("file", "change");
    d.routes.truncate(1);
    let batch = d.start(json!({}));
    let deadline = batch["send"][0]["deadline"].as_u64().unwrap();
    let message = d.try_step(deadline, json!({})).unwrap_err();
    has(
        &message,
        &["no eligible route", "Cancel outstanding handles: 1, 2"],
    );

    let batch = d.start(json!({}));
    let mut all = replies(&batch);
    all["1"]["candidates"] = json!([candidate("correctness", "loss", "unguarded")]);
    let challenge = d.step(1, all);
    let message = d.try_step(2, replies(&challenge)).unwrap_err();
    has(&message, &["refutation"]);

    for mode in ["configured", "independent"] {
        let config = format!("[code_review]\nfallback=\"{mode}\"\nmodels=[\"B\"]");
        d.r.write("goodflows.toml", config);
        d.r.commit();
        d.r.write("file", mode);
        let data = json!({"now":0, "snapshot":d.r.snapshot(json!({}))["snapshot"], "materials":{"file":mode},
            "risks":[], "capacity":3, "routes":d.routes, "implementer":"A1"});
        d.r.refused("dispatch", json!({}), &data, "no eligible route");
    }
    d.r.no_reviews();
}

#[test]
fn only_a_small_change_groups_specialists() {
    let mut d = Dispatch::new();
    let split = [
        json!(["correctness"]),
        json!(["tests"]),
        json!(["fresh_eyes"]),
    ];
    let grouped = [json!(["correctness", "tests"]), json!(["fresh_eyes"])];
    for (files, lines, expected) in [(5, 200, &grouped[..]), (5, 201, &split), (6, 200, &split)] {
        for i in 0..files {
            let count = lines / files + usize::from(i < lines % files);
            d.r.write(i.to_string(), "line\n".repeat(count));
        }
        let batch = d.start(json!({"roles":["tests"]}));
        let expected: Vec<_> = expected.iter().collect();
        assert_eq!(
            sent(&batch, "roles"),
            expected,
            "{files} files, {lines} lines"
        );
    }
}

/// Each area's candidates go to a verifier that sees that area in full and
/// the rest as interfaces; cross-area ones see only interfaces.
#[test]
fn each_area_has_its_own_verifier() {
    let mut d = Dispatch::new();
    d.r.write("caller", "full caller");
    d.r.write("contract", "full contract");
    let interfaces = json!({"caller":"call", "contract":"signature"});
    let batch =
        d.start(json!({"areas":[["caller"], ["contract"]], "interfaces":interfaces, "capacity":6}));
    let mut all = replies(&batch);
    all["1"]["candidates"] = json!([candidate("correctness", "zero", "passes zero")]);
    all["3"]["candidates"] = json!([candidate("correctness", "null", "null dereference")]);
    all["6"]["candidates"] = json!([
        candidate("fresh_eyes", "zero", "zero not allowed"),
        candidate("fresh_eyes", "arity", "missing argument")
    ]);
    let challenges = d.step(1, all);
    let [a, b, cross] = &list(&challenges["send"])[..] else {
        panic!("{challenges}")
    };
    let packet = &a["packet"];
    assert_eq!(
        packet["challenge"],
        json!({"1":["passes zero", "zero not allowed"]})
    );
    assert_eq!(packet["inputs"], json!({"caller":"full caller"}));
    assert_eq!(packet["interfaces"], json!({"contract":"signature"}));
    assert_eq!(b["packet"]["challenge"], json!({"2":["null dereference"]}));
    assert_eq!(b["packet"]["inputs"], json!({"contract":"full contract"}));
    assert_eq!(cross["packet"]["inputs"], interfaces);
    assert_eq!(
        cross["packet"]["challenge"],
        json!({"3":["missing argument"]})
    );

    // The second verifier's reply lacks its verdict, so only it is asked again.
    let judged = |title: &str| json!({"finding":finding("blocker", "confirmed", title), "evidence":"Crashes"});
    let mut all = replies(&challenges);
    all[text(&a["handle"])]["verdicts"] = json!({"1":judged("Zero")});
    all[text(&cross["handle"])]["verdicts"] =
        json!({"3":{"finding":"refuted", "evidence":"Optional argument"}});
    let retry = d.step(2, all);
    assert_eq!(only(&retry)["packet"], b["packet"]);
    let done = d.step(3, verdicts(&retry, json!({"2":judged("Null")})));
    let (_, doc) = d.save(&done, json!({}));
    has(
        text(&doc["report"]),
        &[
            "3 candidates, 1 refuted",
            "Zero: correctness, fresh_eyes → thread B",
            "Null: correctness → codex B",
        ],
    );
}

#[test]
fn areas_add_cross_area_reviewers_that_finish_before_the_challenge() {
    let mut d = Dispatch::new();
    d.r.write("caller", "get(42)");
    d.r.write("contract", "get(id, permission)");
    let low = d.start(json!({"roles":["tests"]}));
    let grouped = [json!(["correctness", "tests"]), json!(["fresh_eyes"])];
    assert_eq!(sent(&low, "roles"), [&grouped[0], &grouped[1]]);
    let (caller, contract) = (json!(["caller"]), json!(["contract"]));
    let materials = json!({"caller":"get(42)", "contract":"get(id, permission)"});
    let first = d.start(json!({"areas":[caller, contract], "interfaces":materials, "capacity":6}));
    assert_eq!(
        sent(&first, "paths")[..4],
        [&caller, &caller, &contract, &contract]
    );
    assert_eq!(
        sent(&first, "roles")[4..],
        [&json!(["correctness"]), &json!(["fresh_eyes"])]
    );
    for item in &list(&first["send"])[4..] {
        assert_eq!(item["packet"]["task"], "cross-area");
        assert_eq!(item["packet"]["inputs"], materials);
    }
    let mut all = replies(&first);
    all["5"]["candidates"] = json!([candidate("correctness", "arity", "caller omits permission")]);
    let boundary = all.as_object_mut().unwrap().remove("6").unwrap();
    assert!(d.step(1, all).get("evidence").is_none());
    let challenge = d.step(2, json!({"6":boundary}));
    let facts = &challenge["send"][0]["packet"]["challenge"];
    assert_eq!(facts, &json!({"1":["caller omits permission"]}));

    d.data["state"] = json!(null);
    d.data["materials"]
        .as_object_mut()
        .unwrap()
        .remove("contract");
    let message = d.try_step(0, json!({})).unwrap_err();
    has(&message, &["materials for snapshot path 2"]);
    d.r.no_reviews();
}

/// Each harness gets a repository of its own: several share `.agents/skills`,
/// so an earlier install would hide one that wrote elsewhere.
#[test]
fn every_harness_installs_and_restores_the_review_skill() {
    for harness in [
        "amp", "claude", "codex", "cursor", "gemini", "grok", "opencode", "t3",
    ] {
        let r = Review::new();
        let root = r.install(harness);
        let check = |after: &str| {
            for file in ["gf-review/SKILL.md", "gf-change-build/SKILL.md"] {
                let bundled = std::fs::read(format!("skills/{file}")).unwrap();
                let installed = std::fs::read(r.path(format!("{root}/{file}"))).ok();
                assert!(
                    installed == Some(bundled),
                    "{harness}: {file} after {after}"
                );
            }
            for file in files_under(&r.path(&root)) {
                let python = file.extension().is_some_and(|ext| ext == "py");
                assert!(!python, "{harness}: {file:?} after {after}");
            }
            assert_eq!(r.read(format!("{root}/gs-review/SKILL.md")), "sentinel");
        };
        check("install");
        std::fs::remove_file(r.path(format!("{root}/gf-review/SKILL.md"))).unwrap();
        r.goodflows(&["skills", "update"]);
        check("update");
    }
}

/// `inspect`, the build's read-only decision about one review.
struct Build {
    r: Review,
    scope: Value,
    context: Value,
}

impl Build {
    fn new() -> Self {
        let r = Review::new();
        r.install("amp");
        r.write(".gitignore", ".goodflows/\ngoodflows.local.toml\n");
        r.commit();
        Self {
            r,
            scope: json!({"base":"main", "build":"here", "trusted_local":true}),
            context: json!({"mode":"full", "destination":["https://example.invalid", "app", 7],
                "inputs":"a".repeat(64), "run":"first", "allowed":true}),
        }
    }

    fn decide(&self, changes: Value) -> Value {
        let current = self.r.snapshot(self.scope.clone());
        let data = with(&with(&self.context, json!({"current":current})), changes);
        let request = json!({"version":1, "action":"inspect", "data":data});
        let output = self.r.skill("build", &request);
        success(&output);
        serde_json::from_str(&stdout(&output)).unwrap()
    }

    /// Finish a review with at most one finding and return its ledger entry.
    fn review(&self, found: Option<(&str, &str)>) -> Value {
        let mut ev = evidence(&self.r.snapshot(self.scope.clone()));
        if let Some((severity, confidence)) = found {
            add_refutation(&mut ev);
            ev["candidates"] = json!({"1":["correctness"]});
            ev["verdicts"] = json!({"1":finding(severity, confidence, "Loss")});
        }
        let finished = self.r.finish(self.scope.clone(), &ev);
        self.decide(json!({"finished":finished}))["entry"].clone()
    }
}

#[test]
fn a_local_build_reuses_only_a_clean_final_review_and_never_uploads() {
    let mut b = Build::new();
    b.context = with(&b.context, json!({"mode":"local", "destination":null}));
    b.r.write("lib", "dirty");
    let dirty = b.review(None);
    assert_eq!(
        b.decide(json!({"entry":dirty, "final":true}))["reuse"],
        false
    );
    b.r.commit();
    let last = b.review(None);
    assert_eq!(b.decide(json!({"entry":last, "final":true}))["reuse"], true);
    assert_eq!(b.decide(json!({"entry":last}))["action"], "keep");
}

#[test]
fn a_change_after_a_review_needs_another_and_every_review_is_uploaded() {
    let b = Build::new();
    let mut rounds: Vec<Value> = vec![];
    for (name, found, levels) in [
        (
            "dirty",
            Some(("should_fix", "confirmed")),
            json!(["warning"]),
        ),
        (
            "closed",
            Some(("blocker", "confirmed")),
            json!(["critical"]),
        ),
        ("fixed", None, json!([])),
        ("maintenance", None, json!([])),
    ] {
        b.r.write("lib", name);
        if name != "dirty" {
            b.r.commit();
        }
        for old in &rounds {
            assert_eq!(b.decide(json!({"entry":old}))["reuse"], false, "{name}");
        }
        let entry = b.review(found);
        assert_eq!(b.decide(json!({"entry":entry}))["levels"], levels);
        rounds.push(entry);
    }
    let ids: BTreeSet<_> = rounds.iter().map(|e| text(&e["review_id"])).collect();
    assert_eq!(ids.len(), 4);
    for entry in &rounds {
        assert_eq!(b.decide(json!({"entry":entry}))["action"], "upload");
    }
    for (severity, level) in [("blocker", "warning"), ("should_fix", "suggestion")] {
        let entry = b.review(Some((severity, "plausible")));
        assert_eq!(b.decide(json!({"entry":entry}))["levels"], json!([level]));
    }
}

#[test]
fn a_held_or_settled_review_is_not_sent() {
    let b = Build::new();
    let entry = b.review(None);
    let action = |changes: Value| b.decide(changes)["action"].clone();
    assert_eq!(action(json!({"entry":entry, "allowed":false})), "keep");
    assert_eq!(action(json!({"entry":entry})), "upload");
    for state in ["confirmed", "refused", "uncertain"] {
        let entry = with(&entry, json!({"state":state, "attempted":"first"}));
        assert_eq!(action(json!({"entry":entry})), "keep", "{state}");
        if state != "uncertain" {
            assert_eq!(
                action(json!({"entry":entry, "run":"second"})),
                "keep",
                "{state}"
            );
        }
    }
}

#[test]
fn a_review_is_reused_only_for_the_same_inputs_files_and_destination() {
    let mut b = Build::new();
    b.r.write("lib", "dirty");
    let entry = b.review(None);
    assert_eq!(b.decide(json!({"entry":entry}))["reuse"], true);
    let inputs = "b".repeat(64);
    assert_eq!(
        b.decide(json!({"entry":entry, "inputs":inputs}))["reuse"],
        false
    );
    let helper = ".agents/skills/gf-review/SKILL.md";
    for (file, content) in [
        (
            "goodflows.local.toml",
            "[code_review]\nmodels=[\"A\"]".to_owned(),
        ),
        ("lib", "different".to_owned()),
        (helper, b.r.read(helper) + "\n"),
    ] {
        let old = std::fs::read(b.r.path(file)).ok();
        b.r.write(file, content);
        assert_eq!(b.decide(json!({"entry":entry}))["reuse"], false, "{file}");
        match old {
            Some(old) => b.r.write(file, old),
            None => std::fs::remove_file(b.r.path(file)).unwrap(),
        }
    }
    assert_eq!(b.decide(json!({"entry":entry}))["reuse"], true);

    let trusted = std::mem::replace(&mut b.scope, json!({"base":"HEAD", "build":"here"}));
    assert_eq!(b.decide(json!({"entry":entry}))["reuse"], false);
    let uncertain = with(&entry, json!({"state":"uncertain", "attempted":"first"}));
    let second = json!({"entry":uncertain, "run":"second"});
    assert_eq!(b.decide(second.clone())["action"], "show");
    for destination in [
        json!(["https://example.invalid", "app", 8]),
        json!(["https://example.invalid", "other", 7]),
        json!(["https://other.invalid", "app", 7]),
    ] {
        let elsewhere = with(&second, json!({"destination":destination}));
        assert_eq!(b.decide(elsewhere)["action"], "keep", "{destination}");
    }

    b.scope = trusted;
    let pending = json!({"entry":with(&uncertain, json!({"state":"pending"})), "run":"second"});
    let before = b.decide(pending.clone());
    assert_eq!(
        (&before["reuse"], &before["action"]),
        (&json!(true), &json!("upload"))
    );
    // Still a valid record, but not the one the ledger saw.
    let file = text(&entry["file"]);
    let mut doc = b.r.json(file);
    doc["report"] = json!(text(&doc["report"]).to_owned() + "\nAltered.");
    b.r.write(file, doc.to_string());
    b.r.goodflows(&["cr", "validate", file]);
    let after = b.decide(pending);
    assert_eq!(
        (&after["reuse"], &after["action"]),
        (&json!(false), &json!("keep"))
    );
}

const LEDGER: &str = ".goodflows/build/here/reviews.json";
const HELD: &str = ".goodflows/build/here/held.md";
const REVIEWS: &str = "/api/v1/projects/project/change-requests/7/code-reviews";

/// What the loopback server was asked and keeps.
#[derive(Default)]
struct Web {
    fault: &'static str,
    /// Requests and the driver's pushes, in order.
    log: Vec<String>,
    /// Upload bodies, byte for byte.
    sent: Vec<Vec<u8>>,
    reviews: BTreeMap<String, Value>,
}

impl Web {
    fn answer(&mut self, request: &mock::Request, ledger: &Path) -> (u16, Value) {
        let fault = self.fault;
        if request.method == "POST" {
            assert_eq!(request.path, REVIEWS);
            let mut row = request.json();
            let id = text(&row["review_id"]).to_owned();
            // The attempt is on disk before the request is.
            let entries: Value = serde_json::from_slice(&std::fs::read(ledger).unwrap()).unwrap();
            assert!(list(&entries).iter().any(|entry| entry["review_id"] == id
                && entry["state"] == "uncertain"
                && !text(&entry["attempted"]).is_empty()));
            self.log.push(format!("upload {id}"));
            self.sent.push(request.body.clone());
            if fault == "503" {
                return (503, json!(null));
            }
            if fault == "403" && entries[0]["review_id"] == id {
                return (403, json!(null));
            }
            row.as_object_mut().unwrap().remove("format");
            let count = |severity: &str| {
                let found = list(&row["findings"]).iter();
                found.filter(|f| f["severity"] == severity).count()
            };
            let counts = json!({"blocker":count("blocker"), "should_fix":count("should_fix"), "note":count("note")});
            let row = with(
                &row,
                json!({"covers_head":false, "finding_counts":counts,
                    "inserted_at":"2026-01-01T00:00:00Z", "posted_by":{"user_id":"user", "key_id":null}}),
            );
            self.reviews.insert(id, row.clone());
            return (
                if matches!(fault, "lost" | "recovery403") {
                    503
                } else {
                    201
                },
                row,
            );
        }
        assert_eq!(request.method, "GET");
        if request.path == "/api/v1/projects/project/changes/here" {
            self.log.push("change".into());
            let change = json!({"id":"here", "change_requests":[{"number":7, "state":"draft"}]});
            return (if fault == "ordinary" { 503 } else { 200 }, change);
        }
        if request.path == REVIEWS {
            self.log.push("list".into());
            if fault == "restricted" {
                let entries: Value =
                    serde_json::from_slice(&std::fs::read(ledger).unwrap()).unwrap();
                return (
                    200,
                    json!([{"review_id":"00000000-0000-4000-8000-000000000123", "reviewer":null,
                    "posted_by":null, "commit":entries[0]["commit"], "dirty":false, "covers_head":true,
                    "outcome":"ship", "finding_counts":{"blocker":0, "should_fix":0, "note":0},
                    "inserted_at":"2026-01-01T00:00:00Z"}]),
                );
            }
            return (200, json!(self.reviews.values().collect::<Vec<_>>()));
        }
        let id = request.path.strip_prefix(&format!("{REVIEWS}/")).unwrap();
        self.log.push(format!("show {id}"));
        match (fault, self.reviews.get(id)) {
            ("recovery403", _) => (403, json!(null)),
            ("read" | "503" | "lost", _) => (503, json!(null)),
            (_, None) => (404, json!(null)),
            ("conflict", Some(row)) => {
                let report = text(&row["report"]).to_owned() + "changed";
                (200, with(row, json!({"report":report})))
            }
            (_, Some(row)) => (200, row.clone()),
        }
    }
}

struct Reviewed {
    commit: String,
    levels: Value,
    paths: Value,
}

/// An installed build, driven the way the gf-change-build skill drives it,
/// with a change request on a loopback server.
struct Flow {
    r: Review,
    web: Arc<Mutex<Web>>,
    context: Value,
    /// The name of every step taken.
    steps: Vec<&'static str>,
    reviewed: Vec<Reviewed>,
    pushed: Vec<String>,
}

impl Flow {
    fn new() -> Self {
        let mut r = Review::new();
        r.goodflows(&["skills", "install", "--harness", "amp"]);
        r.write("goodflows.toml", "[reporting]\nproject=\"project\"\n");
        r.write(".gitignore", ".goodflows/\n.agents/\n");
        r.commit();
        r.write(LEDGER, "[]");
        r.write("lib", "unchecked");
        let web = Arc::new(Mutex::new(Web::default()));
        let (shared, ledger) = (web.clone(), r.path(LEDGER));
        // A failed check in the handler poisons the lock, so the test's next
        // look at the server fails too.
        let server = mock::Mock::start(move |request, _| {
            let (status, data) = shared.lock().unwrap().answer(request, &ledger);
            let retry = vec![("Retry-After".into(), "0".into())];
            mock::Reply::Status(status, retry, json!({"data":data}).to_string())
        });
        r.env = vec![
            ("GOODFLOWS_URL", server.url.clone()),
            ("GOODFLOWS_API_KEY", "synthetic-token".into()),
        ];
        let context = json!({"change":"here", "mode":"full", "run":"first", "inputs":"c".repeat(64),
            "skills":".agents/skills", "destination":[server.url, "project", 7]});
        Self {
            r,
            web,
            context,
            steps: vec![],
            reviewed: vec![],
            pushed: vec![],
        }
    }

    fn local() -> Self {
        let mut flow = Self::new();
        flow.context = with(&flow.context, json!({"mode":"local", "destination":null}));
        flow
    }

    /// A flow with `lib` guarded, committed and reviewed, ready to publish.
    fn reviewed() -> (Self, Value) {
        let mut flow = Self::new();
        flow.r.write("lib", "guarded");
        flow.r.commit();
        let result = flow.review("final");
        assert_eq!(result["next"], "publish");
        (flow, result["entry"].clone())
    }

    fn web(&self) -> MutexGuard<'_, Web> {
        self.web.lock().unwrap()
    }

    /// The server saw nothing and no push happened.
    fn silent(&self) {
        assert!(self.web().log.is_empty(), "{:?}", self.web().log);
    }

    /// The change request calls, without the reads of the change.
    fn calls(&self) -> Vec<String> {
        let mut log = self.web().log.clone();
        log.retain(|call| call != "change");
        log
    }

    fn entries(&self) -> Vec<Value> {
        list(&self.r.json(LEDGER)).clone()
    }

    fn states(&self) -> Vec<Value> {
        self.entries().iter().map(|e| e["state"].clone()).collect()
    }

    fn request(&self, action: &str, data: Value) -> std::process::Output {
        let request = json!({"version":1, "action":action, "data":data});
        self.r.skill("build", &request)
    }

    fn transition(&self, step: &str, extra: Value) -> Value {
        let action = if step == "publish" { step } else { "advance" };
        let data = with(&with(&self.context, json!({"step":step})), extra);
        let output = self.request(action, data);
        success(&output);
        let result: Value = serde_json::from_str(&stdout(&output)).unwrap();
        assert!(result["next"].is_string(), "{result}");
        drop(self.web());
        result
    }

    fn publish(&self, fault: &'static str, run: &str) -> Value {
        self.web().fault = fault;
        self.transition("publish", json!({"commit":self.r.head(), "run":run}))
    }

    fn scope(&self) -> Value {
        json!({"base":"main", "build":"here", "skills":self.context["skills"]})
    }

    fn review(&mut self, step: &str) -> Value {
        let snap = self.r.snapshot(self.scope());
        let mut ev = evidence(&snap);
        let severity = match self.r.read("lib").as_str() {
            "unchecked" => Some("should_fix"),
            "archive regression" => Some("blocker"),
            _ => None,
        };
        if let Some(severity) = severity {
            add_refutation(&mut ev);
            ev["candidates"] = json!({"1":["correctness"]});
            ev["verdicts"] = json!({"1":finding(severity, "confirmed", "Loss")});
        }
        let finished = self.r.finish(self.scope(), &ev);
        let result = self.transition(step, json!({"current":snap, "finished":finished}));
        assert!(self.entries().contains(&result["entry"]));
        self.steps.push("review");
        self.reviewed.push(Reviewed {
            commit: text(&snap["commit"]).to_owned(),
            levels: result["levels"].clone(),
            paths: snap["paths"].clone(),
        });
        result
    }

    /// Take every step the build names until it waits or ends. `late` makes
    /// the first archive bring a regression; the first push is followed by
    /// maintenance of the feature maps.
    fn drive(&mut self, mut late: bool) -> Value {
        let mut result = json!({"next":"verify"});
        for _ in 0..25 {
            let step = match text(&result["next"]) {
                "verify" => "verify",
                "repair" => "repair",
                "close" => "close",
                "final" => "final",
                "publish" => "publish",
                "ship" => "ship",
                _ => return result,
            };
            self.steps.push(step);
            result = match step {
                "verify" | "final" => {
                    let mut result = self.transition(step, json!({}));
                    if result["next"] == "review" {
                        result = self.review(step);
                    }
                    if result.get("not_verified").is_some() {
                        self.steps.push("not_verified");
                    }
                    result
                }
                "repair" => {
                    self.r.write("lib", format!("guarded {}", self.r.head()));
                    self.transition(step, json!({}))
                }
                "close" => {
                    self.r.write(format!("{ARCHIVE}/change.md"), "here");
                    if std::mem::take(&mut late) {
                        self.r.write("lib", "archive regression");
                    }
                    self.r.commit();
                    self.transition(step, json!({}))
                }
                "publish" => self.transition(step, json!({"commit":result["commit"]})),
                _ => {
                    assert_eq!(result["commit"], self.r.head());
                    self.web().log.push("push".into());
                    self.pushed.push(self.r.head());
                    if self.r.path("features").exists() {
                        return result;
                    }
                    self.r.write("features", "maintenance");
                    self.r.commit();
                    self.steps.push("maintenance");
                    self.transition("maintenance", json!({}))
                }
            };
        }
        panic!("the build never ended: {:?}", self.steps);
    }
}

const ARCHIVE: &str = "goodflows/changes/archive/2026-01-01-here";

/// The first word of each call.
fn verbs(calls: &[String]) -> Vec<&str> {
    let verb = |call: &String| call.split(' ').next().unwrap().len();
    calls.iter().map(|call| &call[..verb(call)]).collect()
}

fn upload_then_shows(id: &Value, shows: usize) -> Vec<String> {
    let mut calls = vec![format!("upload {}", text(id))];
    calls.extend(vec![format!("show {}", text(id)); shows]);
    calls
}

#[test]
fn a_local_build_ends_with_a_clean_review_of_the_archive() {
    let mut flow = Flow::local();
    assert_eq!(flow.drive(false)["next"], "done");
    let entries = flow.entries();
    assert_eq!(entries.len(), 3);
    let last = &entries[2];
    assert_eq!(
        (&entries[0]["dirty"], &last["dirty"]),
        (&json!(true), &json!(false))
    );
    assert_eq!(last["commit"], flow.r.head());
    let archived = json!(format!("{ARCHIVE}/change.md"));
    assert!(list(&flow.reviewed.last().unwrap().paths).contains(&archived));
    let snap = flow.r.snapshot(json!({"base":"main", "build":"here"}));
    let resumed = flow.transition("final", json!({"current":snap, "entry":last}));
    assert_eq!(
        (&resumed["next"], &resumed["reuse"]),
        (&json!("done"), &json!(true))
    );
    flow.silent();
}

#[test]
fn validate_archive_checks_the_committed_archive_against_its_own_base() {
    let flow = Flow::new();
    let r = &flow.r;
    r.write(
        format!("{ARCHIVE}/change.md"),
        "---\nformat: goodflows-change/2\nid: here\nsize: small\ndoor: two_way\ncapabilities: [auth]\n\
         depends_on: []\ngoals: [{id: G1, text: Sign in}]\nnon_goals: []\nanti_goals: []\ndecisions: []\n\
         left_to_builder: [The form]\n---\n",
    );
    r.write(
        format!("{ARCHIVE}/verification.md"),
        format!(
            "---\nformat: goodflows-verification/1\nchange: here\nbase: {}\ndeltas: {{}}\nfiles: {{}}\nopen: []\n---\n",
            r.head()
        ),
    );
    r.write(
        format!("{ARCHIVE}/qa-scenarios.md"),
        "---\nformat: qa-scenarios/2\nsource: intent\nchange: here\nspecs: uncommitted\nscenarios:\n  \
         - id: 1\n    name: Sign in\n    priority: must\n    covers:\n      \
         - {capability: auth, requirement: Sign in, implied: true}\n---\n\n# QA\n\n## Scenarios\n\n\
         ### 1. Sign in (Must)\n\nSign in.\n\n- Expect: signed in.\n",
    );
    let requirement = "### Requirement: Sign in\nRefs: G1\nPeople SHALL sign in.\n";
    let delta = format!("{ARCHIVE}/specs/auth/spec.md");
    r.write(&delta, format!("## ADDED Requirements\n\n{requirement}"));
    r.write(
        "goodflows/specs/auth/spec.md",
        format!("## Requirements\n\n{requirement}"),
    );
    r.commit();
    r.write("lib", "later fix");
    r.commit();
    let validate = || {
        let output = flow.request(
            "validate-archive",
            json!({"change":"here", "archive":ARCHIVE}),
        );
        assert!(!r.path("goodflows/changes/here").exists());
        assert_eq!(r.git(&["status", "--porcelain"]), "");
        output
    };
    success(&validate());
    let unknown = requirement.replace("G1", "G9");
    r.write(&delta, format!("## ADDED Requirements\n\n{unknown}"));
    r.commit();
    let output = validate();
    assert!(!output.status.success());
    has(&(stdout(&output) + &stderr(&output)), &["unknown id G9"]);
    flow.silent();
}

#[test]
fn a_dirty_worktree_cannot_be_final() {
    let flow = Flow::new();
    let snap = flow.r.snapshot(json!({"base":"main", "build":"here"}));
    assert_eq!(snap["dirty"], true);
    for mode in ["local", "full"] {
        let extra = json!({"current":snap, "mode":mode});
        assert_eq!(flow.transition("final", extra.clone())["next"], "dirty");
        assert_eq!(flow.transition("verify", extra)["next"], "review");
    }
    flow.silent();
}

#[test]
fn changed_custom_reviewer_instructions_block_reuse() {
    let mut flow = Flow::local();
    flow.r.write("lib", "guarded");
    flow.r.commit();
    flow.r.write(".git/info/exclude", "/.custom/\n");
    let user = flow.r.tools.path().join("user/skills");
    for root in [".custom/skills", user.to_str().unwrap()] {
        flow.context["skills"] = json!(root);
        let instructions = format!("{root}/gf-review/SKILL.md");
        flow.r.write(
            &instructions,
            std::fs::read("skills/gf-review/SKILL.md").unwrap(),
        );
        let entry = flow.review("final")["entry"].clone();
        let snap = flow.r.snapshot(flow.scope());
        let extra = json!({"current":snap, "entry":entry});
        assert_eq!(flow.transition("final", extra)["reuse"], true, "{root}");
        flow.r.append(&instructions, "\nRevised methodology.\n");
        for current in [snap, flow.r.snapshot(flow.scope())] {
            let extra = json!({"current":current, "entry":entry});
            assert_eq!(flow.transition("final", extra)["next"], "review", "{root}");
        }
    }
}

#[test]
fn a_missing_reviewer_is_reported_and_never_replaced() {
    let mut flow = Flow::local();
    flow.r
        .write(".agents/skills/gs-review/SKILL.md", "sentinel");
    let substitute = "open(\"sentinel\", \"w\").close()";
    flow.r
        .write(".agents/skills/gs-review/review.py", substitute);
    std::fs::remove_file(flow.r.path(".agents/skills/gf-review/SKILL.md")).unwrap();
    let missing = flow.drive(false);
    assert_eq!(missing["next"], "done");
    has(text(&missing["not_verified"]), &["gf-review"]);
    let steps = ["verify", "not_verified", "close", "final", "not_verified"];
    assert_eq!(flow.steps, steps);
    assert!(flow.entries().is_empty());
    assert!(!flow.r.path("sentinel").exists());
    flow.silent();
}

/// A regression the archive brings is repaired before anything is pushed,
/// and maintenance after the push is reviewed and uploaded before the next.
#[test]
fn a_full_build_pushes_only_reviewed_commits_and_uploads_every_review() {
    let mut flow = Flow::new();
    flow.drive(true);
    assert_eq!(
        flow.steps,
        [
            "verify",
            "review",
            "repair",
            "verify",
            "review",
            "close",
            "final",
            "review",
            "repair",
            "verify",
            "review",
            "close",
            "final",
            "review",
            "publish",
            "ship",
            "maintenance",
            "final",
            "review",
            "publish",
            "ship",
        ]
    );
    let levels: Vec<_> = flow.reviewed.iter().map(|r| r.levels.clone()).collect();
    let none = json!([]);
    let expected = [
        json!(["warning"]),
        none.clone(),
        json!(["critical"]),
        none.clone(),
        none.clone(),
        none,
    ];
    assert_eq!(levels, expected);
    assert!(list(&flow.reviewed[5].paths).contains(&json!("features")));
    assert_eq!(
        flow.pushed,
        [flow.reviewed[4].commit.clone(), flow.r.head()]
    );
    assert!(!flow.pushed.contains(&flow.reviewed[2].commit));

    let entries = flow.entries();
    let ids: BTreeSet<_> = entries.iter().map(|e| text(&e["review_id"])).collect();
    assert_eq!(ids.len(), 6);
    let commits: Vec<_> = entries.iter().map(|e| text(&e["commit"])).collect();
    let reviewed: Vec<_> = flow.reviewed.iter().map(|r| r.commit.as_str()).collect();
    assert_eq!(commits, reviewed);
    assert_eq!(flow.states(), ["confirmed"; 6]);
    let files: Vec<_> = entries
        .iter()
        .map(|e| std::fs::read(flow.r.path(text(&e["file"]))).unwrap())
        .collect();
    assert!(
        flow.web().sent == files,
        "uploads are the records, byte for byte"
    );
    assert_eq!(
        verbs(&flow.web().log),
        [
            "change", "upload", "upload", "upload", "upload", "upload", "push", "change", "upload",
            "push"
        ]
    );
}

#[test]
fn a_question_holds_every_upload_and_a_refused_one_is_not_repeated() {
    let mut flow = Flow::new();
    flow.r.write("test.py", "assert True");
    flow.r.write(
        HELD,
        "test test.py::case | question | report | Delete? | Recommend: no",
    );
    assert_eq!(flow.drive(false)["next"], "held");
    flow.silent();
    assert_eq!(flow.r.read("test.py"), "assert True");
    let entries = flow.entries();
    assert_eq!(flow.states(), ["pending"; 3]);
    flow.r
        .write(HELD, "check | not_verified | report | unavailable");
    let result = flow.publish("403", "first");
    assert_eq!(result["next"], "ship");
    let issues = list(&result["issues"]);
    assert_eq!(issues.len(), 1);
    has(text(&issues[0]), &[text(&entries[0]["review_id"])]);
    flow.publish("403", "later");
    assert_eq!(verbs(&flow.calls()), ["upload", "upload", "upload", "show"]);
    assert_eq!(flow.states(), ["refused", "confirmed", "confirmed"]);
    for entry in flow.entries() {
        use sha2::Digest;
        let bytes = std::fs::read(flow.r.path(text(&entry["file"]))).unwrap();
        assert_eq!(
            entry["digest"],
            format!("{:x}", sha2::Sha256::digest(bytes))
        );
    }
}

#[test]
fn a_refused_recovery_read_is_read_again_and_never_posted_again() {
    let (flow, entry) = Flow::reviewed();
    for (fault, run, state) in [
        ("recovery403", "one", "refused"),
        ("read", "two", "refused"),
        ("conflict", "three", "refused"),
        ("", "four", "confirmed"),
    ] {
        flow.publish(fault, run);
        assert_eq!(flow.states(), [state], "{fault}");
    }
    assert_eq!(flow.calls(), upload_then_shows(&entry["review_id"], 4));
}

/// An upload whose answer was lost stays uncertain until the server shows the
/// same record, and another destination never gets it.
#[test]
fn a_lost_answer_is_settled_by_reading_the_review_back() {
    let (flow, entry) = Flow::reviewed();
    for destination in [
        json!(["https://example.invalid", "project", 9]),
        json!(["https://other.invalid", "project", 7]),
        json!(["https://example.invalid", "other", 7]),
    ] {
        let extra = json!({"commit":flow.r.head(), "run":"other", "destination":destination});
        let result = flow.transition("publish", extra);
        assert!(!list(&result["issues"]).is_empty(), "{destination}");
    }
    flow.silent();
    assert!(!list(&flow.publish("lost", "one")["issues"]).is_empty());
    assert_eq!(flow.publish("", "one")["next"], "ship");
    for fault in ["conflict", "read"] {
        assert!(!list(&flow.publish(fault, fault)["issues"]).is_empty());
        assert_eq!(flow.states(), ["uncertain"], "{fault}");
    }
    flow.publish("", "resume");
    flow.publish("", "again");
    assert_eq!(flow.states(), ["confirmed"]);
    assert_eq!(flow.entries()[0]["covers_head"], false);
    assert_eq!(flow.calls(), upload_then_shows(&entry["review_id"], 4));
}

#[test]
fn a_failed_upload_is_repeated_only_once_the_server_proves_it_absent() {
    let (flow, _) = Flow::reviewed();
    let result = flow.publish("503", "first");
    assert_eq!(result["next"], "ship");
    has(text(&result["issues"][0]), &["503"]);
    assert_eq!(flow.states(), ["uncertain"]);
    let result = flow.publish("ordinary", "second");
    assert_eq!(result["next"], "blocked");
    has(text(&result["error"]), &["503"]);
    flow.publish("", "third");
    assert_eq!(
        verbs(&flow.calls()),
        ["upload", "show", "show", "list", "upload"]
    );
    assert_eq!(flow.states(), ["confirmed"]);
    let web = flow.web();
    assert_eq!(web.sent.len(), 2);
    assert!(web.sent[0] == web.sent[1], "the retry sends the same bytes");
}

/// A list with a review the key may not identify proves nothing about ours.
#[test]
fn a_restricted_list_does_not_prove_an_upload_absent() {
    let (flow, entry) = Flow::reviewed();
    let legacy = with(&entry, json!({"state":"uncertain", "attempted":"legacy"}));
    flow.r.write(LEDGER, json!([legacy]).to_string());
    flow.r.write(HELD, "risk | question | report | proceed?");
    assert_eq!(flow.publish("", "first")["next"], "held");
    flow.silent();
    flow.r.write(HELD, "");
    assert!(!list(&flow.publish("restricted", "first")["issues"]).is_empty());
    assert_eq!(flow.states(), ["uncertain"]);
    assert!(flow.web().sent.is_empty());
    flow.publish("", "again");
    flow.publish("", "confirmed");
    assert_eq!(flow.states(), ["confirmed"]);
    let bytes = std::fs::read(flow.r.path(text(&entry["file"]))).unwrap();
    assert!(
        flow.web().sent == [bytes],
        "one upload of the record's bytes"
    );
}

/// The bundle has no Python left. An update removes the scripts an earlier
/// release installed, and keeps and names the ones a person edited or linked.
#[test]
fn skills_update_removes_only_untouched_python_helpers() {
    let flow = Flow::new();
    let r = &flow.r;
    let root = r.path(".agents/skills");
    for file in files_under(&root) {
        assert!(file.extension().is_none_or(|ext| ext != "py"), "{file:?}");
        if file.extension().is_some_and(|ext| ext == "md") {
            for script in ["round.py", "session.py", "review.py", "replay.py"] {
                assert!(!r.read(&file).contains(script), "{script} in {file:?}");
            }
        }
    }
    let originals = [("gf-change-build", "round.py"), ("gf-verify", "session.py")];
    for (skill, script) in originals {
        let packed = std::fs::File::open(format!("tests/fixtures/{script}.gz")).unwrap();
        let mut bytes = vec![];
        let mut unpacked = flate2::read::GzDecoder::new(packed);
        std::io::Read::read_to_end(&mut unpacked, &mut bytes).unwrap();
        r.write(root.join(skill).join(script), bytes);
    }
    let (edited, linked) = (
        root.join("gf-setup/replay.py"),
        root.join("gf-review/review.py"),
    );
    std::fs::write(&edited, "custom").unwrap();
    symlink(&edited, &linked).unwrap();
    r.write(root.join("verify-custom/SKILL.md"), "keep");
    let update = r.goodflows(&["skills", "update"]);
    for (skill, script) in originals {
        assert!(
            std::fs::symlink_metadata(root.join(skill).join(script)).is_err(),
            "{script}"
        );
    }
    has(&update, &["replay.py", "review.py"]);
    assert_eq!(r.read(&edited), "custom");
    assert_eq!(std::fs::read_link(&linked).unwrap(), edited);
    assert_eq!(r.read(root.join("verify-custom/SKILL.md")), "keep");

    let data = with(&flow.context, json!({"commit":r.head()}));
    let request = json!({"version":2, "action":"publish", "data":data});
    let output = r.skill("build", &request);
    assert_eq!(output.status.code(), Some(2));
    let event: Value = serde_json::from_str(&stdout(&output)).unwrap();
    has(text(&event["message"]), &["skills update"]);
    assert_eq!(r.read(LEDGER), "[]");
    flow.silent();
}

#[test]
fn publish_needs_the_clean_reviewed_head() {
    let (flow, entry) = Flow::reviewed();
    flow.r.write("lib", "later");
    assert_eq!(flow.publish("", "first")["next"], "final");
    flow.r.commit();
    assert_eq!(flow.publish("", "first")["next"], "final");
    flow.silent();
    assert_eq!(flow.entries(), [entry]);
}

/// A replay reads only Git, even with a server and key configured.
fn replay(flow: &Flow, action: &str, data: Value) -> Value {
    let request = json!({"version":1, "action":action, "data":data});
    let output = flow.r.skill("replay", &request);
    success(&output);
    flow.silent();
    serde_json::from_str(&stdout(&output)).unwrap()
}

#[test]
fn replay_sizes_counts_files_and_lines() {
    let flow = Flow::new();
    flow.r.write("lib", "one\ntwo\n");
    flow.r.commit();
    let sizes = replay(&flow, "sizes", json!({"branch":"HEAD", "limit":1}));
    assert_eq!(sizes["p90"], json!([1, 2]));
}

#[test]
fn replay_matches_rules_and_coverage_against_both_names_of_a_rename() {
    let flow = Flow::new();
    let r = &flow.r;
    r.write("docs/guide.md", "guide");
    r.commit();
    r.git(&["mv", "docs/guide.md", "README.md"]);
    r.commit();
    for (ignores, coverage) in [
        (json!(["README.md"]), "version_zero_only"),
        (json!(["README.md", "docs/**"]), "covered"),
    ] {
        let policy = format!(
            "format=\"review-policy/1\"\n[evidence]\nignore_paths={ignores}\n\
             [[paths]]\nglob=\"docs/**\"\noutcome=\"needs_review\"\n"
        );
        r.write("policy.toml", policy);
        let data = json!({"branch":"HEAD", "limit":1, "policy":"policy.toml"});
        let result = replay(&flow, "policy", data);
        let rows = list(&result["landings"]);
        assert_eq!(rows.len(), 1);
        let row = &rows[0];
        assert_eq!((&row["files"], &row["lines"]), (&json!(1), &json!(0)));
        assert_eq!(row["coverage"], coverage);
        has(&row["rules"].to_string(), &["docs/**"]);
        assert_eq!(row["paths"], json!(["docs/guide.md", "README.md"]));
    }
}
