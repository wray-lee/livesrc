//! Seam A for ticket 09 (kuaishou): ReplayTransport fixtures + FixedClock/FixedRng.
//! Fixtures recorded 2026-12-16 from anonymous curl GETs (see ticket Verification log);
//! `liveroom` subtree trimmed, no cookies. `braces.json` is hand-crafted (braces/undefined
//! inside strings); `live_empty.json` is the live capture with playUrls emptied (CDN-switch window).
use livesrc_core::session::{FixedClock, FixedRng, Session};
use livesrc_core::transport::{ReplayEntry, ReplayTransport};
use livesrc_core::{extract, Category, Filter, Format, LiveStatus, Selection};
use std::sync::Arc;

fn replay(name: &str) -> Arc<Session> {
    let path = format!(
        "{}/tests/fixtures/kuaishou/{}.json",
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
async fn kuaishou_live_fixture_yields_flv_matrix_sorted_plus_hls() {
    let s = replay("live");
    let out = extract(&s, "https://live.kuaishou.com/u/PJ104000", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.platform, "kuaishou");
    assert_eq!(out.room.room_id, "PJ104000");
    assert_eq!(
        out.room.streamer,
        "\u{706b}\u{7ebf}\u{76ae}\u{76ae}\u{9171}~"
    );
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert_eq!(
        out.room.category.as_deref(),
        Some("\u{7a7f}\u{8d8a}\u{706b}\u{7ebf}")
    );
    // caption/title absent in the capture; title falls back to gameInfo.name.
    assert_eq!(out.room.title, "\u{7a7f}\u{8d8a}\u{706b}\u{7ebf}");
    // 4 h264 FLV representations (hevc present but empty -> skipped) + 1 HLS.
    assert_eq!(
        out.streams.len(),
        5,
        "streams: {:?}",
        out.streams
            .iter()
            .map(|x| x.quality.name.clone())
            .collect::<Vec<_>>()
    );
    let flv: Vec<_> = out
        .streams
        .iter()
        .filter(|x| x.format == Format::Flv)
        .collect();
    assert_eq!(flv.len(), 4);
    assert!(flv
        .iter()
        .all(|x| x.quality.codec.as_deref() == Some("h264")));
    assert!(flv.iter().all(|x| x.url.contains(".flv")));
    // sorted by level desc: top is level 130 / 8000 kbps.
    assert_eq!(
        out.streams[0].quality.name,
        "\u{84dd}\u{5149} \u{8d28}\u{81fb}"
    );
    assert_eq!(out.streams[0].quality.rank, 130);
    assert_eq!(out.streams[0].quality.bitrate_bps, Some(8_000_000));
    let ranks: Vec<i64> = flv.iter().map(|x| x.quality.rank).collect();
    let mut sorted = ranks.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(ranks, sorted);
    let hls: Vec<_> = out
        .streams
        .iter()
        .filter(|x| x.format == Format::Hls)
        .collect();
    assert_eq!(hls.len(), 1);
    assert!(hls[0].url.contains(".m3u8"));
    assert_eq!(out.streams.last().unwrap().format, Format::Hls);
    for st in &out.streams {
        assert!(
            st.headers.contains_key("Referer"),
            "missing Referer on {}",
            st.url
        );
        assert!(
            st.headers.contains_key("User-Agent"),
            "missing UA on {}",
            st.url
        );
        assert!(!st.line.is_empty());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kuaishou_offline_fixture_is_offline_with_no_streams() {
    let s = replay("offline");
    let out = extract(&s, "https://live.kuaishou.com/u/yall1102", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.room_id, "yall1102");
    assert_eq!(out.room.live_status, LiveStatus::Offline);
    assert!(out.streams.is_empty());
    assert!(!out.room.streamer.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kuaishou_nonexistent_fixture_is_room_not_found() {
    let s = replay("nonexistent");
    let err = extract(
        &s,
        "https://live.kuaishou.com/u/thisroomdoesnotexist99999xyz",
        Selection::All,
    )
    .await
    .unwrap_err();
    assert_eq!(err.category(), Category::RoomNotFound, "err: {:?}", err);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kuaishou_live_but_empty_playurls_is_live_not_offline() {
    let s = replay("live_empty");
    let out = extract(&s, "https://live.kuaishou.com/u/PJ104000", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert!(out.streams.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kuaishou_braces_and_undefined_inside_strings_parse() {
    let s = replay("braces");
    let out = extract(&s, "https://live.kuaishou.com/u/braceTest1", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.live_status, LiveStatus::Live);
    // string content preserved verbatim (braces + literal "undefined")
    assert!(
        out.room.streamer.contains("{"),
        "streamer: {}",
        out.room.streamer
    );
    assert!(
        out.room.streamer.contains("undefined"),
        "streamer: {}",
        out.room.streamer
    );
    // caption is bare undefined -> null, so title falls back to gameInfo.name
    assert_eq!(out.room.title, "\u{6d4b}\u{8bd5}\u{6e38}\u{620f}");
    let flv: Vec<_> = out
        .streams
        .iter()
        .filter(|x| x.format == Format::Flv)
        .collect();
    assert_eq!(flv.len(), 1);
    assert!(flv[0].url.contains("{b}"), "url: {}", flv[0].url);
    assert!(out.streams.iter().any(|x| x.format == Format::Hls));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kuaishou_non_ascii_outside_strings_does_not_panic() {
    // A JS comment before playList puts multi-byte UTF-8 outside string literals;
    // scanning must stay on bytes (a &str slice there panicked) and the comment
    // then fails strict JSON parsing cleanly.
    let s = replay("braces");
    let err = extract(&s, "https://live.kuaishou.com/u/braceTest2", Selection::All)
        .await
        .unwrap_err();
    assert_eq!(err.category(), Category::PlatformChanged, "err: {:?}", err);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kuaishou_empty_playlist_is_offline_not_platform_changed() {
    let s = replay("empty_playlist");
    let out = extract(&s, "https://live.kuaishou.com/u/emptyList1", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.room_id, "emptyList1");
    assert_eq!(out.room.live_status, LiveStatus::Offline);
    assert!(out.streams.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kuaishou_short_link_follows_redirect_to_room() {
    let s = replay("live");
    let out = extract(&s, "https://v.kuaishou.com/abc123xy", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.platform, "kuaishou");
    assert_eq!(out.room.room_id, "PJ104000");
    assert_eq!(out.room.live_status, LiveStatus::Live);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kuaishou_mobile_host_and_shorthand_case_preserved() {
    let s = replay("live");
    let out = extract(
        &s,
        "https://m.chenzhongtech.com/fw/live/PJ104000",
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(out.room.room_id, "PJ104000");
    let out2 = extract(&s, "kuaishou:PJ104000", Selection::All)
        .await
        .unwrap();
    assert_eq!(out2.room.room_id, "PJ104000");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kuaishou_selection_one_best_is_top_flv_and_format_filter_picks_hls() {
    let s = replay("live");
    let out = extract(
        &s,
        "https://live.kuaishou.com/u/PJ104000",
        Selection::One(Filter::default()),
    )
    .await
    .unwrap();
    assert_eq!(out.streams.len(), 1);
    assert_eq!(out.streams[0].format, Format::Flv);
    assert_eq!(out.streams[0].quality.rank, 130);
    let out = extract(
        &s,
        "https://live.kuaishou.com/u/PJ104000",
        Selection::One(Filter {
            quality: None,
            line: None,
            format: Some(Format::Hls),
        }),
    )
    .await
    .unwrap();
    assert_eq!(out.streams.len(), 1);
    assert_eq!(out.streams[0].format, Format::Hls);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kuaishou_selection_one_unknown_quality_is_no_match() {
    let s = replay("live");
    let err = extract(
        &s,
        "https://live.kuaishou.com/u/PJ104000",
        Selection::One(Filter {
            quality: Some("nope".into()),
            line: None,
            format: None,
        }),
    )
    .await
    .unwrap_err();
    assert_eq!(err.category(), Category::NoMatch, "err: {:?}", err);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kuaishou_registered_in_supported_platform_listing() {
    let s = replay("live");
    let err = extract(&s, "nopeplatform:660000", Selection::All)
        .await
        .unwrap_err();
    assert_eq!(err.category(), Category::UnsupportedInput);
    assert!(err.to_string().contains("kuaishou"), "err: {}", err);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kuaishou_ratelimit_errortype_is_rate_limited_not_room_not_found() {
    let s = replay("ratelimit");
    let err = extract(&s, "https://live.kuaishou.com/u/ai8886363", Selection::All)
        .await
        .unwrap_err();
    assert_eq!(err.category(), Category::RateLimited, "err: {:?}", err);
}
