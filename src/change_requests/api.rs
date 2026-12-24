//! The change request API client: one request per call, no retries, with the
//! `[reporting]` project, URL and key that `history` uses.
//!
//! Responses are untrusted. A failure names the command, the HTTP status and
//! the server's error body (bounded and escaped), which the server never
//! fills with submitted values; it never names the URL or the key. A secret
//! the caller sends, such as a webhook URL, is replaced in that body first.

use crate::config::Reporting;
use crate::reporting::publish::{self, Credentials};
use anyhow::{anyhow, bail, Result};
use reqwest::{header, Method, StatusCode, Url};
use serde_json::Value;
use std::time::Duration;
use tokio::sync::watch;

const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
/// Longest server error body quoted in a failure message.
const MAX_ERROR_BYTES: usize = 2048;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// The whole exchange; long enough for a 16 MiB Git facts body and a
/// 30-second event long-poll.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

pub enum Body {
    None,
    Json(Value),
    Markdown(Vec<u8>),
}

pub struct Api {
    target: publish::Target,
    client: reqwest::Client,
    /// The command named in failures, such as `cr open`.
    command: String,
    cancel: watch::Receiver<Option<i32>>,
    token_env: String,
    url_env: String,
    /// A secret the caller sent, such as a webhook URL, and the fixed text
    /// that replaces it in every failure message.
    redact: Option<(String, &'static str)>,
}

impl Api {
    pub fn new(
        reporting: Option<&Reporting>,
        command: &str,
        cancel: watch::Receiver<Option<i32>>,
    ) -> Result<Self> {
        let Some(reporting) = reporting else {
            bail!("{command} requires a top-level [reporting] block naming the project; add [reporting] with project = \"<slug>\" to the config");
        };
        let read = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        let key = read(&reporting.token_env);
        if key.is_some() {
            crate::reporting::protect_process();
        }
        let target = match publish::resolve(
            read(&reporting.url_env).as_deref(),
            key.as_deref(),
            reporting.project(),
        ) {
            Credentials::Ready(target) => target,
            Credentials::Missing => bail!(
                "{command} requires {} and {} to be set (reporting url_env and token_env)",
                reporting.url_env,
                reporting.token_env
            ),
            Credentials::InvalidUrl => bail!(
                "{} must be an origin-only https URL (http only for loopback)",
                reporting.url_env
            ),
            Credentials::InvalidProject => bail!("reporting project is not a valid slug"),
            Credentials::ProjectUnset => {
                return Err(reporting.require_project(command).unwrap_err())
            }
        };
        let client = target
            .client(CONNECT_TIMEOUT)
            .map_err(|_| anyhow!("{command} failed: could not create an HTTP client"))?;
        Ok(Self {
            target,
            client,
            command: command.to_owned(),
            cancel,
            token_env: reporting.token_env.clone(),
            url_env: reporting.url_env.clone(),
            redact: None,
        })
    }

    /// Replace every occurrence of `secret` in failure messages with
    /// `placeholder`, as sent and as JSON escapes it, before the server's
    /// body is bounded and escaped.
    pub fn redact(&mut self, secret: &str, placeholder: &'static str) {
        self.redact = Some((secret.to_owned(), placeholder));
    }

    /// The variable holding the API key, which git child processes never get.
    pub fn token_env(&self) -> &str {
        &self.token_env
    }

    /// The variable holding the server URL.
    pub fn url_env(&self) -> &str {
        &self.url_env
    }

    /// The `[reporting]` project's slug.
    pub fn project(&self) -> &str {
        self.target.project()
    }

    /// The command named in failures.
    pub fn command(&self) -> &str {
        &self.command
    }

    pub fn cancel(&self) -> watch::Receiver<Option<i32>> {
        self.cancel.clone()
    }

    /// `/api/v1/projects/<project>/<segments...>`, each segment escaped.
    fn url(&self, segments: &[&str], query: &[(&str, String)]) -> Url {
        let mut url = self.target.api("/api/v1/projects/");
        url.path_segments_mut()
            .expect("an https or loopback http URL has path segments")
            .pop_if_empty()
            .push(self.target.project())
            .extend(segments);
        if !query.is_empty() {
            url.query_pairs_mut()
                .extend_pairs(query.iter().map(|(k, v)| (*k, v.as_str())));
        }
        url
    }

    /// Whether the server's `/api/v1/openapi` describes `method` on a path
    /// ending in `suffix`, such as `post` on `/review/reapply`. A `404` for
    /// the document itself is a server that describes no route.
    pub async fn describes(&self, method: &str, suffix: &str) -> Result<bool> {
        let url = self.target.api("/api/v1/openapi");
        // A server that does not serve the document at all describes nothing.
        let spec = match self.json(self.exchange(Method::GET, url, Body::None).await?) {
            Ok((_, spec)) => spec,
            Err(e)
                if e.downcast_ref::<HttpError>()
                    .is_some_and(|e| e.status == 404) =>
            {
                return Ok(false)
            }
            Err(e) => return Err(e),
        };
        Ok(spec["paths"].as_object().is_some_and(|paths| {
            paths
                .iter()
                .any(|(path, ops)| path.ends_with(suffix) && ops.get(method).is_some())
        }))
    }

    pub async fn get(&self, segments: &[&str], query: &[(&str, String)]) -> Result<Value> {
        Ok(self.send(Method::GET, segments, query, Body::None).await?.1)
    }

    pub async fn post(&self, segments: &[&str], body: Body) -> Result<Value> {
        Ok(self.send(Method::POST, segments, &[], body).await?.1)
    }

    /// One request. A `2xx` returns its status and JSON body (`Null` when
    /// empty); anything else fails with an [`HttpError`].
    pub async fn send(
        &self,
        method: Method,
        segments: &[&str],
        query: &[(&str, String)],
        body: Body,
    ) -> Result<(u16, Value)> {
        let answer = self
            .exchange(method, self.url(segments, query), body)
            .await?;
        self.json(answer)
    }

    /// A `2xx` answer's status and JSON body; anything else fails with an
    /// [`HttpError`].
    fn json(&self, answer: Answer) -> Result<(u16, Value)> {
        if answer.status.is_success() {
            let command = &self.command;
            return answer
                .body
                .map(|body| (answer.status.as_u16(), body))
                .ok_or_else(|| anyhow!("{command} failed: the server's response is not JSON"));
        }
        Err(self.failure(answer))
    }

    /// The URL a `GET` of an artifact download route redirects to, which
    /// must be `https`, or `http` on a loopback host. The redirect is not
    /// followed here, so the key never reaches it. A redirect to any other
    /// link fails as `redirect not followed` naming `what`, the artifact
    /// being downloaded, without the link or the body. A `2xx` answer fails
    /// saying the server answered without a redirect, naming `what`, without
    /// the body. Any other answer fails as [`Api::send`] fails.
    pub async fn redirect(&self, segments: &[&str], what: &str) -> Result<Url> {
        let url = self.url(segments, &[]);
        let mut answer = self.exchange(Method::GET, url.clone(), Body::None).await?;
        if answer.status.is_redirection() {
            let target = answer
                .location
                .take()
                .and_then(|l| url.join(&l).ok())
                .filter(presigned);
            if let Some(target) = target {
                return Ok(target);
            }
            bail!(
                "{} failed: redirect not followed (HTTP {}) downloading {what}: the server's link is missing or not https or http on a loopback host, so nothing was written; check the GoodFlows server's object store settings and run the command again",
                self.command,
                answer.status.as_u16()
            );
        }
        if answer.status.is_success() {
            bail!(
                "{} failed: the server answered HTTP {} without a redirect downloading {what}, so nothing was written; check that GOODFLOWS_URL points at a GoodFlows server and run the command again",
                self.command,
                answer.status.as_u16()
            );
        }
        Err(self.failure(answer))
    }

    fn failure(&self, answer: Answer) -> anyhow::Error {
        let body = answer.body.unwrap_or(Value::Null);
        let hint = (answer.status == StatusCode::UNAUTHORIZED)
            .then(|| stale_key_hint(&self.token_env, self.target.key()))
            .flatten();
        HttpError {
            message: http_error(&self.command, answer.status, &body, self.redact.as_ref()),
            hint,
            status: answer.status.as_u16(),
            body,
            retry_after: answer.retry_after,
        }
        .into()
    }

    /// Sends one request and reads its answer, which may be any status.
    async fn exchange(&self, method: Method, url: Url, body: Body) -> Result<Answer> {
        let command = &self.command;
        let mut request = self
            .client
            .request(method, url)
            .header(header::ACCEPT, "application/json")
            .bearer_auth(self.target.key());
        request = match body {
            Body::None => request,
            Body::Json(value) => request
                .header(header::CONTENT_TYPE, "application/json")
                .body(serde_json::to_vec(&value)?),
            Body::Markdown(bytes) => request
                .header(header::CONTENT_TYPE, "text/markdown; charset=utf-8")
                .body(bytes),
        };
        let exchange = async {
            let mut response = request.send().await?;
            let status = response.status();
            let header = |name| {
                response
                    .headers()
                    .get(name)
                    .and_then(|v: &header::HeaderValue| v.to_str().ok())
                    .map(str::to_owned)
            };
            let retry_after =
                header(header::RETRY_AFTER).and_then(|v| v.trim().parse::<u64>().ok());
            let location = header(header::LOCATION);
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await? {
                if bytes.len() + chunk.len() > MAX_RESPONSE_BYTES {
                    return Ok((status, retry_after, location, None));
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok::<_, reqwest::Error>((status, retry_after, location, Some(bytes)))
        };
        let mut cancel = self.cancel.clone();
        let result = tokio::select! {
            biased;
            _ = cancel.wait_for(Option::is_some) => bail!("{command} interrupted"),
            result = tokio::time::timeout(REQUEST_TIMEOUT, exchange) => result,
        };
        let (status, retry_after, location, bytes) = match result {
            Err(_) => bail!("{command} failed: timed out"),
            Ok(Err(error)) if error.is_timeout() => bail!("{command} failed: timed out"),
            Ok(Err(_)) => bail!("{command} failed: could not reach the server"),
            Ok(Ok(parts)) => parts,
        };
        let Some(bytes) = bytes else {
            bail!("{command} failed: the response exceeds 16 MiB");
        };
        let body = if bytes.is_empty() {
            Some(Value::Null)
        } else {
            serde_json::from_slice(&bytes).ok()
        };
        Ok(Answer {
            status,
            retry_after,
            location,
            body,
        })
    }
}

/// A response of any status.
struct Answer {
    status: StatusCode,
    retry_after: Option<u64>,
    location: Option<String>,
    /// The JSON body, `Null` when empty, `None` when it is not JSON.
    body: Option<Value>,
}

/// Whether a presigned link may be used: `https`, or `http` on a loopback
/// host, the rule `GOODFLOWS_URL` follows.
pub fn presigned(url: &Url) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => url.host_str().is_some_and(|h| {
            h.eq_ignore_ascii_case("localhost")
                || h.trim_matches(['[', ']'])
                    .parse::<std::net::IpAddr>()
                    .is_ok_and(|ip| ip.is_loopback())
        }),
        _ => false,
    }
}

/// A non-`2xx` response. Callers downcast to it to act on the status or
/// the parsed body; its message is the generic failure.
#[derive(Debug)]
pub struct HttpError {
    pub status: u16,
    /// The parsed body, `Null` when empty or not JSON. Untrusted.
    pub body: Value,
    /// The `retry-after` header in seconds, when it is one.
    pub retry_after: Option<u64>,
    /// What to do next, reported apart from the message.
    pub hint: Option<String>,
    message: String,
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for HttpError {}

impl HttpError {
    /// The failure's HTTP error, when it is one with this status.
    pub fn of(error: &anyhow::Error, status: u16) -> Option<&HttpError> {
        error
            .downcast_ref::<HttpError>()
            .filter(|e| e.status == status)
    }
}

/// Replaces a `409` failure with `explain`'s message when it recognizes
/// the server's `errors` object; any other failure stays as it is.
pub fn explain_conflict(
    error: anyhow::Error,
    explain: impl FnOnce(&Value) -> Option<String>,
) -> anyhow::Error {
    match HttpError::of(&error, 409).and_then(|e| explain(&e.body["errors"])) {
        Some(message) => anyhow!(message),
        None => error,
    }
}

/// A value from a server body for a message: bounded and escaped.
pub fn quoted(value: &Value) -> String {
    let text = match value {
        Value::String(s) => s.clone(),
        Value::Null => "unknown".to_owned(),
        other => other.to_string(),
    };
    let mut end = text.len().min(256);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    crate::output::visible(&text[..end]).into_owned()
}

/// The failure message: the command, the status, and the server's body,
/// with `redact`'s secret replaced by its placeholder.
fn http_error(
    command: &str,
    status: StatusCode,
    body: &Value,
    redact: Option<&(String, &'static str)>,
) -> String {
    let code = status.as_u16();
    let reason = match code {
        300..=399 => "redirect not followed",
        400 => "bad request",
        401 => "unauthorized",
        403 => "forbidden",
        404 => "not found",
        406 => "not acceptable",
        409 => "conflict",
        410 => "gone",
        413 => "body too large",
        415 => "unsupported media type",
        422 => "request rejected",
        500..=599 => "server error",
        _ => "unexpected response",
    };
    let mut message = format!("{command} failed: {reason} (HTTP {code})");
    if !body.is_null() {
        let mut detail = body.to_string();
        if let Some((secret, placeholder)) = redact.filter(|(s, _)| !s.is_empty()) {
            let json = Value::String(secret.clone()).to_string();
            let escaped = &json[1..json.len() - 1];
            detail = detail
                .replace(escaped, placeholder)
                .replace(secret.as_str(), placeholder);
        }
        if detail.len() > MAX_ERROR_BYTES {
            let mut end = MAX_ERROR_BYTES;
            while !detail.is_char_boundary(end) {
                end -= 1;
            }
            detail.truncate(end);
            detail.push('…');
        }
        message.push_str(": ");
        message.push_str(&crate::output::visible(&detail));
    }
    message
}

/// After a `401`: when `~/.env` assigns `token_env` a different non-empty
/// key from `key`, the key was most likely rotated after this process's
/// environment was loaded. Names the variable, never either key.
fn stale_key_hint(token_env: &str, key: &str) -> Option<String> {
    let home = std::env::var_os("HOME").filter(|h| !h.is_empty())?;
    let path = std::path::Path::new(&home).join(".env");
    // A FIFO or device could block or never end; only a small file is read.
    let meta = std::fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > MAX_ENV_FILE_BYTES {
        return None;
    }
    let text = std::fs::read_to_string(&path).ok()?;
    let stored = env_file_value(&text, token_env)?;
    (stored != key).then(|| format!(
        "~/.env holds a different {token_env} from the one this command sent, so the key was probably rotated after this shell started; in an Amp orb run `amp orb restart-processes`, or `source ~/.env` in this shell, then try again"
    ))
}

const MAX_ENV_FILE_BYTES: u64 = 1024 * 1024;

/// The value the last `NAME=` or `export NAME=` line gives `name` in a
/// shell env file, parsed and never run. `None` when there is none, it is
/// empty, or it needs expansion (`$` or a backtick outside single quotes).
fn env_file_value(text: &str, name: &str) -> Option<String> {
    let mut value = None;
    for line in text.lines() {
        let line = line.trim_start();
        let line = line
            .strip_prefix("export ")
            .map_or(line, |rest| rest.trim_start());
        if let Some(raw) = line.strip_prefix(name).and_then(|r| r.strip_prefix('=')) {
            value = Some(shell_word(raw));
        }
    }
    value.flatten().filter(|v| !v.is_empty())
}

/// The first shell word of `raw` with its quoting removed: single quotes
/// are literal, double quotes and bare text take backslash escapes, and
/// unquoted whitespace ends it. `None` when it needs expansion.
fn shell_word(raw: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = raw.chars();
    while let Some(c) = chars.next() {
        match c {
            '\'' => loop {
                match chars.next()? {
                    '\'' => break,
                    c => out.push(c),
                }
            },
            '"' => loop {
                match chars.next()? {
                    '"' => break,
                    '\\' => match chars.next()? {
                        c @ ('$' | '`' | '"' | '\\') => out.push(c),
                        c => out.extend(['\\', c]),
                    },
                    '$' | '`' => return None,
                    c => out.push(c),
                }
            },
            '\\' => out.extend(chars.next()),
            '$' | '`' => return None,
            c if c.is_whitespace() => break,
            c => out.push(c),
        }
    }
    Some(out)
}

/// The `data` of a response, which every documented response has.
pub fn data(mut body: Value, command: &str) -> Result<Value> {
    match body.get_mut("data") {
        Some(data) if !data.is_null() => Ok(data.take()),
        _ => bail!("{command} failed: the server's response has no data"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn failures_quote_the_server_error_escaped_and_bounded() {
        let error = http_error(
            "cr claims",
            StatusCode::UNPROCESSABLE_ENTITY,
            &json!({"errors": {"head": ["does not match\u{1b}[2J"]}}),
            None,
        );
        assert_eq!(
            error,
            r#"cr claims failed: request rejected (HTTP 422): {"errors":{"head":["does not match\u001b[2J"]}}"#
        );
        let long = http_error(
            "cr open",
            StatusCode::CONFLICT,
            &json!("é".repeat(3000)),
            None,
        );
        assert!(long.ends_with('…'));
        assert!(long.len() < MAX_ERROR_BYTES + 100);
        let empty = http_error("cr ready", StatusCode::NOT_FOUND, &Value::Null, None);
        assert_eq!(empty, "cr ready failed: not found (HTTP 404)");
    }

    #[test]
    fn env_files_are_read_as_the_shell_reads_them() {
        let text = "KEY=first\n  export KEY='a b'\\''c'\nMY_KEY=other\nKEY_X=x\n# KEY=comment\n";
        assert_eq!(env_file_value(text, "KEY").as_deref(), Some("a b'c"));
        assert_eq!(
            env_file_value("KEY=\"x\\\"y\"", "KEY").as_deref(),
            Some("x\"y")
        );
        assert_eq!(env_file_value("KEY=''\n", "KEY"), None);
        assert_eq!(env_file_value("XKEY=1\n", "KEY"), None);
        assert_eq!(
            env_file_value("KEY=abc # note\n", "KEY").as_deref(),
            Some("abc")
        );
        assert_eq!(env_file_value("KEY=$OTHER\n", "KEY"), None);
        assert_eq!(env_file_value("KEY=\"a$B\"\n", "KEY"), None);
        assert_eq!(env_file_value("KEY='a$B'\n", "KEY").as_deref(), Some("a$B"));
        assert_eq!(env_file_value("KEY=a`b`\n", "KEY"), None);
        assert_eq!(env_file_value("KEY='abc\n", "KEY"), None);
        assert_eq!(env_file_value("KEY=a\\ b\n", "KEY").as_deref(), Some("a b"));
        assert_eq!(
            env_file_value(r#"KEY="a\b\$c""#, "KEY").as_deref(),
            Some(r"a\b$c")
        );
    }

    #[test]
    fn presigned_links_are_https_or_http_on_a_loopback_host() {
        let allowed = |url: &str| presigned(&Url::parse(url).unwrap());
        for url in [
            "https://bucket.s3.amazonaws.com/a?X-Amz-Signature=s",
            "https://example.com/a",
            "http://localhost:9000/a",
            "http://LOCALHOST/a",
            "http://127.0.0.1:9000/a",
            "http://127.0.0.2/a",
            "http://[::1]:9000/a",
        ] {
            assert!(allowed(url), "{url} is allowed");
        }
        for url in [
            "http://example.com/a",
            "http://10.0.0.1/a",
            "http://[::2]/a",
            "http://localhost.example.com/a",
            "ftp://127.0.0.1/a",
            "file:///tmp/a",
        ] {
            assert!(!allowed(url), "{url} is refused");
        }
    }

    #[test]
    fn every_path_segment_is_escaped_under_the_project() {
        let Credentials::Ready(target) = publish::resolve(
            Some("http://127.0.0.1:1"),
            Some("sk_test"),
            Some("goodcases"),
        ) else {
            panic!("loopback credentials resolve");
        };
        let api = Api {
            target,
            client: reqwest::Client::new(),
            command: "change show".to_owned(),
            cancel: watch::channel(None).1,
            token_env: "GOODFLOWS_API_KEY".to_owned(),
            url_env: "GOODFLOWS_URL".to_owned(),
            redact: None,
        };
        let url = api.url(&["changes", "a/b?c d", "versions", "1#2"], &[]);
        assert_eq!(
            url.path(),
            "/api/v1/projects/goodcases/changes/a%2Fb%3Fc%20d/versions/1%232"
        );
        assert_eq!(url.query(), None);
    }
}
