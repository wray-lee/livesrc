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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyin_ended_prompt_is_offline_with_user_metadata() {
    let s = replay("ended");
    let out = extract(&s, "https://live.douyin.com/123456789012", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.platform, "douyin");
    assert_eq!(out.room.room_id, "123456789012");
    assert_eq!(out.room.web_url, "https://live.douyin.com/123456789012");
    assert_eq!(out.room.live_status, LiveStatus::Offline);
    assert!(out.streams.is_empty());
    assert_eq!(out.room.streamer, "已下播主播");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyin_fake_origin_sharing_hd_segment_is_dropped() {
    let s = replay("fake_origin");
    let out = extract(&s, "https://live.douyin.com/123371129087", Selection::All)
        .await
        .unwrap();
    let names: Vec<&str> = out
        .streams
        .iter()
        .map(|st| st.quality.name.as_str())
        .collect();
    assert!(!names.contains(&"蓝光"), "fake origin kept: {:?}", names);
    assert!(names.contains(&"超清"), "hd tier dropped: {:?}", names);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyin_audio_only_does_not_collide_with_video_tier_segment() {
    let s = replay("audio_tier_uid");
    let out = extract(&s, "https://live.douyin.com/1000000001", Selection::All)
        .await
        .unwrap();
    let names: Vec<&str> = out
        .streams
        .iter()
        .map(|st| st.quality.name.as_str())
        .collect();
    assert!(names.contains(&"超清"), "video tier dropped: {:?}", names);
    let audio = out
        .streams
        .iter()
        .find(|st| st.quality.name == "纯音频")
        .expect("audio-only stream missing");
    assert!(!audio.url.contains("only_audio=1"), "url: {}", audio.url);
    assert!(
        !audio.url.contains("?&"),
        "bare delimiter left: {}",
        audio.url
    );
    assert!(audio.url.contains("?unique_id="), "url: {}", audio.url);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyin_reflow_first_param_rtm_expr_tag_is_stripped() {
    let s = replay("reflow_first_param");
    let out = extract(&s, "douyin:7719885916474542899", Selection::All)
        .await
        .unwrap();
    assert!(out.room.live_status == LiveStatus::Live);
    assert!(!out.streams.is_empty());
    for st in &out.streams {
        assert!(
            !st.url.contains("rtm_expr_tag"),
            "rtm_expr_tag left in {}",
            st.url
        );
        assert!(!st.url.contains("?&"), "bare delimiter left: {}", st.url);
        assert!(!st.url.contains("&&"), "double ampersand left: {}", st.url);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyin_reflow_without_owner_web_rid_keeps_room_identity() {
    let s = replay("reflow_no_web_rid");
    let out = extract(&s, "douyin:7719885916474542899", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.room_id, "7719885916474542899");
    assert_eq!(
        out.room.web_url,
        "https://live.douyin.com/7719885916474542899"
    );

    let s2 = replay("reflow_no_web_rid");
    let out2 = extract(
        &s2,
        "https://www.douyin.com/user/MS4wLjABAAAA9pUY-icB9iKizowhE9xXmUpowiNsYihGYFHuVz_DS4g",
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(out2.room.room_id, "7719885916474542899");
    assert_eq!(
        out2.room.web_url,
        "https://live.douyin.com/7719885916474542899"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyin_share_shortlink_resolves_to_reflow() {
    let s = replay("share_shortlink");
    let out = extract(
        &s,
        "复制打开抖音，看看直播 https://v.douyin.com/iQLgKSj/ 有惊喜",
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert!(!out.streams.is_empty(), "short link yielded no streams");
    assert_eq!(out.room.room_id, "123371129087");
    assert_ne!(out.room.room_id, "iQLgKSj");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyin_reflow_url_input_uses_reflow() {
    let s = replay("reflow_url");
    let out = extract(
        &s,
        "https://webcast.amemv.com/douyin/webcast/reflow/7719885916474542899?sec_user_id=MS4wLjABAAAA9pUY-icB9iKizowhE9xXmUpowiNsYihGYFHuVz_DS4g",
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert!(!out.streams.is_empty(), "reflow URL yielded no streams");
    assert_eq!(out.room.room_id, "123371129087");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyin_empty_data_sec_uid_falls_back_to_reflow() {
    let s = replay("empty_data_sec_uid");
    let out = extract(&s, "https://live.douyin.com/123371129087", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert!(
        !out.streams.is_empty(),
        "empty data.data + sec_uid must reach reflow"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyin_pull_datas_fake_tier_is_dropped() {
    let s = replay("pull_datas_fake");
    let out = extract(&s, "https://live.douyin.com/1000000002", Selection::All)
        .await
        .unwrap();
    assert!(out.room.live_status == LiveStatus::Live);
    let blues: Vec<&str> = out
        .streams
        .iter()
        .filter(|st| st.quality.name == "蓝光")
        .map(|st| st.url.as_str())
        .collect();
    assert_eq!(
        blues.len(),
        1,
        "expected one true origin stream: {:?}",
        blues
    );
    assert!(
        blues[0].contains("_flv_or4"),
        "kept origin must be true or4 tier: {}",
        blues[0]
    );
}
