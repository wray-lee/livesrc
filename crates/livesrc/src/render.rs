use livesrc_core::{Category, Error, Extraction, Format, LiveStatus};
use unicode_width::UnicodeWidthStr;

#[derive(Debug, PartialEq, Eq)]
pub enum RenderError {
    Offline,
    NoStreams,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Zh,
    En,
}

impl Lang {
    pub fn detect(lc_all: Option<String>, lang: Option<String>) -> Lang {
        let v = lc_all
            .filter(|s| !s.trim().is_empty())
            .or(lang)
            .unwrap_or_default();
        if v.trim_start().to_ascii_lowercase().starts_with("en") {
            Lang::En
        } else {
            Lang::Zh
        }
    }
    pub fn from_env() -> Lang {
        Lang::detect(std::env::var("LC_ALL").ok(), std::env::var("LANG").ok())
    }
}

/// Color decision, computed once in main: flag > env (NO_COLOR > CLICOLOR_FORCE > CLICOLOR=0) > TTY.
/// The same result goes to clap and to the output streams.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorWhen {
    Auto,
    Always,
    Never,
}

pub fn resolve_when(
    flag: Option<ColorWhen>,
    no_color: bool,
    clicolor_force: bool,
    clicolor_zero: bool,
) -> ColorWhen {
    if let Some(f) = flag {
        return f;
    }
    if no_color {
        return ColorWhen::Never;
    }
    if clicolor_force {
        return ColorWhen::Always;
    }
    if clicolor_zero {
        return ColorWhen::Never;
    }
    ColorWhen::Auto
}

/// Find the --color flag in raw argv (program name already skipped) before clap
/// parses, so clap help/errors get the same choice as the output streams.
/// Stops at `--`; a later flag wins; None when omitted (auto).
pub fn scan_color_flag<S: AsRef<str>>(argv: &[S]) -> Option<ColorWhen> {
    let mut flag = None;
    let mut i = 0;
    while i < argv.len() {
        let a = argv[i].as_ref();
        if a == "--" {
            break;
        }
        let value = if let Some(v) = a.strip_prefix("--color=") {
            Some(v)
        } else if a == "--color" {
            i += 1;
            argv.get(i).map(|v| v.as_ref())
        } else {
            None
        };
        if let Some(v) = value {
            flag = Some(match v {
                "always" => ColorWhen::Always,
                "never" => ColorWhen::Never,
                _ => ColorWhen::Auto,
            });
        }
        i += 1;
    }
    flag
}

pub fn color_enabled(when: ColorWhen, is_tty: bool, term_dumb: bool) -> bool {
    match when {
        ColorWhen::Always => true,
        ColorWhen::Never => false,
        ColorWhen::Auto => is_tty && !term_dumb,
    }
}

pub fn hyperlink_enabled(is_tty: bool, supported: bool) -> bool {
    is_tty && supported
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RenderOpts {
    pub color: bool,
    pub hyperlink: bool,
    pub lang: Lang,
}

fn styled(style: anstyle::Style, s: &str, on: bool) -> String {
    if on {
        format!("{style}{s}{style:#}")
    } else {
        s.to_string()
    }
}
fn bold(s: &str, on: bool) -> String {
    styled(anstyle::Style::new().bold(), s, on)
}
fn dim(s: &str, on: bool) -> String {
    styled(anstyle::Style::new().dimmed(), s, on)
}
fn accent(s: &str, on: bool) -> String {
    styled(
        anstyle::Style::new()
            .fg_color(Some(anstyle::Color::Ansi(anstyle::AnsiColor::Red)))
            .bold(),
        s,
        on,
    )
}

fn hyperlink(url: &str, label: &str, on: bool) -> String {
    if on {
        format!("\x1b]8;;{url}\x1b\\{label}\x1b]8;;\x1b\\")
    } else {
        label.to_string()
    }
}

pub fn pad_to_width(s: &str, width: usize) -> String {
    let w = s.width_cjk();
    if w >= width {
        s.to_string()
    } else {
        format!("{}{}", s, " ".repeat(width - w))
    }
}

pub fn render_default(extraction: &Extraction) -> Result<String, RenderError> {
    if extraction.room.live_status != LiveStatus::Live {
        return Err(RenderError::Offline);
    }
    let first = extraction.streams.first().ok_or(RenderError::NoStreams)?;
    Ok(format!("{}\n", first.url))
}

pub fn render_headers_hint(stream: &livesrc_core::Stream, lang: Lang) -> String {
    if stream.headers.is_empty() {
        return String::new();
    }
    let mut keys: Vec<&String> = stream.headers.keys().collect();
    keys.sort();
    match lang {
        Lang::Zh => format!(
            "提示: 该流需要请求头 ({}), 播放器需自行设置\n",
            keys.iter()
                .map(|k| k.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Lang::En => format!(
            "note: this stream needs request headers ({}), set them in your player\n",
            keys.iter()
                .map(|k| k.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

pub fn render_json(extraction: &Extraction) -> Result<String, String> {
    serde_json::to_string_pretty(extraction).map_err(|e| e.to_string())
}

fn fmt_viewers(n: u64, lang: Lang) -> String {
    match lang {
        Lang::En => n.to_string(),
        Lang::Zh => {
            if n >= 10000 {
                let v = n as f64 / 10000.0;
                let s = if (v * 10.0).fract() == 0.0 {
                    format!("{}", v as u64)
                } else {
                    format!("{:.1}", v)
                };
                format!("{}万", s)
            } else {
                n.to_string()
            }
        }
    }
}

fn group_by_quality<'a>(
    streams: &'a [livesrc_core::Stream],
) -> Vec<(livesrc_core::Quality, Vec<&'a livesrc_core::Stream>)> {
    let mut out: Vec<(livesrc_core::Quality, Vec<&'a livesrc_core::Stream>)> = Vec::new();
    for s in streams {
        if let Some((_, group)) = out.iter_mut().find(|(q, _)| q.name == s.quality.name) {
            group.push(s);
        } else {
            out.push((s.quality.clone(), vec![s]));
        }
    }
    out
}

fn group_by_line<'a>(
    streams: &[&'a livesrc_core::Stream],
) -> Vec<(String, Vec<&'a livesrc_core::Stream>)> {
    let mut out: Vec<(String, Vec<&'a livesrc_core::Stream>)> = Vec::new();
    for s in streams {
        if let Some((_, group)) = out.iter_mut().find(|(l, _)| l == &s.line) {
            group.push(s);
        } else {
            out.push((s.line.clone(), vec![s]));
        }
    }
    out
}

pub fn render_full(extraction: &Extraction, opts: &RenderOpts) -> String {
    let room = &extraction.room;
    let lang = opts.lang;
    let mut out = String::new();
    let badge = accent(
        match (room.live_status, lang) {
            (LiveStatus::Live, Lang::Zh) => "● 开播",
            (LiveStatus::Live, Lang::En) => "● LIVE",
            (LiveStatus::Offline, Lang::Zh) => "○ 未开播",
            (LiveStatus::Offline, Lang::En) => "○ OFFLINE",
            (LiveStatus::Rerun, Lang::Zh) => "○ 重播",
            (LiveStatus::Rerun, Lang::En) => "○ RERUN",
        },
        opts.color && room.live_status == LiveStatus::Live,
    );
    let room_label = if room.web_url.is_empty() {
        room.room_id.clone()
    } else {
        hyperlink(&room.web_url, &room.room_id, opts.hyperlink)
    };
    out.push_str(&format!("{} {} {}\n", badge, room.platform, room_label));
    let rows: Vec<(&str, String)> = {
        let mut v: Vec<(&str, String)> = Vec::new();
        if !room.title.is_empty() {
            v.push((
                match lang {
                    Lang::Zh => "标题",
                    Lang::En => "Title",
                },
                room.title.clone(),
            ));
        }
        if !room.streamer.is_empty() {
            v.push((
                match lang {
                    Lang::Zh => "主播",
                    Lang::En => "Streamer",
                },
                room.streamer.clone(),
            ));
        }
        if let Some(cat) = room.category.as_deref().filter(|s| !s.is_empty()) {
            let mut val = cat.to_string();
            if let Some(viewers) = room.viewers {
                val.push_str(&format!(
                    "  {} {}",
                    match lang {
                        Lang::Zh => "观众",
                        Lang::En => "viewers",
                    },
                    fmt_viewers(viewers, lang)
                ));
            }
            v.push((
                match lang {
                    Lang::Zh => "分区",
                    Lang::En => "Category",
                },
                val,
            ));
        } else if let Some(viewers) = room.viewers {
            v.push((
                match lang {
                    Lang::Zh => "观众",
                    Lang::En => "viewers",
                },
                fmt_viewers(viewers, lang),
            ));
        }
        if !room.web_url.is_empty() {
            v.push((
                match lang {
                    Lang::Zh => "房间",
                    Lang::En => "Room",
                },
                room.web_url.clone(),
            ));
        }
        v
    };
    let label_w = rows.iter().map(|(l, _)| l.width_cjk()).max().unwrap_or(0);
    for (label, value) in &rows {
        out.push_str(&format!("{} {}\n", pad_to_width(label, label_w), value));
    }
    if extraction.streams.is_empty() {
        return out;
    }
    out.push('\n');
    let has_flv = extraction.streams.iter().any(|s| s.format == Format::Flv);
    let has_hls = extraction.streams.iter().any(|s| s.format == Format::Hls);
    if has_flv && has_hls {
        match lang {
            Lang::Zh => out.push_str("线路说明: 每组第一行为 FLV (.flv), 第二行为 HLS (.m3u8)\n"),
            Lang::En => out.push_str(
                "legend: first line in each group is FLV (.flv), second is HLS (.m3u8)\n",
            ),
        }
        out.push('\n');
    }
    for (quality, qstreams) in group_by_quality(&extraction.streams) {
        out.push_str(&format!("{}\n", bold(&quality.name, opts.color)));
        for (line, lstreams) in group_by_line(&qstreams) {
            if !line.is_empty() {
                out.push_str(&format!("  {}\n", dim(&line, opts.color)));
            }
            for s in lstreams {
                out.push_str(&format!("    {}\n", s.url));
            }
        }
        out.push('\n');
    }
    out
}

pub fn render_error(err: &Error, lang: Lang, color: bool) -> String {
    let (title, cause, suggestion) = error_parts(err, lang);
    let prefix = accent("error:", color);
    let cause_label = match lang {
        Lang::Zh => "原因",
        Lang::En => "cause",
    };
    let sug_label = match lang {
        Lang::Zh => "建议",
        Lang::En => "hint",
    };
    format!("{prefix} {title}\n{cause_label}: {cause}\n{sug_label}: {suggestion}\n")
}

fn error_parts(err: &Error, lang: Lang) -> (String, String, String) {
    let detail = err.to_string();
    match (err.category(), lang) {
        (Category::UnsupportedInput, Lang::Zh) => ("不支持的输入".into(), detail, "请提供直播间 URL 或形如 huya:660000 的简写".into()),
        (Category::UnsupportedInput, Lang::En) => ("unsupported input".into(), detail, "provide a room URL or shorthand like huya:660000".into()),
        (Category::RoomNotFound, Lang::Zh) => ("直播间不存在".into(), detail, "请检查房间号或 URL 是否正确".into()),
        (Category::RoomNotFound, Lang::En) => ("room not found".into(), detail, "check the room id or URL".into()),
        (Category::CredentialsRequired, Lang::Zh) => ("需要凭据".into(), detail, "请通过 --cookies 文件或配置文件提供该平台的 cookie 后重试".into()),
        (Category::CredentialsRequired, Lang::En) => ("credentials required".into(), detail, "provide this platform's cookie with --cookies or your config file, then retry".into()),
        (Category::CredentialsInvalid, Lang::Zh) => ("凭据无效".into(), detail, "请重新导出该平台的 cookie 后重试".into()),
        (Category::CredentialsInvalid, Lang::En) => ("credentials invalid".into(), detail, "re-export this platform's cookie and retry".into()),
        (Category::NetworkUnreachable, Lang::Zh) => ("网络不可达".into(), detail, "可能需要代理: 用 --proxy、配置文件或 HTTPS_PROXY 设置代理后重试".into()),
        (Category::NetworkUnreachable, Lang::En) => ("network unreachable".into(), detail, "a proxy may be needed: set one with --proxy, your config file, or HTTPS_PROXY, then retry".into()),
        (Category::RateLimited, Lang::Zh) => ("被风控".into(), detail, "平台可能限流或要求验证: 稍后重试, 或提供凭据后重试".into()),
        (Category::RateLimited, Lang::En) => ("rate limited".into(), detail, "the platform may be throttling or challenging requests: retry later, or retry with credentials".into()),
        (Category::PlatformChanged, Lang::Zh) => ("平台接口可能已变更".into(), detail, "请用 -v 收集请求日志并反馈给开发者".into()),
        (Category::PlatformChanged, Lang::En) => ("platform API may have changed".into(), detail, "run with -v to collect the request log and report it to the developers".into()),
        (Category::RegionRestricted, Lang::Zh) => ("地区限制".into(), detail, "该直播在当前地区不可观看, 可尝试代理后重试".into()),
        (Category::RegionRestricted, Lang::En) => ("region restricted".into(), detail, "this broadcast is not available in your region; try a proxy and retry".into()),
        (Category::NoMatch, Lang::Zh) => ("没有匹配的流".into(), detail, "请用 -F 查看全部可用的清晰度和线路, 再指定条件重试".into()),
        (Category::NoMatch, Lang::En) => ("no matching stream".into(), detail, "run with -F to list available qualities and lines, then retry with a matching filter".into()),
    }
}

pub fn render_offline(extraction: &Extraction, lang: Lang, color: bool) -> String {
    let room = &extraction.room;
    let prefix = accent("error:", color);
    match lang {
        Lang::Zh => {
            let status = match room.live_status {
                LiveStatus::Offline => "未开播",
                LiveStatus::Rerun => "重播",
                LiveStatus::Live => "已开播",
            };
            let title_part = if room.title.is_empty() {
                String::new()
            } else {
                format!(" - {}", room.title)
            };
            let streamer_part = if room.streamer.is_empty() {
                String::new()
            } else {
                format!("主播 {}, ", room.streamer)
            };
            format!(
                "{prefix} {status}: {} {}{}\n原因: {}\n建议: {}{}未开播, 请稍后重试\n",
                room.platform, room.room_id, title_part, room.web_url, streamer_part, room.room_id
            )
        }
        Lang::En => {
            let status = match room.live_status {
                LiveStatus::Offline => "offline",
                LiveStatus::Rerun => "rerun",
                LiveStatus::Live => "live",
            };
            format!("{prefix} room is {status}: {} {}\ncause: {}\nhint: nothing to play right now; retry later\n", room.platform, room.room_id, room.web_url)
        }
    }
}

fn three_part(title: &str, cause: &str, suggestion: &str, lang: Lang, color: bool) -> String {
    let prefix = accent("error:", color);
    match lang {
        Lang::Zh => format!("{prefix} {title}\n原因: {cause}\n建议: {suggestion}\n"),
        Lang::En => format!("{prefix} {title}\ncause: {cause}\nhint: {suggestion}\n"),
    }
}

pub fn render_cookies_error(path: &str, detail: &str, lang: Lang, color: bool) -> String {
    let (t, s) = match lang {
        Lang::Zh => ("无法读取 --cookies 文件", "请检查文件路径是否存在且可读"),
        Lang::En => (
            "cannot read --cookies file",
            "check that the file exists and is readable",
        ),
    };
    three_part(t, &format!("{path}: {detail}"), s, lang, color)
}

pub fn render_proxy_error(value: &str, detail: &str, lang: Lang, color: bool) -> String {
    let (t, s) = match lang {
        Lang::Zh => (
            "代理地址无效",
            "请通过 --proxy 提供形如 http://127.0.0.1:7890 的地址后重试",
        ),
        Lang::En => (
            "invalid proxy",
            "pass a proxy URL like http://127.0.0.1:7890 via --proxy and retry",
        ),
    };
    three_part(t, &format!("{value}: {detail}"), s, lang, color)
}

pub fn render_client_build_error(detail: &str, lang: Lang, color: bool) -> String {
    let (t, s) = match lang {
        Lang::Zh => (
            "无法创建 HTTP 客户端",
            "请重试; 若反复失败, 请反馈错误信息给开发者",
        ),
        Lang::En => (
            "failed to build HTTP client",
            "retry; if it keeps failing, report the error to the developers",
        ),
    };
    three_part(t, detail, s, lang, color)
}

pub fn render_runtime_error(detail: &str, lang: Lang, color: bool) -> String {
    let (t, s) = match lang {
        Lang::Zh => (
            "无法启动运行时",
            "请重试; 若反复失败, 请反馈错误信息给开发者",
        ),
        Lang::En => (
            "failed to start runtime",
            "retry; if it keeps failing, report the error to the developers",
        ),
    };
    three_part(t, detail, s, lang, color)
}

pub fn render_no_streams_error(extraction: &Extraction, lang: Lang, color: bool) -> String {
    let (t, s) = match lang {
        Lang::Zh => ("直播间已开播, 但还没有流", "请稍后重试"),
        Lang::En => ("room is live but has no stream yet", "retry shortly"),
    };
    let cause = format!("{} {}", extraction.room.platform, extraction.room.room_id);
    three_part(t, &cause, s, lang, color)
}

pub fn help_examples(lang: Lang) -> &'static str {
    match lang {
        Lang::Zh => "示例:\n  livesrc https://www.twitch.tv/dakotaz\n  livesrc -F https://www.twitch.tv/dakotaz\n  livesrc https://www.twitch.tv/dakotaz --json\n  mpv $(livesrc twitch:dakotaz)",
        Lang::En => "Examples:\n  livesrc https://www.twitch.tv/dakotaz\n  livesrc -F https://www.twitch.tv/dakotaz\n  livesrc https://www.twitch.tv/dakotaz --json\n  mpv $(livesrc twitch:dakotaz)",
    }
}
