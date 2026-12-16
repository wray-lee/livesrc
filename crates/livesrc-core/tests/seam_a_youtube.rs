use livesrc_core::session::{FixedClock, FixedRng, Session};
use livesrc_core::transport::{ReplayEntry, ReplayTransport};
use livesrc_core::{extract, Category, Filter, Format, LiveStatus, Selection};
use std::sync::Arc;

const NASA_VID: &str = "1NnJYU17ulc";
const SERAPH_VID: &str = "AZYURNlGjdA";
const SERAPH_CH: &str = "UC5dJFf4m-mEcoyJRfhBljoA";
const NUMBERPHILE_CH: &str = "UCoxcjq-8xIDTYp3uz647V5A";

fn replay(name: &str) -> Arc<Session> {
    let path = format!(
        "{}/tests/fixtures/youtube/{}.json",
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
async fn live_watch_yields_sorted_hls_variants() {
    let s = replay("live");
    let out = extract(
        &s,
        &format!("https://www.youtube.com/watch?v={NASA_VID}"),
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(out.room.platform, "youtube");
    assert_eq!(out.room.room_id, NASA_VID);
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert!(!out.room.title.is_empty(), "title must be non-empty");
    assert!(!out.room.streamer.is_empty(), "streamer must be non-empty");
    assert_eq!(out.streams.len(), 6);
    assert_eq!(out.streams[0].quality.name, "1080p");
    assert_eq!(out.streams[0].format, Format::Hls);
    assert_eq!(out.streams[0].quality.codec.as_deref(), Some("h264"));
    assert!(
        out.streams[0]
            .headers
            .get("User-Agent")
            .map(|v| v.contains("Chrome"))
            .unwrap_or(false),
        "headers: {:?}",
        out.streams[0].headers
    );
    let ranks: Vec<i64> = out.streams.iter().map(|st| st.quality.rank).collect();
    let mut sorted = ranks.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(ranks, sorted);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn handle_live_url_resolves_via_player_response() {
    let s = replay("channel_live");
    let out = extract(
        &s,
        "https://www.youtube.com/@SeraphDazzlegarden/live",
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(out.room.room_id, SERAPH_VID);
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert_eq!(out.streams.len(), 6);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn channel_live_url_resolves_via_legacy_badge() {
    let s = replay("channel_legacy_live");
    let out = extract(
        &s,
        &format!("https://www.youtube.com/channel/{SERAPH_CH}/live"),
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(out.room.room_id, SERAPH_VID);
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert_eq!(out.streams.len(), 6);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bare_handle_resolves_via_modern_live_lockup() {
    let s = replay("channel_live_bare");
    let out = extract(&s, "https://www.youtube.com/@NASA", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.room_id, NASA_VID);
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert_eq!(out.streams.len(), 6);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn embed_live_stream_url_resolves_channel_live() {
    let s = replay("embed_live_stream");
    let out = extract(
        &s,
        "https://www.youtube.com/embed/live_stream?channel=UCQvWX73GQygcwXOTSf_VDVg",
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(out.room.room_id, NASA_VID);
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert_eq!(out.streams.len(), 6);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn post_live_watch_is_offline_not_error() {
    let s = replay("offline");
    let out = extract(
        &s,
        &format!("https://www.youtube.com/watch?v={NASA_VID}"),
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(out.room.room_id, NASA_VID);
    assert_eq!(out.room.live_status, LiveStatus::Offline);
    assert!(out.streams.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn channel_with_only_vod_is_offline() {
    let s = replay("channel_offline");
    let out = extract(
        &s,
        "https://www.youtube.com/@numberphile/live",
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(out.room.platform, "youtube");
    assert_eq!(out.room.room_id, NUMBERPHILE_CH);
    assert_eq!(out.room.streamer, "Numberphile");
    assert_eq!(out.room.live_status, LiveStatus::Offline);
    assert!(out.streams.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn channel_offline_without_canonical_strips_live_suffix() {
    let s = replay("channel_offline_no_canon");
    let out = extract(
        &s,
        "https://www.youtube.com/@TestChannel/live",
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(out.room.room_id, "@TestChannel");
    assert_ne!(out.room.room_id, "live");
    assert_eq!(out.room.live_status, LiveStatus::Offline);
    assert!(out.streams.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn watch_scrape_fallback_resolves_manifest() {
    let s = replay("watch_scrape");
    let out = extract(
        &s,
        &format!("https://www.youtube.com/watch?v={NASA_VID}"),
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert_eq!(out.streams.len(), 6);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn watch_scrape_region_restricted_surfaces() {
    let s = replay("watch_scrape_region");
    let err = extract(
        &s,
        &format!("https://www.youtube.com/watch?v={NASA_VID}"),
        Selection::All,
    )
    .await
    .unwrap_err();
    assert_eq!(err.category(), Category::RegionRestricted, "err: {err:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn region_restricted_maps_to_region_category() {
    let s = replay("region");
    let err = extract(
        &s,
        &format!("https://www.youtube.com/watch?v={SERAPH_VID}"),
        Selection::All,
    )
    .await
    .unwrap_err();
    assert_eq!(err.category(), Category::RegionRestricted, "err: {err:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn login_required_maps_to_credentials_required() {
    let s = replay("login");
    let err = extract(
        &s,
        &format!("https://www.youtube.com/watch?v={SERAPH_VID}"),
        Selection::All,
    )
    .await
    .unwrap_err();
    assert_eq!(
        err.category(),
        Category::CredentialsRequired,
        "err: {err:?}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unavailable_video_is_room_not_found() {
    let s = replay("unavailable");
    let err = extract(
        &s,
        &format!("https://www.youtube.com/watch?v={SERAPH_VID}"),
        Selection::All,
    )
    .await
    .unwrap_err();
    assert_eq!(err.category(), Category::RoomNotFound, "err: {err:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn manifest_with_n_challenge_is_platform_changed() {
    let s = replay("manifest_n");
    let err = extract(
        &s,
        &format!("https://www.youtube.com/watch?v={SERAPH_VID}"),
        Selection::All,
    )
    .await
    .unwrap_err();
    assert_eq!(err.category(), Category::PlatformChanged, "err: {err:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn selection_one_picks_requested_quality_only() {
    let s = replay("live");
    let out = extract(
        &s,
        &format!("youtube:{NASA_VID}"),
        Selection::One(Filter {
            quality: Some("720p".into()),
            line: None,
            format: None,
        }),
    )
    .await
    .unwrap();
    assert_eq!(out.streams.len(), 1);
    assert_eq!(out.streams[0].quality.name, "720p");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn youtu_be_short_url_matches() {
    let s = replay("live");
    let out = extract(&s, &format!("https://youtu.be/{NASA_VID}"), Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.room_id, NASA_VID);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn non_youtube_url_is_unsupported() {
    let s = replay("live");
    let err = extract(
        &s,
        &format!("https://example.com/watch?v={NASA_VID}"),
        Selection::All,
    )
    .await
    .unwrap_err();
    assert_eq!(err.category(), Category::UnsupportedInput, "err: {err:?}");
}
