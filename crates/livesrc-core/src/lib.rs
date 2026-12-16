//! livesrc-core: resolve a live room from user input into stream URLs.
//! Single public extract entry (Seam A); platform implementations stay internal.

pub mod error;
pub mod hls;
pub mod model;
mod platform;
pub mod session;
pub mod transport;
mod twitch;

pub use error::{Category, Error};
pub use model::{Extraction, Format, LiveStatus, Quality, Room, Selection, Stream};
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
/// Selection::All returns every stream; Selection::One returns at most the best one.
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
    // platform:room shorthand (e.g. twitch:dakotaz) — only twitch wired in ticket 01.
    if let Some((plat, room)) = trimmed.split_once(':') {
        let rest = room.trim();
        if !rest.is_empty() && !rest.contains("://") && !trimmed.contains("://") {
            match plat.trim().to_ascii_lowercase().as_str() {
                "twitch" => {
                    let p = twitch::Twitch;
                    return platform::Platform::extract(
                        &p,
                        session,
                        &rest.to_ascii_lowercase(),
                        &selection,
                    )
                    .await;
                }
                other => {
                    return Err(Error::UnsupportedInput(format!(
                        "platform '{}' is not supported yet",
                        other
                    )));
                }
            }
        }
    }
    let raw_url = first_url(trimmed)
        .ok_or_else(|| Error::UnsupportedInput("no URL found in input".into()))?;
    let url = with_scheme(&raw_url);
    // Follow redirects for short links is handled by the real transport client;
    // for replay the fixture URL already points at the final host.
    let p = twitch::Twitch;
    if let Some(login) = <twitch::Twitch as platform::Platform>::match_url(&p, &url) {
        return platform::Platform::extract(&p, session, &login, &selection).await;
    }
    Err(Error::UnsupportedInput(format!(
        "unrecognized live-room URL: {}",
        raw_url
    )))
}
