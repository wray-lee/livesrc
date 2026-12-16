use livesrc_core::session::{FixedClock, FixedRng, Session};
use livesrc_core::transport::{ReplayEntry, ReplayTransport, Request, Response, Transport};
use livesrc_core::{extract, Category, Error, Filter, Format, LiveStatus, Selection};
use std::sync::Arc;

fn entries_for(name: &str) -> Vec<ReplayEntry> {
    let path = format!(
        "{}/tests/fixtures/douyu/{}.json",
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
            headers: e
                .get("headers")
                .and_then(|h| h.as_array())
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

fn replay(name: &str) -> Arc<Session> {
    Arc::new(
        Session::new(Arc::new(ReplayTransport {
            entries: entries_for(name),
        }))
        .with_clock_rng(
            Arc::new(FixedClock(1700000000000)),
            Arc::new(FixedRng::new(42)),
        ),
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyu_live_fixture_maps_room_and_streams() {
    let s = replay("live");
    let out = extract(&s, "https://www.douyu.com/24422", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.platform, "douyu");
    assert_eq!(out.room.room_id, "24422");
    assert_eq!(out.room.streamer, "pigff");
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert_eq!(out.room.viewers, Some(3010667));
    assert!(!out.streams.is_empty());
    // Anonymous rate=0 request is downgraded to rate=4 live (fixture data.rate=4):
    // streams are named by the returned rate, so no fake 原画2K60 tier appears.
    for q in ["蓝光4M", "超清", "高清"] {
        assert!(
            out.streams.iter().any(|st| st.quality.name == q),
            "missing quality {}",
            q
        );
    }
    assert!(out.streams.iter().all(|st| st.format == Format::Flv));
    for st in &out.streams {
        assert!(st.url.starts_with("https://"), "url: {}", st.url);
        assert_eq!(
            st.headers.get("Referer").map(|s| s.as_str()),
            Some("https://www.douyu.com/")
        );
        assert!(st.headers.contains_key("User-Agent"));
        if st.url.contains("fcdn=ws") && st.url.contains("expire=300") {
            assert!(st.url.ends_with("&expire=0"), "url: {}", st.url);
            assert_eq!(st.url.matches("expire=").count(), 2, "url: {}", st.url);
        }
        assert!(!st.url.contains("&amp;"), "unescaped url: {}", st.url);
    }
    let mut urls: Vec<&str> = out.streams.iter().map(|s| s.url.as_str()).collect();
    urls.sort();
    urls.dedup();
    assert_eq!(urls.len(), out.streams.len());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyu_offline_fixture_is_offline_no_streams() {
    let s = replay("offline");
    let out = extract(&s, "https://www.douyu.com/1158103", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.live_status, LiveStatus::Offline);
    assert!(out.streams.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyu_rerun_fixture_is_rerun_no_streams() {
    // rid 6979222 captured live 2026-12-16 with show_status=1, videoLoop=1; getH5PlayV1 still
    // returns playable URLs for it (loop playback), so the platform must not emit streams.
    let s = replay("rerun");
    let out = extract(&s, "https://www.douyu.com/6979222", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.live_status, LiveStatus::Rerun);
    assert!(
        out.streams.is_empty(),
        "rerun must not emit streams: {:?}",
        out.streams
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyu_nonexistent_fixture_is_room_not_found() {
    let s = replay("nonexistent");
    let err = extract(&s, "https://www.douyu.com/999999999", Selection::All)
        .await
        .unwrap_err();
    assert_eq!(err.category(), Category::RoomNotFound, "err: {:?}", err);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyu_alias_url_resolves_via_mobile_page() {
    let mut entries = entries_for("alias");
    entries.extend(entries_for("live"));
    let s = Arc::new(
        Session::new(Arc::new(ReplayTransport { entries })).with_clock_rng(
            Arc::new(FixedClock(1700000000000)),
            Arc::new(FixedRng::new(42)),
        ),
    );
    let out = extract(&s, "https://www.douyu.com/pigff", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.room_id, "24422");
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert!(!out.streams.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyu_shorthand_works() {
    let s = replay("live");
    let out = extract(&s, "douyu:24422", Selection::All).await.unwrap();
    assert_eq!(out.room.room_id, "24422");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyu_selection_one_best_and_named() {
    let s = replay("live");
    let out = extract(
        &s,
        "https://www.douyu.com/24422",
        Selection::One(Filter::default()),
    )
    .await
    .unwrap();
    assert_eq!(out.streams.len(), 1);
    assert_eq!(out.streams[0].quality.name, "蓝光4M"); // best actually delivered (rate 0 downgraded to 4)
    let s2 = replay("live");
    let out2 = extract(
        &s2,
        "https://www.douyu.com/24422",
        Selection::One(Filter {
            quality: Some("高清".into()),
            line: None,
            format: None,
        }),
    )
    .await
    .unwrap();
    assert_eq!(out2.streams.len(), 1);
    assert_eq!(out2.streams[0].quality.name, "高清");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyu_selection_one_missing_quality_is_no_match() {
    let s = replay("live");
    let err = extract(
        &s,
        "https://www.douyu.com/24422",
        Selection::One(Filter {
            quality: Some("不存在档位".into()),
            line: None,
            format: None,
        }),
    )
    .await
    .unwrap_err();
    assert_eq!(err.category(), Category::NoMatch, "err: {:?}", err);
}

struct Capture {
    inner: ReplayTransport,
    seen: Arc<std::sync::Mutex<Vec<String>>>,
}

#[async_trait::async_trait]
impl Transport for Capture {
    async fn send(&self, req: &Request) -> Result<Response, Error> {
        for (k, v) in &req.headers {
            if k.eq_ignore_ascii_case("cookie") {
                self.seen.lock().unwrap().push(v.clone());
            }
        }
        self.inner.send(req).await
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyu_credentials_never_send_ltp0() {
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut s = Session::new(Arc::new(Capture {
        inner: ReplayTransport {
            entries: entries_for("live"),
        },
        seen: seen.clone(),
    }))
    .with_clock_rng(
        Arc::new(FixedClock(1700000000000)),
        Arc::new(FixedRng::new(42)),
    );
    s.credentials.insert("douyu".into(), "acf_uid=42; LTP0=TOPSECRET; dy_did=10000000000000000000000000001501; acf_auth=zzz; acf_did=10000000000000000000000000001501; unrelated=1".into());
    let s = Arc::new(s);
    let out = extract(&s, "https://www.douyu.com/24422", Selection::All)
        .await
        .unwrap();
    assert!(!out.streams.is_empty());
    let cookies = seen.lock().unwrap();
    assert!(!cookies.is_empty(), "platform sent no Cookie header");
    for c in cookies.iter() {
        assert!(!c.contains("LTP0"), "LTP0 leaked: {}", c);
        assert!(!c.contains("TOPSECRET"), "LTP0 value leaked: {}", c);
        assert!(!c.contains("unrelated"), "unrelated cookie leaked: {}", c);
    }
}
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyu_all_labels_by_returned_rate_and_dedupes_downgrade() {
    let s = replay("live");
    let out = extract(&s, "https://www.douyu.com/24422", Selection::All)
        .await
        .unwrap();
    assert!(
        !out.streams.iter().any(|st| st.quality.name == "原画2K60"),
        "downgraded tier must not be listed: {:?}",
        out.streams
            .iter()
            .map(|s| s.quality.name.clone())
            .collect::<Vec<_>>()
    );
    let names: Vec<&str> = out
        .streams
        .iter()
        .map(|s| s.quality.name.as_str())
        .collect();
    let mut uniq = names.clone();
    uniq.dedup();
    assert_eq!(
        uniq.len(),
        names.len(),
        "duplicate quality in All: {:?}",
        names
    );
    let bluray: Vec<_> = out
        .streams
        .iter()
        .filter(|st| st.quality.name == "蓝光4M")
        .collect();
    assert_eq!(bluray.len(), 1, "蓝光4M streams: {:?}", bluray);
    assert!(
        bluray[0].url.contains("_4000.flv"),
        "url: {}",
        bluray[0].url
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyu_selection_one_refused_tier_is_labeled_truthfully() {
    let s = replay("live");
    let out = extract(
        &s,
        "https://www.douyu.com/24422",
        Selection::One(Filter {
            quality: Some("原画2K60".into()),
            line: None,
            format: None,
        }),
    )
    .await
    .unwrap();
    assert_eq!(out.streams.len(), 1);
    assert_eq!(out.streams[0].quality.name, "蓝光4M");
    assert!(
        out.streams[0].url.contains("_4000.flv"),
        "url: {}",
        out.streams[0].url
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyu_cookie_emits_dy_did_and_acf_did_once() {
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let mut s = Session::new(Arc::new(Capture {
        inner: ReplayTransport {
            entries: entries_for("live"),
        },
        seen: seen.clone(),
    }))
    .with_clock_rng(
        Arc::new(FixedClock(1700000000000)),
        Arc::new(FixedRng::new(42)),
    );
    s.credentials.insert(
        "douyu".into(),
        "dy_did=10000000000000000000000000001501; acf_did=10000000000000000000000000001501; acf_uid=42".into(),
    );
    let s = Arc::new(s);
    let out = extract(&s, "https://www.douyu.com/24422", Selection::All)
        .await
        .unwrap();
    assert!(!out.streams.is_empty());
    let cookies = seen.lock().unwrap();
    assert!(!cookies.is_empty(), "platform sent no Cookie header");
    for c in cookies.iter() {
        assert_eq!(c.matches("dy_did=").count(), 1, "cookie: {}", c);
        assert_eq!(c.matches("acf_did=").count(), 1, "cookie: {}", c);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn douyu_alias_resolves_rid_inside_page_context() {
    let mut entries = entries_for("alias_decoy");
    entries.extend(entries_for("live"));
    let s = Arc::new(
        Session::new(Arc::new(ReplayTransport { entries })).with_clock_rng(
            Arc::new(FixedClock(1700000000000)),
            Arc::new(FixedRng::new(42)),
        ),
    );
    let out = extract(&s, "https://www.douyu.com/pigff", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.room_id, "24422");
}
