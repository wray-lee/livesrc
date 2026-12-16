use livesrc_core::session::{FixedClock, FixedRng, Session};
use livesrc_core::transport::{ReplayEntry, ReplayTransport};
use livesrc_core::{extract, Category, Filter, Format, LiveStatus, Selection};
use std::sync::Arc;

fn replay(name: &str) -> Arc<Session> {
    let path = format!(
        "{}/tests/fixtures/huya/{}.json",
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
async fn huya_live_fixture_yields_all_lines_qualities_formats() {
    let s = replay("live");
    let out = extract(&s, "https://www.huya.com/660000", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.platform, "huya");
    assert_eq!(out.room.room_id, "660000");
    assert_eq!(out.room.streamer, "虎牙英雄联盟赛事");
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert_eq!(out.room.viewers, Some(305611));
    assert!(out.streams.len() >= 24, "streams: {}", out.streams.len());
    assert!(out
        .streams
        .iter()
        .all(|st| st.headers.contains_key("Referer")));
    assert!(out
        .streams
        .iter()
        .any(|st| st.format == Format::Flv && st.url.contains(".flv?")));
    assert!(out
        .streams
        .iter()
        .any(|st| st.format == Format::Hls && st.url.contains(".m3u8?")));
    assert!(out.streams.iter().all(|st| st.url.contains("codec=264")));
    // every quality present for some line, in both formats
    for q in ["2K", "蓝光4M", "超清", "流畅"] {
        assert!(
            out.streams
                .iter()
                .any(|st| st.quality.name == q && st.format == Format::Flv),
            "missing {q} flv"
        );
        assert!(
            out.streams
                .iter()
                .any(|st| st.quality.name == q && st.format == Format::Hls),
            "missing {q} hls"
        );
    }
    // HDR-named qualities are skipped (SimpleLive rule)
    assert!(!out.streams.iter().any(|st| st.quality.name.contains("HDR")));
    // sorted by rank desc
    let ranks: Vec<i64> = out.streams.iter().map(|st| st.quality.rank).collect();
    let mut sorted = ranks.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(ranks, sorted);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn huya_offline_fixture_is_offline_with_no_streams() {
    let s = replay("offline");
    let out = extract(&s, "https://www.huya.com/52333", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.room_id, "52333");
    assert_eq!(out.room.live_status, LiveStatus::Offline);
    assert!(out.streams.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn huya_nonexistent_fixture_is_room_not_found() {
    let s = replay("nonexistent");
    let err = extract(&s, "https://www.huya.com/99999999", Selection::All)
        .await
        .unwrap_err();
    assert_eq!(err.category(), Category::RoomNotFound, "err: {err:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn huya_selection_one_picks_best_flv_by_default_filter() {
    let s = replay("live");
    let out = extract(
        &s,
        "huya:660000",
        Selection::One(Filter {
            quality: None,
            line: None,
            format: Some(Format::Flv),
        }),
    )
    .await
    .unwrap();
    assert_eq!(out.streams.len(), 1);
    assert_eq!(out.streams[0].format, Format::Flv);
    assert_eq!(out.streams[0].quality.name, "2K");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn huya_selection_one_named_quality_and_line() {
    let s = replay("live");
    let out = extract(
        &s,
        "https://m.huya.com/660000",
        Selection::One(Filter {
            quality: Some("流畅".into()),
            line: Some("TX".into()),
            format: Some(Format::Hls),
        }),
    )
    .await
    .unwrap();
    assert_eq!(out.streams.len(), 1);
    assert_eq!(out.streams[0].line, "TX");
    assert!(out.streams[0].url.contains("ratio=500"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn huya_video_url_is_unsupported() {
    let s = replay("live");
    let err = extract(&s, "https://www.huya.com/video/play/123", Selection::All)
        .await
        .unwrap_err();
    assert_eq!(err.category(), Category::UnsupportedInput, "err: {err:?}");
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn huya_no2k_fixture_best_is_source_tier() {
    let s = replay("live_no2k");
    let out = extract(
        &s,
        "https://www.huya.com/660000",
        Selection::One(Filter {
            quality: None,
            line: None,
            format: Some(Format::Flv),
        }),
    )
    .await
    .unwrap();
    assert_eq!(out.streams.len(), 1);
    assert_eq!(out.streams[0].quality.name, "蓝光10M");
    assert!(
        !out.streams[0].url.contains("ratio="),
        "url: {}",
        out.streams[0].url
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn huya_title_with_quot_entity_still_parses() {
    let s = replay("title_quot");
    let out = extract(&s, "https://www.huya.com/660000", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.room_id, "660000");
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert!(!out.streams.is_empty());
}
