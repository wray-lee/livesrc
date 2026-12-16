//! Kuaishou platform: GET room page, balanced-brace extract of __INITIAL_STATE__,
//! generic codec-keyed playUrls enumeration + single hlsPlayUrl. No signing, no JS.

use crate::error::Error;
use crate::model::{
    Extraction, Format, LiveStatus, Quality, Room, Selection, Stream, SCHEMA_VERSION,
};
use crate::platform::Platform;
use crate::session::Session;
use crate::transport::Request;
use async_trait::async_trait;
use std::collections::HashMap;

pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";
const REFERER: &str = "https://live.kuaishou.com/";

pub struct Kuaishou;

impl Kuaishou {
    /// (host, path) routing: live.kuaishou.com/u/<id>, *.chenzhongtech.com/fw/live/<id>, v.kuaishou.com short link.
    /// Short links return Some(""): the room id is only known after following the redirect,
    /// so the dispatcher passes the full URL through as the identifier.
    pub fn login_from_url(url: &str) -> Option<String> {
        let u = url.trim();
        let after = u.split_once("://").map(|x| x.1).unwrap_or(u);
        let host_path = after.split(['?', '#']).next()?;
        let mut parts = host_path.split('/');
        let host = parts.next()?.to_ascii_lowercase();
        let segs: Vec<&str> = parts.filter(|s| !s.is_empty()).collect();
        if host == "v.kuaishou.com" {
            return Some(String::new());
        }
        if host == "live.kuaishou.com" {
            if segs.first() == Some(&"u") {
                if let Some(id) = segs.get(1) {
                    if valid_id(id) {
                        return Some((*id).to_string());
                    }
                }
            }
            return None;
        }
        if (host.ends_with(".chenzhongtech.com") || host == "chenzhongtech.com")
            && segs.first() == Some(&"fw")
            && segs.get(1) == Some(&"live")
        {
            if let Some(id) = segs.get(2) {
                if valid_id(id) {
                    return Some((*id).to_string());
                }
            }
        }
        None
    }
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

#[async_trait]
impl Platform for Kuaishou {
    fn id(&self) -> &'static str {
        "kuaishou"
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
        // A URL here is a v.kuaishou.com short link passed through unchanged: fetch it,
        // follow the redirect, derive the room from final_url (falling back to author.id).
        let (lookup_id, page_url) =
            if room_id.starts_with("http://") || room_id.starts_with("https://") {
                ("", room_id.to_string())
            } else {
                (room_id, format!("https://live.kuaishou.com/u/{}", room_id))
            };
        let mut headers = vec![
            ("User-Agent".to_string(), USER_AGENT.to_string()),
            ("Referer".to_string(), REFERER.to_string()),
            (
                "Accept".to_string(),
                "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8".to_string(),
            ),
        ];
        if let Some(cookie) = session.credentials.get("kuaishou") {
            if !cookie.trim().is_empty() {
                headers.push(("Cookie".to_string(), cookie.trim().to_string()));
            }
        }
        let resp = session
            .transport
            .send(&Request {
                method: "GET".into(),
                url: page_url.clone(),
                headers,
                body: None,
            })
            .await?;
        check_status(resp.status, &resp.body)?;
        let state = parse_initial_state(&resp.body)?;
        let entry = select_entry(&state, lookup_id);
        // A valid empty playList for a known room id is an offline detail, not a shape change.
        let empty_list = state
            .pointer("/liveroom/playList")
            .and_then(|v| v.as_array())
            .is_some_and(|l| l.is_empty());
        if empty_list && !lookup_id.is_empty() {
            let (room, streams) =
                build_room_and_streams(&serde_json::Value::Null, lookup_id, &resp.final_url);
            return Ok(Extraction {
                schema_version: SCHEMA_VERSION,
                room,
                streams,
            });
        }
        let entry = entry.ok_or_else(|| {
            Error::platform_changed("kuaishou room page", "missing liveroom.playList")
        })?;
        // errorType page comes with an empty author. Codes observed live: 22 = room/page
        // not found, 2 = "请求过快，请稍后重试" (rate limit / plain HTTP status on other codes).
        let author_id = entry
            .pointer("/author/id")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if author_id.is_empty() {
            if let Some(et) = entry.get("errorType").filter(|v| !v.is_null()) {
                let code = et.get("type").and_then(|v| v.as_i64()).unwrap_or(0);
                let text = et.get("title").and_then(|v| v.as_str()).unwrap_or("");
                return Err(if code == 22 {
                    Error::RoomNotFound(format!("kuaishou room '{}' does not exist", lookup_id))
                } else {
                    Error::RateLimited(format!("kuaishou errorType {}: {}", code, text))
                });
            }
        }
        let (room, mut streams) = build_room_and_streams(entry, lookup_id, &resp.final_url);
        if room.room_id.is_empty() {
            return Err(Error::RoomNotFound(format!(
                "kuaishou room '{}' does not exist",
                lookup_id
            )));
        }
        if room.live_status != LiveStatus::Live {
            return Ok(Extraction {
                schema_version: SCHEMA_VERSION,
                room,
                streams: vec![],
            });
        }
        // Live but no enumerated streams: CDN-switch window. Still report Live with
        // an empty list under Selection::All; under Selection::One a filter cannot match.
        if let Selection::One(filter) = selection {
            let filtered = filter.apply_filter(streams);
            if filtered.is_empty() {
                return Err(Error::NoMatch(format!(
                    "kuaishou {}: no stream matches quality={:?} line={:?} format={:?}",
                    room.room_id, filter.quality, filter.line, filter.format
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

fn check_status(status: u16, body: &str) -> Result<(), Error> {
    match status {
        200..=299 => Ok(()),
        403 | 412 => Err(Error::RateLimited(format!(
            "kuaishou room page returned {} (possible risk control): {}",
            status,
            snippet(body)
        ))),
        404 => Err(Error::RoomNotFound(
            "kuaishou room page returned 404".into(),
        )),
        429 => Err(Error::RateLimited("kuaishou room page returned 429".into())),
        500..=599 => Err(Error::NetworkUnreachable(format!(
            "kuaishou room page returned {}",
            status
        ))),
        _ => Err(Error::platform_changed(
            "kuaishou room page",
            format!("HTTP {}: {}", status, snippet(body)),
        )),
    }
}

fn snippet(s: &str) -> String {
    s.chars().take(200).collect()
}

/// Extract the JS object literal assigned to window.__INITIAL_STATE__ by balanced-brace
/// scan (string/escape aware), then replace bare `undefined` tokens outside strings with
/// `null` and parse as JSON. Handles braces inside string values.
fn parse_initial_state(html: &str) -> Result<serde_json::Value, Error> {
    let marker = "window.__INITIAL_STATE__=";
    let pos = html.find(marker).ok_or_else(|| {
        Error::platform_changed("kuaishou room page", "__INITIAL_STATE__ not found")
    })?;
    let rest = &html[pos + marker.len()..];
    let start_rel = rest.find('{').ok_or_else(|| {
        Error::platform_changed(
            "kuaishou room page",
            "__INITIAL_STATE__ object start not found",
        )
    })?;
    let start = pos + marker.len() + start_rel;
    let end = balanced_end(html, start).ok_or_else(|| {
        Error::platform_changed("kuaishou room page", "__INITIAL_STATE__ object unbalanced")
    })?;
    let literal = &html[start..=end];
    let json_text = undefined_to_null(literal);
    serde_json::from_str(&json_text).map_err(|e| {
        Error::platform_changed(
            "kuaishou room page",
            format!("invalid INITIAL_STATE JSON: {}", e),
        )
    })
}

fn balanced_end(s: &str, start: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth: i32 = 0;
    let mut in_str = false;
    let mut esc = false;
    let mut i = start;
    while i < bytes.len() {
        let b = bytes[i];
        if in_str {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else {
            match b {
                b'"' => in_str = true,
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

fn undefined_to_null(lit: &str) -> String {
    let b = lit.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(b.len());
    let mut in_str = false;
    let mut esc = false;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if in_str {
            out.push(c);
            if esc {
                esc = false;
            } else if c == b'\\' {
                esc = true;
            } else if c == b'"' {
                in_str = false;
            }
            i += 1;
            continue;
        }
        if c == b'"' {
            in_str = true;
            out.push(c);
            i += 1;
            continue;
        }
        if b[i..].starts_with(b"undefined") {
            let prev_ok =
                i == 0 || !(b[i - 1].is_ascii_alphanumeric() || matches!(b[i - 1], b'_' | b'$'));
            let next_idx = i + b"undefined".len();
            let next_ok = next_idx >= b.len()
                || !(b[next_idx].is_ascii_alphanumeric() || matches!(b[next_idx], b'_' | b'$'));
            if prev_ok && next_ok {
                out.extend_from_slice(b"null");
                i = next_idx;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Pick the playList entry: prefer author.id == room_id, else an entry that resolves
/// live, else the first entry. Empty room_id (short link) matches any author.
fn select_entry<'a>(state: &'a serde_json::Value, room_id: &str) -> Option<&'a serde_json::Value> {
    let list = state.pointer("/liveroom/playList")?.as_array()?;
    if list.is_empty() {
        return None;
    }
    if !room_id.is_empty() {
        if let Some(e) = list
            .iter()
            .find(|e| e.pointer("/author/id").and_then(|v| v.as_str()) == Some(room_id))
        {
            return Some(e);
        }
    }
    if let Some(e) = list.iter().find(|e| entry_is_live(e)) {
        return Some(e);
    }
    list.first()
}

fn truthy(v: Option<&serde_json::Value>) -> bool {
    match v {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::Number(n)) => n.as_i64().map(|x| x != 0).unwrap_or(false),
        Some(serde_json::Value::String(s)) => s == "true" || s == "1",
        _ => false,
    }
}

fn entry_is_live(e: &serde_json::Value) -> bool {
    if truthy(e.get("isLiving")) || truthy(e.get("living")) {
        return true;
    }
    e.pointer("/liveStream/id")
        .and_then(|v| v.as_str())
        .map(|s| !s.is_empty())
        .unwrap_or(false)
}

fn str_field(v: &serde_json::Value, key: &str) -> Option<String> {
    v.get(key)
        .and_then(|x| x.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
}

fn build_room_and_streams(
    entry: &serde_json::Value,
    room_id: &str,
    final_url: &str,
) -> (Room, Vec<Stream>) {
    let effective_id = if !room_id.is_empty() {
        room_id.to_string()
    } else if let Some(id) = Kuaishou::login_from_url(final_url).filter(|s| !s.is_empty()) {
        id
    } else {
        entry
            .pointer("/author/id")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string()
    };
    let author = entry
        .get("author")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let streamer = str_field(&author, "name").unwrap_or_else(|| effective_id.clone());
    let live_stream = entry
        .get("liveStream")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let title = [
        entry.get("caption").and_then(|v| v.as_str()),
        entry.get("title").and_then(|v| v.as_str()),
        live_stream.get("caption").and_then(|v| v.as_str()),
        live_stream.get("title").and_then(|v| v.as_str()),
        entry.pointer("/gameInfo/name").and_then(|v| v.as_str()),
        author.get("name").and_then(|v| v.as_str()),
    ]
    .into_iter()
    .flatten()
    .find(|s| !s.is_empty())
    .unwrap_or("")
    .to_string();
    let category = entry
        .pointer("/gameInfo/name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());
    let cover = str_field(&live_stream, "poster");
    let live_status = if entry_is_live(entry) {
        LiveStatus::Live
    } else {
        LiveStatus::Offline
    };
    let room = Room {
        platform: "kuaishou".into(),
        room_id: effective_id.clone(),
        web_url: format!("https://live.kuaishou.com/u/{}", effective_id),
        title,
        streamer,
        live_status,
        viewers: None,
        category,
        cover,
    };
    if room.live_status != LiveStatus::Live {
        return (room, Vec::new());
    }
    let headers = stream_headers();
    let mut streams: Vec<Stream> = Vec::new();
    if let Some(map) = live_stream.get("playUrls").and_then(|v| v.as_object()) {
        for (codec, codec_val) in map {
            let reps = codec_val
                .pointer("/adaptationSet/representation")
                .and_then(|v| v.as_array());
            let Some(reps) = reps else { continue };
            for rep in reps {
                let Some(url) = rep
                    .get("url")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                else {
                    continue;
                };
                let level = rep.get("level").and_then(|v| v.as_i64()).unwrap_or(0);
                let bitrate_kbps = rep.get("bitrate").and_then(|v| v.as_i64()).unwrap_or(0);
                let name = rep
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                streams.push(Stream {
                    quality: Quality {
                        name,
                        rank: level,
                        bitrate_bps: if bitrate_kbps > 0 {
                            Some((bitrate_kbps * 1000) as u64)
                        } else {
                            None
                        },
                        codec: Some(codec.clone()),
                    },
                    line: host_of(url),
                    format: Format::Flv,
                    url: url.to_string(),
                    headers: headers.clone(),
                });
            }
        }
    }
    streams.sort_by(|a, b| {
        b.quality
            .rank
            .cmp(&a.quality.rank)
            .then(b.quality.bitrate_bps.cmp(&a.quality.bitrate_bps))
    });
    if let Some(hls) = live_stream
        .get("hlsPlayUrl")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    {
        streams.push(Stream {
            quality: Quality {
                name: "HLS".into(),
                rank: -1,
                bitrate_bps: None,
                codec: None,
            },
            line: host_of(hls),
            format: Format::Hls,
            url: hls.to_string(),
            headers,
        });
    }
    (room, streams)
}

fn stream_headers() -> HashMap<String, String> {
    let mut h = HashMap::new();
    h.insert("Referer".to_string(), REFERER.to_string());
    h.insert("User-Agent".to_string(), USER_AGENT.to_string());
    h
}

fn host_of(url: &str) -> String {
    url.split("://")
        .nth(1)
        .and_then(|r| r.split('/').next())
        .unwrap_or("")
        .to_string()
}
