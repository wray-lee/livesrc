use livesrc_core::session::{FixedClock, FixedRng, Session};
use livesrc_core::transport::{ReplayEntry, ReplayTransport, Request, Response, Transport};
use livesrc_core::{extract, Category, Filter, Format, LiveStatus, Selection};
use std::sync::{Arc, Mutex};

fn replay(name: &str) -> Arc<Session> {
    let path = format!(
        "{}/tests/fixtures/kick/{}.json",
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
            body_contains: None,
            status: e["status"].as_u64().unwrap() as u16,
            headers: vec![],
            body: e["body"].as_str().unwrap().into(),
            final_url: None,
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
async fn kick_live_fixture_yields_room_and_sorted_streams() {
    let s = replay("live");
    let out = extract(&s, "https://kick.com/xqc", Selection::All)
        .await
        .unwrap();
    assert_eq!(out.room.platform, "kick");
    assert_eq!(out.room.room_id, "xqc");
    assert_eq!(out.room.web_url, "https://kick.com/xqc");
    assert_eq!(out.room.streamer, "xQc");
    assert_eq!(out.room.title, "Test Kick Stream");
    assert_eq!(out.room.live_status, LiveStatus::Live);
    assert_eq!(out.room.viewers, Some(17071));
    assert_eq!(out.room.category.as_deref(), Some("Just Chatting"));
    assert!(out.room.cover.is_some());
    let names: Vec<&str> = out
        .streams
        .iter()
        .map(|st| st.quality.name.as_str())
        .collect();
    assert_eq!(names, vec!["1080p60", "720p60", "480p", "360p", "160p"]);
    assert_eq!(out.streams[0].format, Format::Hls);
    assert_eq!(out.streams[0].line, "edge.live-video.net");
    assert_eq!(out.streams[0].quality.codec.as_deref(), Some("h264"));
    assert!(out.streams[0].headers.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kick_selection_shorthand_and_no_match() {
    let s = replay("live");
    let picked = extract(
        &s,
        "kick:XQC",
        Selection::One(Filter {
            quality: Some("720".into()),
            line: None,
            format: None,
        }),
    )
    .await
    .unwrap();
    assert_eq!(picked.streams.len(), 1);
    assert_eq!(picked.streams[0].quality.name, "720p60");

    let best = extract(
        &s,
        "https://www.kick.com/xqc/",
        Selection::One(Filter::default()),
    )
    .await
    .unwrap();
    assert_eq!(best.streams[0].quality.name, "1080p60");

    let err = extract(
        &s,
        "kick:xqc",
        Selection::One(Filter {
            quality: None,
            line: None,
            format: Some(Format::Flv),
        }),
    )
    .await
    .unwrap_err();
    assert_eq!(err.category(), Category::NoMatch);
    assert!(err.to_string().contains("1080p60"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kick_offline_and_nonexistent() {
    let off = extract(
        &replay("offline"),
        "https://www.kick.com/nickmercs",
        Selection::All,
    )
    .await
    .unwrap();
    assert_eq!(off.room.live_status, LiveStatus::Offline);
    assert_eq!(off.room.streamer, "NICKMERCS");
    assert!(off.streams.is_empty());

    let err = extract(
        &replay("nonexistent"),
        "kick:missingchannel",
        Selection::All,
    )
    .await
    .unwrap_err();
    assert_eq!(err.category(), Category::RoomNotFound);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kick_status_mappings_and_playlist_404_race() {
    struct Fixed {
        status: u16,
        body: &'static str,
    }
    #[async_trait::async_trait]
    impl Transport for Fixed {
        async fn send(&self, req: &Request) -> Result<Response, livesrc_core::Error> {
            Ok(Response {
                status: self.status,
                headers: vec![],
                body: self.body.into(),
                final_url: req.url.clone(),
            })
        }
    }
    let s_banned = Arc::new(Session::new(Arc::new(Fixed {
        status: 200,
        body: r#"{"slug":"b","is_banned":true,"livestream":null}"#,
    })));
    assert_eq!(
        extract(&s_banned, "kick:b", Selection::All)
            .await
            .unwrap_err()
            .category(),
        Category::RoomNotFound
    );

    let s_403 = Arc::new(Session::new(Arc::new(Fixed {
        status: 403,
        body: "cf challenge",
    })));
    assert_eq!(
        extract(&s_403, "kick:b", Selection::All)
            .await
            .unwrap_err()
            .category(),
        Category::RateLimited
    );

    let s_401 = Arc::new(Session::new(Arc::new(Fixed {
        status: 401,
        body: "unauthorized",
    })));
    assert_eq!(
        extract(&s_401, "kick:b", Selection::All)
            .await
            .unwrap_err()
            .category(),
        Category::CredentialsInvalid
    );

    let entries = vec![
        ReplayEntry { method: "GET".into(), url_prefix: "https://kick.com/api/v2/channels/xqc".into(), body_contains: None, status: 200, headers: vec![], body: r#"{"slug":"xqc","is_banned":false,"playback_url":"https://playback.live-video.net/m.m3u8","livestream":{"is_live":true,"session_title":"t"}}"#.into(), final_url: None },
        ReplayEntry { method: "GET".into(), url_prefix: "https://playback.live-video.net/m.m3u8".into(), body_contains: None, status: 404, headers: vec![], body: "".into(), final_url: None },
    ];
    let race = Arc::new(Session::new(Arc::new(ReplayTransport { entries })));
    let out = extract(&race, "kick:xqc", Selection::All).await.unwrap();
    assert_eq!(out.room.live_status, LiveStatus::Offline);
    assert!(out.streams.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kick_bearer_token_extraction() {
    struct Capture(Mutex<Vec<Vec<(String, String)>>>);
    #[async_trait::async_trait]
    impl Transport for Capture {
        async fn send(&self, req: &Request) -> Result<Response, livesrc_core::Error> {
            self.0.lock().unwrap().push(req.headers.clone());
            Ok(Response {
                status: 200,
                headers: vec![],
                body: r#"{"slug":"xqc","is_banned":false,"livestream":null}"#.into(),
                final_url: req.url.clone(),
            })
        }
    }
    for (cred, expected) in [
        ("session_token=123%7Cabc; other=1", Some("Bearer 123|abc")),
        ("123%7Cbare", Some("Bearer 123|bare")),
        ("cf_clearance=xyz; other=1", None),
    ] {
        let cap = Arc::new(Capture(Mutex::new(vec![])));
        let mut session = Session::new(cap.clone());
        session.credentials.insert("kick".into(), cred.into());
        let _ = extract(&Arc::new(session), "kick:xqc", Selection::All)
            .await
            .unwrap();
        let calls = cap.0.lock().unwrap();
        let auth = calls[0]
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case("authorization"))
            .map(|(_, v)| v.as_str());
        assert_eq!(auth, expected, "cred={cred}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn kick_rejects_non_live_and_lookalike_urls() {
    let s = replay("live");
    for bad in [
        "https://kick.com/xqc/videos/01a0251f-ef48-702d-9289-d66922da0e84",
        "https://kick.com/xqc/clips/clip_01GYXVB5Y8PWAPWCWMSBCFB05X",
        "https://kick.com/xqc?clip=clip_01GYXVB5Y8PWAPWCWMSBCFB05X",
        "https://kick.com/categories/games",
        "https://kick.com/video/123",
        "https://example.com/kick.com/xqc",
        "https://notkick.com/xqc",
    ] {
        let err = extract(&s, bad, Selection::All).await.unwrap_err();
        assert_eq!(err.category(), Category::UnsupportedInput, "url={bad}");
    }
    let err = extract(&s, "nopeplatform:1", Selection::All)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("kick"), "err={err}");
}
