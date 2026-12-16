use livesrc_core::session::{FixedClock, FixedRng, Session};
use livesrc_core::transport::{ReplayEntry, ReplayTransport};
use livesrc_core::{extract, Filter, Format, LiveStatus, Quality, Selection, Stream};
use std::sync::Arc;

fn replay(name: &str) -> Arc<Session> {
    let path = format!(
        "{}/tests/fixtures/twitch/{}.json",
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
async fn twitch_live_fixture_yields_room_and_sorted_streams() {
    let s = replay("live");
    let out = extract(&s, "https://www.twitch.tv/dakotaz", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.platform, "twitch");
    assert_eq!(out.room.room_id, "dakotaz");
    assert_eq!(out.room.streamer, "Dakotaz");
    assert_eq!(out.room.title, "my schedule is cooked");
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert_eq!(out.room.category.as_deref(), Some("Fortnite"));
    assert_eq!(out.room.cover, None);
    assert!(!out.streams.is_empty());
    let first = &out.streams[0];
    assert_eq!(first.format, Format::Hls);
    assert!(first.url.starts_with("https://"), "url: {}", first.url);
    assert!(
        out.streams.iter().any(|st| st.quality.name == "audio_only"),
        "missing audio_only in {:?}",
        out.streams
            .iter()
            .map(|s| s.quality.name.clone())
            .collect::<Vec<_>>()
    );
    // sorted by rank desc (audio_only last)
    let ranks: Vec<i64> = out.streams.iter().map(|st| st.quality.rank).collect();
    let mut sorted = ranks.clone();
    sorted.sort_by(|a, b| b.cmp(a));
    assert_eq!(ranks, sorted);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn twitch_offline_fixture_is_offline_with_no_streams() {
    let s = replay("offline");
    let out = extract(&s, "https://www.twitch.tv/shroud", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.room_id, "shroud");
    assert_eq!(out.room.live_status, LiveStatus::Offline);
    assert!(out.streams.is_empty());
    assert_eq!(
        out.room.title,
        "[DROPS+2GIFTS=LEWT] TESTING RANDOM DUELIST SKILLS I GUESS"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn twitch_nonexistent_fixture_is_room_not_found() {
    let s = replay("nonexistent");
    let err = extract(
        &s,
        "https://www.twitch.tv/thischanneltotallydoesnotexist12345",
        Selection::All,
    )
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
async fn session_is_send_sync_and_concurrent_extracts_agree() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<Session>();
    fn assert_send_sync_arc<T: Send + Sync + ?Sized>() {}
    assert_send_sync_arc::<dyn livesrc_core::transport::Transport>();
    let s = replay("live");
    let (s1, s2) = (s.clone(), s.clone());
    let (a, b) = tokio::join!(
        extract(&s1, "https://www.twitch.tv/dakotaz", Selection::All),
        extract(&s2, "https://www.twitch.tv/dakotaz", Selection::All),
    );
    let (a, b) = (a.unwrap(), b.unwrap());
    assert_eq!(a.room.room_id, "dakotaz");
    assert_eq!(a.streams.len(), b.streams.len());
    assert_eq!(a.streams[0].url, b.streams[0].url);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn selection_one_returns_at_most_one_best_stream() {
    let s = replay("live");
    let out = extract(
        &s,
        "https://www.twitch.tv/dakotaz",
        Selection::One(Filter::default()),
    )
    .await
    .unwrap();
    assert_eq!(out.streams.len(), 1);
    assert_eq!(out.streams[0].quality.name, "1080p60");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn selection_one_quality_filter_picks_named_variant() {
    let s = replay("live");
    let out = extract(
        &s,
        "https://www.twitch.tv/dakotaz",
        Selection::One(Filter {
            quality: Some("720p60".into()),
            line: None,
            format: None,
        }),
    )
    .await
    .unwrap();
    assert_eq!(out.streams.len(), 1);
    assert_eq!(out.streams[0].quality.name, "720p60");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn selection_one_unmatching_format_is_no_match_error() {
    let s = replay("live");
    let err = extract(
        &s,
        "https://www.twitch.tv/dakotaz",
        Selection::One(Filter {
            quality: None,
            line: None,
            format: Some(Format::Flv),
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
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reserved_directory_path_is_unsupported_input() {
    let s = replay("live");
    let err = extract(&s, "https://www.twitch.tv/directory/all", Selection::All)
        .await
        .unwrap_err();
    assert_eq!(
        err.category(),
        livesrc_core::Category::UnsupportedInput,
        "err: {:?}",
        err
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn player_host_matched_by_parsed_host_not_substring() {
    let s = replay("live");
    let out = extract(
        &s,
        "https://player.twitch.tv/?channel=dakotaz",
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(out.room.room_id, "dakotaz");
    let err = extract(
        &s,
        "https://example.com/player.twitch.tv?channel=dakotaz",
        Selection::All,
    )
    .await
    .unwrap_err();
    assert_eq!(
        err.category(),
        livesrc_core::Category::UnsupportedInput,
        "err: {:?}",
        err
    );
}

fn literal_stream(name: &str, rank: i64, format: Format) -> Stream {
    Stream {
        quality: Quality {
            name: name.into(),
            rank,
            bitrate_bps: None,
            codec: None,
        },
        line: "default".into(),
        format,
        url: format!("https://example.com/{name}"),
        headers: Default::default(),
    }
}

// Public Filter seam: format (and line) must narrow candidates before the
// quality pick, or --format flv fails when the top quality has no FLV.
#[test]
fn filter_format_applies_before_quality_pick() {
    let streams = vec![
        literal_stream("1080p", 100, Format::Hls),
        literal_stream("720p", 50, Format::Flv),
    ];
    let out = Filter {
        quality: None,
        line: None,
        format: Some(Format::Flv),
    }
    .apply_filter(streams);
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].quality.name, "720p");
    assert_eq!(out[0].format, Format::Flv);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shorthand_twitch_room_is_lowercased_by_twitch() {
    let s = replay("live");
    let out = extract(&s, "twitch:DakotaZ", Selection::All).await.unwrap();
    assert_eq!(out.room.room_id, "dakotaz");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unknown_shorthand_platform_lists_supported_ids() {
    let s = replay("live");
    let err = extract(&s, "nopeplatform:660000", Selection::All)
        .await
        .unwrap_err();
    assert_eq!(err.category(), livesrc_core::Category::UnsupportedInput);
    assert!(
        err.to_string().contains("twitch") && err.to_string().contains("huya"),
        "err: {}",
        err
    );
}
