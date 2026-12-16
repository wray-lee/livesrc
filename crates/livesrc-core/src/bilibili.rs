//! Bilibili platform: buvid cookies, get_info room resolution, WBI-signed
//! getInfoByRoom rich info, per-qn getRoomPlayInfo (450ms throttle, 429 retry),
//! v1 playUrl fallback. Constants stay here; qn labels prefer server g_qn_desc.

use crate::error::Error;
use crate::model::{
    Extraction, Format, LiveStatus, Quality, Room, Selection, Stream, SCHEMA_VERSION,
};
use crate::platform::Platform;
use crate::session::Session;
use crate::transport::Request;
use async_trait::async_trait;
use md5::{Digest, Md5};
use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36 Edg/126.0.0.0";
pub const ROOM_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/115.0.0.0 Safari/537.36 Edg/115.0.1901.188";
const REFERER: &str = "https://live.bilibili.com/";
const SPI_URL: &str = "https://api.bilibili.com/x/frontend/finger/spi";
const NAV_URL: &str = "https://api.bilibili.com/x/web-interface/nav";
const GET_INFO_URL: &str = "https://api.live.bilibili.com/room/v1/Room/get_info";
const MASTER_URL: &str = "https://api.live.bilibili.com/live_user/v1/Master/info";
const GET_INFO_BY_ROOM_URL: &str =
    "https://api.live.bilibili.com/xlive/web-room/v1/index/getInfoByRoom";
const PLAYINFO_URL: &str = "https://api.live.bilibili.com/xlive/web-room/v2/index/getRoomPlayInfo";
const V1_PLAYURL: &str = "https://api.live.bilibili.com/room/v1/Room/playUrl";

// Permutation table from dart_simple_live mixinKeyEncTab (bilibili_site.dart).
const MIXIN_TAB: [usize; 64] = [
    46, 47, 18, 2, 53, 8, 23, 32, 15, 50, 10, 31, 58, 3, 45, 35, 27, 43, 5, 49, 33, 9, 42, 19, 29,
    28, 14, 39, 12, 38, 41, 13, 37, 48, 7, 16, 24, 55, 40, 61, 26, 17, 0, 1, 60, 51, 30, 4, 22, 25,
    54, 21, 56, 59, 6, 63, 57, 62, 11, 36, 20, 34, 44, 52,
];

fn md5_hex(s: &str) -> String {
    let mut h = Md5::new();
    h.update(s.as_bytes());
    h.finalize().iter().map(|b| format!("{:02x}", b)).collect()
}

pub fn mixin_key(origin: &str) -> String {
    let b = origin.as_bytes();
    MIXIN_TAB
        .iter()
        .take_while(|&&i| i < b.len())
        .map(|&i| b[i] as char)
        .take(32)
        .collect()
}

/// WBI sign: returns (wts, w_rid) for params. Pure; known-answer tested in wbi tests.
pub fn wbi_sign(
    params: &[(String, String)],
    img_key: &str,
    sub_key: &str,
    wts: u64,
) -> (u64, String) {
    let mut m: BTreeMap<String, String> = params.iter().cloned().collect();
    m.insert("wts".into(), wts.to_string());
    let query: Vec<String> = m
        .iter()
        .map(|(k, v)| {
            let clean: String = v.chars().filter(|c| !"!'()*".contains(*c)).collect();
            format!("{}={}", k, urlencode(&clean))
        })
        .collect();
    let q = query.join("&");
    (
        wts,
        md5_hex(&format!(
            "{}{}",
            q,
            mixin_key(&format!("{}{}", img_key, sub_key))
        )),
    )
}

fn urlencode(s: &str) -> String {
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

pub struct Bilibili;

impl Bilibili {
    pub fn room_id_from_url(url: &str) -> Option<String> {
        let u = url.trim();
        let after = u.split_once("://").map(|x| x.1).unwrap_or(u);
        let mut parts = after.split(['/', '?', '#']);
        let host = parts.next()?.to_ascii_lowercase();
        if host != "live.bilibili.com" {
            return None;
        }
        let mut segs = parts.filter(|s| !s.is_empty());
        let first = segs.next()?;
        let id = if first == "blanc" {
            segs.next()?
        } else {
            first
        };
        if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) {
            Some(id.to_string())
        } else {
            None
        }
    }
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

fn check_code(v: &serde_json::Value, step: &'static str) -> Result<(), Error> {
    let code = v.get("code").and_then(|c| c.as_i64()).unwrap_or(-1);
    if code == 0 {
        return Ok(());
    }
    let msg = v
        .get("message")
        .and_then(|m| m.as_str())
        .or_else(|| v.get("msg").and_then(|m| m.as_str()))
        .unwrap_or("");
    if code == 1 && (msg.contains("未找到") || msg.contains("不存在")) {
        return Err(Error::RoomNotFound(format!(
            "bilibili room not found: {}",
            msg
        )));
    }
    if code == -352 || code == -412 {
        return Err(Error::RateLimited(format!(
            "{} code {} {} (risk control)",
            step, code, msg
        )));
    }
    Err(Error::platform_changed(
        step,
        format!("code {}: {}", code, msg),
    ))
}

fn cookie_value(cookie: &str, name: &str) -> Option<String> {
    for part in cookie.split(';') {
        let p = part.trim();
        if let Some(v) = p.strip_prefix(&format!("{}=", name)) {
            return Some(v.trim().to_string());
        }
    }
    None
}

async fn get_json(
    session: &Session,
    url: &str,
    cookie: &str,
    step: &'static str,
) -> Result<serde_json::Value, Error> {
    let mut headers = vec![
        ("User-Agent".to_string(), USER_AGENT.to_string()),
        ("Referer".to_string(), REFERER.to_string()),
        (
            "Origin".to_string(),
            "https://live.bilibili.com".to_string(),
        ),
    ];
    if !cookie.is_empty() {
        headers.push(("Cookie".to_string(), cookie.to_string()));
    }
    let resp = session
        .transport
        .send(&Request {
            method: "GET".into(),
            url: url.to_string(),
            headers,
            body: None,
        })
        .await?;
    check_status(resp.status, &resp.body, step)?;
    let v: serde_json::Value = serde_json::from_str(&resp.body)
        .map_err(|e| Error::platform_changed(step, format!("invalid JSON: {}", e)))?;
    check_code(&v, step)?;
    Ok(v)
}

async fn get_nav(session: &Session, cookie: &str) -> Option<serde_json::Value> {
    // nav returns code -101 when anonymous; wbi_img keys are still present, so parse without check_code.
    let mut headers = vec![
        ("User-Agent".to_string(), USER_AGENT.to_string()),
        ("Referer".to_string(), REFERER.to_string()),
    ];
    if !cookie.is_empty() {
        headers.push(("Cookie".to_string(), cookie.to_string()));
    }
    let resp = session
        .transport
        .send(&Request {
            method: "GET".into(),
            url: NAV_URL.to_string(),
            headers,
            body: None,
        })
        .await
        .ok()?;
    if !(200..300).contains(&resp.status) {
        return None;
    }
    serde_json::from_str(&resp.body).ok()
}
fn fallback_quality(qn: i64) -> String {
    match qn {
        80 => "流畅",
        150 => "高清",
        250 => "超清",
        400 => "蓝光",
        10000 => "原画",
        20000 => "4K",
        30000 => "杜比",
        _ => "未知清晰度",
    }
    .to_string()
}

fn quality_from(qn: i64, labels: &HashMap<i64, String>, codec: Option<String>) -> Quality {
    let name = labels
        .get(&qn)
        .cloned()
        .unwrap_or_else(|| fallback_quality(qn));
    Quality {
        name,
        rank: qn,
        bitrate_bps: None,
        codec,
    }
}

fn host_of(url: &str) -> String {
    url.split("://")
        .nth(1)
        .and_then(|r| r.split('/').next())
        .unwrap_or("")
        .to_string()
}

fn stream_headers() -> HashMap<String, String> {
    let mut h = HashMap::new();
    h.insert(
        "Referer".to_string(),
        "https://live.bilibili.com".to_string(),
    );
    h.insert("User-Agent".to_string(), ROOM_UA.to_string());
    h
}

fn parse_playinfo(
    v: &serde_json::Value,
) -> (HashMap<i64, String>, Vec<i64>, Vec<serde_json::Value>) {
    let playurl = v
        .pointer("/data/playurl_info/playurl")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let mut labels = HashMap::new();
    if let Some(arr) = playurl.get("g_qn_desc").and_then(|a| a.as_array()) {
        for e in arr {
            if let (Some(q), Some(d)) = (
                e.get("qn").and_then(|x| x.as_i64()),
                e.get("desc").and_then(|x| x.as_str()),
            ) {
                labels.insert(q, d.to_string());
            }
        }
    }
    let mut accept: Vec<i64> = Vec::new();
    let mut codecs: Vec<serde_json::Value> = Vec::new();
    if let Some(streams) = playurl.get("stream").and_then(|a| a.as_array()) {
        for s in streams {
            if let Some(formats) = s.get("format").and_then(|a| a.as_array()) {
                for f in formats {
                    if let Some(cs) = f.get("codec").and_then(|a| a.as_array()) {
                        for c in cs {
                            if let Some(aq) = c.get("accept_qn").and_then(|a| a.as_array()) {
                                for q in aq {
                                    if let Some(n) = q.as_i64() {
                                        if !accept.contains(&n) {
                                            accept.push(n);
                                        }
                                    }
                                }
                            }
                            codecs.push(serde_json::json!({
                                "protocol_name": s.get("protocol_name").and_then(|x| x.as_str()).unwrap_or(""),
                                "format_name": f.get("format_name").and_then(|x| x.as_str()).unwrap_or(""),
                                "codec_name": c.get("codec_name").and_then(|x| x.as_str()).unwrap_or(""),
                                "current_qn": c.get("current_qn").and_then(|x| x.as_i64()).unwrap_or(0),
                                "base_url": c.get("base_url").and_then(|x| x.as_str()).unwrap_or(""),
                                "url_info": c.get("url_info").cloned().unwrap_or(serde_json::Value::Null),
                            }));
                        }
                    }
                }
            }
        }
    }
    (labels, accept, codecs)
}

fn streams_from_codecs(
    codecs: &[serde_json::Value],
    labels: &HashMap<i64, String>,
    hdrs: &HashMap<String, String>,
) -> Vec<Stream> {
    let mut out: Vec<Stream> = Vec::new();
    for c in codecs {
        let proto = c
            .get("protocol_name")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let fmt_name = c.get("format_name").and_then(|v| v.as_str()).unwrap_or("");
        let format = match proto {
            "http_stream" => Format::Flv,
            "http_hls" => Format::Hls,
            _ => match fmt_name {
                "flv" => Format::Flv,
                "ts" | "fmp4" => Format::Hls,
                _ => continue,
            },
        };
        let codec_name = c
            .get("codec_name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let qn = c.get("current_qn").and_then(|v| v.as_i64()).unwrap_or(0);
        let base = c.get("base_url").and_then(|v| v.as_str()).unwrap_or("");
        let quality = quality_from(
            qn,
            labels,
            if codec_name.is_empty() {
                None
            } else {
                Some(codec_name.clone())
            },
        );
        if let Some(urls) = c.get("url_info").and_then(|v| v.as_array()) {
            let mut rows: Vec<(String, String)> = urls
                .iter()
                .filter_map(|u| {
                    let host = u.get("host")?.as_str()?;
                    let extra = u.get("extra").and_then(|v| v.as_str()).unwrap_or("");
                    Some((host.to_string(), format!("{}{}{}", host, base, extra)))
                })
                .collect();
            rows.sort_by_key(|r| r.0.contains("mcdn"));
            for (host, url) in rows {
                out.push(Stream {
                    quality: quality.clone(),
                    line: host_of(&host),
                    format,
                    url,
                    headers: hdrs.clone(),
                });
            }
        }
    }
    out
}

#[async_trait]
impl Platform for Bilibili {
    fn id(&self) -> &'static str {
        "bilibili"
    }
    fn match_url(&self, url: &str) -> Option<String> {
        Self::room_id_from_url(url)
    }

    async fn extract(
        &self,
        session: &Session,
        room_id: &str,
        selection: &Selection,
    ) -> Result<Extraction, Error> {
        let rid = room_id.trim().trim_matches('/');
        if rid.is_empty() || !rid.chars().all(|c| c.is_ascii_digit()) {
            return Err(Error::UnsupportedInput(format!(
                "bilibili room id must be digits: {}",
                room_id
            )));
        }
        let cred = session
            .credentials
            .get("bilibili")
            .cloned()
            .unwrap_or_default();
        // Step 0: buvid cookies (reuse credential buvid when present, else finger/spi).
        let has_b3 = cookie_value(&cred, "buvid3").is_some();
        let cookie: String;
        if !cred.is_empty() && has_b3 {
            cookie = cred.clone();
        } else {
            let spi = get_json(session, SPI_URL, &cred, "bilibili buvid").await;
            match spi {
                Ok(v) => {
                    let b3 = v
                        .pointer("/data/b_3")
                        .and_then(|x| x.as_str())
                        .unwrap_or("");
                    let b4 = v
                        .pointer("/data/b_4")
                        .and_then(|x| x.as_str())
                        .unwrap_or("");
                    let mut parts: Vec<String> = Vec::new();
                    if !cred.trim().is_empty() {
                        parts.push(cred.trim().trim_end_matches(';').to_string());
                    }
                    if !b3.is_empty() {
                        parts.push(format!("buvid3={}", b3));
                    }
                    if !b4.is_empty() {
                        parts.push(format!("buvid4={}", b4));
                    }
                    cookie = parts.join("; ");
                }
                Err(_) => cookie = cred.clone(),
            }
        }
        // Step 1: resolve real room + status via get_info (unsigned).
        let info = get_json(
            session,
            &format!("{}?id={}", GET_INFO_URL, rid),
            &cookie,
            "bilibili get_info",
        )
        .await?;
        let data = info.get("data").cloned().unwrap_or(serde_json::Value::Null);
        let real_id = data
            .get("room_id")
            .and_then(|v| v.as_i64())
            .map(|n| n.to_string())
            .unwrap_or_else(|| rid.to_string());
        let live_code = data
            .get("live_status")
            .and_then(|v| v.as_i64())
            .unwrap_or(0);
        let live_status = match live_code {
            1 => LiveStatus::Live,
            2 => LiveStatus::Rerun,
            _ => LiveStatus::Offline,
        };
        let uid = data.get("uid").and_then(|v| v.as_i64()).unwrap_or(0);
        // Rich info via WBI getInfoByRoom; streamer via Master/info. Failures fall back to get_info fields.
        let wbi = get_nav(session, &cookie).await;
        let mut title = data
            .get("title")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let mut streamer = String::new();
        let mut viewers: Option<u64> = data
            .get("online")
            .and_then(|v| v.as_i64())
            .filter(|n| *n > 0)
            .map(|n| n as u64);
        let mut category = data
            .get("parent_area_name")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| {
                format!(
                    "{}>{}",
                    s,
                    data.get("area_name").and_then(|v| v.as_str()).unwrap_or("")
                )
            })
            .or_else(|| {
                data.get("area_name")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
            });
        let mut cover = data
            .get("user_cover")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .map(|s| s.to_string());
        if let Some(nav) = wbi {
            let img_url = nav
                .pointer("/data/wbi_img/img_url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let sub_url = nav
                .pointer("/data/wbi_img/sub_url")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let key_of = |u: &str| {
                u.rsplit('/')
                    .next()
                    .unwrap_or(u)
                    .split('.')
                    .next()
                    .unwrap_or("")
                    .to_string()
            };
            let (img_key, sub_key) = (key_of(&img_url), key_of(&sub_url));
            if !img_key.is_empty() && !sub_key.is_empty() {
                let wts = session.clock.now_secs();
                let (_, w_rid) = wbi_sign(
                    &[("room_id".into(), real_id.clone())],
                    &img_key,
                    &sub_key,
                    wts,
                );
                let u = format!(
                    "{}?room_id={}&wts={}&w_rid={}",
                    GET_INFO_BY_ROOM_URL, real_id, wts, w_rid
                );
                if let Ok(rich) = get_json(session, &u, &cookie, "bilibili getInfoByRoom").await {
                    if let Some(ri) = rich.pointer("/data/room_info") {
                        if let Some(t) = ri.get("title").and_then(|v| v.as_str()) {
                            if !t.is_empty() {
                                title = t.to_string();
                            }
                        }
                        if let Some(o) = ri.get("online").and_then(|v| v.as_i64()) {
                            viewers = Some(o.max(0) as u64);
                        }
                        if let Some(c) = ri.get("cover").and_then(|v| v.as_str()) {
                            if !c.is_empty() {
                                cover = Some(c.to_string());
                            }
                        }
                        if let Some(a) = ri.get("area_name").and_then(|v| v.as_str()) {
                            let p = ri
                                .get("parent_area_name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("");
                            category = Some(if p.is_empty() {
                                a.to_string()
                            } else {
                                format!("{}>{}", p, a)
                            });
                        }
                    }
                    if let Some(u2) = rich
                        .pointer("/data/anchor_info/base_info/uname")
                        .and_then(|v| v.as_str())
                    {
                        streamer = u2.to_string();
                    }
                }
            }
        }
        if streamer.is_empty() && uid > 0 {
            if let Ok(m) = get_json(
                session,
                &format!("{}?uid={}", MASTER_URL, uid),
                &cookie,
                "bilibili master",
            )
            .await
            {
                if let Some(u2) = m.pointer("/data/info/uname").and_then(|v| v.as_str()) {
                    streamer = u2.to_string();
                }
            }
        }
        let room = Room {
            platform: "bilibili".into(),
            room_id: real_id.clone(),
            web_url: format!("https://live.bilibili.com/{}", real_id),
            title,
            streamer,
            live_status,
            viewers,
            category,
            cover,
        };
        if room.live_status != LiveStatus::Live {
            return Ok(Extraction {
                schema_version: SCHEMA_VERSION,
                room,
                streams: vec![],
            });
        }
        let hdrs = stream_headers();
        // Per-qn playinfo calls: 450ms real sleeps between calls; 429 retry inside throttle_get.
        // Enumerate accepted qn (no qn param).
        let want_one: Option<&crate::model::Filter> = match selection {
            Selection::One(f) => Some(f),
            Selection::All => None,
        };
        let enum_url = format!(
            "{}?room_id={}&protocol=0,1&format=0,1,2&codec=0,1&platform=web",
            PLAYINFO_URL, real_id
        );
        let enum_resp = throttle_get(session, &enum_url, &cookie).await?;
        let (labels, accept, _enum_codecs) = parse_playinfo(&enum_resp);
        let mut streams: Vec<Stream> = Vec::new();
        if accept.is_empty() {
            // v1 fallback: playUrl durl[] (unknown quality label from current_qn).
            let v1_url = format!("{}?cid={}&platform=web&quality=4", V1_PLAYURL, real_id);
            let v1 = get_json(session, &v1_url, &cookie, "bilibili playUrl v1").await?;
            let cqn = v1
                .pointer("/data/current_qn")
                .and_then(|x| x.as_i64())
                .unwrap_or(250);
            let mut v1_labels = HashMap::new();
            if let Some(arr) = v1
                .pointer("/data/quality_description")
                .and_then(|x| x.as_array())
            {
                for e in arr {
                    if let (Some(q), Some(d)) = (
                        e.get("qn").and_then(|x| x.as_i64()),
                        e.get("desc").and_then(|x| x.as_str()),
                    ) {
                        v1_labels.insert(q, d.to_string());
                    }
                }
            }
            let quality = quality_from(cqn, &v1_labels, Some("avc".into()));
            if let Some(durl) = v1.pointer("/data/durl").and_then(|x| x.as_array()) {
                let mut rows: Vec<String> = durl
                    .iter()
                    .filter_map(|d| d.get("url").and_then(|v| v.as_str()).map(|s| s.to_string()))
                    .collect();
                rows.sort_by_key(|u| u.contains("mcdn"));
                for url in rows {
                    streams.push(Stream {
                        quality: quality.clone(),
                        line: host_of(&url),
                        format: Format::Flv,
                        url,
                        headers: hdrs.clone(),
                    });
                }
            }
        } else {
            let targets: Vec<i64> = match want_one {
                Some(f) => {
                    let qs: Vec<Quality> = accept
                        .iter()
                        .map(|&q| quality_from(q, &labels, None))
                        .collect();
                    match f.pick_quality(&qs) {
                        Some(q) => vec![accept
                            .iter()
                            .enumerate()
                            .find(|(_, &a)| quality_from(a, &labels, None).name == q.name)
                            .map(|(i, _)| accept[i])
                            .unwrap_or(accept[0])],
                        None => Vec::new(),
                    }
                }
                None => accept.clone(),
            };
            if targets.is_empty() {
                if let Some(want) = want_one {
                    let avail: Vec<String> = accept
                        .iter()
                        .map(|&q| quality_from(q, &labels, None).name)
                        .collect();
                    return Err(Error::NoMatch(format!(
                        "bilibili {}: quality {:?} not available; available: {}",
                        real_id,
                        want.quality,
                        avail.join(", ")
                    )));
                }
            }
            let mut first = true;
            for qn in &targets {
                if first {
                    first = false;
                } else {
                    tokio::time::sleep(Duration::from_millis(450)).await;
                }
                let url = format!(
                    "{}?room_id={}&protocol=0,1&format=0,1,2&codec=0,1,2&qn={}&platform=web",
                    PLAYINFO_URL, real_id, qn
                );
                let resp = throttle_get(session, &url, &cookie).await?;
                let (l2, _, codecs) = parse_playinfo(&resp);
                let mut merged = labels.clone();
                merged.extend(l2);
                streams.extend(streams_from_codecs(&codecs, &merged, &hdrs));
            }
        }
        streams.sort_by_key(|s| std::cmp::Reverse(s.quality.rank));
        if let Selection::One(filter) = selection {
            let mut delivered: Vec<String> = Vec::new();
            for s in &streams {
                if !delivered.contains(&s.quality.name) {
                    delivered.push(s.quality.name.clone());
                }
            }
            let filtered = filter.apply_filter(streams);
            if filtered.is_empty() {
                return Err(Error::NoMatch(format!(
                    "bilibili {}: no stream matches quality={:?} line={:?} format={:?}; delivered: {}",
                    real_id,
                    filter.quality,
                    filter.line,
                    filter.format,
                    delivered.join(", ")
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

async fn throttle_get(
    session: &Session,
    url: &str,
    cookie: &str,
) -> Result<serde_json::Value, Error> {
    let delays = [800u64, 1600];
    let mut attempt = 0usize;
    loop {
        let mut headers = vec![
            ("User-Agent".to_string(), USER_AGENT.to_string()),
            ("Referer".to_string(), REFERER.to_string()),
            (
                "Origin".to_string(),
                "https://live.bilibili.com".to_string(),
            ),
        ];
        if !cookie.is_empty() {
            headers.push(("Cookie".to_string(), cookie.to_string()));
        }
        let resp = session
            .transport
            .send(&Request {
                method: "GET".into(),
                url: url.to_string(),
                headers,
                body: None,
            })
            .await?;
        if resp.status == 429 && attempt < 2 {
            tokio::time::sleep(Duration::from_millis(delays[attempt])).await;
            attempt += 1;
            continue;
        }
        check_status(resp.status, &resp.body, "bilibili playinfo")?;
        let v: serde_json::Value = serde_json::from_str(&resp.body).map_err(|e| {
            Error::platform_changed("bilibili playinfo", format!("invalid JSON: {}", e))
        })?;
        check_code(&v, "bilibili playinfo")?;
        return Ok(v);
    }
}

#[cfg(test)]
mod wbi_tests {
    use super::*;
    // Known-answer vectors from independent Python reference (scratch-t06/probe/wbi_ref.py,
    // run with C:\\Tools\\conda\\python.exe; mixin table from dart bilibili_site.dart master).
    #[test]
    fn mixin_and_sign_match_python() {
        let img = "7cd084941338484aae1ad9425b84077c";
        let sub = "4932caff0ff746eab6f01bf08b70ac45";
        assert_eq!(
            mixin_key(&format!("{}{}", img, sub)),
            "ea1db124af3c7062474693fa704f4ff8"
        );
        let (_, rid) = wbi_sign(&[("room_id".into(), "545068".into())], img, sub, 1700000000);
        assert_eq!(rid, "4f0253adb273bfd6b293812b7f4f4c90");
        let (_, rid2) = wbi_sign(
            &[
                ("foo".into(), "a!b(c)".into()),
                ("room_id".into(), "545068".into()),
            ],
            img,
            sub,
            1700000000,
        );
        assert_eq!(rid2, "5a41ac11c7b8a69642f9c29c88f2ba97");
    }
}
