//! `goodflows schema`, through the real binary: every template it prints
//! passes the validator it names once its placeholders are filled.

mod common;
use common::*;
use serde_json::Value;
use sha2::{Digest, Sha256};

/// `schema show` as JSON, in a project without a config or API key.
fn show(p: &Project, args: &[&str]) -> Value {
    let output = p.run(&[&["schema", "show"], args, &["--json"]].concat());
    success(&output);
    let text = stdout(&output);
    assert_eq!(text.lines().count(), 1, "{text}");
    serde_json::from_str(&text).unwrap()
}

fn sha256(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The template with each `[placeholder]` (a `[` then a letter) filled in
/// as its wording asks; YAML lists such as `[]` and `["a.png"]` stay.
fn fill(template: &str, scenarios_sha256: &str) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('[') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let end = after
            .find(']')
            .filter(|_| after.starts_with(|c: char| c.is_ascii_alphabetic()));
        let Some(end) = end else {
            out.push('[');
            rest = after;
            continue;
        };
        let placeholder = after[..end].to_lowercase();
        out.push_str(if placeholder.contains("sha-256") {
            scenarios_sha256
        } else if placeholder.contains("short sha") {
            "a1b2c3d"
        } else if placeholder.contains("sha") {
            "0123456789abcdef0123456789abcdef01234567"
        } else if placeholder.contains("rfc 3339") {
            "2026-11-19T14:30:00Z"
        } else {
            "filled-text"
        });
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    assert!(!out.contains("filled-text]"), "{out}");
    out
}

fn template(event: &Value) -> &str {
    event["template"].as_str().unwrap()
}

#[test]
fn every_filled_template_passes_the_validator_it_names() {
    let p = Project::new("");
    std::fs::remove_file(p.dir.join("goodflows.toml")).unwrap();
    let validate = |args: &[&str]| {
        let output = p.run(args);
        assert_eq!(
            output.status.code(),
            Some(0),
            "{args:?}\n{}{}",
            stdout(&output),
            stderr(&output)
        );
    };

    let mut sets = Vec::new();
    for source in ["intent", "diff"] {
        let event = show(&p, &["qa-scenarios/2", "--source", source]);
        assert_eq!(event["validate"], "goodflows cr validate <file>");
        let set = fill(template(&event), "");
        let file = format!("{source}-qa-scenarios.md");
        std::fs::write(p.dir.join(&file), &set).unwrap();
        validate(&["cr", "validate", &file]);
        sets.push(set);
    }

    let claims = show(&p, &["change-claims/2"]);
    std::fs::write(p.dir.join("cr.md"), fill(template(&claims), "")).unwrap();
    validate(&["cr", "validate", "cr.md"]);
    // Nor does the server-only part of the claims format warn.
    let output = p.run(&["cr", "validate", "cr.md", "--json"]);
    let event: Value = serde_json::from_str(stdout(&output).trim()).unwrap();
    let warnings = &event["files"][0]["warnings"];
    assert!(
        warnings
            .as_array()
            .unwrap()
            .iter()
            .all(|w| w.as_str().unwrap().contains("HEAD")),
        "{warnings}"
    );

    // The run notes grade the filled diff set, whose ids they list.
    let notes = show(&p, &["verify-run-notes/1"]);
    assert_eq!(notes["validate"], "goodflows cr validate <run folder>");
    let run = p.dir.join(".verify/web/20261119T143000Z-a1b2c3d");
    std::fs::create_dir_all(&run).unwrap();
    std::fs::write(run.join("scenarios.md"), &sets[1]).unwrap();
    std::fs::write(
        run.join("run.md"),
        fill(template(&notes), &sha256(&sets[1])),
    )
    .unwrap();
    for evidence in ["01-scenario-1.png", "02-scenario-2-step-3.png"] {
        std::fs::write(run.join(evidence), "png").unwrap();
    }
    validate(&["cr", "validate", ".verify/web/20261119T143000Z-a1b2c3d"]);

    let feature = show(&p, &["feature-file/1"]);
    assert_eq!(feature["validate"], "goodflows features validate");
    let dir = p.dir.join(".agents/skills/verify-web/features");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("login.md"), fill(template(&feature), "")).unwrap();
    validate(&[
        "features",
        "validate",
        "--dir",
        ".agents/skills/verify-web/features",
    ]);
}

#[test]
fn list_and_show_need_no_config_and_check_names() {
    let p = Project::new("");
    std::fs::remove_file(p.dir.join("goodflows.toml")).unwrap();
    let output = p.run(&["schema", "list", "--json"]);
    success(&output);
    let event: Value = serde_json::from_str(stdout(&output).trim()).unwrap();
    let formats: Vec<_> = event["formats"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["format"].as_str().unwrap(),
                f["validate"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        formats,
        [
            ("qa-scenarios/2", "goodflows cr validate <file>"),
            ("verify-run-notes/1", "goodflows cr validate <run folder>"),
            ("change-claims/2", "goodflows cr validate <file>"),
            ("feature-file/1", "goodflows features validate"),
            (
                "review-policy/1",
                "goodflows policy set <file> (the server checks it and stores a version only when it passes)"
            ),
            ("code-review/1", "goodflows cr validate <file>"),
            ("goodflows-change-summary/1", "goodflows cr validate <file>"),
        ]
    );

    let event = show(&p, &["qa-scenarios", "--source", "intent"]);
    assert_eq!(show(&p, &["--source=intent", "qa-scenarios/2"]), event);
    assert_eq!(
        (&event["type"], &event["format"], &event["source"]),
        (&"schema".into(), &"qa-scenarios/2".into(), &"intent".into())
    );
    for key in ["fields", "body", "handling"] {
        assert!(event[key].as_array().unwrap().iter().all(Value::is_string));
    }

    // Every variant has rules in each section, as JSON and as text.
    let text = stdout(&p.run(&["schema", "list"]));
    for (args, file) in [
        (
            &["qa-scenarios/2", "--source", "intent"][..],
            "qa-scenarios.md",
        ),
        (&["qa-scenarios/2", "--source", "diff"], "qa-scenarios.md"),
        (&["verify-run-notes/1"], "run.md"),
        (&["change-claims/2"], "cr.md"),
        (&["feature-file/1"], "features/<feature>.md"),
        (&["review-policy/1"], "goodflows/review-policy.toml"),
        (&["code-review/1"], "review.json"),
        (
            &["goodflows-change-summary/1"],
            "goodflows/changes/archive/<date>-<id>.md",
        ),
    ] {
        assert!(
            text.contains(&format!("{}\n", args[0])) || text.contains(&format!("{}  (", args[0])),
            "{text}"
        );
        assert!(text.contains(file), "{file}: {text}");
        let validate = show(&p, args)["validate"].as_str().unwrap().to_owned();
        assert!(
            text.contains(&format!("validate: {validate}\n")),
            "{validate}: {text}"
        );
        let event = show(&p, args);
        for key in ["fields", "body", "handling"] {
            assert!(!event[key].as_array().unwrap().is_empty(), "{args:?} {key}");
        }
        let output = p.run(&[&["schema", "show"], args].concat());
        success(&output);
        let shown = stdout(&output);
        let rules = |title: &str| {
            let section = shown
                .split(&format!("\n{title}:\n"))
                .nth(1)
                .unwrap_or_default();
            section.lines().take_while(|l| l.starts_with("- ")).count()
        };
        for (title, key) in [
            ("Fields", "fields"),
            ("Body", "body"),
            ("Handling", "handling"),
        ] {
            assert_eq!(
                rules(title),
                event[key].as_array().unwrap().len(),
                "{args:?} {title}\n{shown}"
            );
        }
        assert!(
            shown.contains(&format!(
                "```{}\n{}```\n",
                event["syntax"].as_str().unwrap(),
                template(&event)
            )),
            "{shown}"
        );
        assert!(shown.ends_with(&format!(
            "\nValidate: {}\n",
            event["validate"].as_str().unwrap()
        )));
    }

    for (args, needle) in [
        (&["qa-scenarios/2"][..], "--source intent or --source diff"),
        (
            &["qa-scenarios/1", "--source", "diff"],
            "only qa-scenarios/2",
        ),
        (&["nope"], "unknown format nope"),
        (&["change-claims", "--source", "diff"], "no variants"),
    ] {
        let output = p.run(&[&["schema", "show"], args].concat());
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert_eq!(stdout(&output), "", "{args:?}");
        assert!(
            stderr(&output).contains(needle),
            "{args:?}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn code_review_template_is_fillable_offline() {
    let p = Project::new("");
    std::fs::remove_file(p.dir.join("goodflows.toml")).unwrap();
    let event = show(&p, &["code-review/1"]);
    assert_eq!(event["syntax"], "json");
    assert_eq!(event["validate"], "goodflows cr validate <file>");
    let filled = template(&event)
        .replace("[new UUID]", "01234567-89ab-4def-8123-456789abcdef")
        .replace("[reviewed commit]", &"a".repeat(64))
        .replace("[outcome]", "ship");
    let review: Value = serde_json::from_str(&fill(&filled, "")).unwrap();
    assert_eq!(review["format"], "code-review/1");
    assert_eq!(review["dirty"], false);
    assert_eq!(review["outcome"], "ship");
    assert_eq!(review["findings"], serde_json::json!([]));
    std::fs::write(p.dir.join("review.json"), fill(&filled, "")).unwrap();
    let output = p.run(&["cr", "validate", "review.json", "--json"]);
    success(&output);
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(result["files"][0]["kind"], "code_review");
    assert_eq!(result["files"][0]["errors"], serde_json::json!([]));
    let fields = event["fields"].to_string();
    for rule in ["1,048,576", "200", "suggested_fix", "confidence", "model"] {
        assert!(fields.contains(rule), "{rule}: {fields}");
    }
    let handling = event["handling"].to_string();
    for rule in ["permanent", "UUID", "retry", "commit", "dirty"] {
        assert!(handling.contains(rule), "{rule}: {handling}");
    }
}

#[test]
fn code_review_validation_checks_bytes_fields_and_safe_errors() {
    use serde_json::json;
    let p = Project::new("");
    let finding = json!({"title":"é".repeat(150), "description":"private-marker",
        "confidence":"plausible", "severity":"note", "path":"missing", "line":9007199254740991u64,
        "suggested_fix":"fix"});
    let review = json!({"format":"code-review/1", "dirty":true, "commit":"a".repeat(40),
        "review_id":"01234567-89ab-cdef-0123-456789abcdef", "outcome":"fix_first",
        "reviewer":{"name":"é".repeat(64),"model":"model"}, "findings":[finding], "report":"private-marker"});
    let raw = review.to_string();
    let mut bad = vec![
        b"{private-marker".to_vec(),
        b"[[[[[[[[[0]]]]]]]]]".to_vec(),
        raw.replace("private-marker", "\0").into_bytes(),
        raw.replace("private-marker", r"\uD800").into_bytes(),
        raw.replace("\"model\":", r#""mo\u0064el":"private-marker","model":"#)
            .into_bytes(),
        format!("{raw} {{}}").into_bytes(),
        raw.replace("9007199254740991", "1e0").into_bytes(),
        raw.replace("9007199254740991", "01").into_bytes(),
        raw.replace("9007199254740991", "1.0").into_bytes(),
        raw.replace("9007199254740991", "18446744073709551617")
            .into_bytes(),
    ];
    let mut invalid_utf8 = raw.as_bytes().to_vec();
    invalid_utf8[raw.find("private-marker").unwrap()] = 0xff;
    bad.push(invalid_utf8);
    for (pointer, value) in [
        ("/report", json!("\u{3000}")),
        ("/report", json!("x".repeat(1048577))),
        ("/report", json!("x\0y")),
        ("/commit", json!("abc")),
        ("/dirty", json!(0)),
        ("/review_id", json!("01234567-89ab-cdef-0123-456789abcdeF")),
        ("/reviewer/model", Value::Null),
        ("/reviewer/name", json!("x\u{85}")),
        ("/reviewer/model", json!("m".repeat(129))),
        ("/outcome", json!("private-marker")),
        ("/findings", json!(vec![&finding; 201])),
        ("/findings/0/title", json!(format!("{}x", "é".repeat(150)))),
        ("/findings/0/path", json!("/abs")),
        ("/findings/0/path", json!("x\t")),
        ("/findings/0/path", json!("x\u{7f}")),
        ("/findings/0/path", json!("x\u{85}")),
        ("/findings/0/path", json!("x\u{9b}")),
        ("/findings/0/line", json!(9007199254740992u64)),
        ("/findings/0/line", json!(0)),
        ("/findings/0/suggested_fix", json!(" ")),
        ("/findings/0/confidence", json!("no")),
    ] {
        let mut doc = review.clone();
        *doc.pointer_mut(pointer).unwrap() = value;
        bad.push(serde_json::to_vec(&doc).unwrap());
    }
    let mut doc = review.clone();
    doc["findings"][0]["private-marker"] = json!(true);
    bad.push(serde_json::to_vec(&doc).unwrap());
    let mut doc = review.clone();
    doc["findings"][0].as_object_mut().unwrap().remove("path");
    bad.push(serde_json::to_vec(&doc).unwrap());
    let line_without_path = bad.len(); // max.json comes first in the results.
    let mut max = review;
    max["findings"] = json!(vec![finding; 200]);
    max["report"] = json!("x".repeat(1048576));
    let mut bytes = serde_json::to_vec(&max).unwrap();
    bytes.resize(2097152, b' ');
    std::fs::write(p.dir.join("max.json"), &bytes).unwrap();
    bytes.push(b' ');
    bad.push(bytes);
    let mut paths = vec![];
    for (i, bytes) in bad.iter().enumerate() {
        let path = format!("{i}.json");
        std::fs::write(p.dir.join(&path), bytes).unwrap();
        paths.push(path);
    }
    let output = p
        .command()
        .args(["cr", "validate", "--json", "max.json"])
        .args(&paths)
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(!format!("{}{}", stdout(&output), stderr(&output)).contains("private-marker"));
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    let files = result["files"].as_array().unwrap();
    assert_eq!(files.len(), bad.len() + 1);
    for (i, file) in files.iter().enumerate() {
        assert_eq!(file["kind"], "code_review", "{file}");
        assert_eq!(file["ok"], i == 0, "{file}");
        assert_eq!(file["errors"].as_array().unwrap().is_empty(), i == 0);
    }
    assert!(files[line_without_path]["errors"][0]
        .as_str()
        .unwrap()
        .contains("findings[0].line"));
}

#[test]
fn code_review_kind_takes_precedence_only_for_explicit_json_files() {
    let p = Project::new("");
    let dir = p.dir.join("verify-test/features");
    std::fs::create_dir_all(dir.join("empty.json")).unwrap();
    std::fs::write(dir.join("review.json"), "{\"private-marker\":1}").unwrap();
    std::fs::write(dir.join("feature.md"), "# Feature").unwrap();
    let output = p.run(&[
        "cr",
        "validate",
        "verify-test/features/review.json",
        "verify-test/features/feature.md",
        "verify-test/features/empty.json",
        "missing.json",
    ]);
    assert_eq!(output.status.code(), Some(1));
    let text = stdout(&output);
    assert!(text.contains("review.json (code_review)"), "{text}");
    assert!(text.contains("feature.md is a feature file"), "{text}");
    assert!(
        text.contains("empty.json is a directory without run.md"),
        "{text}"
    );
    assert!(text.contains("could not read missing.json:"), "{text}");
    assert!(!text.contains("private-marker"));
}

#[test]
fn the_summary_template_names_every_key_and_passes_cr_validate() {
    let p = Project::new("");
    std::fs::remove_file(p.dir.join("goodflows.toml")).unwrap();
    let event = show(&p, &["goodflows-change-summary"]);
    assert_eq!(
        (&event["format"], &event["syntax"], &event["validate"]),
        (
            &"goodflows-change-summary/1".into(),
            &"markdown".into(),
            &"goodflows cr validate <file>".into()
        )
    );
    let rules = event["fields"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    for key in [
        "format",
        "id",
        "title",
        "project",
        "version",
        "archived_at",
        "capabilities",
        "links",
    ] {
        assert!(rules.contains(&format!("{key}:")), "{key}: {rules}");
    }

    // The filled template's archived_at is 2026-11-19 and its id filled-text.
    let filled = fill(template(&event), "");
    let archive = p.dir.join("goodflows/changes/archive");
    std::fs::create_dir_all(&archive).unwrap();
    std::fs::write(archive.join("2026-11-19-filled-text.md"), &filled).unwrap();
    std::fs::write(archive.join("2026-11-20-filled-text.md"), &filled).unwrap();
    std::fs::write(
        archive.join("2026-11-19-bad.md"),
        filled
            .replace("id: \"filled-text\"", "id: \"bad\"")
            .replace("version: 1", "version: 0"),
    )
    .unwrap();
    // Outside archive/ the name is not checked.
    std::fs::write(p.dir.join("summary.md"), &filled).unwrap();

    let output = p.run(&[
        "cr",
        "validate",
        "goodflows/changes/archive/2026-11-19-filled-text.md",
        "summary.md",
        "goodflows/changes/archive/2026-11-20-filled-text.md",
        "goodflows/changes/archive/2026-11-19-bad.md",
        "--json",
    ]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let event: Value = serde_json::from_str(stdout(&output).trim()).unwrap();
    let files = event["files"].as_array().unwrap();
    for file in files {
        assert_eq!(file["kind"], "change_summary", "{file}");
    }
    let errors = |i: usize| files[i]["errors"].as_array().unwrap().clone();
    assert_eq!(errors(0), Vec::<Value>::new());
    assert_eq!(errors(1), Vec::<Value>::new());
    assert_eq!(errors(2).len(), 1, "{:?}", errors(2));
    assert!(
        errors(2)[0]
            .as_str()
            .unwrap()
            .contains("2026-11-19-filled-text.md"),
        "{:?}",
        errors(2)
    );
    assert_eq!(errors(3).len(), 1, "{:?}", errors(3));
    assert!(
        errors(3)[0].as_str().unwrap().contains("version"),
        "{:?}",
        errors(3)
    );
}

#[test]
fn the_policy_template_is_version_0_with_every_key_the_server_accepts() {
    // Version 0 and the allowed keys as goodflows_web's review-policy spec
    // states them; the server, not this CLI, refuses any other key.
    let version_0: toml::Value = toml::from_str(
        r#"
format = "review-policy/1"
[scenarios]
require_approved_intent = false
should_failures = "needs_review"
spec_gaps = "ignore"
approver = "any"
diff_only = "needs_review"
[evidence]
required_workflows = []
ignore_paths = ["docs/**", "**/*.md"]
[claims]
one_way_door = "needs_review"
min_proof_level = "ran"
open_items = "needs_review"
[size]
max_changed_files = 40
max_changed_lines = 1500
[coverage]
unmapped_areas = "ignore"
undriven_features = "ignore"
ignore_paths = ["**/*.md", "**/*.txt", "**/*.toml", "**/*.yaml", "**/*.yml", "**/*.ini", "**/*.cfg", "**/*.conf", "goodflows/changes/**"]
[merge]
lease_ttl = "10m"
regrade_merge_result = true
[review]
carry = "identical_diff"
[orchestrator]
approve_changes = "two_way"
merge = "two_way"
answer_questions = "ordinary"
answer_reviews = "ordinary"
"#,
    )
    .unwrap();
    let p = Project::new("");
    let event = show(&p, &["review-policy"]);
    assert_eq!(
        (&event["format"], &event["syntax"]),
        (&"review-policy/1".into(), &"toml".into())
    );
    let printed: toml::Value = toml::from_str(template(&event)).unwrap();
    assert_eq!(printed, version_0);
    // Every key, and paths, which version 0 leaves empty, has a field rule.
    let fields = event["fields"].as_array().unwrap();
    let rules = fields
        .iter()
        .filter_map(Value::as_str)
        .collect::<Vec<_>>()
        .join("\n");
    for (section, keys) in version_0.as_table().unwrap() {
        for key in keys.as_table().into_iter().flat_map(|t| t.keys()) {
            assert!(
                rules.contains(&format!("{section}.{key}")),
                "{section}.{key}"
            );
        }
    }
    assert!(rules.contains("[[paths]] entries of only glob and outcome"));
    // goodflows.toml is sensitive by default, yet version 0 stays without
    // an authored entry, so a round trip never writes one.
    assert!(printed.get("paths").is_none());
    let builtin = fields
        .iter()
        .filter_map(Value::as_str)
        .find(|f| f.starts_with("paths built-in rule:"))
        .expect("a field rule for the built-in paths rule");
    for fact in [
        "glob goodflows.toml with outcome needs_review",
        "new or existing",
        "repository root",
        "old or new path",
        "does not count toward the 100 entries",
        "exactly goodflows.toml replaces it",
        "blocked or ignore",
        "adds its outcome alongside the built-in rule",
        "neither the document nor the --effective document",
        "builtin_paths",
    ] {
        assert!(builtin.contains(fact), "{fact}: {builtin}");
    }
    assert!(
        rules.contains(
            "scenarios, evidence, claims, paths, size, coverage, merge, review and orchestrator"
        ),
        "{rules}"
    );
    let coverage_ignore = fields
        .iter()
        .filter_map(Value::as_str)
        .find(|f| f.starts_with("coverage.ignore_paths:"))
        .expect("a coverage.ignore_paths field rule");
    assert!(
        coverage_ignore.contains("feature mapping only"),
        "{coverage_ignore}"
    );
}

#[test]
fn the_policy_field_rules_describe_required_jobs_per_required_workflow() {
    // The shape the enforcement corpus's strict policies use:
    // [evidence.required_jobs] <workflow> = [<job>, ...].
    let p = Project::new("");
    let event = show(&p, &["review-policy"]);
    let rule = event["fields"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|f| f.starts_with("evidence.required_jobs:"))
        .expect("an evidence.required_jobs field rule");
    for text in [
        "one entry per required workflow",
        "backend = [\"lint\", \"test\"]",
        "full, enforced run",
        "require_passed",
        "selected, retry or diagnostic",
        "partial pass never clears a full failure",
    ] {
        assert!(rule.contains(text), "{text}: {rule}");
    }
    // Version 0 sets none, so the template stays without it.
    assert!(!template(&event).contains("required_jobs"));
}

#[test]
fn the_policy_field_rules_refuse_review_carry_as_the_server_does() {
    // goodflows_web's Document.carry_errors/2 refuses any value but these
    // two on policy.review.carry with exactly this message.
    let p = Project::new("");
    let event = show(&p, &["review-policy"]);
    let carry = event["fields"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|f| f.starts_with("review.carry:"))
        .expect("a review.carry field rule");
    for text in [
        "identical_diff",
        "unchanged_items",
        "identical diff",
        "did not change",
        "defaults to identical_diff",
        "policy.review.carry",
        "must be identical_diff or unchanged_items",
    ] {
        assert!(carry.contains(text), "{text}: {carry}");
    }
}

/// Scenario 12: the values are the ones goodflows_web's Document.policy_spec/0
/// accepts, and the defaults its version 0 ones.
#[test]
fn the_policy_schema_describes_the_orchestrator_section() {
    let p = Project::new("");
    let event = show(&p, &["review-policy/1"]);
    let fields = event["fields"].as_array().unwrap();
    for (key, facts) in [
        (
            "user_id",
            &[
                "UUID",
                "data.user.id from GET /api/v1/me",
                "owner or admin",
                "no default",
                "leaving user_id out means the project has no orchestrator",
            ][..],
        ),
        (
            "approve_changes",
            &["none, small_two_way, two_way or any", "defaults to two_way"],
        ),
        ("merge", &["none, two_way or any", "defaults to two_way"]),
        (
            "answer_questions",
            &["none, ordinary or any", "defaults to ordinary"],
        ),
        (
            "answer_reviews",
            &["none, ordinary or any", "defaults to ordinary"],
        ),
    ] {
        let rule = fields
            .iter()
            .filter_map(Value::as_str)
            .find(|f| f.starts_with(&format!("orchestrator.{key}: ")))
            .unwrap_or_else(|| panic!("no orchestrator.{key} field rule"));
        for fact in facts {
            assert!(rule.contains(fact), "{fact}: {rule}");
        }
    }
    let printed: toml::Value = toml::from_str(template(&event)).unwrap();
    let section = printed["orchestrator"].as_table().unwrap();
    assert!(!section.contains_key("user_id"), "{section:?}");
    // The member is added as a line under the section's header.
    let named = template(&event).replace(
        "[orchestrator]\n",
        "[orchestrator]\nuser_id = \"0b8f2c52-6d1e-4c39-9a57-2f1f6f0f8d11\"\n",
    );
    let named: toml::Value = toml::from_str(&named).unwrap();
    assert_eq!(named["orchestrator"].as_table().unwrap().len(), 5);
}

/// `skills install --json` in `p` with only `vars` in the environment.
fn install(p: &Project, vars: &[(&str, &str)]) -> Value {
    let mut command = p.command();
    command
        .env_clear()
        .envs(vars.iter().copied())
        .args(["skills", "install", "--json"]);
    let output = command.output().unwrap();
    success(&output);
    serde_json::from_str::<Value>(stdout(&output).trim()).unwrap()
}

/// The guidance files an install event reports, after the skill files.
fn guidance(event: &Value) -> Vec<&str> {
    event["files"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|f| !f.contains("/skills/"))
        .collect()
}

#[test]
fn skills_install_writes_the_formats_block_and_keeps_the_rest_of_agents_md() {
    let p = Project::new("");
    assert_eq!(guidance(&install(&p, &[])), ["AGENTS.md"]);
    let block = p.read("AGENTS.md");
    assert!(block.starts_with("<!-- goodflows:formats -->\n"), "{block}");
    assert!(block.ends_with("<!-- /goodflows:formats -->\n"), "{block}");
    for name in [
        "goodflows schema show",
        "qa-scenarios/2",
        "verify-run-notes/1",
        "change-claims/2",
        "feature-file/1",
    ] {
        assert!(block.contains(name), "{name}");
    }
    // Without Claude Code, no CLAUDE.md; an unchanged AGENTS.md is not reported.
    assert!(!p.dir.join("CLAUDE.md").exists());
    assert_eq!(guidance(&install(&p, &[])), Vec::<&str>::new());

    let edited = format!(
        "# Project rules\n\n{}More rules\n",
        block.replace("File formats", "Stale heading")
    );
    std::fs::write(p.dir.join("AGENTS.md"), edited).unwrap();
    assert_eq!(guidance(&install(&p, &[])), ["AGENTS.md"]);
    assert_eq!(
        p.read("AGENTS.md"),
        format!("# Project rules\n\n{block}More rules\n")
    );

    // A file with CRLF line endings keeps them outside the block.
    std::fs::write(
        p.dir.join("AGENTS.md"),
        "keep\r\n<!-- goodflows:formats -->\r\nstale\r\n<!-- /goodflows:formats -->\r\ntail",
    )
    .unwrap();
    install(&p, &[]);
    assert_eq!(p.read("AGENTS.md"), format!("keep\r\n{block}tail"));

    // A start line with no end line is the project's text: no run deletes
    // what follows it.
    let stray = "<!-- goodflows:formats -->\nKeep this line.\n";
    std::fs::write(p.dir.join("AGENTS.md"), stray).unwrap();
    install(&p, &[]);
    let once = p.read("AGENTS.md");
    assert_eq!(once, format!("{stray}\n{block}"));
    assert_eq!(guidance(&install(&p, &[])), Vec::<&str>::new());
    assert_eq!(p.read("AGENTS.md"), once);
}

#[test]
fn skills_install_for_claude_code_puts_the_block_in_claude_md() {
    let p = Project::new("");
    std::fs::write(p.dir.join("CLAUDE.md"), "# Claude rules\n").unwrap();
    let event = install(&p, &[("CLAUDECODE", "1")]);
    assert_eq!(guidance(&event), ["AGENTS.md", "CLAUDE.md"]);
    let block = p.read("AGENTS.md");
    assert_eq!(p.read("CLAUDE.md"), format!("# Claude rules\n\n{block}"));

    // A CLAUDE.md that imports AGENTS.md already sees the block.
    let q = Project::new("");
    std::fs::write(q.dir.join("CLAUDE.md"), "  @AGENTS.md  \n").unwrap();
    let event = install(&q, &[]);
    assert_eq!(guidance(&event), ["AGENTS.md"]);
    let event = q
        .command()
        .env_clear()
        .args(["skills", "install", "--json", "--harness", "claude"])
        .output()
        .unwrap();
    success(&event);
    assert_eq!(q.read("CLAUDE.md"), "  @AGENTS.md  \n");
}

#[test]
fn the_agent_guide_points_at_schema_list() {
    let output = Project::new("").run(&["agents"]);
    success(&output);
    let guide = stdout(&output);
    assert!(guide.contains("## File formats: `goodflows schema`"));
    assert!(guide.contains("`goodflows schema list`"));
    assert!(guide.contains("`goodflows schema show <format>`"));

    // The installed skills defer to the schema and keep no template of their own.
    let p = Project::new("");
    install(&p, &[]);
    for (skill, command, template) in [
        (
            "gf-change-write",
            "goodflows schema show qa-scenarios/2 --source intent",
            "format: qa-scenarios/2",
        ),
        (
            "gf-change-request",
            "goodflows schema show change-claims/2",
            "format: change-claims/2",
        ),
    ] {
        let text = p.read(&format!(".agents/skills/{skill}/SKILL.md"));
        assert!(text.contains(command), "{skill}");
        assert!(!text.contains(template), "{skill}");
    }
}

#[test]
fn the_agent_guide_explains_every_unmet_reason() {
    let output = Project::new("").run(&["agents"]);
    success(&output);
    let guide = stdout(&output);
    let start = guide
        .find("## Required jobs: read `requirements.unmet`")
        .expect("a required jobs section");
    let section = &guide[start..];
    let section = &section[..section[3..].find("\n## ").map_or(section.len(), |i| i + 3)];
    // The unmet reasons of enforcement contract v1.
    for reason in [
        "failed",
        "timed_out",
        "cancelled",
        "skipped_condition",
        "skipped_dependency",
        "skipped_fail_fast",
        "no_command_executed",
        "call_no_evidence",
    ] {
        assert!(section.contains(&format!("`{reason}`")), "{reason}");
    }
    for field in [
        "`complete: false`",
        "`out_of_scope`",
        "`delivery`",
        "`exit_code`",
    ] {
        assert!(section.contains(field), "{field}");
    }
}

// add-change-links QA scenario 7
#[test]
fn the_agent_guide_documents_change_links() {
    let output = Project::new("").run(&["agents"]);
    success(&output);
    let guide = stdout(&output);
    let start = guide
        .find("## Goodflows changes: `goodflows-change/2`")
        .unwrap();
    let section = &guide[start..];
    let section = &section[..section[3..].find("\n## ").map_or(section.len(), |i| i + 3)];
    let section = section.split_whitespace().collect::<Vec<_>>().join(" ");
    // sync-changes-with-server QA scenario 5 step 4 (D8): the section
    // describes /2, which has no status, and names the server's state as
    // the change's status.
    for part in [
        "`format: goodflows-change/2`",
        "There is no `status` key",
        "the server's state is the change's status",
    ] {
        assert!(section.contains(part), "{part}: {section}");
    }
    for stale in [
        "`status` (`proposed`",
        "status: approved",
        "status: archived",
    ] {
        assert!(!section.contains(stale), "{stale}: {section}");
    }
    for part in [
        "Two keys are optional, `type` and `links`",
        "`tickets`",
        "`threads`",
        "1 to 32",
        "1 to 64 bytes of printable ASCII other than a space or comma",
        "ignoring ASCII case",
        "normalized form",
        "leading zero",
    ] {
        assert!(section.contains(part), "{part}: {section}");
    }
}

// support-change-types QA scenario 2 step 3: the change section names `type`,
// its three values and the files and rules validate applies to each.
#[test]
fn the_agent_guide_documents_change_types() {
    let output = Project::new("").run(&["agents"]);
    success(&output);
    let guide = stdout(&output);
    let start = guide
        .find("## Goodflows changes: `goodflows-change/2`")
        .unwrap();
    let section = &guide[start..];
    let section = &section[..section[3..].find("\n## ").map_or(section.len(), |i| i + 3)];
    let section = section.split_whitespace().collect::<Vec<_>>().join(" ");
    for part in [
        "`type` is `feature`, `fix` or `chore`",
        "A missing `type` means `feature`",
        "Leave the key out of a feature, since goodflows releases without `change new --type` refuse it",
        "Any other `type` is an error, and the change is checked as a `feature`",
        "A `feature` needs `qa-scenarios.md`, and a requirement must cite every `by: user` decision",
        "A `fix` needs `qa-scenarios.md` with at least one `must` scenario, and may have no spec delta",
        "A `chore` has no spec delta and no `qa-scenarios.md`, and its `door` is `two_way`",
        "In a `chore`, and in a `fix` without a spec delta, a goal or decision that no requirement cites is neither an error nor a warning",
        "Every other rule applies to all three types",
        "`change new <id> --title <text> [--type feature|fix|chore]`",
        "a template `change.md` and, except for a `chore`, `qa-scenarios.md`",
        "a server older than change types",
        "`change_new` and `change_show` events carry the type as `change_type`",
        "each `change_list` row carries it as `type`",
    ] {
        assert!(section.contains(part), "{part}: {section}");
    }
    assert!(!section.contains("the one optional key"), "{section}");
}

// add-change-state-commands QA scenario 8 (D17): the guide lists the board
// states, splits the moves between a person and the change requests, makes
// ready_for_agent the approval under scenarios.approver, describes every new
// command, and rewrites the new refusals.
#[test]
fn the_agent_guide_documents_the_board_and_its_commands() {
    let output = Project::new("").run(&["agents"]);
    success(&output);
    let guide = stdout(&output);
    let guide = guide.split_whitespace().collect::<Vec<_>>().join(" ");
    let start = guide
        .find("## Goodflows changes: `goodflows-change/2`")
        .unwrap();
    let section = &guide[start..];
    let section = &section[..section[3..].find(" ## ").map_or(section.len(), |i| i + 3)];
    for part in [
        // The seven states, in order.
        "`backlog`, `ready_for_human`, `ready_for_agent`, `in_progress`, `in_review`, `done` and `abandoned`",
        // A person's moves and the change requests' moves.
        "`goodflows change move <id> <state> [--note <text>]`",
        "change requests that link a change drive it into `in_review` and `done`",
        "`state_derived`",
        // The approval.
        "Moving a change to `ready_for_agent` is the approval",
        "`scenarios.approver`",
        "the version the local copy is synced to",
        "--version <N>",
        // After the start move.
        "the start move",
        "only an abandon or its change requests move it",
        "refuses an ordinary push",
        // The other new commands.
        "`goodflows change set <id>`",
        "--assignee <email>|none",
        "--before <id>",
        "`goodflows change tags list`",
        "`change tags delete <name> --yes`",
        "`goodflows change moves <id>`",
        "`goodflows change specs push`",
        "`refs/remotes/origin/<default_branch>`",
        "`--no-fetch`",
        "`change validate --local`",
        "at most 4 changes at once",
        "`{path, message}`",
        "`errors_total`",
        // Archive is validated by its push (archive-changes-to-summary D18).
        "archive sends no separate validation request",
        "not archived in this checkout",
        // The intent set's approval.
        "`approval: \"change\"`",
        "`change_approval`",
        "`recorded` false",
        "`goodflows cr scenarios approve`",
        "`server_unsupported`",
        "answers `400` or `422` to an upload that carried `approval`",
        "`cr open --change <id>` needs the change in `ready_for_agent` or later",
    ] {
        assert!(section.contains(part), "{part}: {section}");
    }
    for stale in [
        "`change list [--state <a,b>]`",
        "that validates, has no active dependency",
        "as `change validate` and `change verified` do",
        "validates it through the server as `change validate` does",
    ] {
        assert!(!section.contains(stale), "{stale}: {section}");
    }
    // The errors section: the new rewrites and which commands read no config.
    for part in [
        "`change validate --local`, `change verified` and `change archive --local` read no config",
        "| `change_not_approved` | `cr open --change` |",
        "| `change_done` | `cr open --change` |",
        "| `change_not_found` (`404`) | `cr open --change` |",
        "| `change_not_approved` | `cr reopen` |",
        "| `transition_not_allowed` | `change move` |",
        "| `state_derived` | `change move` |",
        "| `change_request_active` | `change move` |",
        "| `approver_forbidden` (`403`) | `change move` |",
        "| `change_invalid` | `change move` |",
        "| `version_conflict` | `change move` |",
        "`change_move`, `change_set`, `change_tags`, `change_tag`, `change_tag_delete`, `change_moves`, `change_specs_push` and `change_validation`",
    ] {
        assert!(guide.contains(part), "{part}");
    }
    assert!(
        !guide.contains("`cr validate`, `features validate`, `change validate`, `change verified`"),
        "the guide still says change validate reads no config"
    );
}

// add-change-links QA scenarios 8, 9 and 10 (D11): the shipped skill states
// each rule from D5, D7, D8, D12 and D14.
#[test]
fn gf_change_write_records_its_planning_thread_in_links() {
    let p = Project::new("");
    install(&p, &[]);
    let skill = p.read(".agents/skills/gf-change-write/SKILL.md");
    for part in [
        // D5 and how the URL is read.
        "links.threads",
        "AMP_CURRENT_THREAD_ID",
        "AMP_THREAD_ID",
        "AMP_URL",
        "never a subagent's or parent thread's",
        "only when the user named one",
        "never a tracker URL",
        // D7.
        "after the URLs already listed",
        "32 entries",
        "Never remove or reorder",
        // D8.
        "write no thread",
        "do not ask the user for a thread URL",
        // D12.
        "0.12.0 and older",
        "upgrade goodflows",
        "keep any `links` already in `change.md` unchanged",
        "reports `unknown field links`: leave that error",
        "fix every error except `unknown field links`",
        "printable ASCII other than a space or comma",
        // D14.
        "Never drop an entry",
        "normalized form",
    ] {
        assert!(skill.contains(part), "{part}");
    }
}

#[test]
fn cr_validate_warns_about_server_only_claims_rules_without_failing() {
    let p = Project::new("");
    std::fs::remove_file(p.dir.join("goodflows.toml")).unwrap();
    std::fs::write(
        p.dir.join("cr.md"),
        "---\nformat: change-claims/2\ncr: null\nhead: abc\ndoor: maybe\ndoor_reason: r\nnote: x\nsafe_because:\n  - {fact: f, location: a:1, proof: ran}\nleft_open: []\nquestions:\n  - {id: \"1\", text: q, options: [a, b], recommendation: c}\ndecisions: []\n---\n# T\n",
    )
    .unwrap();
    let output = p.run(&["cr", "validate", "cr.md", "--json"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let event: Value = serde_json::from_str(stdout(&output).trim()).unwrap();
    let file = &event["files"][0];
    assert_eq!(
        (&file["ok"], &file["errors"]),
        (&Value::Bool(true), &serde_json::json!([]))
    );
    let warnings: Vec<&str> = file["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|w| w.contains("so the server refuses the upload"))
        .collect();
    for needle in [
        "has no reach",
        "note is not a claims key",
        "door must be",
        "proof: ran and no evidence",
        "recommendation must be one of its options",
    ] {
        assert_eq!(
            warnings.iter().filter(|w| w.contains(needle)).count(),
            1,
            "{needle}: {warnings:?}"
        );
    }
    assert_eq!(warnings.len(), 5, "{warnings:?}");
}
