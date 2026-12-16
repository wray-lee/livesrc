//! Huya platform: web room page scrape + anti-code recompute (biliup build_anticode).
//! WUP getCdnTokenInfoEx is the documented primary token source, but the current
//! transport carries String bodies; binary WUP needs a bytes extension first.
//! Page anti-code rebuilt with the same formula plays live (verified 2026-12-16):
//! FLV needs Referer/Origin/Chrome UA, HLS plays with the rebuilt code.

use crate::error::Error;
use crate::model::{
    Extraction, Format, LiveStatus, Quality, Room, Selection, Stream, SCHEMA_VERSION,
};
use crate::platform::Platform;
use crate::session::Session;
use crate::transport::Request;
use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD, Engine as _};
use md5::{Digest, Md5};
use std::collections::HashMap;

pub const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";
const WEB_BASE: &str = "https://www.huya.com";

pub struct Huya;

impl Huya {
    /// First path segment on a huya host is the room id/alias; /video/ is VOD.
    pub fn room_from_url(url: &str) -> Option<String> {
        let after = url.split_once("://").map(|x| x.1).unwrap_or(url);
        let host_path = after.split(['?', '#']).next()?;
        let mut parts = host_path.split('/');
        let host = parts.next()?.to_ascii_lowercase();
        if !(host == "huya.com" || host.ends_with(".huya.com")) {
            return None;
        }
        let first = parts.next().unwrap_or("");
        if first.is_empty() || first.eq_ignore_ascii_case("video") {
            return None;
        }
        Some(first.to_string())
    }

    fn is_numeric(s: &str) -> bool {
        !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
    }
}

#[async_trait]
impl Platform for Huya {
    fn id(&self) -> &'static str {
        "huya"
    }
    fn match_url(&self, url: &str) -> Option<String> {
        Self::room_from_url(url)
    }

    async fn extract(
        &self,
        session: &Session,
        room_id: &str,
        selection: &Selection,
    ) -> Result<Extraction, Error> {
        // Alias resolution needs a page fetch; numeric ids go straight through.
        // No in-process cache: Session is shared and stateless by design.
        let mut resolved = room_id.trim().to_string();
        if !Self::is_numeric(&resolved) {
            let page = fetch_page(session, &resolved).await?;
            let tt = parse_tt_room_data(&page)
                .ok_or_else(|| Error::platform_changed("huya room page", "TT_ROOM_DATA missing"))?;
            resolved = match tt.get("profileRoom") {
                Some(v) => v
                    .as_u64()
                    .map(|n| n.to_string())
                    .or_else(|| v.as_str().map(|s| s.to_string()))
                    .filter(|s| !s.is_empty() && s != "0"),
                None => None,
            }
            .ok_or_else(|| {
                Error::RoomNotFound(format!("huya alias '{}' has no profileRoom", room_id))
            })?;
            // fall through: the alias page already fetched may also carry streams;
            // refetch by numeric id for a consistent single code path.
        }

        let room_url = format!("{WEB_BASE}/{}", resolved);
        let page = fetch_page(session, &resolved).await?;
        let tt = parse_tt_room_data(&page);
        let state = tt
            .as_ref()
            .and_then(|v| v.get("state"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let profile_room = tt
            .as_ref()
            .and_then(|v| v.get("profileRoom"))
            .and_then(|v| v.as_u64());
        if state != "ON" && profile_room == Some(0) {
            return Err(Error::RoomNotFound(format!(
                "huya room '{}' does not exist",
                resolved
            )));
        }

        let stream_blob = extract_stream_blob(&page);
        let (live_info, stream_lines, bitrates) = match &stream_blob {
            Some(v) => {
                let data0 = v
                    .get("data")
                    .and_then(|d| d.as_array())
                    .and_then(|a| a.first())
                    .cloned()
                    .unwrap_or(serde_json::Value::Null);
                let li = data0
                    .get("gameLiveInfo")
                    .cloned()
                    .unwrap_or(serde_json::Value::Null);
                let lines = data0
                    .get("gameStreamInfoList")
                    .and_then(|x| x.as_array())
                    .cloned()
                    .unwrap_or_default();
                let brs = v
                    .get("vMultiStreamInfo")
                    .and_then(|x| x.as_array())
                    .cloned()
                    .unwrap_or_default();
                (li, lines, brs)
            }
            None => (serde_json::Value::Null, Vec::new(), Vec::new()),
        };
        if stream_blob.is_none() && state == "ON" {
            return Err(Error::platform_changed(
                "huya room page",
                "stream JSON not found in page",
            ));
        }

        let title = str_field(&live_info, "roomName", &tt, "roomName");
        let streamer = str_field(&live_info, "nick", &tt, "nick");
        let cover = str_field(&live_info, "screenshot", &tt, "").replace("http://", "https://");
        let category = str_field(&live_info, "gameFullName", &tt, "gameFullName");
        let viewers = live_info
            .get("totalCount")
            .and_then(|v| v.as_u64())
            .or_else(|| {
                tt.as_ref()
                    .and_then(|v| v.get("totalCount"))
                    .and_then(|v| v.as_u64())
            });
        let is_replay = matches!(state.as_str(), "REPLAY")
            || tt
                .as_ref()
                .and_then(|v| v.get("isReplay"))
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
            || is_replay_title(&title);
        let live_status = if is_replay {
            LiveStatus::Rerun
        } else if state == "ON" && !stream_lines.is_empty() && !bitrates.is_empty() {
            LiveStatus::Live
        } else {
            LiveStatus::Offline
        };

        let room = Room {
            platform: "huya".into(),
            room_id: resolved.clone(),
            web_url: room_url,
            title: if title.is_empty() {
                streamer.clone()
            } else {
                title
            },
            streamer,
            live_status,
            viewers,
            category: if category.is_empty() {
                None
            } else {
                Some(category)
            },
            cover: if cover.is_empty() { None } else { Some(cover) },
        };

        if room.live_status != LiveStatus::Live {
            return Ok(Extraction {
                schema_version: SCHEMA_VERSION,
                room,
                streams: vec![],
            });
        }

        let now_ms = session.clock.now_millis();
        let fallback_bitrate = jnum(&live_info, "bitRate");
        let streams = build_streams(&stream_lines, &bitrates, fallback_bitrate, session, now_ms)?;
        let streams = apply_selection(streams, selection, &resolved)?;
        Ok(Extraction {
            schema_version: SCHEMA_VERSION,
            room,
            streams,
        })
    }
}

async fn fetch_page(session: &Session, id: &str) -> Result<String, Error> {
    let url = format!("{WEB_BASE}/{}", id);
    let mut headers = vec![
        ("User-Agent".to_string(), USER_AGENT.to_string()),
        ("Referer".to_string(), url.clone()),
    ];
    if let Some(cookie) = session.credentials.get("huya") {
        if !cookie.trim().is_empty() {
            headers.push(("Cookie".to_string(), cookie.trim().to_string()));
        }
    }
    let resp = session
        .transport
        .send(&Request {
            method: "GET".into(),
            url,
            headers,
            body: None,
        })
        .await?;
    match resp.status {
        200..=299 => {}
        403 | 412 => {
            return Err(Error::RateLimited(format!(
                "huya room page returned {} (possible risk control)",
                resp.status
            )))
        }
        429 => return Err(Error::RateLimited("huya room page returned 429".into())),
        500..=599 => {
            return Err(Error::NetworkUnreachable(format!(
                "huya room page returned {}",
                resp.status
            )))
        }
        other => {
            return Err(Error::platform_changed(
                "huya room page",
                format!("HTTP {}", other),
            ))
        }
    }
    let body = resp.body.clone();
    if body.contains("找不到这个主播") || body.contains("该主播涉嫌违规，正在整改中")
    {
        return Err(Error::RoomNotFound(format!(
            "huya room '{}' is unavailable",
            id
        )));
    }
    Ok(body)
}

fn str_field(
    live_info: &serde_json::Value,
    key: &str,
    tt: &Option<serde_json::Value>,
    tt_key: &str,
) -> String {
    if let Some(s) = live_info.get(key).and_then(|v| v.as_str()) {
        if !s.is_empty() {
            return s.to_string();
        }
    }
    if !tt_key.is_empty() {
        if let Some(v) = tt {
            if let Some(s) = v.get(tt_key).and_then(|x| x.as_str()) {
                return s.to_string();
            }
        }
    }
    String::new()
}

fn is_replay_title(title: &str) -> bool {
    // biliup rule: first/last 3 chars contain 回放 or 重播.
    let head: String = title.chars().take(3).collect();
    let tail: String = title
        .chars()
        .skip(title.chars().count().saturating_sub(3))
        .collect();
    [head, tail]
        .iter()
        .any(|s| s.contains("回放") || s.contains("重播"))
}

/// Balanced-brace scan (string-aware) from the first { or [ at/after start.
fn find_json_value_end(input: &str, start: usize) -> Option<usize> {
    let bytes = input.as_bytes();
    let mut idx = start;
    while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
        idx += 1;
    }
    let closing = match *bytes.get(idx)? {
        b'{' => b'}',
        b'[' => b']',
        _ => return None,
    };
    let mut depth = 0usize;
    let mut in_string = false;
    let mut escaped = false;
    for (offset, byte) in bytes[idx..].iter().copied().enumerate() {
        if in_string {
            if escaped {
                escaped = false;
            } else if byte == b'\\' {
                escaped = true;
            } else if byte == b'"' {
                in_string = false;
            }
            continue;
        }
        match byte {
            b'"' => in_string = true,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => {
                if depth == 0 {
                    return None;
                }
                depth -= 1;
                if depth == 0 && byte == closing {
                    return Some(idx + offset + 1);
                }
            }
            _ => {}
        }
    }
    None
}

fn extract_json_after(page: &str, marker: &str) -> Option<serde_json::Value> {
    let pos = page.find(marker)?;
    let start = pos + marker.len();
    let end = find_json_value_end(page, start)?;
    serde_json::from_str(page[start..end].trim()).ok()
}

fn parse_tt_room_data(page: &str) -> Option<serde_json::Value> {
    extract_json_after(page, "var TT_ROOM_DATA = ")
}

fn extract_stream_blob(page: &str) -> Option<serde_json::Value> {
    extract_json_after(page, "stream: ")
}

fn decode_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
}

fn parse_query(q: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for part in q.split('&') {
        if let Some((k, v)) = part.split_once('=') {
            out.insert(percent_decode(k), percent_decode(v));
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(b) = u8::from_str_radix(h, 16) {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn percent_encode(s: &str) -> String {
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

fn md5_hex(input: &str) -> String {
    let mut h = Md5::new();
    h.update(input.as_bytes());
    h.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}

/// rotl8 on low 32 bits (biliup rotl64): ((x<<8)|(x>>24)) & 0xFFFFFFFF | (x & !0xFFFFFFFF).
fn rotl8_low32(x: u64) -> u64 {
    (((x & 0xFFFF_FFFF) << 8) | ((x & 0xFFFF_FFFF) >> 24)) & 0xFFFF_FFFF | (x & !0xFFFF_FFFF)
}

/// Rebuild the anti-code query (biliup build_anticode port).
/// Pure function; now_ms and uuid are injected for known-answer tests.
/// Returns the input unchanged when it carries no fm param.
pub fn build_anticode(
    stream_name: &str,
    anti_code: &str,
    presenter_uid: u64,
    now_ms: u64,
    uuid: u64,
) -> String {
    let query = parse_query(anti_code);
    let Some(fm_raw) = query.get("fm") else {
        return anti_code.to_string();
    };
    let ctype = query
        .get("ctype")
        .cloned()
        .unwrap_or_else(|| "huya_live".to_string());
    let platform_id = query.get("t").cloned().unwrap_or_else(|| "100".to_string());
    let is_wap = platform_id == "103";
    let uid = presenter_uid;
    let seq_id = uid.wrapping_add(now_ms);
    let secret_hash = md5_hex(&format!("{}|{}|{}", seq_id, ctype, platform_id));
    let convert_uid = rotl8_low32(uid);
    let Ok(fm_bytes) = STANDARD.decode(fm_raw.as_bytes()) else {
        return anti_code.to_string();
    };
    let fm_decoded = String::from_utf8_lossy(&fm_bytes).into_owned();
    let secret_prefix = fm_decoded.split('_').next().unwrap_or_default().to_string();
    let now_secs = now_ms / 1000;
    let mut ws_time = query.get("wsTime").cloned().unwrap_or_default();
    if u64::from_str_radix(&ws_time, 16).unwrap_or_default() < now_secs + 20 * 60 {
        ws_time = format!("{:x}", now_secs + 24 * 60 * 60);
    }
    let calc_uid = if is_wap { uid } else { convert_uid };
    let ws_secret = md5_hex(&format!(
        "{}_{}_{}_{}_{}",
        secret_prefix, calc_uid, stream_name, secret_hash, ws_time
    ));
    let fs = query
        .get("fs")
        .cloned()
        .unwrap_or_else(|| "bgct".to_string());
    let fm_enc = percent_encode(fm_raw);
    let base = format!(
        "wsSecret={}&wsTime={}&seqid={}&ctype={}&ver=1&fs={}&fm={}&t={}",
        ws_secret, ws_time, seq_id, ctype, fs, fm_enc, platform_id
    );
    if is_wap {
        format!("{}&uid={}&uuid={}", base, uid, uuid)
    } else {
        format!("{}&u={}", base, convert_uid)
    }
}

fn jstr(v: &serde_json::Value, key: &str) -> String {
    v.get(key)
        .and_then(|x| x.as_str())
        .unwrap_or_default()
        .to_string()
}

fn jnum(v: &serde_json::Value, key: &str) -> i64 {
    v.get(key)
        .and_then(|x| x.as_i64())
        .or_else(|| v.get(key).and_then(|x| x.as_u64()).map(|n| n as i64))
        .unwrap_or(0)
}

fn playback_headers() -> HashMap<String, String> {
    let mut h = HashMap::new();
    h.insert("Referer".into(), "https://www.huya.com/".into());
    h.insert("Origin".into(), "https://www.huya.com".into());
    h.insert("User-Agent".into(), USER_AGENT.into());
    h
}

fn build_streams(
    lines: &[serde_json::Value],
    bitrates: &[serde_json::Value],
    fallback_bitrate: i64,
    session: &Session,
    now_ms: u64,
) -> Result<Vec<Stream>, Error> {
    // iBitRate is 0 for the source tier (e.g. 蓝光10M): rank it by
    // gameLiveInfo.bitRate when >0, else above every non-zero tier.
    // The URL ratio stays the raw iBitRate so ratio= is omitted for it.
    let max_nonzero = bitrates
        .iter()
        .map(|b| jnum(b, "iBitRate"))
        .filter(|r| *r > 0)
        .max()
        .unwrap_or(0);
    let source_rank = if fallback_bitrate > 0 {
        fallback_bitrate
    } else {
        max_nonzero + 1
    };
    let qualities3: Vec<(String, i64, i64)> = bitrates
        .iter()
        .filter_map(|b| {
            let name = jstr(b, "sDisplayName");
            if name.is_empty() || name.contains("HDR") {
                return None;
            }
            let ratio = jnum(b, "iBitRate");
            let rank = if ratio == 0 { source_rank } else { ratio };
            Some((name, ratio, rank))
        })
        .collect();
    let qualities3 = if qualities3.is_empty() {
        vec![("原画".to_string(), 0, source_rank)]
    } else {
        qualities3
    };

    let mut out: Vec<Stream> = Vec::new();
    // Anti-code depends only on stream_name (+uid); cache per (stream_name, format).
    let mut cache: HashMap<(String, u8), String> = HashMap::new();
    for line in lines {
        let cdn = jstr(line, "sCdnType");
        if cdn.is_empty() {
            continue;
        }
        let stream_name = jstr(line, "sStreamName");
        if stream_name.is_empty() {
            continue;
        }
        let presenter_uid = jnum(line, "lPresenterUid").max(0) as u64;
        let uid = if presenter_uid == 0 {
            12340000 + (session.rng.next_u64() % 10000)
        } else {
            presenter_uid
        };
        for (base_key, suffix_key, ac_key, fmt) in [
            ("sFlvUrl", "sFlvUrlSuffix", "sFlvAntiCode", Format::Flv),
            ("sHlsUrl", "sHlsUrlSuffix", "sHlsAntiCode", Format::Hls),
        ] {
            let base_url = jstr(line, base_key);
            let suffix = jstr(line, suffix_key);
            let raw_ac = decode_html_entities(&jstr(line, ac_key));
            if base_url.is_empty() || suffix.is_empty() || raw_ac.is_empty() {
                continue;
            }
            let key = (stream_name.clone(), matches!(fmt, Format::Flv) as u8);
            let anti = cache.entry(key).or_insert_with(|| {
                let uuid = session.rng.next_u64() % 1_000_000_000;
                build_anticode(&stream_name, &raw_ac, uid, now_ms, uuid)
            });
            let base_url = base_url.replace("http://", "https://");
            for (qname, ratio, rank) in &qualities3 {
                let mut url = format!("{}/{}.{}?{}&codec=264", base_url, stream_name, suffix, anti);
                if *ratio > 0 {
                    url.push_str(&format!("&ratio={}", ratio));
                }
                out.push(Stream {
                    quality: Quality {
                        name: qname.clone(),
                        rank: *rank,
                        bitrate_bps: if *rank > 0 {
                            Some((*rank as u64) * 1000)
                        } else {
                            None
                        },
                        codec: None,
                    },
                    line: cdn.clone(),
                    format: fmt,
                    url,
                    headers: playback_headers(),
                });
            }
        }
    }
    // Rank desc; stable within a rank so platform line order (recommendation) holds.
    out.sort_by_key(|s| std::cmp::Reverse(s.quality.rank));
    if out.is_empty() {
        return Err(Error::platform_changed(
            "huya streams",
            "no playable stream lines in page data",
        ));
    }
    Ok(out)
}

fn apply_selection(
    streams: Vec<Stream>,
    selection: &Selection,
    room_id: &str,
) -> Result<Vec<Stream>, Error> {
    if let Selection::One(filter) = selection {
        let picked = filter.apply_filter(streams);
        if picked.is_empty() {
            return Err(Error::NoMatch(format!(
                "huya {}: no stream matches quality={:?} line={:?} format={:?}",
                room_id, filter.quality, filter.line, filter.format
            )));
        }
        return Ok(picked);
    }
    Ok(streams)
}

#[cfg(test)]
mod tests {
    // Known-answer vectors moved from tests/anticode_huya.rs (biliup formula;
    // see that file for provenance). Vectors unchanged.
    use super::*;
    #[test]
    fn anti_code_t100_default_matches_reference() {
        let out = build_anticode(
            "1234567-0-1-imgplus",
            "wsSecret=old&wsTime=ffffffff&fm=UFJFRklYXyQwXyQxXyQyXyQz&ctype=huya_live&fs=bgct",
            1346609715,
            1700000000000,
            424242,
        );
        assert_eq!(
            out,
            "wsSecret=2140152ca2a7f71a96bc960460e865e2&wsTime=ffffffff&seqid=1701346609715&ctype=huya_live&ver=1&fs=bgct&fm=UFJFRklYXyQwXyQxXyQyXyQz&t=100&u=1134703440"
        );
    }

    #[test]
    fn anti_code_t103_wap_branch_matches_reference() {
        let out = build_anticode(
            "streamX",
            "wsSecret=old&wsTime=ffffffff&fm=UEZYMl8kMF8kMQ%3D%3D&ctype=tars_mobile&t=103&fs=bgct",
            987654321,
            1700000000000,
            424242,
        );
        assert_eq!(
            out,
            "wsSecret=b8335f9da4b99ae934d86d0e2c27a9a7&wsTime=ffffffff&seqid=1700987654321&ctype=tars_mobile&ver=1&fs=bgct&fm=UEZYMl8kMF8kMQ%3D%3D&t=103&uid=987654321&uuid=424242"
        );
    }

    #[test]
    fn anti_code_expiring_wstime_is_refreshed() {
        let out = build_anticode(
            "streamY",
            "wsSecret=old&wsTime=10&fm=UFhfJDA%3D&ctype=huya_live&t=100&fs=bgct",
            111,
            1700000000000,
            424242,
        );
        assert_eq!(
            out,
            "wsSecret=df76350d08d2dfcd92980fb2b69eef19&wsTime=65554280&seqid=1700000000111&ctype=huya_live&ver=1&fs=bgct&fm=UFhfJDA%3D&t=100&u=28416"
        );
    }

    #[test]
    fn anti_code_without_fm_is_passed_through() {
        assert_eq!(
            build_anticode("s", "wsSecret=x&t=100", 5, 1700000000000, 424242),
            "wsSecret=x&t=100"
        );
    }
}
