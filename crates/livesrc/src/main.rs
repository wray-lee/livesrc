use clap::{
    builder::Styles, ArgAction, ArgMatches, CommandFactory, FromArgMatches, Parser, ValueEnum,
};
use livesrc::render::{
    color_enabled, hyperlink_enabled, resolve_when, scan_color_flag, ColorWhen, Lang,
};
use livesrc_core::config::{config_path, Config};
use livesrc_core::transport::HttpTransport;
use livesrc_core::{extract, parse_netscape, resolve_proxy, Filter, Format, Session};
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

// Help text is set at runtime from Lang (see localized_command); the doc
// comments below are the English fallback strings.
#[derive(Parser, Debug)]
#[command(name = "livesrc", version, disable_help_flag = true, disable_version_flag = true, styles = styles())]
struct Args {
    /// Live-room URL, share text, or platform:room (e.g. twitch:dakotaz)
    input: String,
    /// Show all qualities/lines/formats grouped by quality (-F)
    #[arg(short = 'F', long = "full")]
    full: bool,
    /// Output the full structured result as JSON
    #[arg(long)]
    json: bool,
    /// Proxy URL (overrides config and HTTPS_PROXY / ALL_PROXY)
    #[arg(long)]
    proxy: Option<String>,
    /// Color output: auto, always, never (overrides NO_COLOR/CLICOLOR; default auto)
    #[arg(long, value_enum, hide_possible_values = true)]
    color: Option<ColorArg>,
    /// Verbose: request log on stderr (credentials redacted)
    #[arg(short = 'v', long)]
    verbose: bool,
    /// Netscape cookie file (yt-dlp format); cookies go only to matching domains
    #[arg(long = "cookies")]
    cookies: Option<std::path::PathBuf>,
    /// Quality to pick: best, worst, exact name, or resolution number (e.g. 720)
    #[arg(short = 'q', long = "quality")]
    quality: Option<String>,
    /// Line (CDN) to pick, by platform name
    #[arg(long = "line")]
    line: Option<String>,
    /// Container format to pick: flv or hls
    #[arg(
        long = "format",
        value_enum,
        ignore_case = true,
        hide_possible_values = true
    )]
    format: Option<FormatArg>,
    /// Print help
    #[arg(short = 'h', long = "help", action = ArgAction::Help)]
    help: Option<bool>,
    /// Print version
    #[arg(short = 'V', long = "version", action = ArgAction::Version)]
    version: Option<bool>,
}

fn set_help(mut cmd: clap::Command, id: &str, help: &'static str) -> clap::Command {
    cmd = cmd.mut_arg(id, |a| a.help(help));
    cmd
}

/// Localize the derive command for --help: about, per-arg help and the
/// Usage/Arguments/Options headings. The headings go through a custom
/// help_template because clap hardcodes them; {positionals}/{options} print
/// no titles, so the template carries the localized words itself. The blank
/// line before the examples block lives in rendered_clap_error.
fn localized_command(lang: Lang) -> clap::Command {
    let cmd = Args::command();
    let (about, usage, args_h, opts_h, helps): (
        &'static str,
        &'static str,
        &'static str,
        &'static str,
        [(&str, &'static str); 12],
    ) = match lang {
        Lang::En => (
            "Print playable live stream URLs",
            "Usage",
            "Arguments",
            "Options",
            [
                (
                    "input",
                    "Live-room URL, share text, or platform:room (e.g. twitch:dakotaz)",
                ),
                (
                    "full",
                    "Show all qualities/lines/formats grouped by quality (-F)",
                ),
                ("json", "Output the full structured result as JSON"),
                (
                    "proxy",
                    "Proxy URL (overrides config and HTTPS_PROXY / ALL_PROXY)",
                ),
                (
                    "color",
                    "Color output: auto, always, never (overrides NO_COLOR/CLICOLOR; default auto)",
                ),
                (
                    "verbose",
                    "Verbose: request log on stderr (credentials redacted)",
                ),
                (
                    "cookies",
                    "Netscape cookie file (yt-dlp format); cookies go only to matching domains",
                ),
                (
                    "quality",
                    "Quality to pick: best, worst, exact name, or resolution number (e.g. 720)",
                ),
                ("line", "Line (CDN) to pick, by platform name"),
                ("format", "Container format to pick: flv or hls"),
                ("help", "Print help"),
                ("version", "Print version"),
            ],
        ),
        Lang::Zh => (
            "打印可播放的直播流地址",
            "用法",
            "参数",
            "选项",
            [
                (
                    "input",
                    "直播间 URL, 分享文本或 platform:room (如 twitch:dakotaz)",
                ),
                ("full", "按清晰度分组显示全部清晰度/线路/格式 (-F)"),
                ("json", "输出完整结构化结果为 JSON"),
                ("proxy", "代理地址 (覆盖配置文件和 HTTPS_PROXY / ALL_PROXY)"),
                (
                    "color",
                    "颜色输出: auto, always, never (覆盖 NO_COLOR/CLICOLOR; 默认 auto)",
                ),
                ("verbose", "详细模式: 请求日志输出到 stderr (凭据已脱敏)"),
                (
                    "cookies",
                    "Netscape cookie 文件 (yt-dlp 格式); cookie 只发往匹配的域名",
                ),
                (
                    "quality",
                    "要选的清晰度: best, worst, 精确名称或分辨率数字 (如 720)",
                ),
                ("line", "按平台名称指定的线路 (CDN)"),
                ("format", "封装格式: flv 或 hls"),
                ("help", "打印帮助"),
                ("version", "打印版本"),
            ],
        ),
    };
    let mut cmd = cmd.about(about);
    for (id, help) in helps {
        cmd = set_help(cmd, id, help);
    }
    // Headings via template: clap hardcodes "Usage" in {usage-heading},
    // and {positionals}/{options} print no titles, so carry the words here.
    let template = format!(
        "{{before-help}}{{about-with-newline}}\n{usage}: {{usage}}\n\n{args_h}:\n{{positionals}}\n\n{opts_h}:\n{{options}}{{after-help}}"
    );
    cmd.help_template(template)
}

fn parse_args(lang: Lang) -> Result<Args, clap::Error> {
    // Mirrors Parser::try_parse_from but parses with the localized command.
    let mut matches: ArgMatches =
        localized_command(lang).try_get_matches_from(std::env::args_os())?;
    Args::from_arg_matches_mut(&mut matches)
}

fn main() -> ExitCode {
    ExitCode::from(run() as u8)
}

fn run() -> i32 {
    let lang = Lang::from_env();
    // Single color decision: flag > NO_COLOR > CLICOLOR_FORCE > CLICOLOR=0 > TTY.
    // Expand --color into anstream's global choice BEFORE clap parses, so clap
    // help/errors and every anstream stream honour the same result.
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let cfg = Config::load_from(&config_path());
    let cfg_color = cfg.color.clone();
    let resolved = resolve_when(
        scan_color_flag(&argv),
        env_non_empty("NO_COLOR"),
        env_non_empty("CLICOLOR_FORCE"),
        std::env::var_os("CLICOLOR").is_some_and(|v| v == "0"),
    );
    // config.toml color only fills the gap: no --color flag and no color env vars.
    let when = if resolved == ColorWhen::Auto {
        match cfg_color.as_deref() {
            Some("always") => ColorWhen::Always,
            Some("never") => ColorWhen::Never,
            _ => ColorWhen::Auto,
        }
    } else {
        resolved
    };
    set_global_color(when);
    let args = match parse_args(lang) {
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
    let _ = args.color; // --color was already resolved into 'when' before parsing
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
    // Credentials: --cookies file overrides config per platform.
    let mut credentials = cfg.credentials.clone();
    if let Some(path) = &args.cookies {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                for (plat, cookie) in parse_netscape(&text) {
                    credentials.insert(plat, cookie);
                }
            }
            Err(e) => {
                let text = livesrc::render::render_cookies_error(
                    &path.display().to_string(),
                    &e.to_string(),
                    lang,
                    color_stderr,
                );
                let _ = write!(anstream::stderr(), "{}", text);
                return 1;
            }
        }
    }
    let proxy = resolve_proxy(args.proxy.clone(), cfg.proxy.clone());
    let mut builder = reqwest::Client::builder()
        .http1_title_case_headers()
        .cookie_store(true)
        .gzip(true)
        .brotli(true);
    if let Some(p) = &proxy {
        match reqwest::Proxy::all(p.as_str()) {
            Ok(px) => builder = builder.proxy(px),
            Err(e) => {
                let text =
                    livesrc::render::render_proxy_error(p, &e.to_string(), lang, color_stderr);
                let _ = write!(anstream::stderr(), "{}", text);
                return 1;
            }
        }
    }
    let client = match builder.build() {
        Ok(c) => c,
        Err(e) => {
            let text =
                livesrc::render::render_client_build_error(&e.to_string(), lang, color_stderr);
            let _ = write!(anstream::stderr(), "{}", text);
            return 1;
        }
    };
    let session =
        Arc::new(Session::new(Arc::new(HttpTransport { client })).with_credentials(credentials));
    if args.verbose {
        session.set_verbose();
    }
    let input = args.input.clone();
    let json = args.json;
    let full = args.full;
    // Default mode always uses Selection::One so per-quality platforms skip
    // unused qualities; --json and -F want every stream (Selection::All).
    let filter = Filter {
        quality: args.quality.clone(),
        line: args.line.clone(),
        format: args.format.map(Format::from).or_else(|| {
            cfg.format
                .as_deref()
                .and_then(|f| match f.trim().to_ascii_lowercase().as_str() {
                    "flv" => Some(Format::Flv),
                    "hls" => Some(Format::Hls),
                    _ => None,
                })
        }),
    };
    let selection = livesrc::build_selection(json || full, filter);
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(e) => {
            let text = livesrc::render::render_runtime_error(&e.to_string(), lang, color_stderr);
            let _ = write!(anstream::stderr(), "{}", text);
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
    let result = rt.block_on(async move { extract(&session, &input, selection).await });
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
                        let text = livesrc::render::render_no_streams_error(
                            &extraction,
                            lang,
                            color_stderr,
                        );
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
            "{}\n\n{}\n",
            s.trim_end(),
            livesrc::render::help_examples(lang)
        )
    } else {
        s
    }
}
