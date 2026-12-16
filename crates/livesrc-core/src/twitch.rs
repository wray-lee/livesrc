//! Twitch platform: GQL metadata + playback token + usher v2 master playlist.
//! Constants (Client-ID, persisted hashes) live here; hashes rotate, keep in one place.

use crate::error::Error;
use crate::model::{Extraction, LiveStatus, Room, Selection, SCHEMA_VERSION};
use crate::platform::Platform;
use crate::session::Session;
use crate::transport::Request;
use async_trait::async_trait;

pub const CLIENT_ID: &str = "kimne78kx3ncx6brgo4mv6wki5h1ko"; // streamlink/seam web client
pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const GQL_URL: &str = "https://gql.twitch.tv/gql";
// yt-dlp hashes (verified live 2026-12-16 against gql.twitch.tv)
const HASH_STREAM_METADATA: &str =
    "ad022ca32220d5523d03a23cbcb5beaa1e0999889c1f8f78f9f2520dafb5cae6";
const HASH_COMSCORE: &str = "e1edae8122517d013405f237ffcc124515dc6ded82480a88daef69c83b53ac01";

pub struct Twitch;

/// First path segments that are site pages, not channel logins.
const RESERVED: &[&str] = &[
    "directory",
    "search",
    "settings",
    "downloads",
    "jobs",
    "p",
    "turbo",
    "subscriptions",
    "inventory",
    "wallet",
    "friends",
    "messages",
    "prime",
    "store",
    "videos",
    "video",
    "clip",
    "clips",
    "following",
    "dashboard",
    "squad",
    "team",
    "login",
    "signup",
    "logout",
    "about",
    "help",
    "support",
    "legal",
    "privacy",
    "terms",
    "cookies",
    "press",
    "blog",
    "news",
    "events",
    "products",
    "giftcard",
    "bits",
    "drops",
    "rewards",
    "mobile",
    "apps",
    "studio",
    "creator",
    "embed",
    "affiliate",
    "partnership",
];

impl Twitch {
    pub fn login_from_url(url: &str) -> Option<String> {
        let u = url.trim();
        // player.twitch.tv/?channel=<login> -- matched by parsed host, not substring.
        let after_scheme = u.split_once("://").map(|x| x.1).unwrap_or(u);
        let host_only = after_scheme
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if host_only == "player.twitch.tv" {
            for part in u.split(['?', '&']) {
                if let Some(v) = part.strip_prefix("channel=") {
                    if !v.is_empty() {
                        return Some(v.to_ascii_lowercase());
                    }
                }
            }
            return None;
        }
        let after = u.split_once("://").map(|x| x.1).unwrap_or(u);
        let host_path = after.split(['?', '#']).next()?;
        let mut parts = host_path.split('/');
        let host = parts.next()?.to_ascii_lowercase();
        let is_twitch_host = host == "twitch.tv" || host.ends_with(".twitch.tv");
        if !is_twitch_host {
            return None;
        }
        if host.starts_with("clips.") {
            return None;
        }
        let first = parts.next().unwrap_or("");
        if first.is_empty() {
            return None;
        }
        let low = first.to_ascii_lowercase();
        if RESERVED.contains(&low.as_str()) {
            return None;
        }
        Some(low)
    }
}

#[async_trait]
impl Platform for Twitch {
    fn id(&self) -> &'static str {
        "twitch"
    }
    fn match_url(&self, url: &str) -> Option<String> {
        Self::login_from_url(url)
    }

    async fn extract(
        &self,
        session: &Session,
        room_id: &str,
        selection: &Selection,
    ) -> Result<Extraction, Error> {
        let login = room_id.to_ascii_lowercase();
        // ---- Step 1: metadata (batched persisted queries) ----
        let meta_body = serde_json::json!([
            {"operationName":"StreamMetadata","variables":{"channelLogin":login,"includeIsDJ":true},"extensions":{"persistedQuery":{"version":1,"sha256Hash":HASH_STREAM_METADATA}}},
            {"operationName":"ComscoreStreamingQuery","variables":{"channel":login,"clipSlug":"","isClip":false,"isLive":true,"isVodOrCollection":false,"vodID":""},"extensions":{"persistedQuery":{"version":1,"sha256Hash":HASH_COMSCORE}}},
        ]).to_string();
        let mut headers = vec![
            ("Client-ID".to_string(), CLIENT_ID.to_string()),
            (
                "Content-Type".to_string(),
                "text/plain;charset=UTF-8".to_string(),
            ),
            ("User-Agent".to_string(), USER_AGENT.to_string()),
        ];
        if let Some(tok) = session.credentials.get("twitch") {
            // cookie may be a full cookie string or bare auth-token value
            let v = extract_auth_token(tok).unwrap_or_else(|| tok.trim().to_string());
            if !v.is_empty() {
                headers.push(("Authorization".to_string(), format!("OAuth {}", v)));
            }
        }
        let resp = session
            .transport
            .send(&Request {
                method: "POST".into(),
                url: GQL_URL.into(),
                headers: headers.clone(),
                body: Some(meta_body),
            })
            .await?;
        check_status(resp.status, &resp.body, "twitch metadata")?;
        let meta: serde_json::Value = serde_json::from_str(&resp.body).map_err(|e| {
            Error::platform_changed("twitch metadata", format!("invalid JSON: {}", e))
        })?;
        let (streamer, title, live, category, cover) = parse_metadata(&meta, &login)?;
        let _ = &cover;

        let room = Room {
            platform: "twitch".into(),
            room_id: login.clone(),
            web_url: format!("https://www.twitch.tv/{}", login),
            title,
            streamer,
            live_status: live,
            viewers: None,
            category,
            cover: None, // profile avatar is not a room cover; fixture has no stream preview
        };

        if matches!(selection, Selection::One(_)) && room.live_status != LiveStatus::Live {
            return Ok(Extraction {
                schema_version: SCHEMA_VERSION,
                room,
                streams: vec![],
            });
        }
        if room.live_status != LiveStatus::Live {
            // Offline: token+usher would 404 (verified); return empty streams.
            return Ok(Extraction {
                schema_version: SCHEMA_VERSION,
                room,
                streams: vec![],
            });
        }

        // ---- Step 2: playback access token (raw query, no persisted hash) ----
        let tok_body = serde_json::json!([
            {"query":"query PlaybackAccessToken($login: String!) { streamPlaybackAccessToken(channelName: $login, params: {platform: \"web\", playerBackend: \"mediaplayer\", playerType: \"site\"}) { value signature } }","variables":{"login":login}}
        ]).to_string();
        let tresp = session
            .transport
            .send(&Request {
                method: "POST".into(),
                url: GQL_URL.into(),
                headers,
                body: Some(tok_body),
            })
            .await?;
        check_status(tresp.status, &tresp.body, "twitch token")?;
        let tok_json: serde_json::Value = serde_json::from_str(&tresp.body)
            .map_err(|e| Error::platform_changed("twitch token", format!("invalid JSON: {}", e)))?;
        let (value, signature) = parse_token(&tok_json)?;

        // ---- Step 3: usher v2 master playlist ----
        let p = 1000000 + (session.rng.next_u64() % 9000000);
        let url = format!(
            "https://usher.ttvnw.net/api/v2/channel/hls/{}.m3u8?platform=web&p={}&allow_source=true&allow_audio_only=true&playlist_include_framerate=true&multigroup_video=true&supported_codecs=h264,h265,av1&sig={}&token={}&fast_bread=true",
            login, p, signature, urlencode(&value)
        );
        let uresp = session
            .transport
            .send(&Request {
                method: "GET".into(),
                url,
                headers: vec![
                    ("User-Agent".into(), USER_AGENT.into()),
                    ("Referer".into(), "https://player.twitch.tv".into()),
                    ("Origin".into(), "https://player.twitch.tv".into()),
                ],
                body: None,
            })
            .await?;
        if uresp.status == 404 {
            // Channel went offline between metadata and usher (or no live broadcast).
            let mut room2 = room.clone();
            room2.live_status = LiveStatus::Offline;
            return Ok(Extraction {
                schema_version: SCHEMA_VERSION,
                room: room2,
                streams: vec![],
            });
        }
        check_status(uresp.status, &uresp.body, "twitch usher")?;
        if !uresp.body.contains("#EXTM3U") {
            return Err(Error::platform_changed(
                "twitch usher",
                snippet(&uresp.body),
            ));
        }
        let mut streams = crate::hls::parse_master(&uresp.body);
        // Twitch usher needs Referer/Origin to fetch variants: record them on each stream.
        for st in &mut streams {
            st.headers
                .insert("Referer".into(), "https://player.twitch.tv".into());
            st.headers
                .insert("Origin".into(), "https://player.twitch.tv".into());
        }
        if let Selection::One(filter) = selection {
            let filtered = filter.apply_filter(streams);
            if filtered.is_empty() {
                return Err(Error::NoMatch(format!(
                    "twitch {}: no stream matches quality={:?} line={:?} format={:?}",
                    login, filter.quality, filter.line, filter.format
                )));
            }
            streams = filtered;
        }
        Ok(Extraction {
            schema_version: SCHEMA_VERSION,
            room,
            streams,
        })
    }
}

pub fn extract_auth_token(cookie: &str) -> Option<String> {
    for part in cookie.split(';') {
        let part = part.trim();
        if let Some(v) = part.strip_prefix("auth-token=") {
            return Some(v.trim().to_string());
        }
    }
    None
}

pub fn urlencode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}

fn snippet(s: &str) -> String {
    s.chars().take(200).collect()
}

fn check_status(status: u16, body: &str, step: &'static str) -> Result<(), Error> {
    match status {
        200..=299 => Ok(()),
        401 => Err(Error::CredentialsInvalid(format!("{} returned 401", step))),
        403 => Err(Error::RateLimited(format!(
            "{} returned 403 (possible risk control): {}",
            step,
            snippet(body)
        ))),
        404 => Err(Error::RoomNotFound(format!("{} returned 404", step))),
        429 => Err(Error::RateLimited(format!("{} returned 429", step))),
        500..=599 => Err(Error::NetworkUnreachable(format!(
            "{} returned {}",
            step, status
        ))),
        _ => Err(Error::platform_changed(
            step,
            format!("HTTP {}: {}", status, snippet(body)),
        )),
    }
}

/// Returns (streamer, title, live_status, category, cover).
/// user == null => RoomNotFound. stream == null => Offline (title from broadcastSettings/lastBroadcast).
type Metadata = (String, String, LiveStatus, Option<String>, Option<String>);
fn parse_metadata(meta: &serde_json::Value, login: &str) -> Result<Metadata, Error> {
    let arr = meta.as_array().ok_or_else(|| {
        Error::platform_changed("twitch metadata", "response is not a JSON array")
    })?;
    let first = arr
        .first()
        .ok_or_else(|| Error::platform_changed("twitch metadata", "empty response"))?;
    if let Some(errs) = first.get("errors") {
        if !errs.is_null() && errs.as_array().map(|a| !a.is_empty()).unwrap_or(false) {
            return Err(Error::platform_changed(
                "twitch metadata",
                snippet(&errs.to_string()),
            ));
        }
    }
    let user = first
        .pointer("/data/user")
        .ok_or_else(|| Error::platform_changed("twitch metadata", "missing data.user"))?;
    if user.is_null() {
        return Err(Error::RoomNotFound(format!(
            "twitch channel '{}' does not exist",
            login
        )));
    }
    let second_user = arr
        .get(1)
        .and_then(|v| v.pointer("/data/user"))
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let streamer = second_user
        .get("displayName")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string())
        .unwrap_or_else(|| login.to_string());
    let title = second_user
        .pointer("/broadcastSettings/title")
        .and_then(|v| v.as_str())
        .or_else(|| {
            user.pointer("/lastBroadcast/title")
                .and_then(|v| v.as_str())
        })
        .unwrap_or("")
        .to_string();
    let stream = user.get("stream");
    let live = match stream {
        None | Some(serde_json::Value::Null) => LiveStatus::Offline,
        Some(s) => {
            let t = s.get("type").and_then(|v| v.as_str()).unwrap_or("");
            if t == "live" {
                LiveStatus::Live
            } else {
                LiveStatus::Rerun
            }
        }
    };
    let category = user
        .pointer("/stream/game/name")
        .and_then(|v| v.as_str())
        .or_else(|| {
            second_user
                .pointer("/stream/game/name")
                .and_then(|v| v.as_str())
        })
        .map(|s| s.to_string());
    let cover = user
        .get("profileImageURL")
        .and_then(|v| v.as_str())
        .map(|s| s.to_string());
    Ok((streamer, title, live, category, cover))
}

fn parse_token(tok: &serde_json::Value) -> Result<(String, String), Error> {
    let t = tok
        .pointer("/0/data/streamPlaybackAccessToken")
        .ok_or_else(|| {
            Error::platform_changed("twitch token", "missing streamPlaybackAccessToken")
        })?;
    if t.is_null() {
        return Err(Error::platform_changed(
            "twitch token",
            "empty access token (channel may be offline)",
        ));
    }
    let value = t
        .get("value")
        .and_then(|v| v.as_str())
        .ok_or_else(|| Error::platform_changed("twitch token", "missing token value"))?;
    let signature = t
        .get("signature")
        .and_then(|v| v.as_str())
        .ok_or_else(|| Error::platform_changed("twitch token", "missing token signature"))?;
    // Surface geoblock / forbidden from inner token JSON when present.
    if let Ok(inner) = serde_json::from_str::<serde_json::Value>(value) {
        let forbidden = inner
            .pointer("/authorization/forbidden")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        if forbidden {
            let reason = inner
                .pointer("/authorization/reason")
                .and_then(|v| v.as_str())
                .unwrap_or("forbidden");
            return Err(Error::RegionRestricted(format!(
                "twitch playback forbidden: {}",
                reason
            )));
        }
        if let Some(gb) = inner.get("geoblock_reason").and_then(|v| v.as_str()) {
            if !gb.is_empty() {
                return Err(Error::RegionRestricted(format!("twitch geoblock: {}", gb)));
            }
        }
    }
    Ok((value.to_string(), signature.to_string()))
}
