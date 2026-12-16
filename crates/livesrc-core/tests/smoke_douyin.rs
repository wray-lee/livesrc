//! Manual live smoke test (ignored by default). Run before release:
//!   LIVESRC_DOUYIN_ROOM=123371129087 cargo test -p livesrc-core --test smoke_douyin -- --ignored
use livesrc_core::transport::HttpTransport;
use livesrc_core::{extract, Selection, Session};
use std::sync::Arc;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "live network smoke test; set LIVESRC_DOUYIN_ROOM"]
async fn douyin_live_smoke() {
    let room = std::env::var("LIVESRC_DOUYIN_ROOM").unwrap_or_else(|_| "123371129087".into());
    let client = reqwest::Client::builder()
        .cookie_store(true)
        .gzip(true)
        .brotli(true)
        .build()
        .unwrap();
    let session = Arc::new(Session::new(Arc::new(HttpTransport { client })));
    let url = format!("https://live.douyin.com/{}", room);
    let out = extract(&session, &url, Selection::All).await.unwrap();
    assert_eq!(out.room.platform, "douyin");
    assert!(
        !out.streams.is_empty(),
        "expected at least one stream for live room {}",
        room
    );
    for st in &out.streams {
        assert!(st.url.starts_with("https://"));
    }
}
