//! YouTube platform: resolve input to a videoId (direct, or channel/handle page
//! scrape), then ANDROID innertube player for hlsManifestUrl, then the HLS
//! master playlist split into qualities. No FLV, no CDN-line axis.
//! shortcut: /n/ challenge and PO tokens unsolved (PlatformChanged); upgrade
//! by solving the base.js n-function when manifests start requiring it.

use crate::error::Error;
use crate::hls;
use crate::model::{Extraction, LiveStatus, Room, Selection, SCHEMA_VERSION};
use crate::platform::Platform;
use crate::session::Session;
use crate::transport::Request;
use async_trait::async_trait;

pub struct Youtube;

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
// Streamlink innertube fallback key (public web client key).
const API_KEY_FALLBACK: &str = "AIzaSyAO_FJ2SlqU8Q4STEHLGCilw_Y9_11qcW8";
const PLAYER_URL: &str = "https://www.youtube.com/youtubei/v1/player";

fn host_of(url: &str) -> String {
    let after = url.split_once("://").map(|x| x.1).unwrap_or(url);
    after
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn valid_video_id(s: &str) -> bool {
    s.len() == 11
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn query_param(url: &str, key: &str) -> Option<String> {
    let q = url.split('?').nth(1)?.split('#').next()?;
    for part in q.split('&') {
        if let Some(v) = part.strip_prefix(&format!("{key}=")) {
            return Some(v.to_string());
        }
    }
    None
}

/// Room id passed to extract(): a bare 11-char videoId, or a full URL for
/// channel/handle forms that must be resolved by fetching the page first.
fn is_youtube_host(h: &str) -> bool {
    h == "youtube.com"
        || h.ends_with(".youtube.com")
        || h == "youtu.be"
        || h == "youtube-nocookie.com"
        || h.ends_with(".youtube-nocookie.com")
}

impl Youtube {
    pub fn room_id_from_url(url: &str) -> Option<String> {
        let host = host_of(url);
        if !is_youtube_host(&host) {
            return None;
        }
        if host == "youtu.be" {
            let id = url
                .split_once("://")
                .map(|x| x.1)
                .unwrap_or(url)
                .split('/')
                .nth(1)?
                .split(['?', '#'])
                .next()?;
            return valid_video_id(id).then(|| id.to_string());
        }
        let path = url
            .split_once("://")
            .map(|x| x.1)
            .unwrap_or(url)
            .split(['?', '#'])
            .next()?;
        let segs: Vec<&str> = path.split('/').collect();
        // [host, watch|live|v|embed|shorts, id]
        if segs.get(1) == Some(&"embed") && segs.get(2) == Some(&"live_stream") {
            if let Some(ch) = query_param(url, "channel") {
                if !ch.is_empty() && !ch.contains('/') {
                    return Some(format!("https://www.youtube.com/channel/{ch}/live"));
                }
            }
            return None;
        }
        if segs.len() >= 3 {
            match segs[1] {
                "live" | "v" | "embed" | "shorts" => {
                    let id = segs[2];
                    if valid_video_id(id) {
                        return Some(id.to_string());
                    }
                }
                _ => {}
            }
        }
        if segs.get(1) == Some(&"watch") {
            if let Some(v) = query_param(url, "v") {
                if valid_video_id(&v) {
                    return Some(v);
                }
            }
            return None;
        }
        // Channel/handle forms: return the URL itself as the room id; extract()
        // fetches it to find the current live videoId. Forms: /channel/<id>/live,
        // /c/<name>/live, /user/<name>/live, /@<handle>/live, bare /@<handle>,
        // /embed/live_stream?channel=<id>.
        let channel_like = matches!(
            segs.get(1).copied(),
            Some("channel") | Some("c") | Some("user")
        ) || segs.get(1).map(|s| s.starts_with('@')).unwrap_or(false)
            || (segs.get(1) == Some(&"embed") && segs.get(2) == Some(&"live_stream"));
        if channel_like && segs.len() >= 2 && !segs[1].is_empty() {
            return Some(url.to_string());
        }
        None
    }
}

fn snippet(s: &str) -> String {
    s.chars().take(200).collect()
}

fn check_status(status: u16, body: &str, step: &'static str) -> Result<(), Error> {
    match status {
        200..=299 => Ok(()),
        401 => Err(Error::CredentialsInvalid(format!("{step} returned 401"))),
        403 => Err(Error::RateLimited(format!(
            "{step} returned 403 (possible risk control): {}",
            snippet(body)
        ))),
        404 => Err(Error::RoomNotFound(format!("{step} returned 404"))),
        429 => Err(Error::RateLimited(format!("{step} returned 429"))),
        500..=599 => Err(Error::NetworkUnreachable(format!(
            "{step} returned {status}"
        ))),
        _ => Err(Error::platform_changed(
            step,
            format!("HTTP {status}: {}", snippet(body)),
        )),
    }
}

fn page_headers(session: &Session) -> Vec<(String, String)> {
    let mut h = vec![
        ("User-Agent".into(), USER_AGENT.into()),
        ("Accept-Language".into(), "en-US,en;q=0.9".into()),
    ];
    if let Some(c) = session.credentials.get("youtube") {
        let c = c.trim();
        if !c.is_empty() {
            h.push(("Cookie".into(), c.to_string()));
        }
    }
    h
}

/// Brace-balanced extraction of the object assigned to `var ytInitialPlayerResponse = {...}`.
/// shortcut: string search + balanced braces (no regex crate); upgrade if the page nests this in a way that breaks balancing.
fn extract_player_response_json(html: &str) -> Option<String> {
    let marker = "var ytInitialPlayerResponse = ";
    let start = html.find(marker)? + marker.len();
    let bytes = html.as_bytes();
    let mut depth = 0i32;
    let mut in_str = false;
    let mut esc = false;
    let mut obj_start = None;
    for i in start..bytes.len() {
        let c = bytes[i] as char;
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '{' => {
                if obj_start.is_none() {
                    obj_start = Some(i);
                }
                depth += 1;
            }
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return obj_start.map(|s| html[s..=i].to_string());
                }
            }
            _ => {}
        }
    }
    None
}

fn id_after_key(s: &str, key: &str) -> Option<String> {
    // s starts at `"key":"<id>"`; read the value between the quotes.
    let v = s.strip_prefix(key)?.split('"').next()?;
    valid_video_id(v).then(|| v.to_string())
}

fn live_video_id_from_modern_lockups(html: &str) -> Option<String> {
    let mut search = 0;
    while let Some(rel) = html[search..].find("THUMBNAIL_OVERLAY_BADGE_STYLE_LIVE") {
        let abs = search + rel;
        // The lockup's own video id: animationActivationTargetId sits on the
        // badge itself and matches contentId. Probe it, then the nearest
        // preceding contentId, only within the lockup window.
        let probe_end = (abs + 600).min(html.len());
        let probe_end = html.floor_char_boundary(probe_end);
        let probe = &html[abs..probe_end];
        if let Some(trel) = probe.find("\"animationActivationTargetId\":\"") {
            if let Some(v) = id_after_key(&probe[trel..], "\"animationActivationTargetId\":\"") {
                return Some(v);
            }
        }
        // contentId follows the overlays in lockupViewModel (here ~10KB past
        // the badge); probe forward first, then the nearest preceding one.
        let fwd_end = html.floor_char_boundary((abs + 16000).min(html.len()));
        if let Some(cid) = html[abs..fwd_end].find("\"contentId\":\"") {
            if let Some(v) = id_after_key(&html[abs + cid..], "\"contentId\":\"") {
                return Some(v);
            }
        }
        let tail_start = html.floor_char_boundary(abs.saturating_sub(6000));
        let tail = &html[tail_start..abs];
        if let Some(cid) = tail.rfind("\"contentId\":\"") {
            if let Some(v) = id_after_key(&tail[cid..], "\"contentId\":\"") {
                return Some(v);
            }
        }
        search = abs + 1;
    }
    None
}

/// First videoId whose gridVideoRenderer carries a LIVE badge; None if no live item.
fn live_video_id_from_channel_page(html: &str) -> Option<String> {
    let mut from = 0;
    while let Some(rel) = html[from..].find("\"videoId\":\"") {
        let abs = from + rel;
        let after = &html[abs + "\"videoId\":\"".len()..];
        let end = after.find('"')?;
        let vid = &after[..end];
        // Badge lives in the same renderer object, before the next videoId.
        let slice_end = html.floor_char_boundary((abs + 12000).min(html.len()));
        let next_vid = html[abs + 1..slice_end]
            .find("\"videoId\":\"")
            .map(|n| abs + 1 + n)
            .unwrap_or(slice_end);
        let slice = &html[abs..next_vid];
        if valid_video_id(vid) && slice.contains("BADGE_STYLE_TYPE_LIVE_NOW") {
            return Some(vid.to_string());
        }
        from = abs + 1;
    }
    None
}

/// Offline channel page (no LIVE-badged video): build an offline Room from
/// the canonical channel link and og:title. room_id is the channel id.
fn channel_offline_room(html: &str, url: &str) -> Room {
    let canonical = html
        .split("rel=\"canonical\" href=\"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .unwrap_or("");
    let room_id = canonical
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            let u = url.trim_end_matches('/');
            let seg = u.rsplit('/').next().unwrap_or("");
            if seg == "live" {
                u.rsplit_once('/')
                    .map(|(h, _)| h.rsplit('/').next().unwrap_or(""))
                    .filter(|s| !s.is_empty())
            } else if seg.is_empty() {
                None
            } else {
                Some(seg)
            }
        })
        .unwrap_or(url)
        .to_string();
    let streamer = html
        .split("property=\"og:title\" content=\"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .or_else(|| {
            html.split("<title>")
                .nth(1)
                .and_then(|r| r.split(" - YouTube").next())
        })
        .unwrap_or("")
        .to_string();
    Room {
        platform: "youtube".into(),
        room_id,
        web_url: url.to_string(),
        title: String::new(),
        streamer,
        live_status: LiveStatus::Offline,
        viewers: None,
        category: None,
        cover: None,
    }
}

struct PlayerInfo {
    video_id: String,
    title: String,
    author: String,
    is_live: bool,
    hls_manifest: Option<String>,
    viewers: Option<u64>,
    category: Option<String>,
    playability: Option<(String, String)>,
}

fn parse_player(v: &serde_json::Value) -> PlayerInfo {
    let vd = v
        .get("videoDetails")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    let s = |k: &str| vd.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let playability = v.get("playabilityStatus").map(|p| {
        (
            p.get("status")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
            p.get("reason")
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string(),
        )
    });
    let category = v
        .pointer("/microformat/playerMicroformatRenderer/category")
        .and_then(|x| x.as_str())
        .map(|x| x.to_string());
    PlayerInfo {
        video_id: s("videoId"),
        title: s("title"),
        author: s("author"),
        is_live: vd.get("isLive").and_then(|x| x.as_bool()).unwrap_or(false),
        hls_manifest: v
            .pointer("/streamingData/hlsManifestUrl")
            .and_then(|x| x.as_str())
            .filter(|x| !x.is_empty())
            .map(|x| x.to_string()),
        viewers: s("viewCount").parse().ok(),
        category,
        playability,
    }
}

fn map_playability(info: &PlayerInfo) -> Option<Error> {
    let (status, reason) = info.playability.as_ref()?;
    let vid = if info.video_id.is_empty() {
        "?"
    } else {
        &info.video_id
    };
    let detail = if reason.is_empty() {
        status.clone()
    } else {
        format!("{status}: {reason}")
    };
    match status.as_str() {
        "OK" => None,
        "UNPLAYABLE" => {
            if reason.to_ascii_lowercase().contains("country")
                || reason.to_ascii_lowercase().contains("available in your")
                || reason.to_ascii_lowercase().contains("blocked")
            {
                Some(Error::RegionRestricted(format!("youtube {vid}: {detail}")))
            } else {
                None
            } // post-live/unavailable handled by caller via is_live gate
        }
        "LOGIN_REQUIRED" => Some(Error::CredentialsRequired(format!(
            "youtube {vid}: {detail} (try providing youtube cookies)"
        ))),
        "ERROR" => Some(Error::RoomNotFound(format!("youtube {vid}: {detail}"))),
        other => Some(Error::platform_changed(
            "youtube player",
            format!("youtube {vid}: unexpected playability {other}: {detail}"),
        )),
    }
}

#[async_trait]
impl Platform for Youtube {
    fn id(&self) -> &'static str {
        "youtube"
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
        // ---- Resolve room_id to a videoId ----
        let video_id: String = if valid_video_id(room_id) {
            room_id.to_string()
        } else {
            // Channel/handle URL: fetch the page, find the LIVE-badged video.
            let url = if room_id.contains("://") {
                room_id.to_string()
            } else {
                format!(
                    "https://www.youtube.com/{}",
                    room_id.trim_start_matches('/')
                )
            };
            let resp = session
                .transport
                .send(&Request {
                    method: "GET".into(),
                    url: url.clone(),
                    headers: page_headers(session),
                    body: None,
                })
                .await?;
            if resp.final_url.contains("consent.youtube.com") {
                return Err(Error::platform_changed(
                    "youtube consent",
                    "consent wall redirect; try again or use cookies",
                ));
            }
            check_status(resp.status, &resp.body, "youtube channel")?;
            let channel_live = extract_player_response_json(&resp.body)
                .and_then(|js| serde_json::from_str::<serde_json::Value>(&js).ok())
                .and_then(|v| {
                    let info = parse_player(&v);
                    (info.is_live && valid_video_id(&info.video_id)).then_some(info.video_id)
                })
                .or_else(|| live_video_id_from_modern_lockups(&resp.body))
                .or_else(|| live_video_id_from_channel_page(&resp.body));
            match channel_live {
                Some(v) => v,
                None => {
                    return Ok(Extraction {
                        schema_version: SCHEMA_VERSION,
                        room: channel_offline_room(&resp.body, &url),
                        streams: vec![],
                    })
                }
            }
        };

        // ---- Main path: ANDROID innertube player ----
        let body = serde_json::json!({"videoId": video_id, "contentCheckOk": true, "racyCheckOk": true, "context": {"client": {"clientName": "ANDROID", "clientVersion": "21.08.266", "platform": "DESKTOP", "clientScreen": "EMBED", "clientFormFactor": "UNKNOWN_FORM_FACTOR", "browserName": "Chrome"}, "user": {"lockedSafetyMode": "false"}, "request": {"useSsl": "true"}}}).to_string();
        let mut headers = vec![
            ("User-Agent".into(), USER_AGENT.into()),
            ("Content-Type".into(), "application/json".into()),
        ];
        if let Some(c) = session.credentials.get("youtube") {
            if !c.trim().is_empty() {
                headers.push(("Cookie".into(), c.trim().to_string()));
            }
        }
        let api_key = API_KEY_FALLBACK.to_string();
        let player_url = format!("{PLAYER_URL}?key={api_key}");
        let presp = session
            .transport
            .send(&Request {
                method: "POST".into(),
                url: player_url,
                headers: headers.clone(),
                body: Some(body),
            })
            .await?;
        check_status(presp.status, &presp.body, "youtube player")?;
        let pval: serde_json::Value = serde_json::from_str(&presp.body)
            .map_err(|e| Error::platform_changed("youtube player", format!("invalid JSON: {e}")))?;
        let mut info = parse_player(&pval);
        if info.video_id.is_empty() {
            info.video_id = video_id.clone();
        }

        // Innertube already answered with a finished/post-live or VOD video:
        // isLive=false is authoritative, no scrape can make it live.
        if !info.is_live && info.hls_manifest.is_none() {
            if let Some(err) = map_playability(&info) {
                let region = matches!(err, Error::RegionRestricted(_));
                if region
                    || !matches!(
                        info.playability.as_ref().map(|p| p.0.as_str()),
                        Some("UNPLAYABLE")
                    )
                {
                    return Err(err);
                }
            }
            let room = Room {
                platform: "youtube".into(),
                room_id: info.video_id.clone(),
                web_url: format!("https://www.youtube.com/watch?v={}", info.video_id),
                title: info.title.clone(),
                streamer: info.author.clone(),
                live_status: LiveStatus::Offline,
                viewers: info.viewers,
                category: info.category.clone(),
                cover: None,
            };
            return Ok(Extraction {
                schema_version: SCHEMA_VERSION,
                room,
                streams: vec![],
            });
        }

        // ---- Fallback: webpage scrape (only when innertube gave no manifest) ----
        if info.hls_manifest.is_none() {
            if let Some(err) = map_playability(&info) {
                // LOGIN_REQUIRED/ERROR/region must surface, not be masked by the scrape.
                let fatal = matches!(
                    info.playability.as_ref().map(|p| p.0.as_str()),
                    Some("LOGIN_REQUIRED") | Some("ERROR")
                ) || matches!(err, Error::RegionRestricted(_));
                if fatal {
                    return Err(err);
                }
            }
            let watch_url = format!("https://www.youtube.com/watch?v={video_id}");
            let wresp = session
                .transport
                .send(&Request {
                    method: "GET".into(),
                    url: watch_url,
                    headers: page_headers(session),
                    body: None,
                })
                .await?;
            if wresp.final_url.contains("consent.youtube.com") {
                return Err(Error::platform_changed(
                    "youtube consent",
                    "consent wall redirect; try again or use cookies",
                ));
            }
            check_status(wresp.status, &wresp.body, "youtube watch")?;
            if let Some(js) = extract_player_response_json(&wresp.body) {
                if let Ok(wval) = serde_json::from_str::<serde_json::Value>(&js) {
                    let winfo = parse_player(&wval);
                    if winfo.hls_manifest.is_some() {
                        info = winfo;
                    }
                }
            }
        }

        if let Some(err) = map_playability(&info) {
            if matches!(err, Error::RegionRestricted(_))
                || !matches!(
                    info.playability.as_ref().map(|p| p.0.as_str()),
                    Some("UNPLAYABLE")
                )
            {
                return Err(err);
            }
        }

        let room = Room {
            platform: "youtube".into(),
            room_id: info.video_id.clone(),
            web_url: format!("https://www.youtube.com/watch?v={}", info.video_id),
            title: info.title.clone(),
            streamer: info.author.clone(),
            live_status: if info.is_live {
                LiveStatus::Live
            } else {
                LiveStatus::Offline
            },
            viewers: info.viewers,
            category: info.category.clone(),
            cover: None,
        };

        if room.live_status != LiveStatus::Live {
            return Ok(Extraction {
                schema_version: SCHEMA_VERSION,
                room,
                streams: vec![],
            });
        }
        let manifest_url =
            match &info.hls_manifest {
                Some(u) => u.clone(),
                None => return Err(Error::platform_changed(
                    "youtube player",
                    "live but no hlsManifestUrl (page and API both missing; PO/n gating may apply)",
                )),
            };
        if manifest_url.contains("/n/") || manifest_url.contains("/pot/") {
            return Err(Error::platform_changed(
                "youtube manifest",
                "hlsManifestUrl carries an /n/ challenge or PO token the client cannot solve",
            ));
        }

        // ---- Master playlist -> one Stream per variant ----
        let mresp = session
            .transport
            .send(&Request {
                method: "GET".into(),
                url: manifest_url,
                headers: vec![("User-Agent".into(), USER_AGENT.into())],
                body: None,
            })
            .await?;
        check_status(mresp.status, &mresp.body, "youtube manifest")?;
        let mut streams = hls::parse_master(&mresp.body);
        // YouTube names: 720p60 for 60fps, plain 720p otherwise (spec story 45).
        {
            let variants = hls::parse_variants(&mresp.body);
            let fps_by_url: std::collections::HashMap<&str, f64> = variants
                .iter()
                .filter_map(|v| v.framerate.map(|f| (v.url.as_str(), f)))
                .collect();
            for st in &mut streams {
                if let Some(f) = fps_by_url.get(st.url.as_str()) {
                    if *f > 30.0 && !st.quality.name.ends_with("60") && st.quality.rank > 0 {
                        let base = st.quality.name.trim_end_matches('p').to_string();
                        if base.chars().all(|c| c.is_ascii_digit()) {
                            st.quality.name = format!("{base}p{}", f.round() as i64);
                        }
                    }
                }
            }
        }
        if streams.is_empty() {
            return Err(Error::platform_changed(
                "youtube manifest",
                "master playlist has no variants",
            ));
        }
        for st in &mut streams {
            st.headers.insert("User-Agent".into(), USER_AGENT.into());
            st.headers
                .insert("Referer".into(), "https://www.youtube.com/".into());
        }
        if let Selection::One(filter) = selection {
            let filtered = filter.apply_filter(streams);
            if filtered.is_empty() {
                return Err(Error::NoMatch(format!(
                    "youtube {}: no stream matches quality={:?} line={:?} format={:?}",
                    info.video_id, filter.quality, filter.line, filter.format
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
