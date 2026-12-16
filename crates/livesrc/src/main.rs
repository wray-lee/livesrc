use clap::{builder::Styles, Parser, ValueEnum};
use livesrc::render::{color_enabled, hyperlink_enabled, resolve_when, ColorWhen, Lang};
use livesrc_core::transport::HttpTransport;
use livesrc_core::{extract, Selection, Session};
use std::io::{IsTerminal, Write};
use std::process::ExitCode;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ColorArg {
    Auto,
    Always,
    Never,
}

impl From<ColorArg> for ColorWhen {
    fn from(v: ColorArg) -> Self {
        match v {
            ColorArg::Auto => ColorWhen::Auto,
            ColorArg::Always => ColorWhen::Always,
            ColorArg::Never => ColorWhen::Never,
        }
    }
}

fn to_anstream(when: ColorWhen) -> anstream::ColorChoice {
    match when {
        ColorWhen::Auto => anstream::ColorChoice::Auto,
        ColorWhen::Always => anstream::ColorChoice::Always,
        ColorWhen::Never => anstream::ColorChoice::Never,
    }
}

fn set_global_color(when: ColorWhen) {
    anstream::ColorChoice::write_global(to_anstream(when));
}

fn styles() -> Styles {
    Styles::styled()
        .header(anstyle::AnsiColor::Red.on_default().bold())
        .usage(anstyle::AnsiColor::Red.on_default().bold())
        .literal(anstyle::AnsiColor::Red.on_default().bold())
        .placeholder(anstyle::Style::new().dimmed())
}

#[derive(Parser, Debug)]
#[command(name = "livesrc", version, about = "Print playable live stream URLs", styles = styles())]
struct Args {
    /// Live-room URL, share text, or platform:room (e.g. twitch:dakotaz)
    input: String,
    /// Show all qualities/lines/formats grouped by quality (-F)
    #[arg(short = 'F', long = "full")]
    full: bool,
    /// Output the full structured result as JSON
    #[arg(long)]
    json: bool,
    /// Proxy URL (overrides HTTPS_PROXY / ALL_PROXY)
    #[arg(long)]
    proxy: Option<String>,
    /// Color output: auto, always, never (overrides NO_COLOR/CLICOLOR; default auto)
    #[arg(long, value_enum, default_value_t = ColorArg::Auto)]
    color: ColorArg,
    /// Verbose: request log on stderr (ticket 04)
    #[arg(short = 'v', long)]
    verbose: bool,
    // Reserved for ticket 03 (easy extension point):
    // quality: Option<String>, line: Option<String>, format: Option<Format>
    // Reserved for ticket 04:
    // cookies: Option<PathBuf>
}

fn main() -> ExitCode {
    ExitCode::from(run() as u8)
}

fn run() -> i32 {
    let lang = Lang::from_env();
    // Single color decision: flag > NO_COLOR > CLICOLOR_FORCE > CLICOLOR=0 > TTY.
    // Expand --color into anstream's global choice BEFORE clap parses, so clap
    // help/errors and every anstream stream honour the same result.
    let pre_when = pre_parse_color();
    set_global_color(pre_when);
    let args = match Args::try_parse() {
        Ok(a) => a,
        Err(e) => {
            let code = e.exit_code();
            let use_stderr = e.use_stderr();
            if use_stderr {
                let _ = write!(anstream::stderr(), "{}", rendered_clap_error(&e, lang));
            } else {
                let _ = write!(anstream::stdout(), "{}", rendered_clap_error(&e, lang));
            }
            return code;
        }
    };
    let _ = args.verbose;
    set_global_color(ColorWhen::from(args.color));
    let when = resolve_when(
        Some(ColorWhen::from(args.color)),
        env_non_empty("NO_COLOR"),
        env_non_empty("CLICOLOR_FORCE"),
        std::env::var_os("CLICOLOR").is_some_and(|v| v == "0"),
    );
    let stdout_tty = std::io::stdout().is_terminal();
    let stderr_tty = std::io::stderr().is_terminal();
    let term_dumb = std::env::var("TERM").map(|v| v == "dumb").unwrap_or(false);
    let color_stdout = color_enabled(when, stdout_tty, term_dumb);
    let color_stderr = color_enabled(when, stderr_tty, term_dumb);
    let want_hyperlink = hyperlink_enabled(
        stdout_tty,
        supports_hyperlinks::on(supports_hyperlinks::Stream::Stdout),
    );
    let opts = livesrc::render::RenderOpts {
        color: color_stdout,
        hyperlink: want_hyperlink,
        lang,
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
                let _ = writeln!(anstream::stderr(), "error: invalid --proxy '{}': {}", p, e);
                return 1;
            }
        }
    }
    let client = match builder.build() {
        Ok(c) => c,
        Err(e) => {
            let _ = writeln!(
                anstream::stderr(),
                "error: failed to build HTTP client: {}",
                e
            );
            return 1;
        }
    };
    let session = Arc::new(Session::new(Arc::new(HttpTransport { client })));
    let input = args.input.clone();
    let json = args.json;
    let full = args.full;
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            let _ = writeln!(anstream::stderr(), "error: failed to start runtime: {}", e);
            return 1;
        }
    };
    let spinner = if !json {
        let bar = indicatif::ProgressBar::new_spinner();
        bar.set_style(
            indicatif::ProgressStyle::with_template("{spinner} {msg}")
                .expect("static spinner template"),
        );
        bar.set_message(
            match lang {
                Lang::Zh => "正在获取直播间信息...",
                Lang::En => "fetching room info...",
            }
            .to_string(),
        );
        bar.enable_steady_tick(std::time::Duration::from_millis(120));
        Some(bar)
    } else {
        None
    };
    let result = rt.block_on(async move { extract(&session, &input, Selection::All).await });
    if let Some(bar) = &spinner {
        bar.finish_and_clear();
    }
    match result {
        Ok(extraction) => {
            if json {
                match livesrc::render::render_json(&extraction) {
                    Ok(s) => {
                        let _ = writeln!(anstream::stdout(), "{}", s);
                        livesrc::exit_code_for(&extraction)
                    }
                    Err(_) => 1,
                }
            } else if full {
                let text = livesrc::render::render_full(&extraction, &opts);
                let _ = write!(anstream::stdout(), "{}", text);
                livesrc::exit_code_for(&extraction)
            } else {
                match livesrc::render::render_default(&extraction) {
                    Ok(s) => {
                        let _ = write!(anstream::stdout(), "{}", s);
                        if let Some(first) = extraction.streams.first() {
                            let hint = livesrc::render::render_headers_hint(first, lang);
                            if !hint.is_empty() {
                                let hint_text = if color_stderr {
                                    format!("\x1b[2m{}\x1b[0m", hint.trim_end())
                                } else {
                                    hint.trim_end().to_string()
                                };
                                let _ = writeln!(anstream::stderr(), "{}", hint_text);
                            }
                        }
                        0
                    }
                    Err(livesrc::render::RenderError::Offline) => {
                        let text = livesrc::render::render_offline(&extraction, lang, color_stderr);
                        let _ = write!(anstream::stderr(), "{}", text);
                        3
                    }
                    Err(livesrc::render::RenderError::NoStreams) => {
                        let text = livesrc::render::render_offline(&extraction, lang, color_stderr);
                        let _ = write!(anstream::stderr(), "{}", text);
                        1
                    }
                }
            }
        }
        Err(e) => {
            let text = livesrc::render::render_error(&e, lang, color_stderr);
            let _ = write!(anstream::stderr(), "{}", text);
            1
        }
    }
}

fn pre_parse_color() -> ColorWhen {
    let mut flag: Option<ColorArg> = None;
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let mut i = 0;
    while i < argv.len() {
        let a = &argv[i];
        if let Some(v) = a.strip_prefix("--color=") {
            flag = Some(match v {
                "always" => ColorArg::Always,
                "never" => ColorArg::Never,
                _ => ColorArg::Auto,
            });
            break;
        }
        if a == "--color" {
            if let Some(v) = argv.get(i + 1) {
                flag = Some(match v.as_str() {
                    "always" => ColorArg::Always,
                    "never" => ColorArg::Never,
                    _ => ColorArg::Auto,
                });
            }
            break;
        }
        i += 1;
    }
    resolve_when(
        flag.map(ColorWhen::from),
        env_non_empty("NO_COLOR"),
        env_non_empty("CLICOLOR_FORCE"),
        std::env::var_os("CLICOLOR").is_some_and(|v| v == "0"),
    )
}

fn env_non_empty(k: &str) -> bool {
    std::env::var_os(k).is_some_and(|v| !v.is_empty())
}

fn rendered_clap_error(e: &clap::Error, lang: Lang) -> String {
    // Color honouring comes from the global choice set before parsing (see run()).
    // Append examples to help output only.
    let s = e.render().ansi().to_string();
    let kind = e.kind();
    if kind == clap::error::ErrorKind::DisplayHelp
        || kind == clap::error::ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    {
        format!(
            "{}\n{}\n",
            s.trim_end(),
            livesrc::render::help_examples(lang)
        )
    } else {
        s
    }
}
