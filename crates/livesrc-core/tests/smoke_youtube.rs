//! Manual live smoke test (ignored by default). Run before release:
//!   LIVESRC_YOUTUBE_ROOM=AZYURNlGjdA cargo test -p livesrc-core --test smoke_youtube -- --ignored
//! LIVESRC_YOUTUBE_ROOM may also be a full channel/handle live URL.
use livesrc_core::transport::HttpTransport;
use livesrc_core::{extract, Selection, Session};
use std::sync::Arc;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "live network smoke test; set LIVESRC_YOUTUBE_ROOM"]
async fn youtube_live_smoke() {
    let room = std::env::var("LIVESRC_YOUTUBE_ROOM").expect("set LIVESRC_YOUTUBE_ROOM");
    let client = reqwest::Client::builder()
        .cookie_store(true)
        .gzip(true)
        .brotli(true)
        .build()
        .unwrap();
    let session = Arc::new(Session::new(Arc::new(HttpTransport { client })));
    let url = if room.contains("://") {
        room.clone()
    } else {
        format!("https://www.youtube.com/watch?v={room}")
    };
    let out = extract(&session, &url, Selection::All).await.unwrap();
    assert_eq!(out.room.platform, "youtube");
    assert_eq!(
        out.room.live_status,
        livesrc_core::LiveStatus::Live,
        "room: {:?}",
        out.room
    );
    assert!(!out.streams.is_empty(), "expected streams for {url}");
    assert!(out
        .streams
        .iter()
        .all(|s| s.format == livesrc_core::Format::Hls));
}
