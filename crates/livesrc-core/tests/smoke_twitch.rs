//! Manual live smoke test (ignored by default). Run before release:
//!   LIVESRC_TWITCH_CHANNEL=dakotaz cargo test -p livesrc-core --test smoke_twitch -- --ignored
use livesrc_core::transport::HttpTransport;
use livesrc_core::{extract, Selection, Session};
use std::sync::Arc;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "live network smoke test; set LIVESRC_TWITCH_CHANNEL"]
async fn twitch_live_smoke() {
    let channel = std::env::var("LIVESRC_TWITCH_CHANNEL").expect("set LIVESRC_TWITCH_CHANNEL");
    let client = reqwest::Client::builder()
        .cookie_store(true)
        .gzip(true)
        .brotli(true)
        .build()
        .unwrap();
    let session = Arc::new(Session::new(Arc::new(HttpTransport { client })));
    let url = format!("https://www.twitch.tv/{}", channel);
    let out = extract(&session, &url, Selection::All).await.unwrap();
    assert_eq!(out.room.platform, "twitch");
    assert!(
        !out.streams.is_empty(),
        "expected at least one stream for live channel {}",
        channel
    );
}
