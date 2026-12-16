use clap::{Parser, ValueEnum};
use livesrc_core::transport::HttpTransport;
use livesrc_core::{extract, Filter, Format, Session};
use std::process::ExitCode;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum FormatArg {
    Flv,
    Hls,
}

impl From<FormatArg> for Format {
    fn from(v: FormatArg) -> Self {
        match v {
            FormatArg::Flv => Format::Flv,
            FormatArg::Hls => Format::Hls,
        }
    }
}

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
    /// Quality to pick: best, worst, exact name, or resolution number (e.g. 720)
    #[arg(short = 'q', long = "quality")]
    quality: Option<String>,
    /// Line (CDN) to pick, by platform name
    #[arg(long = "line")]
    line: Option<String>,
    /// Container format to pick: flv or hls
    #[arg(long = "format", value_enum, ignore_case = true)]
    format: Option<FormatArg>,
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => ExitCode::from(code as u8),
        Err(code) => ExitCode::from(code as u8),
    }
}

fn run() -> Result<i32, i32> {
    let args = match Args::try_parse() {
        Ok(a) => a,
        Err(e) => {
            let code = e.exit_code();
            let _ = e.print();
            return Err(code);
        }
    };
    let proxy = args
        .proxy
        .clone()
        .or_else(|| std::env::var("HTTPS_PROXY").ok())
        .or_else(|| std::env::var("https_proxy").ok())
        .or_else(|| std::env::var("ALL_PROXY").ok());
    let mut builder = reqwest::Client::builder()
        .cookie_store(true)
        .gzip(true)
        .brotli(true);
    if let Some(p) = &proxy {
        match reqwest::Proxy::all(p.as_str()) {
            Ok(px) => builder = builder.proxy(px),
            Err(e) => {
                eprintln!("error: invalid --proxy '{}': {}", p, e);
                return Err(1);
            }
        }
    }
    let client = match builder.build() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: failed to build HTTP client: {}", e);
            return Err(1);
        }
    };
    let session = Arc::new(Session::new(Arc::new(HttpTransport { client })));
    let input = args.input.clone();
    let json = args.json;
    // -q/--line/--format always build Selection::One (also when unset: default
    // mode picks the single best stream, letting per-quality platforms skip work).
    // --json wants the full result, so it passes Selection::All.
    let filter = Filter {
        quality: args.quality.clone(),
        line: args.line.clone(),
        format: args.format.map(Format::from),
    };
    let selection = livesrc::build_selection(json, filter);
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("error: failed to start runtime: {}", e);
            return Err(1);
        }
    };
    let result = rt.block_on(async move { extract(&session, &input, selection).await });
    match result {
        Ok(extraction) => {
            if json {
                match livesrc::render::render_json(&extraction) {
                    Ok(s) => {
                        println!("{}", s);
                        Ok(livesrc::exit_code_for(&extraction))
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
