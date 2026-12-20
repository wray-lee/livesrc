//! livesrc-core: resolve a live room from user input into stream URLs.
//! Single public extract entry (Seam A); platform implementations stay internal.

mod bilibili;
pub mod config;
mod douyin;
mod douyu;
pub mod error;
pub mod hls;
mod huya;
mod kick;
mod kuaishou;
pub mod model;
mod platform;
pub mod session;
pub mod transport;
mod twitch;
mod youtube;

pub use douyu::compute_auth as douyu_compute_auth;

pub use config::{
    cookie_for_platform, domain_matches, parse_netscape, resolve_proxy, Config, PLATFORM_DOMAINS,
};
pub use error::{Category, Error};
pub use model::{Extraction, Filter, Format, LiveStatus, Quality, Room, Selection, Stream};
pub use session::Session;
pub use transport::{
    redact_line, redact_url, ManagedTransport, RecordEntry, TransportCtx, Verbosity,
};

use std::sync::Arc;
use transport::Request;

/// Max requests spent following short links when no platform matches the URL.
const MAX_SHORT_LINK_FETCHES: usize = 3;

/// Extract the first URL from arbitrary pasted text (share text).
/// Scans for the earliest http:// / https:// / www. token and keeps ASCII
/// URL characters, so URLs glued to CJK share text or punctuation still work.
pub fn first_url(input: &str) -> Option<String> {
    let lower = input.to_ascii_lowercase();
    let mut starts: Vec<usize> = ["http://", "https://", "www."]
        .iter()
        .flat_map(|pat| lower.match_indices(pat).map(move |(i, _)| i))
        .filter(|&i| {
            input[..i].chars().next_back().is_none_or(|c| {
                !c.is_ascii_alphanumeric() && !matches!(c, '.' | '/' | '-' | '_' | '@')
            })
        })
        .collect();
    starts.sort_unstable();
    for start in starts {
        let rest = &input[start..];
        let end = rest
            .char_indices()
            .find(|&(_, c)| {
                !c.is_ascii_graphic()
                    || matches!(c, '"' | '\'' | '<' | '>' | '`' | '|' | '\\' | '^')
            })
            .map(|(i, _)| i)
            .unwrap_or(rest.len());
        let token = rest[..end].trim_end_matches(|c: char| {
            matches!(
                c,
                '.' | ',' | ';' | ':' | '!' | '?' | ')' | ']' | '}' | '\'' | '"'
            )
        });
        let has_body = ["http://", "https://", "www."]
            .iter()
            .any(|pat| token.to_ascii_lowercase().starts_with(pat) && token.len() > pat.len());
        if has_body {
            return Some(token.to_string());
        }
    }
    None
}

fn with_scheme(u: &str) -> String {
    let http = u
        .get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("http://"));
    let https = u
        .get(..8)
        .is_some_and(|p| p.eq_ignore_ascii_case("https://"));
    if http || https {
        u.to_string()
    } else {
        format!("https://{}", u)
    }
}

fn match_platform<'a>(
    platforms: &'a [Arc<dyn platform::Platform>],
    url: &str,
) -> Option<(&'a Arc<dyn platform::Platform>, String)> {
    for p in platforms {
        if let Some(id) = p.match_url(url) {
            // Short link (empty identifier): hand the URL through unchanged so the
            // platform can fetch it, follow the redirect and normalise from final_url.
            let login = if id.is_empty() { url.to_string() } else { id };
            return Some((p, login));
        }
    }
    None
}

/// The single public extract entry (Seam A).
/// Input: pasted text / URL / `platform:room` shorthand. Pure numbers are unsupported.
/// Selection::All returns every stream; Selection::One(filter) returns 0 or 1 stream
/// (Error::NoMatch when the filter matches nothing).
/// Platform registry below is the single dispatch list: add a platform = new module + one line here.
pub async fn extract(
    session: &Arc<Session>,
    input: &str,
    selection: Selection,
) -> Result<Extraction, Error> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(Error::UnsupportedInput("empty input".into()));
    }
    if trimmed.chars().all(|c| c.is_ascii_digit()) {
        return Err(Error::UnsupportedInput(
            "bare numbers are not supported; use '<platform>:<room>' or a room URL".into(),
        ));
    }
    // Single registry: add a platform = new module + one line here.
    let platforms: Vec<Arc<dyn platform::Platform>> = vec![
        Arc::new(twitch::Twitch),
        Arc::new(huya::Huya),
        Arc::new(douyu::Douyu),
        Arc::new(bilibili::Bilibili),
        Arc::new(kuaishou::Kuaishou),
        Arc::new(douyin::Douyin),
        Arc::new(youtube::Youtube),
        Arc::new(kick::Kick),
    ];
    let supported = platforms
        .iter()
        .map(|p| p.id())
        .collect::<Vec<_>>()
        .join(", ");
    // platform:room shorthand (e.g. twitch:dakotaz); platform id is case-insensitive
    if let Some((plat, room)) = trimmed.split_once(':') {
        let rest = room.trim();
        if !rest.is_empty() && !rest.contains("://") && !trimmed.contains("://") {
            let want = plat.trim().to_ascii_lowercase();
            for p in &platforms {
                if p.id() == want {
                    // room part passes through unchanged (ids are case-sensitive on
                    // several platforms); each platform normalises its own ids.
                    return p.extract(session, rest, &selection).await;
                }
            }
            return Err(Error::UnsupportedInput(format!(
                "platform '{}' is not supported; supported: {}",
                plat.trim(),
                supported
            )));
        }
    }
    let raw_url = first_url(trimmed)
        .ok_or_else(|| Error::UnsupportedInput("no URL found in input".into()))?;
    let mut url = with_scheme(&raw_url);
    if let Some((p, login)) = match_platform(&platforms, &url) {
        return p.extract(session, &login, &selection).await;
    }
    // Opaque short links: GET through the transport (real client follows redirects)
    // and re-match on Response.final_url, bounded to MAX_SHORT_LINK_FETCHES requests.
    // Transport errors and non-redirecting responses fall through to unsupported.
    for _ in 0..MAX_SHORT_LINK_FETCHES {
        let Ok(resp) = session
            .transport
            .send(&Request {
                method: "GET".into(),
                url: url.clone(),
                headers: vec![],
                body: None,
            })
            .await
        else {
            break;
        };
        let next = resp.final_url.trim().to_string();
        if next.is_empty() || next == url {
            break;
        }
        url = next;
        if let Some((p, login)) = match_platform(&platforms, &url) {
            return p.extract(session, &login, &selection).await;
        }
        // Real transport resolves redirects itself (final status is non-3xx), so
        // only replay fixtures chain hops explicitly; stop once resolved.
        if !(300..400).contains(&resp.status) {
            break;
        }
    }
    Err(Error::UnsupportedInput(format!(
        "unrecognized live-room URL: {} (supported platforms: {})",
        raw_url, supported
    )))
}
