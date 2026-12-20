//! Kick platform: /api/v2/channels/<slug> metadata + Amazon IVS HLS master playlist.
//! No JS engine; optional session_token from session.credentials["kick"] as Bearer.

use crate::error::Error;
use crate::model::{Extraction, LiveStatus, Room, Selection, SCHEMA_VERSION};
use crate::platform::Platform;
use crate::session::Session;
use crate::transport::Request;
use async_trait::async_trait;

pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const API_BASE: &str = "https://kick.com/api/v2/channels";

/// First path segments that are site pages, not channel slugs.
const RESERVED: &[&str] = &[
    "video",
    "videos",
    "categories",
    "category",
    "search",
    "auth",
    "clips",
    "clip",
    "following",
    "dashboard",
    "settings",
    "notifications",
    "wallet",
    "subscriptions",
    "transactions",
    "store",
    "about",
    "help",
    "api",
];

pub struct Kick;

impl Kick {
    pub fn slug_from_url(url: &str) -> Option<String> {
        let u = url.trim();
        let after = u.split_once("://").map(|x| x.1).unwrap_or(u);
        let (host_path, query_frag) = match after.find(['?', '#']) {
            Some(i) => (&after[..i], &after[i..]),
            None => (after, ""),
        };
        if let Some(q) = query_frag.strip_prefix('?') {
            let q_only = q.split('#').next().unwrap_or("");
            if q_only.split('&').any(|p| p.starts_with("clip=")) {
                return None;
            }
        }
        let mut parts = host_path.split('/');
        let host = parts.next()?.to_ascii_lowercase();
        let ok_host = host == "kick.com" || host.ends_with(".kick.com");
        if !ok_host {
            return None;
        }
        let first = parts.next().unwrap_or("").trim();
        if first.is_empty() {
            return None;
        }
        let low = first.to_ascii_lowercase();
        if RESERVED.contains(&low.as_str()) {
            return None;
        }
        let second = parts.next().unwrap_or("").to_ascii_lowercase();
        if second == "videos" || second == "clips" {
            return None;
        }
        Some(low)
    }
}

/// Extract URL-decoded session_token from a Cookie header string, or accept a bare token.
fn extract_bearer_token(cred: &str) -> Option<String> {
    let trimmed = cred.trim();
    if trimmed.is_empty() {
        return None;
    }
    for part in trimmed.split(';') {
        let p = part.trim();
        if let Some(v) = p.strip_prefix("session_token=") {
            let unquoted = v.trim().trim_matches('"');
            let decoded = percent_decode(unquoted);
            if !decoded.is_empty() {
                return Some(decoded);
            }
            return None;
        }
    }
    if trimmed.contains('=') {
        return None;
    }
    let decoded = percent_decode(trimmed.trim_matches('"'));
    if decoded.is_empty() {
        None
    } else {
        Some(decoded)
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn snippet(s: &str) -> String {
    s.chars().take(200).collect()
}

fn check_status(status: u16, body: &str, step: &'static str) -> Result<(), Error> {
    match status {
        200..=299 => Ok(()),
        401 => Err(Error::CredentialsInvalid(format!(
            "{} returned 401 (credential expired or invalid; re-export cookies)",
            step
        ))),
        403 => Err(Error::RateLimited(format!(
            "{} returned 403 (cloudflare/risk control): {}",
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

#[async_trait]
impl Platform for Kick {
    fn id(&self) -> &'static str {
        "kick"
    }
    fn match_url(&self, url: &str) -> Option<String> {
        Self::slug_from_url(url)
    }

    async fn extract(
        &self,
        session: &Session,
        room_id: &str,
        selection: &Selection,
    ) -> Result<Extraction, Error> {
        let slug = room_id.trim().to_ascii_lowercase();
        if slug.is_empty() {
            return Err(Error::UnsupportedInput("empty kick channel".into()));
        }
        let url = format!("{}/{}", API_BASE, slug);
        let mut headers = vec![
            ("User-Agent".to_string(), USER_AGENT.to_string()),
            ("Accept".to_string(), "application/json".to_string()),
            ("Referer".to_string(), format!("https://kick.com/{}", slug)),
        ];
        if let Some(cred) = session.credentials.get("kick") {
            if let Some(tok) = extract_bearer_token(cred) {
                headers.push(("Authorization".to_string(), format!("Bearer {}", tok)));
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
        check_status(resp.status, &resp.body, "kick channel")?;
        let data: serde_json::Value = serde_json::from_str(&resp.body)
            .map_err(|e| Error::platform_changed("kick channel", format!("invalid JSON: {}", e)))?;
        if data
            .get("is_banned")
            .and_then(|v| v.as_bool())
            .unwrap_or(false)
        {
            return Err(Error::RoomNotFound(format!(
                "kick channel '{}' is banned",
                slug
            )));
        }
        let room_id_out = data
            .get("slug")
            .and_then(|v| v.as_str())
            .map(|s| s.to_ascii_lowercase())
            .unwrap_or_else(|| slug.clone());
        let streamer = data
            .pointer("/user/username")
            .and_then(|v| v.as_str())
            .or_else(|| data.get("slug").and_then(|v| v.as_str()))
            .unwrap_or(&room_id_out)
            .to_string();
        let ls = data.get("livestream").filter(|v| v.is_object());
        let live_status = match ls {
            Some(obj) => {
                if obj.get("is_live").and_then(|v| v.as_bool()).unwrap_or(true) {
                    LiveStatus::Live
                } else {
                    LiveStatus::Offline
                }
            }
            None => LiveStatus::Offline,
        };
        let title = ls
            .and_then(|o| o.get("session_title"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let viewers = ls
            .and_then(|o| o.get("viewer_count"))
            .and_then(|v| v.as_u64());
        let category = ls
            .and_then(|o| o.get("categories"))
            .and_then(|a| a.as_array())
            .and_then(|a| a.first())
            .and_then(|c| c.get("name"))
            .and_then(|v| v.as_str())
            .or_else(|| {
                ls.and_then(|o| o.pointer("/category/name"))
                    .and_then(|v| v.as_str())
            })
            .map(|s| s.to_string());
        let cover = ls.and_then(|o| o.get("thumbnail")).and_then(|t| {
            if let Some(s) = t.as_str() {
                Some(s.to_string())
            } else {
                t.get("src").and_then(|v| v.as_str()).map(|s| s.to_string())
            }
        });
        let room = Room {
            platform: "kick".into(),
            room_id: room_id_out.clone(),
            web_url: format!("https://kick.com/{}", room_id_out),
            title,
            streamer,
            live_status,
            viewers,
            category,
            cover,
        };
        if live_status != LiveStatus::Live {
            return Ok(Extraction {
                schema_version: SCHEMA_VERSION,
                room,
                streams: vec![],
            });
        }
        let playback_url = data
            .get("playback_url")
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .ok_or_else(|| Error::platform_changed("kick channel", "missing playback_url"))?;
        let mresp = session
            .transport
            .send(&Request {
                method: "GET".into(),
                url: playback_url.to_string(),
                headers: vec![
                    ("User-Agent".into(), USER_AGENT.into()),
                    ("Accept".into(), "*/*".into()),
                ],
                body: None,
            })
            .await?;
        if mresp.status == 404 {
            let mut room2 = room.clone();
            room2.live_status = LiveStatus::Offline;
            return Ok(Extraction {
                schema_version: SCHEMA_VERSION,
                room: room2,
                streams: vec![],
            });
        }
        check_status(mresp.status, &mresp.body, "kick playlist")?;
        if !mresp.body.contains("#EXTM3U") {
            return Err(Error::platform_changed(
                "kick playlist",
                snippet(&mresp.body),
            ));
        }
        let mut streams = crate::hls::parse_master(&mresp.body);
        if let Selection::One(filter) = selection {
            streams = filter.select(streams, "kick", &room_id_out)?;
        }
        Ok(Extraction {
            schema_version: SCHEMA_VERSION,
            room,
            streams,
        })
    }
}
