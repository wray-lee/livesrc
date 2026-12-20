//! Config file (config.toml) in the system config dir under livesrc/, plus
//! Netscape cookie import. Parses without the toml crate (keeps the
//! dependency set unchanged): only the flat keys below are recognised.

use std::collections::HashMap;
use std::path::PathBuf;

/// Parsed config.toml. Missing keys stay None/empty; unknown keys are ignored.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Config {
    /// [credentials] section: platform id -> Cookie header string.
    pub credentials: HashMap<String, String>,
    pub proxy: Option<String>,
    pub format: Option<String>,
    pub color: Option<String>,
}

impl Config {
    /// Parse config.toml text. Recognised keys:
    /// cookies.<platform>, proxy, format, color (and [credentials] aliases).
    pub fn parse(text: &str) -> Config {
        let mut cfg = Config::default();
        let mut section = String::new();
        for raw in text.lines() {
            let line = strip_comment(raw).trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                section = line
                    .trim_matches(|c| c == '[' || c == ']')
                    .trim()
                    .to_ascii_lowercase();
                continue;
            }
            let Some((key, val)) = line.split_once('=') else {
                continue;
            };
            let key = key
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_ascii_lowercase();
            let val = unquote(val.trim());
            if key.is_empty() {
                continue;
            }
            let top = key.split('.').next().unwrap_or("");
            match top {
                "proxy" => cfg.proxy = Some(val),
                "format" | "default_format" => cfg.format = Some(val),
                "color" => cfg.color = Some(val),
                "cookies" | "cookie" | "credentials" | "credential" => {
                    let plat = key
                        .split_once('.')
                        .map(|(_, rest)| rest.trim().to_ascii_lowercase());
                    if let Some(plat) = plat.filter(|p| !p.is_empty()) {
                        cfg.credentials.insert(plat, val);
                    }
                }
                _ => {
                    if matches!(section.as_str(), "credentials" | "cookies" | "cookie") {
                        cfg.credentials.insert(key.clone(), val);
                    } else if section == "proxy" && key == "url" {
                        cfg.proxy = Some(val);
                    } else if section == "ui" && key == "format" {
                        cfg.format = Some(val);
                    } else if section == "ui" && key == "color" {
                        cfg.color = Some(val);
                    }
                }
            }
        }
        if cfg.proxy.as_deref() == Some("") {
            cfg.proxy = None;
        }
        if cfg.format.as_deref() == Some("") {
            cfg.format = None;
        }
        if cfg.color.as_deref() == Some("") {
            cfg.color = None;
        }
        cfg.credentials.retain(|_, v| !v.trim().is_empty());
        cfg
    }

    /// Load from config_path(); missing/unreadable file = defaults.
    pub fn load() -> Config {
        Self::load_from(&config_path())
    }

    /// Load from an explicit path (tests / LIVESRC_CONFIG). Missing = defaults.
    pub fn load_from(path: &PathBuf) -> Config {
        match std::fs::read_to_string(path) {
            Ok(text) => Config::parse(&text),
            Err(_) => Config::default(),
        }
    }
}

fn env_dir(name: &str) -> Option<PathBuf> {
    let v = std::env::var_os(name)?;
    if v.is_empty() || v.to_str().is_some_and(|s| s.trim().is_empty()) {
        return None;
    }
    Some(PathBuf::from(v))
}

/// Config path: LIVESRC_CONFIG (no fallback), else <config_dir>/livesrc/config.toml.
pub fn config_path() -> PathBuf {
    if let Some(p) = env_dir("LIVESRC_CONFIG") {
        return p;
    }
    match config_dir() {
        Some(b) => b.join("livesrc").join("config.toml"),
        None => PathBuf::from("config.toml"),
    }
}

/// Config dir precedence: XDG_CONFIG_HOME, ~/.config (HOME then USERPROFILE),
/// then APPDATA. Returns the first dir containing livesrc/config.toml, or the
/// highest-priority set dir when none exists yet.
pub fn config_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Some(x) = env_dir("XDG_CONFIG_HOME") {
        candidates.push(x);
    }
    if let Some(h) = env_dir("HOME").or_else(|| env_dir("USERPROFILE")) {
        candidates.push(h.join(".config"));
    }
    if let Some(a) = env_dir("APPDATA") {
        candidates.push(a);
    }
    candidates
        .iter()
        .find(|d| d.join("livesrc").join("config.toml").is_file())
        .cloned()
        .or_else(|| candidates.into_iter().next())
}
fn strip_comment(line: &str) -> &str {
    let mut in_q = false;
    let mut prev = '\0';
    for (i, c) in line.char_indices() {
        if c == '"' && prev != '\\' {
            in_q = !in_q;
        }
        if c == '#' && !in_q {
            return &line[..i];
        }
        prev = c;
    }
    line
}

fn unquote(v: &str) -> String {
    let v = v.trim();
    if v.len() >= 2 && v.starts_with('"') && v.ends_with('"') {
        let inner = &v[1..v.len() - 1];
        let mut out = String::with_capacity(inner.len());
        let mut chars = inner.chars();
        while let Some(c) = chars.next() {
            if c == '\\' {
                match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some(other) => out.push(other),
                    None => out.push('\\'),
                }
            } else {
                out.push(c);
            }
        }
        out
    } else if v.len() >= 2 && v.starts_with('\'') && v.ends_with('\'') {
        v[1..v.len() - 1].to_string()
    } else {
        v.to_string()
    }
}

/// Proxy precedence: CLI flag > config > HTTPS_PROXY/https_proxy > ALL_PROXY/all_proxy.
pub fn resolve_proxy(cli: Option<String>, cfg_proxy: Option<String>) -> Option<String> {
    fn pick(v: Option<String>) -> Option<String> {
        v.and_then(|v| {
            let t = v.trim().to_string();
            if t.is_empty() {
                None
            } else {
                Some(t)
            }
        })
    }
    pick(cli)
        .or_else(|| pick(cfg_proxy))
        .or_else(|| pick(std::env::var("HTTPS_PROXY").ok()))
        .or_else(|| pick(std::env::var("https_proxy").ok()))
        .or_else(|| pick(std::env::var("ALL_PROXY").ok()))
        .or_else(|| pick(std::env::var("all_proxy").ok()))
}

/// Netscape cookie file -> platform id -> Cookie header string.
/// Lines: domain, tailmatch, path, secure, expiry, name, value.
/// Comment lines (#...) and blanks are skipped; #HttpOnly_ lines are kept as
/// domain lines (browser exporters prefix HttpOnly cookies with it).
pub fn parse_netscape(text: &str) -> HashMap<String, String> {
    struct Row {
        domain: String,
        name: String,
        value: String,
    }
    let mut rows: Vec<Row> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim_end_matches(['\r', '\n']);
        if line.trim().is_empty() {
            continue;
        }
        let line = line
            .strip_prefix("#HttpOnly_")
            .map(|s| s.to_string())
            .unwrap_or_else(|| line.to_string());
        if line.starts_with('#') {
            continue;
        }
        let fields: Vec<&str> = line.split('\t').collect();
        if fields.len() < 7 {
            continue;
        }
        let domain = fields[0].trim().to_ascii_lowercase();
        let name = fields[5].trim().to_string();
        let value = fields[6..].join("\t");
        let value = value.trim().to_string();
        if domain.is_empty() || name.is_empty() {
            continue;
        }
        rows.push(Row {
            domain,
            name,
            value,
        });
    }
    let mut out: HashMap<String, String> = HashMap::new();
    for (key, _) in PLATFORM_DOMAINS {
        let mut pairs: Vec<String> = Vec::new();
        for r in &rows {
            if domain_matches(r.domain.as_str(), key) {
                pairs.push(format!("{}={}", r.name, r.value));
            }
        }
        if !pairs.is_empty() {
            out.insert(key.to_string(), pairs.join("; "));
        }
    }
    out
}

/// (platform id, cookie domains). The platform id is what session.credentials
/// uses; a hit on any listed domain maps the cookie to that platform.
pub const PLATFORM_DOMAINS: &[(&str, &[&str])] = &[
    ("bilibili", &["bilibili.com"]),
    ("douyu", &["douyu.com"]),
    ("huya", &["huya.com"]),
    ("douyin", &["douyin.com", "bytedance.com"]),
    ("kuaishou", &["kuaishou.com", "ksapisrv.com", "gifshow.com"]),
    ("youtube", &["youtube.com", "google.com"]),
    ("twitch", &["twitch.tv", "ttvnw.net"]),
    ("kick", &["kick.com"]),
];

pub fn domain_matches(cookie_domain: &str, platform_id: &str) -> bool {
    let host = cookie_domain.trim_start_matches('.').to_ascii_lowercase();
    let Some((_, domains)) = PLATFORM_DOMAINS
        .iter()
        .find(|(id, _)| *id == platform_id.to_ascii_lowercase())
    else {
        return false;
    };
    domains
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{}", d)))
}

/// Pick cookies for a platform from a Netscape file the user supplied.
/// Returns the Cookie header string for that platform id, if any.
pub fn cookie_for_platform(text: &str, platform_id: &str) -> Option<String> {
    parse_netscape(text).remove(&platform_id.to_ascii_lowercase())
}
