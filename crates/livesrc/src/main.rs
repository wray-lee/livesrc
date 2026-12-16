use clap::Parser;
use livesrc_core::transport::HttpTransport;
use livesrc_core::{extract, Selection, Session};
use std::process::ExitCode;
use std::sync::Arc;

/// livesrc: print a playable live stream URL for a room.
/// Examples:
///  clip livesrc https://www.twitch.tv/dakotaz
///  clip livesrc https://www.twitch.tv/dakotaz --json
#[derive(Parser, Debug)]
#[command(name = "livesrc", version, about = "Print playable live stream URLs")]
struct Args {
    /// Live-room URL, share text, or platform:room (e.g. twitch:dakotaz)
    input: String,
    /// Output the full structured result as JSON
    #[arg(long)]
    json: bool,
    /// Proxy URL (overrides HTTPS_PROXY / ALL_PROXY)
    #[arg(long)]
    proxy: Option<String>,
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code as u8),
        Err(code) => ExitCode::from(code as u8),
    }
}

fn run() -> Result<i32, i32> {
    // Parse manually so usage errors exit 2 and print to stderr (clap default via try_parse).
    let args = match Args::try_parse() {
        Ok(a) => a,
        Err(e) => {
            let code = e.exit_code();
            let _ = e.print();
            return Err(code);
        }
    };
    // Build session on a tokio runtime (single command at a time).
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|_| 1)?;
    let (tx, rx) = std::sync::mpsc::channel();
    let proxy = args
        .proxy
        .clone()
        .or_else(|| std::env::var("HTTPS_PROXY").ok())
        .or_else(|| std::env::var("https_proxy").ok())
        .or_else(|| std::env::var("ALL_PROXY").ok());
    let input = args.input.clone();
    let json = args.json;
    rt.spawn(async move {
        let mut b = reqwest::Client::builder()
            .cookie_store(true)
            .gzip(true)
            .brotli(true);
        if let Some(p) = &proxy {
            if let Ok(px) = reqwest::Proxy::all(p.as_str()) {
                b = b.proxy(px);
            }
        }
        let client = b.build().unwrap_or_else(|_| reqwest::Client::new());
        let session = Arc::new(Session::new(Arc::new(HttpTransport { client })));
        let result = extract(&session, &input, Selection::All).await;
        let _ = tx.send((result, json));
    });
    let (result, json_flag) = rx.recv().map_err(|_| 1)?;
    match result {
        Ok(extraction) => {
            if json_flag {
                match livesrc::render::render_json(&extraction) {
                    Ok(s) => {
                        println!("{}", s);
                        Ok(livesrc::exit_code_for(&extraction, false))
                    }
                    Err(_) => Err(1),
                }
            } else {
                match livesrc::render::render_default(&extraction) {
                    Ok(s) => {
                        print!("{}", s);
                        Ok(0)
                    }
                    Err(livesrc::render::RenderError::Offline) => {
                        eprintln!(
                            "error: room is offline ({} {})",
                            extraction.room.platform, extraction.room.room_id
                        );
                        Err(3)
                    }
                    Err(livesrc::render::RenderError::NoStreams) => {
                        eprintln!(
                            "error: no playable streams for {} {}",
                            extraction.room.platform, extraction.room.room_id
                        );
                        Err(1)
                    }
                }
            }
        }
        Err(e) => {
            eprintln!("error: {}", e);
            Err(1)
        }
    }
}
