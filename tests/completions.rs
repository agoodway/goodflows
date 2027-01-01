#![cfg(target_os = "linux")]

mod common;
use common::*;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// What the user types before Tab, and the command line after it.
const CASES: &[(&str, &str)] = &[
    ("val", "validate"),
    ("completions z", "completions zsh"),
    ("reports up", "reports upload"),
    ("reports upload ar", "reports upload artifacts/"),
    (
        "reports upload artifacts --con",
        "reports upload artifacts --config",
    ),
    (
        "reports upload artifacts --bu",
        "reports upload artifacts --budget",
    ),
    ("init --for", "init --force"),
    ("init --wor", "init --workflow"),
    ("init --template ge", "init --template generic"),
    ("init --template=el", "init --template=elixir"),
    ("init --config proj", "init --config project.toml"),
    ("list --work", "list --workflows"),
    ("validate ci --jo", "validate ci --jobs"),
    ("run ci --dry", "run ci --dry-run"),
    ("run --spr", "run --sprite"),
    ("sprite col", "sprite collect"),
    (
        "sprite collect T --output ar",
        "sprite collect T --output artifacts/",
    ),
    ("run ci --fail-f", "run ci --fail-fast"),
    ("run -c proj", "run -c project.toml"),
    ("config sh", "config show"),
    ("config show --sou", "config show --sources"),
    ("events --fol", "events --follow"),
    ("age", "agents"),
    ("mc", "mcp"),
    ("mcp --rej", "mcp --reject-overrides"),
    ("mcp --jso", "mcp --jso"),
    ("schema sh", "schema show"),
    ("schema show qa", "schema show qa-scenarios/2"),
    (
        "schema show qa-scenarios/2 --source in",
        "schema show qa-scenarios/2 --source intent",
    ),
    ("skills up", "skills update"),
    (
        "skills install --harness cl",
        "skills install --harness claude",
    ),
    ("run --output f", "run --output failures"),
    ("run --output=st", "run --output=stream"),
    ("run --log-dir ar", "run --log-dir artifacts/"),
    ("history --reg", "history --regression-percent"),
    ("history sta", "history stats"),
    ("history list --cur", "history list --cursor"),
    ("policy cal", "policy calibration"),
    ("policy hi", "policy history"),
    ("change verif", "change verified"),
    ("change tags cr", "change tags create"),
    ("change specs pu", "change specs push"),
    ("features sy", "features sync"),
    ("cr rev", "cr review"),
    ("cr lease ac", "cr lease acquire"),
    ("cr scenarios ap", "cr scenarios approve"),
    ("cr scenarios up", "cr scenarios upload"),
    ("cr runs up", "cr runs upload"),
    ("cr lease res", "cr lease resolution"),
    ("cr webhooks de", "cr webhooks delete"),
    ("cr tasks do", "cr tasks done"),
    ("cr questions an", "cr questions answer"),
    ("cr questions add Q --ri", "cr questions add Q --risk"),
    ("cr merge-approval re", "cr merge-approval record"),
    ("logs id --str", "logs id --stream"),
    (
        "timings first.jsonl sec",
        "timings first.jsonl second.jsonl",
    ),
    ("wait id --tim", "wait id --timeout"),
    ("last --js", "last --json"),
    ("cancel id --tim", "cancel id --tim"),
    ("status id --dry", "status id --dry"),
    ("init --inter", "init --interactive"),
    ("migrate --dr", "migrate --dry-run"),
    ("run rel", "run release"),
    ("list --base-only rel", "list --base-only rel"),
    ("history def", "history default"),
    ("validate --env sta", "validate --env staging"),
    ("run --env ", "run --env staging"),
    ("run release --env=sta", "run release --env=staging"),
    ("run release --jobs=pub", "run release --jobs=publish"),
    (
        "run release --jobs package,pu",
        "run release --jobs package,publish",
    ),
    (
        "run release --jobs publish,",
        "run release --jobs publish,package",
    ),
    ("list --require-passed bu", "list --require-passed build"),
    (
        "run --config project.toml --jobs ot",
        "run --config project.toml --jobs other",
    ),
    (
        "run --config=project.toml --jobs ot",
        "run --config=project.toml --jobs other",
    ),
    ("run --jobs pub", "run --jobs pub"),
];

const CONFIG: &str = r#"
[environments.staging.settings]
parallelism = 2
[[jobs]]
name = 'build'
command = 'true'
[[jobs]]
name = '$(touch injected)'
command = 'touch executed'
"#;

const REPO: &str = r#"
[[workflows.release.jobs]]
name = 'package'
command = 'touch executed'
[[workflows.release.jobs]]
name = 'publish'
command = 'touch executed'
"#;

/// Presses Tab after every case in a real interactive shell, whose `goodflows`
/// function records its arguments instead of running them.
fn press_tab(shell: &str, interactive: &str, setup: &str) {
    let p = Project::new(CONFIG);
    p.write_layers(Some(REPO), None);
    for (name, text) in [
        ("project.toml", "[[jobs]]\nname='other'\ncommand='true'\n"),
        ("artifact.txt", ""),
        ("second.jsonl", ""),
        ("results", ""),
    ] {
        std::fs::write(p.dir.join(name), text).unwrap();
    }
    std::fs::create_dir(p.dir.join("artifacts")).unwrap();

    let started = p.run(&["run", "--jobs=build", "--detach", "--json"]);
    success(&started);
    let id = events(&started)[0]["run_id"].as_str().unwrap().to_owned();
    success(&p.run(&["wait", &id]));
    let short = &id[..8];
    let mut cases: Vec<(String, String)> = CASES
        .iter()
        .map(|(typed, expected)| (typed.to_string(), expected.to_string()))
        .collect();
    cases.push((format!("status {short}"), format!("status {id}")));
    // A finished run cannot be cancelled, so cancel does not offer it.
    cases.push((format!("cancel {short}"), format!("cancel {short}")));

    let script = p.run(&["completions", shell]);
    success(&script);
    std::fs::write(p.dir.join("completion"), &script.stdout).unwrap();
    let typed: String = cases
        .iter()
        .map(|(typed, _)| format!("goodflows {typed}\t\n"))
        .collect();
    let keys = p.dir.join("keys");
    std::fs::write(
        &keys,
        format!("{setup}\nsource ./completion\n{typed}exit\n"),
    )
    .unwrap();
    let bin = std::path::Path::new(env!("CARGO_BIN_EXE_goodflows"))
        .parent()
        .unwrap();
    let path = format!("{}:{}", bin.display(), std::env::var("PATH").unwrap());
    let mut session = Command::new("script")
        .args(["-qec", interactive, "/dev/null"])
        .current_dir(&p.dir)
        .envs([("HOME", p.dir.to_str().unwrap()), ("TERM", "xterm")])
        .envs([("INPUTRC", "/dev/null"), ("PATH", path.as_str())])
        .stdin(std::fs::File::open(&keys).unwrap())
        .stdout(std::fs::File::create(p.dir.join("screen")).unwrap())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + Duration::from_secs(60);
    let status = loop {
        if let Some(status) = session.try_wait().unwrap() {
            break status;
        }
        if Instant::now() > deadline {
            session.kill().unwrap();
            panic!("{shell} did not finish");
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let screen =
        String::from_utf8_lossy(&std::fs::read(p.dir.join("screen")).unwrap()).into_owned();
    assert!(
        status.success(),
        "this test needs {shell} and util-linux script installed: {status}\n{screen}"
    );
    let results = p.read("results");
    let lines: Vec<_> = results.lines().collect();
    assert_eq!(lines.len(), cases.len(), "{shell}: {results}\n{screen}");
    for ((typed, expected), line) in cases.iter().zip(lines) {
        // Zsh drops a directory's trailing slash on Enter.
        assert_eq!(
            line.trim_end_matches('/'),
            expected.trim_end_matches('/'),
            "{shell}: {typed:?}"
        );
    }
    assert!(!p.dir.join("executed").exists() && !p.dir.join("injected").exists());
}

#[test]
fn bash_completes_commands_flags_and_config_names() {
    press_tab(
        "bash",
        "bash --noprofile --norc -i",
        "goodflows() { echo \"$*\" >> results; }",
    );
}

#[test]
fn zsh_completes_commands_flags_and_config_names() {
    // Without -u, compinit asks about group-writable system directories, such
    // as those on GitHub's runners, and takes the next key as the answer.
    press_tab(
        "zsh",
        "zsh -fi",
        "autoload -Uz compinit; compinit -u -D; goodflows() { echo \"$*\" >> results; }",
    );
}

#[test]
fn fish_completes_commands_flags_and_config_names() {
    press_tab(
        "fish",
        "fish --no-config -i",
        "function goodflows; echo $argv >> results; end",
    );
}

#[test]
fn completion_stays_silent_without_a_readable_config() {
    let p = Project::new(CONFIG);
    std::fs::write(p.dir.join("broken.toml"), "[[incomplete").unwrap();
    let fifo = std::ffi::CString::new(p.dir.join("blocked.toml").to_str().unwrap()).unwrap();
    // SAFETY: fifo is a valid NUL-terminated path.
    assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o600) }, 0);
    for config in ["missing.toml", "broken.toml", "blocked.toml"] {
        let output = p.run(&["__complete", "pos", "", "run", "--config", config]);
        success(&output);
        assert!(
            output.stdout.is_empty() && output.stderr.is_empty(),
            "{config}"
        );
    }
    // A job name that is shell syntax is never offered.
    let output = p.run(&["__complete", "jobs", "", "run"]);
    assert_eq!(stdout(&output), "build\n");
    let output = p.run(&["completions", "unknown"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
}
