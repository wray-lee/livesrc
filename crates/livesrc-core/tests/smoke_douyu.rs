//! Manual live smoke test (ignored by default). Run before release:
//!   LIVESRC_DOUYU_ROOM=24422 cargo test -p livesrc-core --test smoke_douyu -- --ignored
use livesrc_core::transport::HttpTransport;
use livesrc_core::{extract, Selection, Session};
use std::sync::Arc;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "live network smoke test; set LIVESRC_DOUYU_ROOM"]
async fn douyu_live_smoke() {
    let room = std::env::var("LIVESRC_DOUYU_ROOM").expect("set LIVESRC_DOUYU_ROOM");
    let client = reqwest::Client::builder()
        .cookie_store(true)
        .gzip(true)
        .brotli(true)
        .build()
        .unwrap();
    let session = Arc::new(Session::new(Arc::new(HttpTransport { client })));
    let url = format!("https://www.douyu.com/{}", room);
    let out = extract(&session, &url, Selection::All).await.unwrap();
    assert_eq!(out.room.platform, "douyu");
    assert!(
        !out.streams.is_empty(),
        "expected at least one stream for live room {}",
        room
    );
}
