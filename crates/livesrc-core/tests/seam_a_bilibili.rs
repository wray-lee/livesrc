//! Seam A for bilibili (ticket 06): ReplayTransport fixtures + FixedClock + FixedRng.
//! Fixtures recorded 2026-12-16 with curl (buvid-only anonymous cookies, no credentials).
//! Live room 545068 (short 7777), offline 196 (real 263605), nonexistent 999999999.
//! WBI rich-info body is trimmed to the fields the code reads; stream URLs are real
//! time-limited CDN URLs from the recording (they expire; assertions check shape, not playback).
use livesrc_core::session::{FixedClock, FixedRng, Session};
use livesrc_core::transport::{ReplayEntry, ReplayTransport};
use livesrc_core::{extract, Filter, Format, LiveStatus, Selection};
use std::sync::Arc;

/// Replay transport that records every requested URL, so tests can assert on the
/// exact set of per-quality requests (ReplayTransport alone only answers by prefix).
struct RecordingReplay {
    inner: ReplayTransport,
    seen: std::sync::Mutex<Vec<String>>,
}
impl RecordingReplay {
    fn new(entries: Vec<ReplayEntry>) -> Self {
        Self {
            inner: ReplayTransport { entries },
            seen: std::sync::Mutex::new(Vec::new()),
        }
    }
    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}
#[async_trait::async_trait]
impl livesrc_core::transport::Transport for RecordingReplay {
    async fn send(
        &self,
        req: &livesrc_core::transport::Request,
    ) -> Result<livesrc_core::transport::Response, livesrc_core::error::Error> {
        self.seen.lock().unwrap().push(req.url.clone());
        self.inner.send(req).await
    }
}

fn entries_of(name: &str) -> Vec<ReplayEntry> {
    let path = format!(
        "{}/tests/fixtures/bilibili/{}.json",
        env!("CARGO_MANIFEST_DIR"),
        name
    );
    let raw = std::fs::read_to_string(&path).unwrap();
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    v.as_array()
        .unwrap()
        .iter()
        .map(|e| ReplayEntry {
            method: e["method"].as_str().unwrap().into(),
            url_prefix: e["url_prefix"].as_str().unwrap().into(),
            body_contains: e["body_contains"].as_str().map(|s| s.to_string()),
            status: e["status"].as_u64().unwrap() as u16,
            headers: vec![],
            body: e["body"].as_str().unwrap().into(),
            final_url: e
                .get("final_url")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string()),
        })
        .collect()
}

fn session_from(transport: Arc<RecordingReplay>) -> Arc<Session> {
    Arc::new(Session::new(transport).with_clock_rng(
        Arc::new(FixedClock(1700000000000)),
        Arc::new(FixedRng::new(42)),
    ))
}

fn replay(name: &str) -> Arc<Session> {
    let path = format!(
        "{}/tests/fixtures/bilibili/{}.json",
        env!("CARGO_MANIFEST_DIR"),
        name
    );
    let raw = std::fs::read_to_string(&path).unwrap();
    let v: serde_json::Value = serde_json::from_str(&raw).unwrap();
    let entries = v
        .as_array()
        .unwrap()
        .iter()
        .map(|e| ReplayEntry {
            method: e["method"].as_str().unwrap().into(),
            url_prefix: e["url_prefix"].as_str().unwrap().into(),
            body_contains: e["body_contains"].as_str().map(|s| s.to_string()),
            status: e["status"].as_u64().unwrap() as u16,
            headers: vec![],
            body: e["body"].as_str().unwrap().into(),
            final_url: e
                .get("final_url")
                .and_then(|x| x.as_str())
                .map(|s| s.to_string()),
        })
        .collect();
    Arc::new(
        Session::new(Arc::new(ReplayTransport { entries })).with_clock_rng(
            Arc::new(FixedClock(1700000000000)),
            Arc::new(FixedRng::new(42)),
        ),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bilibili_short_id_resolves_to_real_room_live() {
    let s = replay("live");
    let out = extract(&s, "https://live.bilibili.com/7777", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.platform, "bilibili");
    assert_eq!(out.room.room_id, "545068");
    assert_eq!(out.room.web_url, "https://live.bilibili.com/545068");
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert_eq!(out.room.title, "live-title-from-wbi");
    assert_eq!(out.room.streamer, "live-streamer");
    assert!(!out.streams.is_empty());
    assert!(out.streams.iter().any(|x| x.format == Format::Flv));
    assert!(out.streams.iter().any(|x| x.format == Format::Hls));
    for st in &out.streams {
        assert!(
            st.headers.contains_key("Referer"),
            "missing Referer on {:?}",
            st.url
        );
        assert!(
            st.headers.contains_key("User-Agent"),
            "missing UA on {:?}",
            st.url
        );
        assert!(st.url.starts_with("https://"), "url: {}", st.url);
    }
    let ranks: Vec<i64> = out.streams.iter().map(|x| x.quality.rank).collect();
    let mut sorted = ranks.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(ranks, sorted, "streams must be rank-desc");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bilibili_blanc_and_query_forms_match() {
    let s = replay("live");
    let out = extract(
        &s,
        "https://live.bilibili.com/blanc/7777?broadcast_type=0",
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(out.room.room_id, "545068");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bilibili_shorthand_resolves() {
    let s = replay("live");
    let out = extract(&s, "bilibili:7777", Selection::All).await.unwrap();
    assert_eq!(out.room.room_id, "545068");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bilibili_selection_one_only_needs_one_quality_request() {
    // Filter asks for 超清 (qn=250). Only the qn=250 per-quality fixture is provided,
    // and the recorder asserts the enumerate call plus exactly one qn=250 call were
    // made (no qn=10000 / qn=400 fetch).
    let entries: Vec<ReplayEntry> = entries_of("live")
        .into_iter()
        .filter(|e| !e.url_prefix.contains("&qn=") || e.url_prefix.contains("qn=250"))
        .collect();
    let rec = Arc::new(RecordingReplay::new(entries));
    let s = session_from(rec.clone());
    let out = extract(
        &s,
        "bilibili:7777",
        Selection::One(Filter {
            quality: Some("超清".into()),
            line: None,
            format: Some(Format::Flv),
        }),
    )
    .await
    .unwrap();
    assert_eq!(out.streams.len(), 1);
    assert_eq!(out.streams[0].format, Format::Flv);
    assert_eq!(out.streams[0].quality.name, "超清");
    let seen = rec.seen();
    let playinfo: Vec<&String> = seen
        .iter()
        .filter(|u| u.contains("getRoomPlayInfo"))
        .collect();
    let qn_calls: Vec<&&String> = playinfo.iter().filter(|u| u.contains("&qn=")).collect();
    assert_eq!(
        qn_calls.len(),
        1,
        "expected one qn call, saw {:?}",
        qn_calls
    );
    assert!(
        qn_calls[0].contains("&qn=250"),
        "expected qn=250 call, saw {}",
        qn_calls[0]
    );
    assert!(
        playinfo.iter().any(|u| !u.contains("&qn=")),
        "expected enumerate call, saw {:?}",
        playinfo
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bilibili_downgraded_quality_lists_delivered_names() {
    // Selection::One asks for 原画 (qn=10000), which is in accept_qn, but the server
    // downgrades anonymous requests to current_qn=250/400. The NoMatch error must
    // name the qualities actually delivered (超清 / 蓝光), not just the filter.
    let entries: Vec<ReplayEntry> = entries_of("live")
        .into_iter()
        .filter(|e| !e.url_prefix.contains("&qn=") || e.url_prefix.contains("qn=10000"))
        .collect();
    let rec = Arc::new(RecordingReplay::new(entries));
    let s = session_from(rec);
    let err = extract(
        &s,
        "bilibili:7777",
        Selection::One(Filter {
            quality: Some("原画".into()),
            line: None,
            format: None,
        }),
    )
    .await
    .unwrap_err();
    assert_eq!(
        err.category(),
        livesrc_core::Category::NoMatch,
        "err: {:?}",
        err
    );
    let msg = err.to_string();
    assert!(
        msg.contains("超清") && msg.contains("蓝光"),
        "error should list delivered qualities, got: {}",
        msg
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bilibili_offline_has_no_streams() {
    let s = replay("offline");
    let out = extract(&s, "https://live.bilibili.com/196", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.room_id, "263605");
    assert_eq!(out.room.live_status, LiveStatus::Offline);
    assert!(out.streams.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bilibili_nonexistent_is_room_not_found() {
    let s = replay("nonexistent");
    let err = extract(&s, "https://live.bilibili.com/999999999", Selection::All)
        .await
        .unwrap_err();
    assert_eq!(
        err.category(),
        livesrc_core::Category::RoomNotFound,
        "err: {:?}",
        err
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bilibili_unavailable_quality_lists_available() {
    let s = replay("live");
    let err = extract(
        &s,
        "bilibili:7777",
        Selection::One(Filter {
            quality: Some("no-such-quality".into()),
            line: None,
            format: None,
        }),
    )
    .await
    .unwrap_err();
    assert_eq!(
        err.category(),
        livesrc_core::Category::NoMatch,
        "err: {:?}",
        err
    );
    assert!(
        err.to_string().contains("原画") || err.to_string().contains("超清"),
        "err: {}",
        err
    );
}
