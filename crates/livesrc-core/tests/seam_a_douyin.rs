//! Seam A for ticket 08: Douyin extract with replay fixtures.
use livesrc_core::session::{FixedClock, FixedRng, Session};
use livesrc_core::transport::{ReplayEntry, ReplayTransport};
use livesrc_core::{extract, Category, Filter, Format, LiveStatus, Selection};
use std::sync::Arc;

fn replay(name: &str) -> Arc<Session> {
    let path = format!(
        "{}/tests/fixtures/douyin/{}.json",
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
                .and_then(|v| v.as_str())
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
async fn douyin_live_fixture_yields_room_streams_and_headers() {
    let s = replay("live");
    let out = extract(&s, "https://live.douyin.com/123371129087", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.platform, "douyin");
    assert_eq!(out.room.room_id, "123371129087");
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert!(!out.room.title.is_empty());
    assert!(!out.room.streamer.is_empty());
    assert!(!out.streams.is_empty(), "expected streams");
    let names: Vec<&str> = out
        .streams
        .iter()
        .map(|st| st.quality.name.as_str())
        .collect();
    assert!(names.contains(&"蓝光"), "missing origin tier: {:?}", names);
    assert!(names.contains(&"超清"), "missing hd tier: {:?}", names);
    let ranks: Vec<i64> = out.streams.iter().map(|st| st.quality.rank).collect();
    let mut sorted = ranks.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(ranks, sorted, "streams must be rank-desc");
    for st in &out.streams {
        assert!(st.url.starts_with("https://"), "url not https: {}", st.url);
        assert!(!st.line.is_empty());
        assert!(st.headers.contains_key("User-Agent"), "missing UA header");
        assert!(st.headers.contains_key("Referer"), "missing Referer header");
    }
    assert!(out.streams.iter().any(|st| st.format == Format::Flv));
    assert!(out.streams.iter().any(|st| st.format == Format::Hls));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyin_offline_fixture_is_offline_no_streams() {
    let s = replay("offline");
    let out = extract(&s, "https://live.douyin.com/335354047186", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.platform, "douyin");
    assert_eq!(out.room.live_status, LiveStatus::Offline);
    assert!(out.streams.is_empty());
    assert!(!out.room.streamer.is_empty() || !out.room.title.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyin_nonexistent_fixture_is_room_not_found() {
    let s = replay("nonexistent");
    let err = extract(
        &s,
        "https://live.douyin.com/99999999999999999999",
        Selection::All,
    )
    .await
    .unwrap_err();
    assert_eq!(err.category(), Category::RoomNotFound, "err: {:?}", err);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyin_login_wall_falls_back_to_reflow() {
    let s = replay("login_wall_reflow");
    let out = extract(&s, "https://live.douyin.com/123371129087", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert!(
        !out.streams.is_empty(),
        "reflow fallback should yield streams"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyin_room_id_shorthand_uses_reflow() {
    let s = replay("reflow_live");
    let out = extract(&s, "douyin:7719885916474542899", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.platform, "douyin");
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert!(!out.streams.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyin_selection_one_picks_best_and_named() {
    let s = replay("live");
    let out = extract(
        &s,
        "https://live.douyin.com/123371129087",
        Selection::One(Filter::default()),
    )
    .await
    .unwrap();
    assert_eq!(out.streams.len(), 1);
    let s2 = replay("live");
    let out2 = extract(
        &s2,
        "https://live.douyin.com/123371129087",
        Selection::One(Filter {
            quality: Some("超清".into()),
            line: None,
            format: None,
        }),
    )
    .await
    .unwrap();
    assert_eq!(out2.streams.len(), 1);
    assert_eq!(out2.streams[0].quality.name, "超清");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyin_www_and_plus_url_forms() {
    let s = replay("live");
    let out = extract(
        &s,
        "https://www.douyin.com/live/123371129087",
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(out.room.room_id, "123371129087");
    let s2 = replay("live");
    let out2 = extract(&s2, "https://www.douyin.com/+123371129087", Selection::All)
        .await
        .unwrap();
    assert_eq!(out2.room.room_id, "123371129087");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyin_host_lookalike_is_unsupported() {
    let s = replay("live");
    let err = extract(
        &s,
        "https://live.douyin.com.evil.example/123371129087",
        Selection::All,
    )
    .await
    .unwrap_err();
    assert_eq!(err.category(), Category::UnsupportedInput, "err: {:?}", err);
}
