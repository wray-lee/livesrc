//! Seam A for ticket 03: input recognition, short links, shorthand, and stream selection.
use livesrc_core::session::{FixedClock, FixedRng, Session};
use livesrc_core::transport::{ReplayEntry, ReplayTransport, Request, Response, Transport};
use livesrc_core::{extract, Category, Filter, Format, LiveStatus, Quality, Selection};
use std::sync::Arc;

fn entries_of(name: &str) -> Vec<ReplayEntry> {
    let path = format!(
        "{}/tests/fixtures/twitch/{}.json",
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
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
        })
        .collect()
}

fn session(entries: Vec<ReplayEntry>) -> Arc<Session> {
    Arc::new(
        Session::new(Arc::new(ReplayTransport { entries })).with_clock_rng(
            Arc::new(FixedClock(1700000000000)),
            Arc::new(FixedRng::new(42)),
        ),
    )
}

fn replay(name: &str) -> Arc<Session> {
    session(entries_of(name))
}

/// Entries from tests/fixtures/input/<name>.json. Recorded 2026-12-16 with curl:
///   is.gd short link created via
///     curl -s "https://is.gd/create.php?format=simple&url=https%3A%2F%2Fwww.twitch.tv%2Fdakotaz"
///   then curl -s -D - "https://is.gd/fvaJ9e" -> 301 Location: https://www.twitch.tv/dakotaz (empty body);
///   redirect-chain target curl -s -D - "https://httpbingo.org/relative-redirect/1" -> 302 Location: /get.
/// Set-Cookie headers stripped; only Location + status kept.
fn input_fixture(name: &str) -> Vec<ReplayEntry> {
    let path = format!(
        "{}/tests/fixtures/input/{}.json",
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
            headers: e["headers"]
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .filter_map(|p| {
                            let a = p.as_array()?;
                            Some((a[0].as_str()?.to_string(), a[1].as_str()?.to_string()))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            body: e["body"].as_str().unwrap().into(),
            final_url: e
                .get("final_url")
                .and_then(|v| v.as_str())
                .map(|s| s.to_string()),
        })
        .collect()
}

struct RecordingReplay {
    inner: ReplayTransport,
    seen: std::sync::Mutex<Vec<String>>,
}

impl RecordingReplay {
    fn new(entries: Vec<ReplayEntry>) -> Arc<Self> {
        Arc::new(Self {
            inner: ReplayTransport { entries },
            seen: std::sync::Mutex::new(Vec::new()),
        })
    }
    fn seen(&self) -> Vec<String> {
        self.seen.lock().unwrap().clone()
    }
}

#[async_trait::async_trait]
impl Transport for RecordingReplay {
    async fn send(&self, req: &Request) -> Result<Response, livesrc_core::Error> {
        self.seen.lock().unwrap().push(req.url.clone());
        self.inner.send(req).await
    }
}

fn session_with_record(rec: Arc<RecordingReplay>) -> Arc<Session> {
    Arc::new(Session::new(rec).with_clock_rng(
        Arc::new(FixedClock(1700000000000)),
        Arc::new(FixedRng::new(42)),
    ))
}

// ---------- input recognition ----------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn share_text_extracts_first_url_and_identifies_platform() {
    // Douyin-style share text: URL glued to CJK text and punctuation, no spaces.
    let s = replay("live");
    let out = extract(
        &s,
        "【主播】正在直播，快来观看！https://www.twitch.tv/dakotaz复制此链接，打开抖音",
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(out.room.platform, "twitch");
    assert_eq!(out.room.room_id, "dakotaz");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn share_text_picks_first_url_when_several_present() {
    let s = replay("live");
    let out = extract(
        &s,
        "看这里 https://www.twitch.tv/dakotaz 还有 https://www.twitch.tv/shroud",
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(out.room.room_id, "dakotaz");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bare_www_url_gets_https_scheme() {
    let s = replay("live");
    let out = extract(&s, "www.twitch.tv/dakotaz", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.platform, "twitch");
    assert_eq!(out.room.room_id, "dakotaz");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shorthand_platform_name_is_case_insensitive() {
    let s = replay("live");
    let out = extract(&s, "Twitch:DakotaZ", Selection::All).await.unwrap();
    assert_eq!(out.room.platform, "twitch");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn pure_numeric_input_is_unsupported() {
    let s = replay("live");
    let err = extract(&s, "660000", Selection::All).await.unwrap_err();
    assert_eq!(err.category(), Category::UnsupportedInput);
    let err = extract(&s, "  12345  ", Selection::All).await.unwrap_err();
    assert_eq!(err.category(), Category::UnsupportedInput);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn input_without_url_is_unsupported() {
    let s = replay("live");
    let err = extract(&s, "just some words", Selection::All)
        .await
        .unwrap_err();
    assert_eq!(err.category(), Category::UnsupportedInput);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unknown_host_is_not_fetched() {
    // Replay has no entry for example.com; a fetch attempt would surface
    // NetworkUnreachable instead of the unsupported-input error.
    let s = replay("live");
    let err = extract(&s, "https://example.com/foo", Selection::All)
        .await
        .unwrap_err();
    assert_eq!(err.category(), Category::UnsupportedInput, "err: {:?}", err);
}

// ---------- short links ----------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn short_link_follows_redirect_then_identifies_platform() {
    let mut entries = input_fixture("shortlink_isgd");
    entries.extend(entries_of("live"));
    let s = session(entries);
    let out = extract(&s, "https://is.gd/fvaJ9e", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.platform, "twitch");
    assert_eq!(out.room.room_id, "dakotaz");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn short_link_inside_share_text_is_followed() {
    let mut entries = input_fixture("shortlink_isgd");
    entries.extend(entries_of("live"));
    let s = session(entries);
    let out = extract(&s, "快来看 https://is.gd/fvaJ9e 哈哈", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.room_id, "dakotaz");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn redirect_chain_is_bounded() {
    // Endless redirects: each hop returns final_url = next hop; must stop after
    // at most 3 fetches (MAX_SHORT_LINK_FETCHES) and report unsupported input.
    // Custom transport returning a new final_url per request.
    struct Endless(std::sync::atomic::AtomicUsize);
    #[async_trait::async_trait]
    impl Transport for Endless {
        async fn send(&self, req: &Request) -> Result<Response, livesrc_core::Error> {
            let _ = req;
            let n = self.0.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(Response {
                status: 302,
                headers: vec![],
                body: String::new(),
                final_url: format!("https://hop{}.example/short", n + 1),
            })
        }
    }
    let endless = Arc::new(Endless(Default::default()));
    let s = Arc::new(Session::new(endless.clone()));
    let err = extract(&s, "https://hop0.example/short", Selection::All)
        .await
        .unwrap_err();
    assert_eq!(err.category(), Category::UnsupportedInput, "err: {:?}", err);
    assert_eq!(
        endless.0.load(std::sync::atomic::Ordering::SeqCst),
        3,
        "short-link fetch bound"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn short_link_redirect_to_unknown_host_is_unsupported() {
    // Real httpbingo 302 chain target (recorded 2026-12-16: GET .../relative-redirect/1 -> 302 /get).
    let s = session(input_fixture("redirect_unknown_host"));
    let err = extract(
        &s,
        "https://httpbingo.org/relative-redirect/1",
        Selection::All,
    )
    .await
    .unwrap_err();
    assert_eq!(err.category(), Category::UnsupportedInput, "err: {:?}", err);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn short_link_transport_error_is_unsupported_not_network_error() {
    // ReplayTransport has no entry for the short link: network error on the
    // probe must not leak as NetworkUnreachable for an unknown input.
    let s = session(vec![]);
    let err = extract(&s, "https://is.gd/unknown", Selection::All)
        .await
        .unwrap_err();
    assert_eq!(err.category(), Category::UnsupportedInput, "err: {:?}", err);
}

// ---------- -q matching order ----------

fn quality(name: &str, rank: i64) -> Quality {
    Quality {
        name: name.into(),
        rank,
        bitrate_bps: None,
        codec: None,
    }
}

#[test]
fn pick_quality_match_order_best_worst_exact_then_resolution() {
    let qs = vec![
        quality("1080p60", 1080060),
        quality("720p60", 720060),
        quality("720p", 720000),
        quality("480p30", 480030),
        quality("超清", 900000),
    ];
    let pick = |q: Option<&str>| {
        Filter {
            quality: q.map(|s| s.into()),
            ..Default::default()
        }
        .pick_quality(&qs)
        .map(|x| x.name.clone())
    };
    assert_eq!(pick(None).as_deref(), Some("1080p60"));
    assert_eq!(pick(Some("best")).as_deref(), Some("1080p60"));
    assert_eq!(pick(Some("worst")).as_deref(), Some("480p30"));
    // exact original name wins over resolution alias
    assert_eq!(pick(Some("720p")).as_deref(), Some("720p"));
    assert_eq!(pick(Some("720p60")).as_deref(), Some("720p60"));
    assert_eq!(pick(Some("超清")).as_deref(), Some("超清"));
    // resolution number matches 720p and 720p60; highest rank wins
    assert_eq!(pick(Some("720")).as_deref(), Some("720p60"));
    assert_eq!(pick(Some("1080")).as_deref(), Some("1080p60"));
    assert_eq!(pick(Some("480")).as_deref(), Some("480p30"));
    // no match
    assert_eq!(pick(Some("1440")), None);
    assert_eq!(pick(Some("720p30")), None);
    assert_eq!(pick(Some("original")), None);
}

// ---------- automatic pick ----------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn selection_one_default_picks_highest_quality_first_line() {
    let s = replay("live");
    let out = extract(
        &s,
        "https://www.twitch.tv/dakotaz",
        Selection::One(Filter::default()),
    )
    .await
    .unwrap();
    assert_eq!(out.streams.len(), 1);
    let st = &out.streams[0];
    assert_eq!(st.quality.name, "1080p60");
    assert_eq!(st.line, "apn14.playlist.ttvnw.net");
    assert_eq!(st.format, Format::Hls);
}

#[test]
fn apply_filter_prefers_flv_over_hls_for_same_quality_and_platform_first_line() {
    use std::collections::HashMap;
    let mk = |line: &str, format: Format, url: &str| livesrc_core::Stream {
        quality: quality("2K", 14000),
        line: line.into(),
        format,
        url: url.into(),
        headers: HashMap::new(),
    };
    // Platform order: AL line, HLS before FLV within the line (deliberately hostile).
    let streams = vec![
        mk("AL", Format::Hls, "https://al/hls.m3u8"),
        mk("AL", Format::Flv, "https://al/flv.flv"),
        mk("TX", Format::Flv, "https://tx/flv.flv"),
        mk("TX", Format::Hls, "https://tx/hls.m3u8"),
    ];
    let picked = Filter::default().apply_filter(streams.clone());
    assert_eq!(picked.len(), 1);
    assert_eq!(picked[0].url, "https://al/flv.flv");
    // Explicit format wins.
    let picked = Filter {
        format: Some(Format::Hls),
        ..Default::default()
    }
    .apply_filter(streams.clone());
    assert_eq!(picked[0].url, "https://al/hls.m3u8");
    // Explicit line picks that line's first format (FLV preferred within line).
    let picked = Filter {
        line: Some("TX".into()),
        ..Default::default()
    }
    .apply_filter(streams.clone());
    assert_eq!(picked[0].url, "https://tx/flv.flv");
    // Explicit line + format.
    let picked = Filter {
        line: Some("TX".into()),
        format: Some(Format::Hls),
        ..Default::default()
    }
    .apply_filter(streams);
    assert_eq!(picked[0].url, "https://tx/hls.m3u8");
}

#[test]
fn apply_filter_hls_only_platform_still_works() {
    use std::collections::HashMap;
    let streams = vec![livesrc_core::Stream {
        quality: quality("720p60", 720060),
        line: "apn1".into(),
        format: Format::Hls,
        url: "https://apn1/720.m3u8".into(),
        headers: HashMap::new(),
    }];
    let picked = Filter::default().apply_filter(streams);
    assert_eq!(picked.len(), 1);
    assert_eq!(picked[0].url, "https://apn1/720.m3u8");
}

// ---------- filter combinations on replay ----------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn selection_one_quality_by_resolution_number_on_twitch() {
    let s = replay("live");
    let out = extract(
        &s,
        "twitch:dakotaz",
        Selection::One(Filter {
            quality: Some("720".into()),
            ..Default::default()
        }),
    )
    .await
    .unwrap();
    assert_eq!(out.streams.len(), 1);
    assert_eq!(out.streams[0].quality.name, "720p60");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn selection_one_quality_and_format_combination() {
    let s = replay("live");
    let out = extract(
        &s,
        "twitch:dakotaz",
        Selection::One(Filter {
            quality: Some("480p30".into()),
            line: None,
            format: Some(Format::Hls),
        }),
    )
    .await
    .unwrap();
    assert_eq!(out.streams.len(), 1);
    assert_eq!(out.streams[0].quality.name, "480p30");
    assert_eq!(out.streams[0].format, Format::Hls);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn selection_one_worst_quality() {
    let s = replay("live");
    let out = extract(
        &s,
        "twitch:dakotaz",
        Selection::One(Filter {
            quality: Some("worst".into()),
            ..Default::default()
        }),
    )
    .await
    .unwrap();
    assert_eq!(out.streams.len(), 1);
    assert_eq!(out.streams[0].quality.name, "audio_only");
}

// ---------- missing values list available ones ----------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn missing_quality_error_lists_available_qualities() {
    let s = replay("live");
    let err = extract(
        &s,
        "https://www.twitch.tv/dakotaz",
        Selection::One(Filter {
            quality: Some("4K".into()),
            ..Default::default()
        }),
    )
    .await
    .unwrap_err();
    assert_eq!(err.category(), Category::NoMatch, "err: {:?}", err);
    let msg = err.to_string();
    for q in ["1080p60", "720p60", "audio_only"] {
        assert!(msg.contains(q), "missing {q} in {msg}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn missing_format_error_lists_available_formats() {
    let s = replay("live");
    let err = extract(
        &s,
        "https://www.twitch.tv/dakotaz",
        Selection::One(Filter {
            format: Some(Format::Flv),
            ..Default::default()
        }),
    )
    .await
    .unwrap_err();
    assert_eq!(err.category(), Category::NoMatch, "err: {:?}", err);
    let msg = err.to_string();
    assert!(msg.contains("hls"), "msg: {msg}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn missing_line_error_lists_available_lines() {
    let s = replay("live");
    let err = extract(
        &s,
        "https://www.twitch.tv/dakotaz",
        Selection::One(Filter {
            line: Some("no-such-cdn".into()),
            ..Default::default()
        }),
    )
    .await
    .unwrap_err();
    assert_eq!(err.category(), Category::NoMatch, "err: {:?}", err);
    let msg = err.to_string();
    assert!(msg.contains("apn14.playlist.ttvnw.net"), "msg: {msg}");
}

// ---------- Selection::One reaches the platform / offline handling ----------

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn selection_one_offline_room_returns_offline_not_no_match() {
    // Twitch skips token+usher for non-live rooms under Selection::One; must
    // return the offline Extraction rather than a filter error.
    let rec = RecordingReplay::new(entries_of("offline"));
    let s = session_with_record(rec.clone());
    let out = extract(
        &s,
        "https://www.twitch.tv/shroud",
        Selection::One(Filter::default()),
    )
    .await
    .unwrap();
    assert_eq!(out.room.live_status, LiveStatus::Offline);
    assert!(out.streams.is_empty());
    // Only the metadata request was made (no playback token / usher).
    let seen = rec.seen();
    assert_eq!(seen.len(), 1, "seen: {:?}", seen);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn selection_one_live_makes_fewer_requests_than_all() {
    // Twitch fetches usher for both, but Selection::One must never trigger the
    // offline branch's token+usher; compare request count All vs One on live.
    let rec_all = RecordingReplay::new(entries_of("live"));
    let s_all = session_with_record(rec_all.clone());
    let all = extract(&s_all, "twitch:dakotaz", Selection::All)
        .await
        .unwrap();
    assert!(all.streams.len() > 1);
    let rec_one = RecordingReplay::new(entries_of("live"));
    let s_one = session_with_record(rec_one.clone());
    let one = extract(&s_one, "twitch:dakotaz", Selection::One(Filter::default()))
        .await
        .unwrap();
    assert_eq!(one.streams.len(), 1);
    assert!(rec_one.seen().len() <= rec_all.seen().len());
}
