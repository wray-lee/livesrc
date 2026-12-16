//! Seam A for bilibili (ticket 06): ReplayTransport fixtures + FixedClock + FixedRng.
//! Fixtures recorded 2026-12-16 with curl (buvid-only anonymous cookies, no credentials).
//! Live room 545068 (short 7777), offline 196 (real 263605), nonexistent 999999999.
//! WBI rich-info body is trimmed to the fields the code reads; stream URLs are real
//! time-limited CDN URLs from the recording (they expire; assertions check shape, not playback).
use livesrc_core::session::{FixedClock, FixedRng, Session};
use livesrc_core::transport::{ReplayEntry, ReplayTransport};
use livesrc_core::{extract, Filter, Format, LiveStatus, Selection};
use std::sync::Arc;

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
    // qn=250 fixture is present, but Selection::One(best) must pick by rank from
    // accept_qn and only fetch that qn; use a Filter for the top accepted quality
    // name (server desc for 10000) and assert a single stream comes back.
    let s = replay("live");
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
