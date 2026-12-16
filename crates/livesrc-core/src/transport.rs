use crate::error::Error;
use async_trait::async_trait;
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
    /// Final URL after redirects (empty/request url for replay without override).
    pub final_url: String,
}

#[async_trait]
pub trait Transport: Send + Sync {
    async fn send(&self, req: &Request) -> Result<Response, Error>;
}

/// Real-network transport (reqwest). Defined here, wired in session.
pub struct HttpTransport {
    pub client: reqwest::Client,
}

#[async_trait]
impl Transport for HttpTransport {
    async fn send(&self, req: &Request) -> Result<Response, Error> {
        let mut b = match req.method.as_str() {
            "GET" => self.client.get(&req.url),
            "POST" => self.client.post(&req.url),
            _ => self.client.request(
                reqwest::Method::from_bytes(req.method.as_bytes()).unwrap_or(reqwest::Method::GET),
                &req.url,
            ),
        };
        for (k, v) in &req.headers {
            b = b.header(k.as_str(), v.as_str());
        }
        if let Some(body) = &req.body {
            b = b.body(body.clone());
        }
        let resp = b.send().await.map_err(|e| {
            let detail = format!(
                "{} | is_timeout={} is_connect={}",
                e,
                e.is_timeout(),
                e.is_connect()
            );
            Error::NetworkUnreachable(detail)
        })?;
        let status = resp.status().as_u16();
        let final_url = resp.url().to_string();
        let headers: Vec<(String, String)> = resp
            .headers()
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_str().unwrap_or_default().to_string()))
            .collect();
        let body = resp.text().await.map_err(|e| {
            let detail = format!(
                "{} | is_timeout={} is_connect={}",
                e,
                e.is_timeout(),
                e.is_connect()
            );
            Error::NetworkUnreachable(detail)
        })?;
        Ok(Response {
            status,
            headers,
            body,
            final_url,
        })
    }
}

/// Fixture-replay transport for tests (Seam A). Entries matched by method + url_prefix + body_contains.
pub struct ReplayTransport {
    pub entries: Vec<ReplayEntry>,
}

#[derive(Debug, Clone)]
pub struct ReplayEntry {
    pub method: String,
    pub url_prefix: String,
    pub body_contains: Option<String>,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
    pub final_url: Option<String>,
}

#[async_trait]
impl Transport for ReplayTransport {
    async fn send(&self, req: &Request) -> Result<Response, Error> {
        for e in &self.entries {
            if e.method != req.method {
                continue;
            }
            if !req.url.starts_with(&e.url_prefix) {
                continue;
            }
            if let Some(needle) = &e.body_contains {
                let body = req.body.as_deref().unwrap_or("");
                if !body.contains(needle.as_str()) {
                    continue;
                }
            }
            return Ok(Response {
                status: e.status,
                headers: e.headers.clone(),
                body: e.body.clone(),
                final_url: e.final_url.clone().unwrap_or_else(|| req.url.clone()),
            });
        }
        Err(Error::NetworkUnreachable(format!(
            "no fixture for {} {}",
            req.method, req.url
        )))
    }
}

/// Verbosity of the -v request log (transport-level).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verbosity {
    Quiet,
    Verbose,
}

/// Transport-wide config shared by Session and the managed wrapper:
/// verbose logging, bounded retries on 429/5xx, optional fixture recording.
pub struct TransportCtx {
    cfg: Mutex<TransportCfg>,
}

type LogSink = Arc<dyn Fn(&str) + Send + Sync>;
type RecordSink = Arc<dyn Fn(&RecordEntry) + Send + Sync>;

struct TransportCfg {
    verbosity: Verbosity,
    sink: Option<LogSink>,
    retry_delay_ms: u64,
    secrets: Vec<String>,
    record: Option<RecordSink>,
}

const DEFAULT_RETRY_DELAY_MS: u64 = 250;
const MAX_RETRIES: u32 = 2;

impl TransportCtx {
    pub fn new() -> Self {
        Self {
            cfg: Mutex::new(TransportCfg {
                verbosity: Verbosity::Quiet,
                sink: None,
                retry_delay_ms: DEFAULT_RETRY_DELAY_MS,
                secrets: Vec::new(),
                record: None,
            }),
        }
    }
    pub fn set_verbose(&self, sink: LogSink) {
        let mut g = self.cfg.lock().unwrap();
        g.verbosity = Verbosity::Verbose;
        g.sink = Some(sink);
    }
    pub fn set_record(&self, cb: RecordSink) {
        self.cfg.lock().unwrap().record = Some(cb);
    }
    pub fn set_retry_delay(&self, ms: u64) {
        self.cfg.lock().unwrap().retry_delay_ms = ms;
    }
    /// Extra secret strings (credential values) scrubbed from logs and
    /// recordings on top of the generic name-based redaction.
    pub fn set_secrets(&self, secrets: Vec<String>) {
        let mut out: Vec<String> = Vec::new();
        for s in secrets {
            for part in s.split(';') {
                let part = part.trim().to_string();
                if part.len() >= 4 {
                    out.push(part.clone());
                }
                if let Some((_, v)) = part.split_once('=') {
                    let v = v.trim().to_string();
                    if v.len() >= 4 {
                        out.push(v);
                    }
                }
            }
        }
        out.sort();
        out.dedup();
        self.cfg.lock().unwrap().secrets = out;
    }
    fn snapshot(
        &self,
    ) -> (
        Verbosity,
        Option<LogSink>,
        u64,
        Option<RecordSink>,
        Vec<String>,
    ) {
        let g = self.cfg.lock().unwrap();
        (
            g.verbosity,
            g.sink.clone(),
            g.retry_delay_ms,
            g.record.clone(),
            g.secrets.clone(),
        )
    }
}

impl Default for TransportCtx {
    fn default() -> Self {
        Self::new()
    }
}

/// One recorded request/response exchange, sanitized for use as a fixture
/// file (same shape as the hand-written fixture entries, plus request_body).
#[derive(Debug, Clone, Serialize)]
pub struct RecordEntry {
    pub method: String,
    pub url_prefix: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_body: Option<String>,
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub final_url: Option<String>,
}
pub fn is_secret_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n == "sig"
        || n.contains("token")
        || n.contains("secret")
        || n.contains("password")
        || n.contains("passwd")
        || matches!(
            n.as_str(),
            "access_token"
                | "auth"
                | "authorization"
                | "cookie"
                | "credential"
                | "credentials"
                | "key"
                | "api_key"
                | "apikey"
                | "mstoken"
                | "a_bogus"
                | "sessdata"
                | "session"
        )
}

fn is_secret_header_name(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n.contains("cookie") || n.contains("token") || n.contains("auth") || n == "authorization"
}

/// Replace values of secret-looking name=value pairs with ***.
/// Used for -v log lines, URLs and recorded bodies.
pub fn redact_line(s: &str) -> String {
    scrub(s, &[])
}

pub fn redact_url(url: &str) -> String {
    scrub(url, &[])
}

fn scrub(s: &str, secrets: &[String]) -> String {
    let mut out = s.to_string();
    for sec in secrets {
        if !sec.is_empty() {
            out = out.replace(sec.as_str(), "***");
        }
    }
    redact_pairs(&out)
}

fn redact_pairs(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '=' {
            let mut j = i;
            while j > 0
                && (chars[j - 1].is_ascii_alphanumeric() || matches!(chars[j - 1], '_' | '-'))
            {
                j -= 1;
            }
            let name: String = chars[j..i].iter().collect();
            if !name.is_empty() && is_secret_name(&name) {
                out.push('=');
                out.push_str("***");
                i += 1;
                while i < chars.len()
                    && !matches!(
                        chars[i],
                        ' ' | '\t' | '&' | ';' | '"' | '\'' | '<' | '>' | ')' | ']' | '}' | ','
                    )
                {
                    i += 1;
                }
                continue;
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

fn is_retryable_status(status: u16) -> bool {
    status == 429 || (500..=599).contains(&status)
}

fn is_transient(e: &Error) -> bool {
    if !matches!(e, Error::NetworkUnreachable(_)) {
        return false;
    }
    let m = e.to_string().to_ascii_lowercase();
    [
        "timed out",
        "timeout",
        "connection",
        "connect",
        "reset",
        "broken pipe",
        "temporar",
    ]
    .iter()
    .any(|k| m.contains(k))
        && !m.contains("no fixture")
}

/// Transport wrapper adding bounded retries (429/5xx and transient network
/// errors), the -v request log, and optional fixture recording.
pub struct ManagedTransport {
    pub inner: Arc<dyn Transport>,
    pub ctx: Arc<TransportCtx>,
}

#[async_trait]
impl Transport for ManagedTransport {
    async fn send(&self, req: &Request) -> Result<Response, Error> {
        let (verbosity, sink, delay_ms, record_cb, secrets) = self.ctx.snapshot();
        let start = Instant::now();
        let mut attempt: u32 = 0;
        loop {
            match self.inner.send(req).await {
                Ok(resp) => {
                    if attempt < MAX_RETRIES && is_retryable_status(resp.status) {
                        attempt += 1;
                        sleep_backoff(delay_ms, attempt).await;
                        continue;
                    }
                    if verbosity == Verbosity::Verbose {
                        if let Some(s) = &sink {
                            s(&format!(
                                "{} {} -> {} {}ms",
                                req.method,
                                scrub(&req.url, &secrets),
                                resp.status,
                                start.elapsed().as_millis()
                            ));
                        }
                    }
                    if let Some(cb) = &record_cb {
                        cb(&RecordEntry::from_exchange(req, &resp, &secrets));
                    }
                    return Ok(resp);
                }
                Err(e) => {
                    if attempt < MAX_RETRIES && is_transient(&e) {
                        attempt += 1;
                        sleep_backoff(delay_ms, attempt).await;
                        continue;
                    }
                    if verbosity == Verbosity::Verbose {
                        if let Some(s) = &sink {
                            s(&format!(
                                "{} {} -> error {}ms: {}",
                                req.method,
                                scrub(&req.url, &secrets),
                                start.elapsed().as_millis(),
                                scrub(&e.to_string(), &secrets)
                            ));
                        }
                    }
                    return Err(e);
                }
            }
        }
    }
}

async fn sleep_backoff(delay_ms: u64, attempt: u32) {
    let ms = delay_ms.saturating_mul(1u64 << (attempt - 1).min(4));
    if ms > 0 {
        tokio::time::sleep(Duration::from_millis(ms)).await;
    }
}

impl RecordEntry {
    pub fn from_exchange(req: &Request, resp: &Response, secrets: &[String]) -> Self {
        let url_prefix = scrub(&req.url, secrets);
        let headers = resp
            .headers
            .iter()
            .filter(|(k, _)| !k.eq_ignore_ascii_case("set-cookie"))
            .map(|(k, v)| {
                let val = if is_secret_header_name(k) {
                    "***".to_string()
                } else {
                    scrub(v, secrets)
                };
                (k.clone(), val)
            })
            .collect();
        let final_url = scrub(&resp.final_url, secrets);
        Self {
            method: req.method.clone(),
            url_prefix: url_prefix.clone(),
            request_body: req.body.as_deref().map(|b| scrub(b, secrets)),
            status: resp.status,
            headers,
            body: scrub(&resp.body, secrets),
            final_url: if final_url.is_empty() || final_url == url_prefix {
                None
            } else {
                Some(final_url)
            },
        }
    }
}
