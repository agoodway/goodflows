#![allow(dead_code)]

use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT: AtomicU64 = AtomicU64::new(0);

/// Variables goodflows reads run links from. An Amp session or PR CI sets
/// some of them, and they must not add `links` to records tests compare.
pub const LINK_VARIABLES: [&str; 7] = [
    "AMP_CURRENT_THREAD_ID",
    "AMP_THREAD_ID",
    "AMP_URL",
    "GOODFLOWS_TICKETS",
    "GOODFLOWS_THREAD_URLS",
    "GITHUB_HEAD_REF",
    "GITHUB_BASE_REF",
];

pub struct Project {
    pub dir: PathBuf,
}

impl Project {
    pub fn new(config: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "goodflows test {} {}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        // Resolve symlinked temp dirs (macOS /var -> /private/var) so paths the
        // CLI prints compare equal to paths the tests build.
        let dir = std::fs::canonicalize(&dir).unwrap();
        std::fs::write(dir.join("goodflows.toml"), config).unwrap();
        Self { dir }
    }

    pub fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_goodflows"));
        command.current_dir(&self.dir).env("NO_COLOR", "1");
        // Tests must never reach a real reporting endpoint through inherited variables.
        for name in [
            "GOODFLOWS_URL",
            "GOODFLOWS_API_KEY",
            "GOODFLOWS_RUN_ID",
            "GOODFLOWS_REPORT_DIR",
            // A project from the caller, and CI variables that decide whether
            // goodflows.local.toml applies, must not leak into tests.
            "GOODFLOWS_PROJECT",
            "CI",
            "GITHUB_ACTIONS",
        ]
        .into_iter()
        .chain(LINK_VARIABLES)
        {
            command.env_remove(name);
        }
        command
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.command().args(args).output().unwrap()
    }

    /// Write the repo and local config layers beside `goodflows.toml`;
    /// `None` removes the layer.
    pub fn write_layers(&self, repo: Option<&str>, local: Option<&str>) {
        for (name, text) in [
            ("goodflows.repo.toml", repo),
            ("goodflows.local.toml", local),
        ] {
            let path = self.dir.join(name);
            match text {
                Some(text) => std::fs::write(path, text).unwrap(),
                None => {
                    let _ = std::fs::remove_file(path);
                }
            }
        }
    }

    pub fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.dir.join(path)).unwrap()
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

pub fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

pub fn success(output: &Output) {
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        stdout(output),
        stderr(output)
    );
}

/// A Git repository for `goodflows skills run`. goodflows finds only Git on
/// `PATH`, so an operation that needs Python or any other tool fails.
pub struct SkillRepo {
    pub project: Project,
    pub tools: tempfile::TempDir,
    /// Extra variables for every goodflows command.
    pub env: Vec<(&'static str, String)>,
}

impl SkillRepo {
    pub fn new() -> Self {
        let project = Project::new("");
        std::fs::remove_file(project.dir.join("goodflows.toml")).unwrap();
        let tools = tempfile::tempdir().unwrap();
        let git = Command::new("sh")
            .args(["-c", "command -v git"])
            .output()
            .unwrap();
        std::os::unix::fs::symlink(stdout(&git).trim(), tools.path().join("git")).unwrap();
        let repo = Self {
            project,
            tools,
            env: vec![],
        };
        repo.git(&["init", "-q", "-b", "main"]);
        repo.git(&["config", "user.name", "Test"]);
        repo.git(&["config", "user.email", "test@example.invalid"]);
        repo
    }

    pub fn path(&self, name: impl AsRef<std::path::Path>) -> PathBuf {
        self.project.dir.join(name)
    }

    pub fn write(&self, name: impl AsRef<std::path::Path>, text: impl AsRef<[u8]>) {
        let path = self.path(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    pub fn append(&self, name: impl AsRef<std::path::Path>, text: &str) {
        let path = self.path(name);
        let old = std::fs::read_to_string(&path).unwrap();
        std::fs::write(path, old + text).unwrap();
    }

    pub fn read(&self, name: impl AsRef<std::path::Path>) -> String {
        std::fs::read_to_string(self.path(name)).unwrap()
    }

    pub fn json(&self, name: impl AsRef<std::path::Path>) -> serde_json::Value {
        serde_json::from_str(&self.read(name)).unwrap()
    }

    pub fn git(&self, args: &[&str]) -> String {
        let output = Command::new("git")
            .args(args)
            .current_dir(&self.project.dir)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .output()
            .unwrap();
        success(&output);
        stdout(&output)
    }

    pub fn commit(&self) {
        self.git(&["add", "."]);
        self.git(&["commit", "-qm", "fixture"]);
    }

    pub fn head(&self) -> String {
        self.git(&["rev-parse", "HEAD"]).trim().to_owned()
    }

    pub fn command(&self) -> Command {
        let mut command = self.project.command();
        command
            .env("PATH", self.tools.path())
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .envs(self.env.iter().map(|(key, value)| (key, value)));
        command
    }

    /// Run a goodflows command that must succeed.
    pub fn goodflows(&self, args: &[&str]) -> String {
        let output = self.command().args(args).output().unwrap();
        success(&output);
        stdout(&output)
    }

    /// Send one request to `goodflows skills run OPERATION --json`.
    pub fn skill(&self, operation: &str, request: &serde_json::Value) -> Output {
        use std::io::Write;
        let mut child = self
            .command()
            .args(["skills", "run", operation, "--json"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(request.to_string().as_bytes()).unwrap();
        drop(stdin);
        child.wait_with_output().unwrap()
    }
}

/// `base` with the fields of `extra` added or replaced.
pub fn with(base: &serde_json::Value, extra: serde_json::Value) -> serde_json::Value {
    let mut base = base.clone();
    for (key, value) in extra.as_object().unwrap() {
        base[key] = value.clone();
    }
    base
}

/// Minimal threaded HTTP/1.1 server for reporting tests. One request per connection.
pub mod mock {
    use std::collections::HashMap;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::time::Duration;

    #[derive(Clone, Debug)]
    pub struct Request {
        pub method: String,
        pub path: String,
        pub headers: HashMap<String, String>,
        pub body: Vec<u8>,
    }

    impl Request {
        pub fn json(&self) -> serde_json::Value {
            serde_json::from_slice(&self.body).unwrap()
        }
    }

    pub enum Reply {
        Raw(String),
        Status(u16, Vec<(String, String)>, String),
        /// Close one byte short of the announced Content-Length.
        Truncated(u16, Vec<(String, String)>, String),
        /// A binary body, such as an archive.
        Bytes(u16, Vec<u8>),
        /// A binary body with extra headers, such as a `206` part.
        BytesWith(u16, Vec<(String, String)>, Vec<u8>),
        Hang(Duration),
        /// A 200 announcing the whole body that sends only its first half,
        /// then stalls for the duration.
        Stall(Vec<u8>, Duration),
        Close,
    }

    type Handler = dyn Fn(&Request, usize) -> Reply + Send + Sync;

    pub struct Mock {
        pub url: String,
        pub requests: Arc<Mutex<Vec<Request>>>,
        pub connections: Arc<Mutex<usize>>,
    }

    impl Mock {
        pub fn start(handler: impl Fn(&Request, usize) -> Reply + Send + Sync + 'static) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}", listener.local_addr().unwrap());
            let requests = Arc::new(Mutex::new(Vec::new()));
            let connections = Arc::new(Mutex::new(0));
            let handler: Arc<Handler> = Arc::new(handler);
            let (log, count) = (requests.clone(), connections.clone());
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else { break };
                    *count.lock().unwrap() += 1;
                    let (log, handler) = (log.clone(), handler.clone());
                    std::thread::spawn(move || {
                        let Some(request) = read(&mut stream) else {
                            return;
                        };
                        let index = {
                            let mut log = log.lock().unwrap();
                            log.push(request.clone());
                            log.len() - 1
                        };
                        let reply = handler(&request, index);
                        let truncated = matches!(reply, Reply::Truncated(..));
                        match reply {
                            Reply::Raw(response) => {
                                let _ = stream.write_all(response.as_bytes());
                            }
                            Reply::Status(code, headers, body)
                            | Reply::Truncated(code, headers, body) => {
                                let mut head = format!(
                                    "HTTP/1.1 {code} Mock\r\nContent-Length: {}\r\nConnection: close\r\n",
                                    body.len() + usize::from(truncated)
                                );
                                for (k, v) in headers {
                                    head.push_str(&format!("{k}: {v}\r\n"));
                                }
                                let _ = write!(stream, "{head}\r\n{body}");
                            }
                            Reply::Bytes(code, body) => {
                                let _ = write!(
                                    stream,
                                    "HTTP/1.1 {code} Mock\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    body.len()
                                );
                                let _ = stream.write_all(&body);
                            }
                            Reply::BytesWith(code, headers, body) => {
                                let mut head = format!(
                                    "HTTP/1.1 {code} Mock\r\nContent-Length: {}\r\nConnection: close\r\n",
                                    body.len()
                                );
                                for (k, v) in headers {
                                    head.push_str(&format!("{k}: {v}\r\n"));
                                }
                                let _ = write!(stream, "{head}\r\n");
                                let _ = stream.write_all(&body);
                            }
                            Reply::Hang(duration) => std::thread::sleep(duration),
                            Reply::Stall(body, duration) => {
                                let _ = write!(
                                    stream,
                                    "HTTP/1.1 200 Mock\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                                    body.len()
                                );
                                let _ = stream.write_all(&body[..body.len() / 2]);
                                let _ = stream.flush();
                                std::thread::sleep(duration);
                            }
                            Reply::Close => {}
                        }
                    });
                }
            });
            Self {
                url,
                requests,
                connections,
            }
        }

        /// Emulates the server's idempotent store: 201 new, 200 exact retry,
        /// 409 different payload, for test reports and run records.
        pub fn store() -> Self {
            let rows: Mutex<HashMap<String, (Vec<u8>, String)>> = Mutex::new(HashMap::new());
            let next = Mutex::new(0u32);
            Self::start(move |request, _| store_reply(&rows, &next, request))
        }

        pub fn requests(&self) -> Vec<Request> {
            self.requests.lock().unwrap().clone()
        }

        pub fn connections(&self) -> usize {
            *self.connections.lock().unwrap()
        }
    }

    pub fn store_reply(
        rows: &Mutex<HashMap<String, (Vec<u8>, String)>>,
        next: &Mutex<u32>,
        request: &Request,
    ) -> Reply {
        let body = request.json();
        let run_record = request.path.ends_with("/workflow-runs");
        let report_id = if run_record {
            body["run_id"].as_str().unwrap().to_owned()
        } else {
            body["report"]["report_id"].as_str().unwrap().to_owned()
        };
        let key = if run_record {
            format!("{}|{report_id}", request.path)
        } else {
            format!(
                "{}|{}|{}|{}",
                request.path, body["workflow_run_id"], body["job"], report_id
            )
        };
        let mut rows = rows.lock().unwrap();
        let (code, id, duplicate) = match rows.get(&key) {
            Some((stored, id)) if stored == &request.body => (200, id.clone(), true),
            Some(_) => {
                return Reply::Status(409, vec![], r#"{"errors":{"detail":"conflict"}}"#.into())
            }
            None => {
                let mut next = next.lock().unwrap();
                *next += 1;
                let id = format!("00000000-0000-4000-8000-{:012}", *next);
                rows.insert(key, (request.body.clone(), id.clone()));
                (201, id, false)
            }
        };
        let body = if run_record {
            run_ack(&id, &report_id, duplicate)
        } else {
            ack(&id, &report_id, duplicate)
        };
        Reply::Status(code, vec![], body)
    }

    /// A `workflow-runs` acknowledgement.
    pub fn run_ack(id: &str, run_id: &str, duplicate: bool) -> String {
        format!(r#"{{"data":{{"id":"{id}","run_id":"{run_id}","duplicate":{duplicate}}}}}"#)
    }

    pub fn ack(id: &str, report_id: &str, duplicate: bool) -> String {
        format!(
            r#"{{"data":{{"id":"{id}","report_id":"{report_id}","status":"complete","duplicate":{duplicate}}}}}"#
        )
    }

    fn read(stream: &mut std::net::TcpStream) -> Option<Request> {
        let mut reader = BufReader::new(stream.try_clone().ok()?);
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let mut parts = line.split_whitespace();
        let method = parts.next()?.to_owned();
        let path = parts.next()?.to_owned();
        let mut headers = HashMap::new();
        loop {
            let mut header = String::new();
            reader.read_line(&mut header).ok()?;
            let header = header.trim_end();
            if header.is_empty() {
                break;
            }
            let (key, value) = header.split_once(':')?;
            headers.insert(key.trim().to_ascii_lowercase(), value.trim().to_owned());
        }
        let length = headers
            .get("content-length")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let mut body = vec![0; length];
        reader.read_exact(&mut body).ok()?;
        Some(Request {
            method,
            path,
            headers,
            body,
        })
    }
}

/// One complete synthetic `test-timings/1` report as JSONL: one group holding
/// a test inside a describe path, with runner metadata in `meta`.
pub fn timing_report(report_id: &str, partition: Option<&str>) -> String {
    let partition = serde_json::json!(partition);
    let group = serde_json::json!({"group":"MyTest","file":"test/my_test.exs","execution_id":1,"started_offset_us":2});
    let test = serde_json::json!({"group":"MyTest","path":["math"],"name":"test works","file":"test/my_test.exs",
        "line":3,"execution_id":1,"started_offset_us":5});
    let record = |event: &str, offset: u64, core: &serde_json::Value, extra: serde_json::Value| {
        let mut record = serde_json::json!({"event":event,"suite_id":"suite-1","report_id":report_id,
            "received_offset_us":offset});
        for fields in [core, &extra] {
            for (key, value) in fields.as_object().unwrap() {
                record[key] = value.clone();
            }
        }
        record
    };
    let none = serde_json::json!({});
    [
        record("suite_started", 0, &none, serde_json::json!({"format":"test-timings/1",
            "started_at":"2026-11-01T00:00:00Z","runner":{"name":"exunit","version":"1.18.0"},
            "partition":partition,"partition_count":3,"seed":1,"filters":{"include":[],"exclude":[]},
            "meta":{"elixir_version":"1.18.0","otp_release":"27","max_cases":2,"schedulers":2}})),
        record("group_started", 2, &group, serde_json::json!({"meta":{"async":true}})),
        record("test_started", 5, &test, serde_json::json!({"meta":{"async":true}})),
        record("test_finished", 10, &test, serde_json::json!({"duration_us":42,"outcome":"passed"})),
        record("group_finished", 60, &group, serde_json::json!({"duration_us":50,"outcome":"passed",
            "counts":{"passed":1}})),
        record("suite_finished", 99, &none, serde_json::json!({"aborted":false,"unfinished_tests":0,
            "unfinished_groups":0,"counts":{"passed":1},"duration_us":100,
            "meta":{"run_us":100,"async_us":60,"sync_us":40,"load_us":null,"total_us":100}})),
    ]
    .iter()
    .map(|r| format!("{r}\n"))
    .collect()
}

pub fn events(output: &Output) -> Vec<serde_json::Value> {
    stdout(output)
        .lines()
        .map(|line| {
            let event: serde_json::Value = serde_json::from_str(line)
                .unwrap_or_else(|e| panic!("invalid JSON line {line:?}: {e}"));
            assert_eq!(event["schema_version"], 1);
            event
        })
        .collect()
}

/// Recursively list regular files under a directory.
pub fn files_under(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let kind = entry.file_type().unwrap();
            if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file() {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

/// Whether a name is a run stem: `YYYYMMDDTHHMMSSZ-<lowercase uuid>`.
pub fn is_stem(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 53
        && b[..8].iter().all(u8::is_ascii_digit)
        && b[8] == b'T'
        && b[9..15].iter().all(u8::is_ascii_digit)
        && b[15] == b'Z'
        && b[16] == b'-'
        && name[17..]
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c) || c == b'-')
}

/// Log run directories (stem-named directories, never history files) directly
/// under `dir`, oldest first, as absolute paths.
pub fn run_dirs(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut dirs: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().unwrap().is_dir())
        .map(|e| e.path())
        .filter(|p| is_stem(p.file_name().unwrap().to_str().unwrap_or_default()))
        .collect();
    dirs.sort();
    dirs
}

/// The single log run directory directly under `dir`, as an absolute path.
/// Panics unless there is exactly one.
pub fn run_dir(dir: &std::path::Path) -> PathBuf {
    let dirs = run_dirs(dir);
    assert_eq!(
        dirs.len(),
        1,
        "expected one run directory in {}: {dirs:?}",
        dir.display()
    );
    dirs.into_iter().next().unwrap()
}

/// Log file names in a run directory, excluding the run's lock file.
pub fn log_names(dir: &std::path::Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|name| name != ".goodflows.lock")
        .collect();
    names.sort();
    names
}

/// A `git` first on `PATH` that appends each call's arguments to `git.log`
/// in `dir`, then runs the real git. With `stall`, the links scan's shallow
/// check first sleeps that many seconds, past the scan's timeout. Returns
/// the `PATH` to run with.
pub fn fake_git(dir: &std::path::Path, stall: Option<u32>) -> String {
    let real = Command::new("sh")
        .args(["-c", "command -v git"])
        .output()
        .unwrap();
    let real = String::from_utf8(real.stdout).unwrap().trim().to_owned();
    let bin = dir.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    // The sleep holds no pipe, so it never delays the caller's output.
    let stall = stall.map_or(String::new(), |secs| {
        format!(
            "case \"$*\" in *--is-shallow-repository*) \
             sleep {secs} </dev/null >/dev/null 2>&1;; esac\n"
        )
    });
    let script = bin.join("git");
    std::fs::write(
        &script,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\n{stall}exec '{real}' \"$@\"\n",
            dir.join("git.log").display()
        ),
    )
    .unwrap();
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
    format!("{}:{}", bin.display(), std::env::var("PATH").unwrap())
}

/// The scans for links in [`fake_git`]'s log: each starts with the shallow
/// check.
pub fn link_scans(dir: &std::path::Path) -> usize {
    std::fs::read_to_string(dir.join("git.log"))
        .unwrap_or_default()
        .lines()
        .filter(|line| line.contains("--is-shallow-repository"))
        .count()
}
