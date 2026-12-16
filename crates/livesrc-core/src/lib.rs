//! livesrc-core: resolve a live room from user input into stream URLs.
//! Single public extract entry (Seam A); platform implementations stay internal.

mod bilibili;
mod douyin;
mod douyu;
pub mod error;
pub mod hls;
mod huya;
mod kuaishou;
pub mod model;
mod platform;
pub mod session;
pub mod transport;
mod twitch;

pub use douyu::compute_auth as douyu_compute_auth;

pub use error::{Category, Error};
pub use huya::build_anticode;
pub use model::{Extraction, Filter, Format, LiveStatus, Quality, Room, Selection, Stream};
pub use session::Session;

use std::sync::Arc;

/// Extract the first URL-like token from arbitrary pasted text (share text).
/// shortcut: whitespace split; upgrade when a URL is glued to CJK punctuation.
pub fn first_url(input: &str) -> Option<String> {
    for tok in input.split_whitespace() {
        let t = tok.trim_matches(|c: char| {
            matches!(
                c,
                '"' | '\''
                    | '<'
                    | '>'
                    | '('
                    | ')'
                    | '['
                    | ']'
                    | '{'
                    | '}'
                    | '，'
                    | '。'
                    | '、'
                    | '；'
                    | '：'
            )
        });
        if t.contains("://") || t.starts_with("www.") {
            return Some(t.to_string());
        }
    }
    // Whole input may be a bare URL without scheme handled above; also accept single token URL.
    let t = input.trim();
    if t.contains("://") {
        return Some(t.to_string());
    }
    None
}

fn with_scheme(u: &str) -> String {
    if u.starts_with("http://") || u.starts_with("https://") {
        u.to_string()
    } else {
        format!("https://{}", u)
    }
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
    ];
    let supported = platforms
        .iter()
        .map(|p| p.id())
        .collect::<Vec<_>>()
        .join(", ");
    // platform:room shorthand (e.g. twitch:dakotaz)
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
    let url = with_scheme(&raw_url);
    // Follow redirects for short links is handled by the real transport client;
    // for replay the fixture URL already points at the final host.
    for p in &platforms {
        if let Some(login) = p.match_url(&url) {
            // Short link (empty identifier): hand the URL through unchanged so the
            // platform can fetch it, follow the redirect and normalise from final_url.
            let login = if login.is_empty() { url.clone() } else { login };
            return p.extract(session, &login, &selection).await;
        }
    }
    Err(Error::UnsupportedInput(format!(
        "unrecognized live-room URL: {} (supported platforms: {})",
        raw_url, supported
    )))
}
