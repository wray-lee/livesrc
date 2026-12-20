//! Seam A for ticket 04: credentials, proxy resolution, retry, -v logging,
//! fixture recording. Exercises extract() with ReplayTransport and fake
//! transports; no network.
use livesrc_core::config::{cookie_for_platform, domain_matches, parse_netscape, Config};
use livesrc_core::session::{FixedClock, FixedRng, Session};
use livesrc_core::transport::{
    redact_line, redact_url, ManagedTransport, RecordEntry, ReplayEntry, ReplayTransport, Request,
    Response, Transport, TransportCtx,
};
use livesrc_core::{extract, Category, Selection};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

fn replay(name: &str) -> Vec<ReplayEntry> {
    let path = format!(
        "{}/tests/fixtures/twitch/{}.json",
        env!("CARGO_MANIFEST_DIR"),
        name
    );
    let raw = std::fs::read_to_string(&path).unwrap();
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    v.as_array()
        .unwrap()
        .iter()
        .map(|e| ReplayEntry {
            method: e["method"].as_str().unwrap().into(),
            url_prefix: e["url_prefix"].as_str().unwrap().into(),
            body_contains: e["body_contains"].as_str().map(|s| s.to_string()),
            status: e["status"].as_u64().unwrap() as u16,
            headers: vec![],
            body: e["body"].as_str().unwrap().into(),
            final_url: None,
        })
        .collect()
}

fn session_with(
    entries: Vec<ReplayEntry>,
    credentials: std::collections::HashMap<String, String>,
) -> Arc<Session> {
    let ctx = Arc::new(TransportCtx::new());
    ctx.set_retry_delay(1);
    let mut s = Session::with_ctx(Arc::new(ReplayTransport { entries }), ctx).with_clock_rng(
        Arc::new(FixedClock(1700000000000)),
        Arc::new(FixedRng::new(42)),
    );
    s.credentials = credentials;
    Arc::new(s)
}

fn session(entries: Vec<ReplayEntry>) -> Arc<Session> {
    session_with(entries, Default::default())
}

// ---------------- Netscape parsing + domain isolation ----------------

fn netscape_sample() -> String {
    "# Netscape HTTP Cookie File
         #HttpOnly_.bilibili.com	TRUE	/	TRUE	1893456000	SESSDATA	sess-secret-1
     .bilibili.com	TRUE	/	FALSE	1893456000	bili_jct	jct-secret-2
     .douyu.com	TRUE	/	TRUE	1893456000	acf_did	douyu-secret-3
     .twitch.tv	TRUE	/	FALSE	1893456000	auth-token	twitch-secret-4
     .example.com	TRUE	/	FALSE	1893456000	tracker	track-me-not
     
     badlinewithouttab
"
    .to_string()
}

#[test]
fn netscape_file_maps_cookies_to_platforms_by_domain() {
    let m = parse_netscape(&netscape_sample());
    assert_eq!(
        m.get("bilibili").map(|s| s.as_str()),
        Some("SESSDATA=sess-secret-1; bili_jct=jct-secret-2")
    );
    assert_eq!(
        m.get("douyu").map(|s| s.as_str()),
        Some("acf_did=douyu-secret-3")
    );
    assert_eq!(
        m.get("twitch").map(|s| s.as_str()),
        Some("auth-token=twitch-secret-4")
    );
    // unrelated domains are never assigned to any platform
    for v in m.values() {
        assert!(!v.contains("tracker"), "leaked unrelated cookie: {}", v);
        assert!(
            !v.contains("track-me-not"),
            "leaked unrelated cookie: {}",
            v
        );
    }
    assert_eq!(
        cookie_for_platform(&netscape_sample(), "bilibili").unwrap(),
        "SESSDATA=sess-secret-1; bili_jct=jct-secret-2"
    );
    assert!(cookie_for_platform(&netscape_sample(), "huya").is_none());
}

#[test]
fn domain_matching_is_suffix_aware() {
    assert!(domain_matches(".bilibili.com", "bilibili"));
    assert!(domain_matches("api.bilibili.com", "bilibili"));
    assert!(domain_matches("live.bilibili.com", "bilibili"));
    assert!(!domain_matches("bilibili.com.evil.example", "bilibili"));
    assert!(!domain_matches("notbilibili.com", "bilibili"));
}

// ---------------- config.toml ----------------

#[test]
fn config_parses_platform_credentials_proxy_format_color() {
    let text = [
        "proxy = \"http://127.0.0.1:7890\"",
        "format = \"flv\"",
        "color = \"never\"",
        "[credentials]",
        "\"bilibili\" = \"SESSDATA=abc; bili_jct=def\"",
        "\"twitch\" = \"auth-token=xyz123\"",
    ]
    .join("\n");
    let c = Config::parse(&text);
    assert_eq!(c.proxy.as_deref(), Some("http://127.0.0.1:7890"));
    assert_eq!(c.format.as_deref(), Some("flv"));
    assert_eq!(c.color.as_deref(), Some("never"));
    assert_eq!(
        c.credentials.get("bilibili").map(|s| s.as_str()),
        Some("SESSDATA=abc; bili_jct=def")
    );
    assert_eq!(
        c.credentials.get("twitch").map(|s| s.as_str()),
        Some("auth-token=xyz123")
    );
}

#[test]
fn config_missing_file_defaults_and_empty_values_are_ignored() {
    let missing = Config::load_from(&std::path::PathBuf::from("definitely-not-here-04.toml"));
    assert_eq!(missing, Config::default());
    let c = Config::parse("proxy = \"\"\ncookies.douyu = \"acf_did=1\"\n");
    assert_eq!(c.proxy, None);
    assert_eq!(
        c.credentials.get("douyu").map(|s| s.as_str()),
        Some("acf_did=1")
    );
    let c2 = Config::parse(
        "
# nothing configured

",
    );
    assert_eq!(c2, Config::default());
}

// ---------------- proxy precedence ----------------

#[test]
fn proxy_precedence_cli_over_config_over_env() {
    for k in ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"] {
        std::env::remove_var(k);
    }
    std::env::set_var("HTTPS_PROXY", "http://env-proxy:1111");
    assert_eq!(
        livesrc_core::resolve_proxy(
            Some("http://cli:2222".into()),
            Some("http://cfg:3333".into())
        )
        .as_deref(),
        Some("http://cli:2222")
    );
    assert_eq!(
        livesrc_core::resolve_proxy(None, Some("http://cfg:3333".into())).as_deref(),
        Some("http://cfg:3333")
    );
    assert_eq!(
        livesrc_core::resolve_proxy(None, None).as_deref(),
        Some("http://env-proxy:1111")
    );
    std::env::remove_var("HTTPS_PROXY");
    std::env::set_var("ALL_PROXY", "http://all:4444");
    assert_eq!(
        livesrc_core::resolve_proxy(None, None).as_deref(),
        Some("http://all:4444")
    );
    std::env::remove_var("ALL_PROXY");
    assert_eq!(livesrc_core::resolve_proxy(None, None), None);
}

// ---------------- redaction (pure functions) ----------------

#[test]
fn redaction_hides_cookie_token_sig_and_bogus_values() {
    let line = "GET https://x.example/?a_bogus=SECRET1&sig=SECRET2&name=keep&token=SECRET3&sessionid=SECRET6&w_rid=SECRET7 Cookie: SESSDATA=SECRET4; auth-token=SECRET5";
    let out = redact_line(line);
    for secret in [
        "SECRET1", "SECRET2", "SECRET3", "SECRET4", "SECRET5", "SECRET6", "SECRET7",
    ] {
        assert!(!out.contains(secret), "leaked {} in: {}", secret, out);
    }
    assert!(out.contains("name=keep"), "kept param redacted: {}", out);
    let url = redact_url(
        "https://usher.ttvnw.net/api/v2/x.m3u8?sig=deadbeef&token=%7B%22a%22%7D&platform=web",
    );
    assert!(!url.contains("deadbeef"), "sig leaked: {}", url);
    assert!(url.contains("platform=web"), "kept param lost: {}", url);
}

// ---------------- -v logging through extract ----------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn verbose_log_contains_method_url_status_and_hides_credential() {
    let mut creds = std::collections::HashMap::new();
    creds.insert(
        "twitch".to_string(),
        "auth-token=super-secret-token-value-1234".to_string(),
    );
    let s = session_with(replay("live"), creds);
    let lines: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
    let sink_lines = lines.clone();
    s.ctx.set_verbose(Arc::new(move |line: &str| {
        sink_lines.lock().unwrap().push(line.to_string());
    }));
    let out = extract(&s, "https://www.twitch.tv/dakotaz", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.room_id, "dakotaz");
    let joined = lines.lock().unwrap().join(
        "
",
    );
    assert!(
        joined.contains("POST https://gql.twitch.tv/gql"),
        "log: {}",
        joined
    );
    assert!(joined.contains("200"), "log missing status: {}", joined);
    assert!(joined.contains("ms"), "log missing duration: {}", joined);
    assert!(
        !joined.contains("super-secret-token-value-1234"),
        "credential leaked: {}",
        joined
    );
    assert!(
        !joined.contains("auth-token="),
        "auth-token leaked: {}",
        joined
    );
}

// ---------------- recording (fixture sanitization) ----------------

struct FakeTransport {
    calls: AtomicUsize,
}

#[async_trait::async_trait]
impl Transport for FakeTransport {
    async fn send(&self, _req: &Request) -> Result<Response, livesrc_core::Error> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(Response {
            status: 200,
            headers: vec![
                ("Content-Type".into(), "text/plain".into()),
                (
                    "Set-Cookie".into(),
                    "SESSDATA=should-be-stripped; Path=/".into(),
                ),
                ("X-Trace".into(), "trace-token=abc123".into()),
            ],
            body: "hello token=leakme".into(),
            final_url: "https://api.example.com/?token=leakme".into(),
        })
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn recording_strips_set_cookie_and_request_credentials() {
    let ctx = Arc::new(TransportCtx::new());
    ctx.set_secrets(vec!["SESSDATA=super-secret-value".to_string()]);
    let fake = Arc::new(FakeTransport {
        calls: AtomicUsize::new(0),
    });
    let managed = ManagedTransport {
        inner: fake.clone(),
        ctx: ctx.clone(),
    };
    let recorded: Arc<Mutex<Vec<RecordEntry>>> = Arc::new(Mutex::new(Vec::new()));
    let slot = recorded.clone();
    ctx.set_record(Arc::new(move |e: &RecordEntry| {
        slot.lock().unwrap().push(e.clone())
    }));
    let resp = managed
        .send(&Request {
            method: "GET".into(),
            url: "https://api.example.com/room?sig=deadbeef&x=1".into(),
            headers: vec![("Cookie".into(), "SESSDATA=super-secret-value".into())],
            body: None,
        })
        .await
        .unwrap();
    assert_eq!(resp.status, 200);
    assert_eq!(fake.calls.load(Ordering::SeqCst), 1);
    let recs = recorded.lock().unwrap();
    assert_eq!(recs.len(), 1);
    let e = &recs[0];
    assert!(
        e.headers
            .iter()
            .all(|(k, _)| !k.eq_ignore_ascii_case("set-cookie")),
        "Set-Cookie kept: {:?}",
        e.headers
    );
    let dump = format!("{:?}", e);
    assert!(
        !dump.contains("should-be-stripped"),
        "set-cookie value kept: {}",
        dump
    );
    assert!(
        !dump.contains("super-secret-value"),
        "credential kept: {}",
        dump
    );
    assert!(!dump.contains("deadbeef"), "sig kept: {}", dump);
    assert!(!dump.contains("abc123"), "response token kept: {}", dump);
    assert!(!dump.contains("leakme"), "body token kept: {}", dump);
    assert_eq!(e.headers.len(), 2);
}

// ---------------- retry ----------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn retries_on_429_then_success() {
    struct Flaky {
        calls: AtomicUsize,
    }
    #[async_trait::async_trait]
    impl Transport for Flaky {
        async fn send(&self, _req: &Request) -> Result<Response, livesrc_core::Error> {
            let n = self.calls.fetch_add(1, Ordering::SeqCst);
            let status = if n < 2 { 429 } else { 200 };
            Ok(Response {
                status,
                headers: vec![],
                body: if status == 200 {
                    "ok".into()
                } else {
                    "busy".into()
                },
                final_url: "https://x.example/".into(),
            })
        }
    }
    let flaky = Arc::new(Flaky {
        calls: AtomicUsize::new(0),
    });
    let ctx = Arc::new(TransportCtx::new());
    ctx.set_retry_delay(1);
    let managed = ManagedTransport {
        inner: flaky.clone(),
        ctx,
    };
    let resp = managed
        .send(&Request {
            method: "GET".into(),
            url: "https://x.example/".into(),
            headers: vec![],
            body: None,
        })
        .await
        .unwrap();
    assert_eq!(resp.status, 200);
    assert_eq!(flaky.calls.load(Ordering::SeqCst), 3);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn does_not_retry_on_404_or_401() {
    struct Fixed {
        calls: AtomicUsize,
        status: u16,
    }
    #[async_trait::async_trait]
    impl Transport for Fixed {
        async fn send(&self, _req: &Request) -> Result<Response, livesrc_core::Error> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(Response {
                status: self.status,
                headers: vec![],
                body: "x".into(),
                final_url: "https://x.example/".into(),
            })
        }
    }
    for status in [404u16, 401u16, 403u16] {
        let fixed = Arc::new(Fixed {
            calls: AtomicUsize::new(0),
            status,
        });
        let ctx = Arc::new(TransportCtx::new());
        ctx.set_retry_delay(1);
        let managed = ManagedTransport {
            inner: fixed.clone(),
            ctx,
        };
        let _ = managed
            .send(&Request {
                method: "GET".into(),
                url: "https://x.example/".into(),
                headers: vec![],
                body: None,
            })
            .await
            .unwrap();
        assert_eq!(fixed.calls.load(Ordering::SeqCst), 1, "status {}", status);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn transport_errors_are_not_retried() {
    struct Down {
        calls: AtomicUsize,
    }
    #[async_trait::async_trait]
    impl Transport for Down {
        async fn send(&self, _req: &Request) -> Result<Response, livesrc_core::Error> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Err(livesrc_core::Error::NetworkUnreachable(
                "error sending request: connection reset by peer".into(),
            ))
        }
    }
    let down = Arc::new(Down {
        calls: AtomicUsize::new(0),
    });
    let ctx = Arc::new(TransportCtx::new());
    ctx.set_retry_delay(1);
    let managed = ManagedTransport {
        inner: down.clone(),
        ctx,
    };
    let err = managed
        .send(&Request {
            method: "GET".into(),
            url: "https://x.example/".into(),
            headers: vec![],
            body: None,
        })
        .await
        .unwrap_err();
    assert_eq!(err.category(), Category::NetworkUnreachable);
    assert_eq!(
        down.calls.load(Ordering::SeqCst),
        1,
        "transport errors are not retried"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn retries_on_5xx_then_success() {
    struct Flaky5xx {
        calls: AtomicUsize,
    }
    #[async_trait::async_trait]
    impl Transport for Flaky5xx {
        async fn send(&self, _req: &Request) -> Result<Response, livesrc_core::Error> {
            let n = self.calls.fetch_add(1, Ordering::SeqCst);
            let status = if n < 2 { 503 } else { 200 };
            Ok(Response {
                status,
                headers: vec![],
                body: "x".into(),
                final_url: "https://x.example/".into(),
            })
        }
    }
    let flaky = Arc::new(Flaky5xx {
        calls: AtomicUsize::new(0),
    });
    let ctx = Arc::new(TransportCtx::new());
    ctx.set_retry_delay(1);
    let managed = ManagedTransport {
        inner: flaky.clone(),
        ctx,
    };
    let resp = managed
        .send(&Request {
            method: "GET".into(),
            url: "https://x.example/".into(),
            headers: vec![],
            body: None,
        })
        .await
        .unwrap();
    assert_eq!(resp.status, 200);
    assert_eq!(flaky.calls.load(Ordering::SeqCst), 3);
}
// ---------------- invalid credentials (401) ----------------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn twitch_401_with_credential_is_credentials_invalid() {
    let entries = vec![ReplayEntry {
        method: "POST".into(),
        url_prefix: "https://gql.twitch.tv/gql".into(),
        body_contains: Some("StreamMetadata".into()),
        status: 401,
        headers: vec![],
        body: "{\"error\":\"unauthorized\"}".into(),
        final_url: None,
    }];
    let mut creds = std::collections::HashMap::new();
    creds.insert(
        "twitch".to_string(),
        "auth-token=expired-token-value".to_string(),
    );
    let s = session_with(entries, creds);
    let err = extract(&s, "https://www.twitch.tv/dakotaz", Selection::All)
        .await
        .unwrap_err();
    assert_eq!(
        err.category(),
        Category::CredentialsInvalid,
        "err: {:?}",
        err
    );
    assert!(
        err.to_string().contains("re-export"),
        "hint missing: {}",
        err
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn twitch_empty_credential_sends_no_auth_header() {
    struct Capture {
        seen: Mutex<Vec<(String, String)>>,
    }
    struct Wrap {
        inner: ReplayTransport,
        cap: Arc<Capture>,
    }
    #[async_trait::async_trait]
    impl Transport for Wrap {
        async fn send(&self, req: &Request) -> Result<Response, livesrc_core::Error> {
            self.cap
                .seen
                .lock()
                .unwrap()
                .extend(req.headers.iter().cloned());
            self.inner.send(req).await
        }
    }
    let cap = Arc::new(Capture {
        seen: Mutex::new(Vec::new()),
    });
    let ctx = Arc::new(TransportCtx::new());
    ctx.set_retry_delay(1);
    let wrap = Wrap {
        inner: ReplayTransport {
            entries: replay("live"),
        },
        cap: cap.clone(),
    };
    let mut creds = std::collections::HashMap::new();
    creds.insert("twitch".to_string(), "".to_string());
    let mut s = Session::with_ctx(Arc::new(wrap), ctx).with_clock_rng(
        Arc::new(FixedClock(1700000000000)),
        Arc::new(FixedRng::new(42)),
    );
    s.credentials = creds;
    let s = Arc::new(s);
    let out = extract(&s, "https://www.twitch.tv/dakotaz", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.room_id, "dakotaz");
    let seen = cap.seen.lock().unwrap();
    assert!(
        seen.iter()
            .all(|(k, _)| !k.eq_ignore_ascii_case("authorization")),
        "empty credential sent: {:?}",
        *seen
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn twitch_429_fixture_retries_then_rate_limited() {
    let entries = vec![ReplayEntry {
        method: "POST".into(),
        url_prefix: "https://gql.twitch.tv/gql".into(),
        body_contains: Some("StreamMetadata".into()),
        status: 429,
        headers: vec![],
        body: "slow down".into(),
        final_url: None,
    }];
    let s = session(entries);
    let err = extract(&s, "https://www.twitch.tv/dakotaz", Selection::All)
        .await
        .unwrap_err();
    assert_eq!(err.category(), Category::RateLimited, "err: {:?}", err);
}

/// config.example.toml stays in sync with the parser: as shipped it changes
/// nothing, and uncommenting every setting line yields every key and platform.
#[test]
fn config_example_parses() {
    let text = include_str!("../../../config.example.toml");
    assert_eq!(Config::parse(text), Config::default());
    let uncommented: String = text
        .lines()
        .map(|l| match l.strip_prefix("# ") {
            Some(rest)
                if rest.split_once('=').is_some_and(|(k, _)| {
                    let k = k.trim();
                    !k.is_empty() && k.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                }) =>
            {
                rest
            }
            _ => l,
        })
        .collect::<Vec<_>>()
        .join("\n");
    let c = Config::parse(&uncommented);
    assert_eq!(c.proxy.as_deref(), Some("http://127.0.0.1:7890"));
    assert_eq!(c.format.as_deref(), Some("hls"));
    assert_eq!(c.color.as_deref(), Some("auto"));
    let mut got: Vec<_> = c.credentials.keys().cloned().collect();
    got.sort();
    let mut want: Vec<_> = livesrc_core::config::PLATFORM_DOMAINS
        .iter()
        .map(|(id, _)| id.to_string())
        .collect();
    want.sort();
    assert_eq!(got, want);
    assert_eq!(c.credentials["douyu"], "dy_did=...; acf_auth=...");
}

#[test]
fn config_path_precedence_and_fallback() {
    use livesrc_core::config::{config_dir, config_path};
    const VARS: &[&str] = &[
        "LIVESRC_CONFIG",
        "XDG_CONFIG_HOME",
        "HOME",
        "USERPROFILE",
        "APPDATA",
    ];
    struct Guard(
        Vec<(&'static str, Option<std::ffi::OsString>)>,
        std::path::PathBuf,
    );
    impl Drop for Guard {
        fn drop(&mut self) {
            for (k, v) in &self.0 {
                match v {
                    Some(val) => std::env::set_var(k, val),
                    None => std::env::remove_var(k),
                }
            }
            let _ = std::fs::remove_dir_all(&self.1);
        }
    }
    let root = std::env::temp_dir().join(format!("livesrc-cfg-prec-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let saved = VARS.iter().map(|&k| (k, std::env::var_os(k))).collect();
    let _guard = Guard(saved, root.clone());
    let clear = || {
        for k in VARS {
            std::env::remove_var(k);
        }
    };
    let write_cfg = |base: &std::path::Path, color: &str| {
        let f = base.join("livesrc").join("config.toml");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, format!("color = \"{}\"\n", color)).unwrap();
        f
    };

    let xdg = root.join("xdg");
    let home = root.join("home");
    let winhome = root.join("winhome");
    let appdata = root.join("appdata");
    let explicit = root.join("explicit.toml");

    // Nothing set (or whitespace-only): fallback to relative config.toml
    clear();
    std::env::set_var("XDG_CONFIG_HOME", "   ");
    std::env::set_var("HOME", "");
    assert_eq!(config_dir(), None);
    assert_eq!(config_path(), std::path::PathBuf::from("config.toml"));

    // When no file exists yet, returns highest-priority set candidate
    clear();
    std::env::set_var("APPDATA", &appdata);
    assert_eq!(config_path(), appdata.join("livesrc").join("config.toml"));
    std::env::set_var("USERPROFILE", &winhome);
    assert_eq!(
        config_path(),
        winhome.join(".config").join("livesrc").join("config.toml")
    );
    std::env::set_var("HOME", &home);
    assert_eq!(
        config_path(),
        home.join(".config").join("livesrc").join("config.toml")
    );
    std::env::set_var("XDG_CONFIG_HOME", &xdg);
    assert_eq!(config_path(), xdg.join("livesrc").join("config.toml"));

    // Only APPDATA exists: falls through from missing XDG_CONFIG_HOME and ~/.config
    let appdata_cfg = write_cfg(&appdata, "always");
    assert_eq!(config_path(), appdata_cfg);
    assert_eq!(Config::load().color.as_deref(), Some("always"));

    // USERPROFILE/.config beats APPDATA when HOME is unset
    let winhome_cfg = write_cfg(&winhome.join(".config"), "never");
    std::env::remove_var("HOME");
    assert_eq!(config_path(), winhome_cfg);
    assert_eq!(Config::load().color.as_deref(), Some("never"));

    // HOME/.config beats USERPROFILE/.config and APPDATA
    std::env::set_var("HOME", &home);
    assert_eq!(config_path(), appdata_cfg);
    let home_cfg = write_cfg(&home.join(".config"), "auto");
    assert_eq!(config_path(), home_cfg);
    assert_eq!(Config::load().color.as_deref(), Some("auto"));

    // XDG_CONFIG_HOME beats ~/.config and APPDATA when present
    let xdg_cfg = write_cfg(&xdg, "always");
    assert_eq!(config_path(), xdg_cfg);
    assert_eq!(Config::load().color.as_deref(), Some("always"));

    // LIVESRC_CONFIG wins with no fallback, even when the file does not exist
    std::env::set_var("LIVESRC_CONFIG", &explicit);
    assert_eq!(config_path(), explicit);
    assert_eq!(Config::load(), Config::default());
}
