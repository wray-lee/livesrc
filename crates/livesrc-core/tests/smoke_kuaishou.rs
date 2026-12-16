//! Manual live smoke test (ignored by default). Run before release:
//!   LIVESRC_KUAISHOU_ROOM=PJ104000 cargo test -p livesrc-core --test smoke_kuaishou -- --ignored
use livesrc_core::transport::HttpTransport;
use livesrc_core::{extract, Selection, Session};
use std::sync::Arc;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "live network smoke test; set LIVESRC_KUAISHOU_ROOM"]
async fn kuaishou_live_smoke() {
    let room = std::env::var("LIVESRC_KUAISHOU_ROOM").expect("set LIVESRC_KUAISHOU_ROOM");
    let client = reqwest::Client::builder()
        .cookie_store(true)
        .gzip(true)
        .brotli(true)
        .build()
        .unwrap();
    let session = Arc::new(Session::new(Arc::new(HttpTransport { client })));
    let url = format!("https://live.kuaishou.com/u/{}", room);
    let out = extract(&session, &url, Selection::All).await.unwrap();
    assert_eq!(out.room.platform, "kuaishou");
    assert!(
        !out.streams.is_empty(),
        "expected streams for live room {}",
        room
    );
    assert!(out
        .streams
        .iter()
        .any(|s| s.format == livesrc_core::Format::Hls));
}
