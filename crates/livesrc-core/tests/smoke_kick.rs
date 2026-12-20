//! Manual live smoke test (ignored by default). Run before release:
//!   LIVESRC_KICK_CHANNEL=xqc cargo test -p livesrc-core --test smoke_kick -- --ignored
use livesrc_core::transport::HttpTransport;
use livesrc_core::{extract, Selection, Session};
use std::sync::Arc;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "live network smoke test; set LIVESRC_KICK_CHANNEL"]
async fn kick_live_smoke() {
    let ch = std::env::var("LIVESRC_KICK_CHANNEL").expect("set LIVESRC_KICK_CHANNEL");
    let client = reqwest::Client::builder()
        .http1_title_case_headers()
        .cookie_store(true)
        .gzip(true)
        .brotli(true)
        .build()
        .unwrap();
    let session = Arc::new(Session::new(Arc::new(HttpTransport { client })));
    let url = format!("https://kick.com/{}", ch);
    let out = extract(&session, &url, Selection::All).await.unwrap();
    assert_eq!(out.room.platform, "kick");
    assert!(
        !out.streams.is_empty(),
        "expected at least one stream for live channel {}",
        ch
    );
}
