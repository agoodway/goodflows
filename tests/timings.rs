mod common;
use common::*;
use serde_json::{json, Value};

const CONFIG: &str = r#"
[environments.small.partitions]
test = 1
[[jobs]]
name = 'test'
command = 'printf %s "$GOODFLOWS_PARTITION_FILES" > part$GOODFLOWS_PARTITION'
partitions = { count = 2, strategy = 'timings', files = ['d d', 'b', 'a', 'c'], timings = ['first.jsonl', 'next.jsonl'] }
[[jobs]]
name = 'join'
depends_on = ['test']
command = 'test -f part1 && test -f part2'
[[jobs]]
name = 'other'
command = 'true'
"#;

/// Writes a `test-timings/1` report holding one finished test per row.
fn report(p: &Project, name: &str, tests: &[(Option<&str>, i64)], complete: bool) {
    let mut rows = vec![json!({"event": "suite_started", "format": "test-timings/1",
        "started_at": "2026-11-01T00:00:00Z", "runner": {"name": "jest", "version": "30"},
        "partition": null, "partition_count": null, "seed": null,
        "filters": {"include": [], "exclude": []}})];
    for (index, (file, duration)) in tests.iter().enumerate() {
        let mut test = json!({"event": "test_started", "group": "suite", "path": [],
            "name": format!("case {index}"), "file": file, "line": null,
            "execution_id": index + 1, "started_offset_us": 0});
        rows.push(test.clone());
        test["event"] = json!("test_finished");
        test["duration_us"] = json!(duration);
        test["outcome"] = json!("passed");
        rows.push(test);
    }
    if complete {
        rows.push(
            json!({"event": "suite_finished", "duration_us": null, "counts": {},
            "aborted": false, "unfinished_tests": 0, "unfinished_groups": 0}),
        );
    }
    let text: String = rows
        .into_iter()
        .enumerate()
        .map(|(index, mut row)| {
            row["report_id"] = json!(name);
            row["suite_id"] = json!("unit");
            row["received_offset_us"] = json!(index);
            format!("{row}\n")
        })
        .collect();
    std::fs::write(p.dir.join(format!("{name}.jsonl")), text).unwrap();
}

fn project() -> Project {
    let p = Project::new(CONFIG);
    let first = [
        ("a", 4000),
        ("a", 6000),
        ("b", 8000),
        ("c", 3000),
        ("d d", 2000),
    ];
    report(&p, "first", &first.map(|(file, us)| (Some(file), us)), true);
    report(&p, "next", &[(Some("a"), 8000), (None, 13000)], false);
    p
}

fn run(p: &Project, args: &[&str], code: i32) -> Value {
    let output = p.run(&[args, &["--json"]].concat());
    assert_eq!(output.status.code(), Some(code), "{args:?}: {output:?}");
    serde_json::from_str(stdout(&output).lines().last().unwrap()).unwrap()
}

fn configure(p: &Project, from: &str, to: &str) {
    assert!(CONFIG.contains(from));
    std::fs::write(p.dir.join("goodflows.toml"), CONFIG.replace(from, to)).unwrap();
}

#[test]
fn timings_average_each_files_reports_and_count_duplicates_once() {
    let p = project();
    let stats = run(
        &p,
        &["timings", "first.jsonl", "next.jsonl", "first.jsonl"],
        0,
    );
    // File a took 10000 in one report and 8000 in the other.
    assert_eq!(
        stats["weights"],
        json!({"a": 9000, "b": 8000, "c": 3000, "d d": 2000})
    );
    assert_eq!(stats["duplicates"], 1);
    assert_eq!(stats["unfinished_reports"], 1);
    assert_eq!(stats["finished_tests"], 7);
    assert_eq!(stats["slowest"][0]["duration_us"], 13000);

    report(&p, "first", &[(Some("a"), -1)], true);
    assert_eq!(
        run(&p, &["timings", "first.jsonl"], 2)["code"],
        "invalid_timings"
    );
    // Only a run that needs the timings reads them.
    assert_eq!(run(&p, &["run"], 2)["type"], "error");
    assert_eq!(run(&p, &["run", "--jobs=other"], 0)["passed"], 1);
}

#[test]
fn a_timings_partition_balances_files_as_the_dry_run_shows() {
    let p = project();
    let preview = run(&p, &["run", "--dry-run", "--jobs=join"], 0)["jobs"].clone();
    let names: Vec<_> = preview
        .as_array()
        .unwrap()
        .iter()
        .map(|job| &job["name"])
        .collect();
    assert_eq!(names, ["test", "test", "join"]);
    assert!(!p.dir.join("part1").exists() && !p.dir.join("part2").exists());

    let results = run(&p, &["run", "--jobs=join"], 0)["results"].clone();
    for (index, files) in [json!(["a", "d d"]), json!(["b", "c"])].iter().enumerate() {
        let received: Value = serde_json::from_str(&p.read(&format!("part{}", index + 1))).unwrap();
        assert_eq!(&received, files);
        let assignment = json!({"files": files, "estimated_us": 11000});
        assert_eq!(results[index]["assignment"], assignment);
        assert_eq!(preview[index]["assignment"], assignment);
    }
    assert_eq!(run(&p, &["last"], 0)["results"], results);
}

#[test]
fn timings_partitions_handle_new_repeated_and_untimed_files() {
    let p = project();
    // A file without a timing gets the upper median of the known ones, 8000.
    configure(&p, "'c'", "'new'");
    let solo = run(&p, &["run", "--jobs=test", "--env=small"], 0)["results"].clone();
    assert_eq!(solo.as_array().unwrap().len(), 1);
    assert_eq!(
        solo[0]["assignment"],
        json!({"files": ["a", "b", "new", "d d"], "estimated_us": 27000})
    );
    configure(&p, "'c'", "'a'");
    assert_eq!(run(&p, &["run"], 2)["type"], "error");
    configure(&p, ", timings = ['first.jsonl', 'next.jsonl']", "");
    let cold = run(&p, &["run", "--jobs=test"], 0)["results"].clone();
    assert_eq!(cold[0]["assignment"]["files"], json!(["a", "c"]));
    assert_eq!(cold[1]["assignment"]["files"], json!(["b", "d d"]));
}
