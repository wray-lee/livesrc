//! Douyu platform: betard room info + V1 signing (getEncryption + iterated MD5, ADR 0001; no JS).
//! Constants (UA, ver) verified live 2026-12-16 from this machine; see ticket verification log.

use crate::error::Error;
use crate::model::{
    Extraction, Filter, Format, LiveStatus, Quality, Room, Selection, Stream, SCHEMA_VERSION,
};
use crate::platform::Platform;
use crate::session::Session;
use crate::transport::Request;
use async_trait::async_trait;
use md5::{Digest, Md5};
use std::collections::HashMap;

pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
// ver accepted live 2026-12-16: "Douyu_new", "219032101" and "" all returned error=0 for rid 24422.
const VER: &str = "Douyu_new";
const REFERER_ROOT: &str = "https://www.douyu.com/";

#[derive(Debug, Clone)]
struct Multirate {
    name: String,
    rate: i64,
    bit: Option<i64>,
}

#[derive(Debug, Clone)]
struct PlayData {
    url: String,
    rate: i64,
    multirates: Vec<Multirate>,
    cdns: Vec<serde_json::Value>,
    rtmp_cdn: String,
}

pub struct Douyu;

fn md5_hex(s: &str) -> String {
    let mut h = Md5::new();
    h.update(s.as_bytes());
    h.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}

/// V1 auth: iterate md5(rand_str+key) enc_time times, then md5(f+key+suffix).
/// suffix is "" when is_special==1, else rid+ts. Pure; KAT-tested against the python reference.
pub fn compute_auth(
    rid: &str,
    key: &str,
    rand_str: &str,
    enc_time: i64,
    ts: i64,
    is_special: i64,
) -> String {
    let mut f = rand_str.to_string();
    for _ in 0..enc_time.max(0) {
        f = md5_hex(&format!("{}{}", f, key));
    }
    let suffix = if is_special == 1 {
        String::new()
    } else {
        format!("{}{}", rid, ts)
    };
    md5_hex(&format!("{}{}{}", f, key, suffix))
}

fn header_value(headers: &[(String, String)], name: &str) -> Option<String> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.clone())
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

/// Parse an HTTP Date header (RFC1123, e.g. "Wed, 16 Dec 2026 13:01:08 GMT") to epoch secs.
/// Returns None on any malformed input; caller falls back to the session clock.
fn parse_http_date(s: &str) -> Option<i64> {
    // "Wed, 16 Dec 2026 13:01:08 GMT" -> day, mon, year, hh:mm:ss
    let rest = s.split_once(", ").map(|x| x.1).unwrap_or(s);
    let parts: Vec<&str> = rest.split_whitespace().collect();
    if parts.len() < 4 {
        return None;
    }
    let day: i64 = parts[0].parse().ok()?;
    let mon = MONTHS.iter().position(|m| *m == parts[1])? as i64 + 1;
    let year: i64 = parts[2].parse().ok()?;
    let mut it = parts[3].split(':');
    let hh: i64 = it.next()?.parse().ok()?;
    let mm: i64 = it.next()?.parse().ok()?;
    let ss: i64 = it.next()?.parse().ok()?;
    // days-from-civil (Howard Hinnant), epoch 1970-01-01
    let y = if mon <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (mon + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(days * 86400 + hh * 3600 + mm * 60 + ss)
}

/// Keep only acf_* and dy_did pairs from a cookie header; drop everything else (incl. LTP0).
pub fn filtered_cookie(cookie: &str) -> String {
    let mut seen_dy_did = false;
    let mut seen_acf_did = false;
    cookie
        .split(';')
        .filter_map(|p| {
            let p = p.trim();
            let name = p.split('=').next()?.trim();
            if name == "dy_did" {
                if seen_dy_did {
                    return None;
                }
                seen_dy_did = true;
            }
            if name == "acf_did" {
                if seen_acf_did {
                    return None;
                }
                seen_acf_did = true;
            }
            if name.starts_with("acf_") || name == "dy_did" {
                Some(p.to_string())
            } else {
                None
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn cookie_value(cookie: &str, name: &str) -> Option<String> {
    cookie.split(';').find_map(|p| {
        let p = p.trim();
        p.strip_prefix(&format!("{}=", name))
            .map(|v| v.trim().to_string())
    })
}

/// Device id: credential dy_did/acf_did if present, else a generated 32-hex id from session.rng.
/// shortcut: not persisted across runs (no per-platform store in Session yet); upgrade when one exists.
fn device_id(session: &Session) -> String {
    if let Some(c) = session.credentials.get("douyu") {
        if let Some(v) = cookie_value(c, "dy_did").or_else(|| cookie_value(c, "acf_did")) {
            if !v.is_empty() && v.len() <= 36 && v.chars().all(|ch| ch.is_ascii_alphanumeric()) {
                return v;
            }
        }
    }
    let mut s = String::with_capacity(32);
    for _ in 0..4 {
        s.push_str(&format!("{:016x}", session.rng.next_u64()));
    }
    s.truncate(32);
    s
}

fn html_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&#38;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

fn is_wangsu_host(url: &str) -> bool {
    if url.contains("fcdn=ws") {
        return true;
    }
    let host = url
        .split("://")
        .nth(1)
        .and_then(|r| r.split('/').next())
        .unwrap_or("");
    host.starts_with("ws") && (host.ends_with(".douyucdn.cn") || host.ends_with(".douyucdn2.cn"))
}

/// Wangsu links expire every 5 min (single expire=300); appending expire=0 extends, rewriting 403s.
fn with_ws_expire(url: &str) -> String {
    if !is_wangsu_host(url) {
        return url.to_string();
    }
    let count = url.split("expire=").count() - 1;
    if count != 1 {
        return url.to_string();
    }
    let val = url.split("expire=").nth(1).unwrap_or("");
    let val = val.split('&').next().unwrap_or("");
    if val == "0" || val.is_empty() {
        return url.to_string();
    }
    format!("{}&expire=0", url)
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

fn urlenc(s: &str) -> String {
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

impl Douyu {
    /// Digits path -> rid; rid= query -> rid; other first segment -> alias (resolved via mobile page).
    pub fn match_url(url: &str) -> Option<String> {
        let after = url.split_once("://").map(|x| x.1).unwrap_or(url);
        let host_path = after.split(['?', '#']).next()?;
        let mut parts = host_path.split('/');
        let host = parts.next()?.to_ascii_lowercase();
        if !(host == "douyu.com" || host.ends_with(".douyu.com")) {
            return None;
        }
        // topic/<word>?rid=<digits>
        if let Some(q) = url.split_once('?').map(|x| x.1) {
            for pair in q.split('&') {
                if let Some(v) = pair.strip_prefix("rid=") {
                    let v = v.split('#').next().unwrap_or(v);
                    if !v.is_empty() && v.chars().all(|c| c.is_ascii_digit()) {
                        return Some(v.to_string());
                    }
                }
            }
        }
        let segs: Vec<&str> = parts.filter(|s| !s.is_empty()).collect();
        let first = segs.first().copied()?;
        if first == "topic" {
            return None;
        }
        if first.chars().all(|c| c.is_ascii_digit()) {
            return Some(first.to_string());
        }
        Some(first.to_string())
    }

    async fn resolve_alias(&self, session: &Session, alias: &str) -> Result<String, Error> {
        let url = format!("https://m.douyu.com/{}", urlenc(alias));
        let resp = session
            .transport
            .send(&Request {
                method: "GET".into(),
                url,
                headers: vec![
                    ("User-Agent".into(), USER_AGENT.into()),
                    ("Referer".into(), REFERER_ROOT.into()),
                ],
                body: None,
            })
            .await?;
        check_status(resp.status, &resp.body, "douyu alias")?;
        // mobile page embeds "rid":<digits> in its page context JSON; anchor there
        // so an unrelated "rid" elsewhere in the page cannot win.
        let body = &resp.body;
        let anchor = body
            .find("vike_pageContext")
            .map(|i| i + "vike_pageContext".len())
            .or_else(|| body.find("roomInfo").map(|i| i + "roomInfo".len()))
            .unwrap_or(0);
        let scoped = &body[anchor..];
        if let Some(i) = scoped.find("\"rid\"") {
            let tail = &scoped[i..];
            let digits: String = tail
                .trim_start_matches(|c: char| c != ':')
                .trim_start_matches(':')
                .trim()
                .trim_matches('"')
                .chars()
                .take_while(|c| c.is_ascii_digit())
                .collect();
            if !digits.is_empty() {
                return Ok(digits);
            }
        }
        Err(Error::platform_changed(
            "douyu alias",
            format!("no rid in mobile page for '{}'", alias),
        ))
    }

    async fn fetch_room(
        &self,
        session: &Session,
        rid: &str,
        cookie: Option<&str>,
    ) -> Result<Room, Error> {
        let mut headers = vec![
            ("User-Agent".to_string(), USER_AGENT.to_string()),
            ("Referer".to_string(), REFERER_ROOT.to_string()),
        ];
        if let Some(c) = cookie {
            if !c.is_empty() {
                headers.push(("Cookie".to_string(), c.to_string()));
            }
        }
        let resp = session
            .transport
            .send(&Request {
                method: "GET".into(),
                url: format!("https://www.douyu.com/betard/{}", rid),
                headers,
                body: None,
            })
            .await?;
        check_status(resp.status, &resp.body, "douyu betard")?;
        parse_betard(&resp.body, rid)
    }

    async fn play_once(
        &self,
        session: &Session,
        rid: &str,
        did: &str,
        cookie: Option<&str>,
        rate: i64,
        cdn: &str,
    ) -> Result<PlayData, Error> {
        let room_ref = format!("https://www.douyu.com/{}", rid);
        let mut enc_headers = vec![
            ("User-Agent".to_string(), USER_AGENT.to_string()),
            ("Referer".to_string(), room_ref.clone()),
        ];
        if let Some(c) = cookie {
            if !c.is_empty() {
                enc_headers.push(("Cookie".to_string(), c.to_string()));
            }
        }
        let enc_url = format!(
            "https://www.douyu.com/wgapi/livenc/liveweb/websec/getEncryption?did={}",
            urlenc(did)
        );
        let enc_resp = session
            .transport
            .send(&Request {
                method: "GET".into(),
                url: enc_url,
                headers: enc_headers,
                body: None,
            })
            .await?;
        check_status(enc_resp.status, &enc_resp.body, "douyu getEncryption")?;
        let enc: serde_json::Value = serde_json::from_str(&enc_resp.body).map_err(|e| {
            Error::platform_changed("douyu getEncryption", format!("invalid JSON: {}", e))
        })?;
        let data = enc
            .get("data")
            .ok_or_else(|| Error::platform_changed("douyu getEncryption", "missing data"))?;
        let get_s = |k: &str| {
            data.get(k)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        let key = get_s("key");
        let rand_str = get_s("rand_str");
        let enc_data = get_s("enc_data");
        let enc_time = data.get("enc_time").and_then(|v| v.as_i64()).unwrap_or(0);
        let is_special = data.get("is_special").and_then(|v| v.as_i64()).unwrap_or(0);
        if key.is_empty()
            || rand_str.is_empty()
            || enc_data.is_empty()
            || !(0..=10000).contains(&enc_time)
        {
            return Err(Error::platform_changed(
                "douyu getEncryption",
                format!("unexpected encryption payload: {}", snippet(&enc_resp.body)),
            ));
        }
        let ts = header_value(&enc_resp.headers, "date")
            .and_then(|d| parse_http_date(&d))
            .unwrap_or_else(|| session.clock.now_secs() as i64);
        let auth = compute_auth(rid, &key, &rand_str, enc_time, ts, is_special);
        let body =
            format!(
            "enc_data={}&tt={}&did={}&auth={}&cdn={}&rate={}&ver={}&iar=0&ive=0&hevc=0&fa=0&sov=0",
            urlenc(&enc_data), ts, urlenc(did), auth, urlenc(cdn), rate, urlenc(VER)
        );
        let mut play_headers = vec![
            ("User-Agent".to_string(), USER_AGENT.to_string()),
            ("Referer".to_string(), room_ref),
            (
                "Content-Type".to_string(),
                "application/x-www-form-urlencoded".to_string(),
            ),
        ];
        if let Some(c) = cookie {
            if !c.is_empty() {
                play_headers.push(("Cookie".to_string(), c.to_string()));
            }
        }
        let resp = session
            .transport
            .send(&Request {
                method: "POST".into(),
                url: format!("https://www.douyu.com/lapi/live/getH5PlayV1/{}", rid),
                headers: play_headers,
                body: Some(body),
            })
            .await?;
        check_status(resp.status, &resp.body, "douyu getH5PlayV1")?;
        parse_play(&resp.body, session)
    }
}

fn parse_betard(body: &str, rid: &str) -> Result<Room, Error> {
    let v: serde_json::Value = match serde_json::from_str(body) {
        Ok(v) => v,
        Err(_) => {
            return Err(Error::RoomNotFound(format!(
                "douyu room '{}' does not exist",
                rid
            )))
        }
    };
    let room = match v.get("room") {
        Some(r) if r.is_object() => r.clone(),
        _ => {
            return Err(Error::RoomNotFound(format!(
                "douyu room '{}' does not exist",
                rid
            )))
        }
    };
    let show = room
        .get("show_status")
        .and_then(|x| x.as_i64())
        .unwrap_or(0);
    let loop1 = room.get("videoLoop").and_then(|x| x.as_i64()).unwrap_or(0) == 1;
    // Live = show_status==1 and not a loop/rerun. Live-verified 2026-12-16: rid 24422 live (1/0) plays;
    // rid 6979222 (1/1) still returns playable URLs from getH5PlayV1, i.e. a public rerun loop. See ticket log.
    let live_status = if show == 1 && !loop1 {
        LiveStatus::Live
    } else if show == 1 {
        LiveStatus::Rerun
    } else {
        LiveStatus::Offline
    };
    let get_s = |k: &str| {
        room.get(k)
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string()
    };
    let room_id = room
        .get("room_id")
        .and_then(|x| x.as_i64())
        .map(|n| n.to_string())
        .unwrap_or_else(|| rid.to_string());
    let viewers = room
        .pointer("/room_biz_all/hot")
        .and_then(|x| x.as_str())
        .and_then(|s| s.parse::<u64>().ok());
    Ok(Room {
        platform: "douyu".into(),
        room_id,
        web_url: format!("https://www.douyu.com/{}", rid),
        title: get_s("room_name"),
        streamer: {
            let s = get_s("nickname");
            if s.is_empty() {
                get_s("owner_name")
            } else {
                s
            }
        },
        live_status,
        viewers,
        category: None, // betard carries only cate ids here; no human-readable name observed live
        cover: {
            let s = get_s("room_pic");
            if s.is_empty() {
                None
            } else {
                Some(s)
            }
        },
    })
}

fn parse_play(body: &str, session: &Session) -> Result<PlayData, Error> {
    let _ = session;
    let v: serde_json::Value = serde_json::from_str(body).map_err(|e| {
        Error::platform_changed("douyu getH5PlayV1", format!("invalid JSON: {}", e))
    })?;
    let err = v.get("error").and_then(|x| x.as_i64()).unwrap_or(-999);
    let msg = v
        .get("msg")
        .and_then(|x| x.as_str())
        .unwrap_or("")
        .to_string();
    if err != 0 {
        return Err(match err {
            -5 => Error::platform_changed(
                "douyu getH5PlayV1",
                format!("room not live (error -5): {}", msg),
            ),
            -3 => Error::RoomNotFound(format!("douyu room does not exist (error -3): {}", msg)),
            -9 => Error::platform_changed(
                "douyu getH5PlayV1",
                format!("timestamp check failed (error -9): {}", msg),
            ),
            126 => Error::RegionRestricted(format!("douyu region restricted (error 126): {}", msg)),
            _ => {
                Error::platform_changed("douyu getH5PlayV1", format!("play error {}: {}", err, msg))
            }
        });
    }
    let data = v.get("data").cloned().unwrap_or(serde_json::Value::Null);
    if !data.is_object() {
        return Err(Error::platform_changed(
            "douyu getH5PlayV1",
            "error=0 but data is not an object",
        ));
    }
    let get_s = |k: &str| {
        data.get(k)
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string()
    };
    let rtmp_url = get_s("rtmp_url");
    let mut live = html_unescape(&get_s("rtmp_live"));
    let mixed = data
        .get("is_mixed")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    if mixed {
        let mu = get_s("mixed_url");
        let ml = html_unescape(&get_s("mixed_live"));
        if !mu.is_empty() && !ml.is_empty() {
            live = ml;
            return Ok(PlayData {
                url: with_ws_expire(&format!("{}/{}", mu.trim_end_matches('/'), live)),
                rate: data.get("rate").and_then(|x| x.as_i64()).unwrap_or(0),
                multirates: parse_multirates(&data),
                cdns: parse_cdns(&data),
                rtmp_cdn: get_s("rtmp_cdn"),
            });
        }
    }
    if rtmp_url.is_empty() || live.is_empty() {
        return Err(Error::platform_changed(
            "douyu getH5PlayV1",
            "error=0 but stream url missing",
        ));
    }
    Ok(PlayData {
        url: with_ws_expire(&format!("{}/{}", rtmp_url.trim_end_matches('/'), live)),
        rate: data.get("rate").and_then(|x| x.as_i64()).unwrap_or(0),
        multirates: parse_multirates(&data),
        cdns: parse_cdns(&data),
        rtmp_cdn: get_s("rtmp_cdn"),
    })
}

fn parse_multirates(data: &serde_json::Value) -> Vec<Multirate> {
    data.get("multirates")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|m| {
                    Some(Multirate {
                        name: m.get("name")?.as_str()?.to_string(),
                        rate: m.get("rate")?.as_i64()?,
                        bit: m.get("bit").and_then(|x| x.as_i64()),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

fn parse_cdns(data: &serde_json::Value) -> Vec<serde_json::Value> {
    data.get("cdnsWithName")
        .and_then(|x| x.as_array())
        .cloned()
        .unwrap_or_default()
}

/// Stream identity for dedup: scheme+host+path (query holds per-mint auth, not identity).
fn url_identity(url: &str) -> String {
    let base = url.split('?').next().unwrap_or(url);
    base.to_string()
}

/// Quality named by the rate the server actually returned, not the requested
/// tier (anonymous requests for a higher tier are downgraded server-side).
fn quality_for_rate(multirates: &[Multirate], rate: i64, fallback: &Quality) -> Quality {
    multirates
        .iter()
        .find(|m| m.rate == rate)
        .map(|m| Quality {
            name: m.name.clone(),
            rank: m.rate * 1000 + m.bit.unwrap_or(0),
            bitrate_bps: m.bit.map(|b| (b * 1000) as u64),
            codec: None,
        })
        .unwrap_or_else(|| fallback.clone())
}

fn stream_headers() -> HashMap<String, String> {
    let mut h = HashMap::new();
    h.insert("Referer".to_string(), REFERER_ROOT.to_string());
    h.insert("User-Agent".to_string(), USER_AGENT.to_string());
    h
}

fn make_stream(q: &Quality, line: &str, url: &str) -> Stream {
    let live = url.rsplit('/').next().unwrap_or(url);
    let format = if live.contains(".m3u8") {
        Format::Hls
    } else {
        Format::Flv
    };
    Stream {
        quality: q.clone(),
        line: line.to_string(),
        format,
        url: url.to_string(),
        headers: stream_headers(),
    }
}

#[async_trait]
impl Platform for Douyu {
    fn id(&self) -> &'static str {
        "douyu"
    }
    fn match_url(&self, url: &str) -> Option<String> {
        Self::match_url(url)
    }

    async fn extract(
        &self,
        session: &Session,
        room_id: &str,
        selection: &Selection,
    ) -> Result<Extraction, Error> {
        let rid = if !room_id.is_empty() && room_id.chars().all(|c| c.is_ascii_digit()) {
            room_id.to_string()
        } else {
            self.resolve_alias(session, room_id).await?
        };
        let cred = session.credentials.get("douyu").map(|c| filtered_cookie(c));
        let did = device_id(session);
        // dy_did/acf_did are emitted once from the device id; drop them from the
        // credential remainder so a credential carrying them cannot repeat them.
        let rest: Vec<&str> = cred
            .as_deref()
            .unwrap_or("")
            .split(';')
            .map(|p| p.trim())
            .filter(|p| !p.starts_with("dy_did=") && !p.starts_with("acf_did="))
            .filter(|p| !p.is_empty())
            .collect();
        let cookie = Some(if rest.is_empty() {
            format!("dy_did={0}; acf_did={0}", did)
        } else {
            format!("dy_did={0}; acf_did={0}; {1}", did, rest.join("; "))
        });
        let room = self.fetch_room(session, &rid, cookie.as_deref()).await?;
        if room.live_status != LiveStatus::Live {
            return Ok(Extraction {
                schema_version: SCHEMA_VERSION,
                room,
                streams: vec![],
            });
        }
        // Discovery: one fresh-signed request at source rate enumerates qualities x lines.
        let disc = self
            .play_once(session, &rid, &did, cookie.as_deref(), 0, "")
            .await?;
        if disc.multirates.is_empty() {
            // Single-quality room: emit the discovery cell itself.
            let q = Quality {
                name: format!("rate{}", disc.rate),
                rank: disc.rate * 1000,
                bitrate_bps: None,
                codec: None,
            };
            let streams = vec![make_stream(&q, &disc.rtmp_cdn, &disc.url)];
            if let Selection::One(filter) = selection {
                return finish_one(room, streams, filter);
            }
            return Ok(Extraction {
                schema_version: SCHEMA_VERSION,
                room,
                streams,
            });
        }
        let qualities: Vec<Quality> = disc
            .multirates
            .iter()
            .map(|m| Quality {
                name: m.name.clone(),
                rank: m.rate * 1000 + m.bit.unwrap_or(0),
                bitrate_bps: m.bit.map(|b| (b * 1000) as u64),
                codec: None,
            })
            .collect();
        // Lines are (request cdn, display name). Server may ignore a requested cdn (live 24422:
        // every cdn returns rtmp_cdn=ws-h5); the display name stays the advertised line.
        let mut lines: Vec<(String, String)> = Vec::new();
        for raw in &disc.cdns {
            let cdn = raw.get("cdn").and_then(|x| x.as_str()).unwrap_or("");
            let name = raw.get("name").and_then(|x| x.as_str()).unwrap_or("");
            let (cdn, name) = (cdn.to_string(), name.to_string());
            if !cdn.is_empty() && !lines.iter().any(|(c, _)| *c == cdn) {
                lines.push((cdn, name));
            }
        }
        if !disc.rtmp_cdn.is_empty() && !lines.iter().any(|(c, _)| *c == disc.rtmp_cdn) {
            lines.push((disc.rtmp_cdn.clone(), disc.rtmp_cdn.clone()));
        }
        // scdn* lines last (platform order otherwise preserved).
        lines.sort_by_key(|(c, _)| c.starts_with("scdn"));

        match selection {
            Selection::One(filter) => {
                let target = filter.pick_quality(&qualities).ok_or_else(|| {
                    Error::NoMatch(format!(
                        "douyu {}: no quality matches {:?} (available: {})",
                        rid,
                        filter.quality,
                        qualities
                            .iter()
                            .map(|q| q.name.clone())
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))
                })?;
                let rate = disc
                    .multirates
                    .iter()
                    .find(|m| m.name == target.name)
                    .map(|m| m.rate)
                    .unwrap_or(0);
                // Filter.line matches either the request cdn id or the display name.
                let picked = filter
                    .line
                    .as_ref()
                    .and_then(|want| lines.iter().find(|(cdn, name)| cdn == want || name == want))
                    .or_else(|| {
                        if filter.line.is_none() {
                            lines.first()
                        } else {
                            None
                        }
                    });
                let (cdn_req, line_name) = match picked {
                    Some(pair) => pair.clone(),
                    None => {
                        return Err(Error::NoMatch(format!(
                            "douyu {}: no stream matches quality={:?} line={:?} format={:?}",
                            rid, filter.quality, filter.line, filter.format
                        )));
                    }
                };
                // Reuse discovery cell only when the server actually returned the
                // requested rate on that line (discovery asks rate 0, which may
                // be downgraded; reusing it for the requested tier would mislabel).
                let play =
                    if disc.rate == rate && cdn_req == disc.rtmp_cdn && filter.format.is_none() {
                        disc.clone()
                    } else {
                        self.play_once(session, &rid, &did, cookie.as_deref(), rate, &cdn_req)
                            .await?
                    };
                let actual = quality_for_rate(&disc.multirates, play.rate, target);
                let mut streams = vec![make_stream(&actual, &line_name, &play.url)];
                if let Some(f) = filter.format {
                    streams.retain(|s| s.format == f);
                    if streams.is_empty() {
                        return Err(Error::NoMatch(format!(
                            "douyu {}: no stream matches quality={:?} line={:?} format={:?}",
                            rid, filter.quality, filter.line, filter.format
                        )));
                    }
                }
                Ok(Extraction {
                    schema_version: SCHEMA_VERSION,
                    room,
                    streams,
                })
            }
            Selection::All => {
                let mut streams: Vec<Stream> = Vec::new();
                let mut seen: Vec<String> = Vec::new();
                for m in &disc.multirates {
                    let q = qualities
                        .iter()
                        .find(|x| x.name == m.name)
                        .cloned()
                        .unwrap();
                    for (cdn_req, line_name) in &lines {
                        let play = if m.rate == 0 && cdn_req == &disc.rtmp_cdn {
                            disc.clone()
                        } else {
                            self.play_once(session, &rid, &did, cookie.as_deref(), m.rate, cdn_req)
                                .await?
                        };
                        // Name by the returned rate: a downgraded request must not
                        // create a fake tier. Dedupe by (returned rate, URL path):
                        // same stream under two advertised lines is one stream
                        // (per-request wsAuth differs; path is the identity).
                        let actual = quality_for_rate(&disc.multirates, play.rate, &q);
                        let key = format!("{}|{}", play.rate, url_identity(&play.url));
                        if seen.contains(&key) {
                            continue;
                        }
                        seen.push(key);
                        streams.push(make_stream(&actual, line_name, &play.url));
                    }
                }
                streams.sort_by_key(|a| std::cmp::Reverse(a.quality.rank));
                Ok(Extraction {
                    schema_version: SCHEMA_VERSION,
                    room,
                    streams,
                })
            }
        }
    }
}

fn finish_one(room: Room, streams: Vec<Stream>, filter: &Filter) -> Result<Extraction, Error> {
    let filtered = filter.apply_filter(streams);
    if filtered.is_empty() {
        return Err(Error::NoMatch(format!(
            "douyu {}: no stream matches quality={:?} line={:?} format={:?}",
            room.room_id, filter.quality, filter.line, filter.format
        )));
    }
    Ok(Extraction {
        schema_version: SCHEMA_VERSION,
        room,
        streams: filtered,
    })
}

#[cfg(test)]
mod unit_tests {
    // Known-answer vectors for compute_auth, from an independent Python reference implementation.
    // Reference: hashlib.md5 iterated exactly as streamlink Douyu._compute_auth (douyu.py) describes.
    // Command: python F:/Projects/live-wt/scratch-t07/kat.py (2026-12-16). Vectors:
    //   rid=6979222 key=B8JA7MY3Io6a62wBMtYN767987 rand=vid0lDeO5uu9VFed enc_time=1 ts=1797426014 special=0 -> 5e68703302d1bc663ed91a57eb34baf0
    //   rid=24422   (same key) rand=qW3XIJzzLt0iX4kL enc_time=1 ts=1797426078 special=0 -> 0b1a06553440657f686807bfddb9ecd5
    //   rid=12345 key=TESTKEY rand=abc123 enc_time=3 ts=1700000000 special=0 -> 29e4b796a5d912a92d6dccef1a99be05
    //   rid=12345 key=TESTKEY rand=abc123 enc_time=0 ts=1700000000 special=1 -> f87bfcf6d6c30766dc6c535d0edf4286
    //   rid=999 key=k2 rand=r2 enc_time=2 ts=60 special=0 -> a2ff846060d3357cec90fc029dd151df
    use super::*;
    #[test]
    fn auth_known_answers() {
        assert_eq!(
            compute_auth(
                "6979222",
                "B8JA7MY3Io6a62wBMtYN767987",
                "vid0lDeO5uu9VFed",
                1,
                1797426014,
                0
            ),
            "5e68703302d1bc663ed91a57eb34baf0"
        );
        assert_eq!(
            compute_auth(
                "24422",
                "B8JA7MY3Io6a62wBMtYN767987",
                "qW3XIJzzLt0iX4kL",
                1,
                1797426078,
                0
            ),
            "0b1a06553440657f686807bfddb9ecd5"
        );
        assert_eq!(
            compute_auth("12345", "TESTKEY", "abc123", 3, 1700000000, 0),
            "29e4b796a5d912a92d6dccef1a99be05"
        );
        assert_eq!(
            compute_auth("12345", "TESTKEY", "abc123", 0, 1700000000, 1),
            "f87bfcf6d6c30766dc6c535d0edf4286"
        );
        assert_eq!(
            compute_auth("999", "k2", "r2", 2, 60, 0),
            "a2ff846060d3357cec90fc029dd151df"
        );
    }
    #[test]
    fn http_date_parses_to_epoch() {
        assert_eq!(
            parse_http_date("Wed, 16 Dec 2026 13:01:08 GMT"),
            Some(1797426068)
        );
        assert_eq!(
            parse_http_date("Wed, 16 Dec 2026 13:01:14 GMT"),
            Some(1797426074)
        );
        assert_eq!(parse_http_date("garbage"), None);
        assert_eq!(parse_http_date(""), None);
    }
    #[test]
    fn cookie_filter_keeps_only_acf_and_dy_did() {
        let c = "acf_uid=1; LTP0=secret; dy_did=abc123; acf_auth=xyz; other=1; acf_did=def456";
        assert_eq!(
            filtered_cookie(c),
            "acf_uid=1; dy_did=abc123; acf_auth=xyz; acf_did=def456"
        );
        assert!(!filtered_cookie(c).contains("LTP0"));
        assert!(!filtered_cookie(c).contains("other"));
    }
    #[test]
    fn ws_expire_appended_once() {
        assert_eq!(
            with_ws_expire("https://ws1a.douyucdn.cn/live/x.flv?expire=300&fcdn=ws"),
            "https://ws1a.douyucdn.cn/live/x.flv?expire=300&fcdn=ws&expire=0"
        );
        assert_eq!(
            with_ws_expire("https://ws1a.douyucdn.cn/live/x.flv?expire=0"),
            "https://ws1a.douyucdn.cn/live/x.flv?expire=0"
        );
        assert_eq!(
            with_ws_expire("https://hw.douyucdn.cn/live/x.flv?expire=300"),
            "https://hw.douyucdn.cn/live/x.flv?expire=300"
        );
    }
    #[test]
    fn match_url_forms() {
        assert_eq!(
            Douyu::match_url("https://www.douyu.com/24422"),
            Some("24422".into())
        );
        assert_eq!(
            Douyu::match_url("https://www.douyu.com/topic/ydxc?rid=6560603"),
            Some("6560603".into())
        );
        assert_eq!(
            Douyu::match_url("https://www.douyu.com/pigff"),
            Some("pigff".into())
        );
        assert_eq!(
            Douyu::match_url("https://m.douyu.com/24422"),
            Some("24422".into())
        );
        assert_eq!(Douyu::match_url("https://example.com/24422"), None);
    }
}
