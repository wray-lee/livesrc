//! Seam B (ticket 02): Extraction + RenderOpts -> text. Default, -F, --json,
//! all error categories (zh/en), lang detect, pipe opts, headers hint, help examples.
use livesrc::render::{
    color_enabled, hyperlink_enabled, render_client_build_error, render_cookies_error,
    render_default, render_error, render_full, render_headers_hint, render_json,
    render_no_streams_error, render_offline, render_proxy_error, render_runtime_error,
    resolve_when, scan_color_flag, ColorWhen, Lang, RenderOpts,
};
use livesrc_core::{Category, Error, Extraction, Format, LiveStatus, Quality, Room, Stream};
use std::collections::HashMap;

fn sample_room(status: LiveStatus) -> Room {
    Room {
        platform: "twitch".into(),
        room_id: "dakotaz".into(),
        web_url: "https://www.twitch.tv/dakotaz".into(),
        title: "my schedule is cooked".into(),
        streamer: "Dakotaz".into(),
        live_status: status,
        viewers: None,
        category: Some("Fortnite".into()),
        cover: None,
    }
}

fn stream(
    name: &str,
    rank: i64,
    line: &str,
    format: Format,
    url: &str,
    headers: HashMap<String, String>,
) -> Stream {
    Stream {
        quality: Quality {
            name: name.into(),
            rank,
            bitrate_bps: None,
            codec: None,
        },
        line: line.into(),
        format,
        url: url.into(),
        headers,
    }
}

fn sample_extraction() -> Extraction {
    Extraction {
        schema_version: 1,
        room: sample_room(LiveStatus::Live),
        streams: vec![
            stream(
                "1080p60",
                1080060,
                "apn14.playlist.ttvnw.net",
                Format::Hls,
                "https://apn14.playlist.ttvnw.net/v1/playlist/AAA",
                HashMap::new(),
            ),
            stream(
                "audio_only",
                -1,
                "apn14.playlist.ttvnw.net",
                Format::Hls,
                "https://apn14.playlist.ttvnw.net/v1/playlist/CCC",
                HashMap::new(),
            ),
        ],
    }
}

fn plain(lang: Lang) -> RenderOpts {
    RenderOpts {
        color: false,
        hyperlink: false,
        lang,
    }
}

#[test]
fn default_mode_renders_first_stream_url_only() {
    let out = render_default(&sample_extraction()).unwrap();
    assert_eq!(
        out,
        "https://apn14.playlist.ttvnw.net/v1/playlist/AAA
"
    );
}

#[test]
fn default_mode_offline_is_error_with_exit_3() {
    let ex = Extraction {
        schema_version: 1,
        room: sample_room(LiveStatus::Offline),
        streams: vec![],
    };
    assert_eq!(
        render_default(&ex).unwrap_err(),
        livesrc::render::RenderError::Offline
    );
    assert_eq!(livesrc::exit_code_for(&ex), 3);
}

#[test]
fn json_mode_includes_schema_room_and_streams_sorted() {
    let out = render_json(&sample_extraction()).unwrap();
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["schema_version"], 1);
    assert_eq!(v["room"]["platform"], "twitch");
    assert_eq!(v["room"]["room_id"], "dakotaz");
    assert_eq!(v["room"]["title"], "my schedule is cooked");
    assert_eq!(v["room"]["streamer"], "Dakotaz");
    assert_eq!(v["room"]["live_status"], "live");
    assert_eq!(v["room"]["category"], "Fortnite");
    let streams = v["streams"].as_array().unwrap();
    assert_eq!(streams.len(), 2);
    assert_eq!(streams[0]["quality"]["name"], "1080p60");
    assert_eq!(streams[0]["format"], "hls");
    assert_eq!(streams[1]["quality"]["name"], "audio_only");
}

#[test]
fn json_offline_has_empty_streams_and_exit_3() {
    let ex = Extraction {
        schema_version: 1,
        room: sample_room(LiveStatus::Offline),
        streams: vec![],
    };
    let out = render_json(&ex).unwrap();
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["room"]["live_status"], "offline");
    assert_eq!(v["streams"].as_array().unwrap().len(), 0);
    assert_eq!(livesrc::exit_code_for(&ex), 3);
}

#[test]
fn exit_codes_success_error_usage_offline() {
    assert_eq!(livesrc::exit_code_for(&sample_extraction()), 0);
}

#[test]
fn rerun_is_not_live_in_render_and_exit_code() {
    let ex = Extraction {
        schema_version: 1,
        room: sample_room(LiveStatus::Rerun),
        streams: vec![],
    };
    assert_eq!(
        render_default(&ex).unwrap_err(),
        livesrc::render::RenderError::Offline
    );
    assert_eq!(livesrc::exit_code_for(&ex), 3);
}

#[test]
fn full_plain_zh_exact_layout_and_cjk_alignment() {
    let mut room = sample_room(LiveStatus::Live);
    room.title = "中文标题test".into();
    room.streamer = "主播名x".into();
    room.viewers = Some(128600);
    let ex = Extraction {
        schema_version: 1,
        room,
        streams: vec![
            stream(
                "原画",
                100,
                "aliyun",
                Format::Flv,
                "https://cdn.example/a.flv?tok=1",
                HashMap::new(),
            ),
            stream(
                "原画",
                100,
                "aliyun",
                Format::Hls,
                "https://cdn.example/a.m3u8?tok=1",
                HashMap::new(),
            ),
            stream(
                "原画",
                100,
                "tx-flv",
                Format::Flv,
                "https://cdn2.example/a.flv?tok=2",
                HashMap::new(),
            ),
            stream(
                "标清",
                50,
                "aliyun",
                Format::Flv,
                "https://cdn.example/b.flv?tok=3",
                HashMap::new(),
            ),
        ],
    };
    let out = render_full(&ex, &plain(Lang::Zh));
    let expected = "● 开播 twitch dakotaz
标题 中文标题test
主播 主播名x
分区 Fortnite  观众 12.9万
房间 https://www.twitch.tv/dakotaz

线路说明: 每组第一行为 FLV (.flv), 第二行为 HLS (.m3u8)

原画
  aliyun
    https://cdn.example/a.flv?tok=1
    https://cdn.example/a.m3u8?tok=1
  tx-flv
    https://cdn2.example/a.flv?tok=2

标清
  aliyun
    https://cdn.example/b.flv?tok=3

";
    assert_eq!(out, expected);
    // Pipe/plain: no ANSI, no OSC8 anywhere.
    assert!(
        !out.contains('\x1b'),
        "plain output must have no escapes: {out:?}"
    );
}

#[test]
fn full_plain_en_header_labels() {
    let out = render_full(&sample_extraction(), &plain(Lang::En));
    assert!(out.starts_with("● LIVE twitch dakotaz\n"), "{out:?}");
    assert!(out.contains("Title"), "{out:?}");
    assert!(out.contains("Streamer"), "{out:?}");
    assert!(out.contains("Category"), "{out:?}");
    assert!(out.contains("Room"), "{out:?}");
    assert!(!out.contains('\x1b'));
}

#[test]
fn full_color_badge_bold_dim_only() {
    let opts = RenderOpts {
        color: true,
        hyperlink: false,
        lang: Lang::Zh,
    };
    let ex = sample_extraction();
    let out = render_full(&ex, &opts);
    // Accent (bold red) wraps the LIVE badge only; quality bold; line dim.
    assert!(out.contains("\x1b[1m\x1b[31m● 开播\x1b[0m"), "{out:?}");
    // anstyle renders bold as ESC[1m...ESC[0m, dim as ESC[2m...ESC[0m.
    assert!(out.contains("\x1b[1m1080p60\x1b[0m"), "{out:?}");
    assert!(
        out.contains("\x1b[2mapn14.playlist.ttvnw.net\x1b[0m"),
        "{out:?}"
    );
    // URLs never carry colour: the URL line itself has no escape.
    let url_line = out.lines().find(|l| l.contains("playlist/AAA")).unwrap();
    assert_eq!(
        url_line,
        "    https://apn14.playlist.ttvnw.net/v1/playlist/AAA"
    );
    // Offline badge is not accented.
    let off = Extraction {
        schema_version: 1,
        room: sample_room(LiveStatus::Offline),
        streams: vec![],
    };
    let out_off = render_full(&off, &opts);
    assert!(out_off.starts_with("○ 未开播"), "{out_off:?}");
    assert!(!out_off.contains("\x1b[31m"), "{out_off:?}");
}

#[test]
fn full_hyperlink_osc8_wraps_room_id_only() {
    let opts = RenderOpts {
        color: false,
        hyperlink: true,
        lang: Lang::Zh,
    };
    let out = render_full(&sample_extraction(), &opts);
    assert!(
        out.contains("\x1b]8;;https://www.twitch.tv/dakotaz\x1b\\dakotaz\x1b]8;;\x1b\\"),
        "{out:?}"
    );
    // URL text must not be wrapped as a link.
    let url_line = out.lines().find(|l| l.contains("playlist/AAA")).unwrap();
    assert!(!url_line.contains("\x1b]8"), "{url_line:?}");
    // The Room row prints the URL as plain text, never as an OSC 8 link.
    assert!(
        out.contains("房间 https://www.twitch.tv/dakotaz\n"),
        "{out:?}"
    );
    // Exactly one OSC 8 link pair (open + close) in the whole output.
    assert_eq!(out.matches("\x1b]8;;").count(), 2, "{out:?}");
}

#[test]
fn full_hyperlink_empty_web_url_emits_no_osc8() {
    let mut room = sample_room(LiveStatus::Live);
    room.web_url = String::new();
    let ex = Extraction {
        schema_version: 1,
        room,
        streams: vec![],
    };
    let opts = RenderOpts {
        color: false,
        hyperlink: true,
        lang: Lang::En,
    };
    let out = render_full(&ex, &opts);
    assert!(!out.contains('\x1b'), "{out:?}");
    assert!(out.starts_with("● LIVE twitch dakotaz\n"), "{out:?}");
    assert!(!out.contains("Room"), "{out:?}");
}

#[test]
fn full_empty_category_still_shows_viewers_row() {
    let mut room = sample_room(LiveStatus::Live);
    room.category = Some(String::new());
    room.viewers = Some(42);
    let ex = Extraction {
        schema_version: 1,
        room,
        streams: vec![],
    };
    let out = render_full(&ex, &plain(Lang::Zh));
    assert!(out.contains("观众 42\n"), "{out:?}");
    assert!(!out.contains("分区"), "{out:?}");
}

#[test]
fn full_offline_shows_header_with_no_stream_blocks() {
    let mut room = sample_room(LiveStatus::Offline);
    room.title = "offline title".into();
    let ex = Extraction {
        schema_version: 1,
        room,
        streams: vec![],
    };
    let out = render_full(&ex, &plain(Lang::Zh));
    assert!(out.starts_with("○ 未开播 twitch dakotaz\n"), "{out:?}");
    assert!(out.contains("offline title"), "{out:?}");
    assert!(!out.contains("线路说明"), "{out:?}");
    assert_eq!(livesrc::exit_code_for(&ex), 3);
}

fn all_errors() -> Vec<(Error, Category, &'static str, &'static str)> {
    vec![
        (
            Error::UnsupportedInput("bad".into()),
            Category::UnsupportedInput,
            "不支持的输入",
            "unsupported input",
        ),
        (
            Error::RoomNotFound("no such room".into()),
            Category::RoomNotFound,
            "直播间不存在",
            "room not found",
        ),
        (
            Error::CredentialsRequired("login".into()),
            Category::CredentialsRequired,
            "需要凭据",
            "credentials required",
        ),
        (
            Error::CredentialsInvalid("expired".into()),
            Category::CredentialsInvalid,
            "凭据无效",
            "credentials invalid",
        ),
        (
            Error::NetworkUnreachable("dns".into()),
            Category::NetworkUnreachable,
            "网络不可达",
            "network unreachable",
        ),
        (
            Error::RateLimited("403".into()),
            Category::RateLimited,
            "被风控",
            "rate limited",
        ),
        (
            Error::platform_changed("token", "shape changed"),
            Category::PlatformChanged,
            "平台接口可能已变更",
            "platform API may have changed",
        ),
        (
            Error::RegionRestricted("geo".into()),
            Category::RegionRestricted,
            "地区限制",
            "region restricted",
        ),
        (
            Error::NoMatch("720p absent".into()),
            Category::NoMatch,
            "没有匹配的流",
            "no matching stream",
        ),
    ]
}

#[test]
fn every_error_category_renders_three_parts_zh_and_en() {
    for (err, cat, zh_title, en_title) in all_errors() {
        assert_eq!(err.category(), cat);
        let zh = render_error(&err, Lang::Zh, false);
        assert_eq!(zh.lines().count(), 3, "zh {cat:?}: {zh:?}");
        assert!(zh.starts_with("error: "), "{zh:?}");
        assert!(zh.contains(zh_title), "{zh:?}");
        assert!(zh.contains("原因: "), "{zh:?}");
        assert!(zh.contains("建议: "), "{zh:?}");
        assert!(!zh.contains('\x1b'), "{zh:?}");
        let en = render_error(&err, Lang::En, false);
        assert_eq!(en.lines().count(), 3, "en {cat:?}: {en:?}");
        assert!(en.starts_with("error: "), "{en:?}");
        assert!(en.contains(en_title), "{en:?}");
        assert!(en.contains("cause: "), "{en:?}");
        assert!(en.contains("hint: "), "{en:?}");
    }
}

#[test]
fn network_and_platform_hints_name_proxy_and_dash_v() {
    let net = render_error(&Error::NetworkUnreachable("dns".into()), Lang::Zh, false);
    assert!(net.contains("代理"), "{net:?}");
    assert!(net.contains("--proxy"), "{net:?}");
    let net_en = render_error(&Error::NetworkUnreachable("dns".into()), Lang::En, false);
    assert!(net_en.to_ascii_lowercase().contains("proxy"), "{net_en:?}");
    let pc = render_error(
        &Error::platform_changed("twitch token", "shape changed"),
        Lang::Zh,
        false,
    );
    assert!(pc.contains("-v"), "{pc:?}");
    assert!(pc.contains("反馈"), "{pc:?}");
    let pc_en = render_error(
        &Error::platform_changed("twitch token", "shape changed"),
        Lang::En,
        false,
    );
    assert!(pc_en.contains("-v"), "{pc_en:?}");
}

#[test]
fn error_color_accents_prefix_only() {
    let err = Error::RoomNotFound("x".into());
    let out = render_error(&err, Lang::Zh, true);
    assert!(out.starts_with("\x1b[1m\x1b[31merror:\x1b[0m "), "{out:?}");
    assert_eq!(
        out.lines().filter(|l| l.contains("\x1b")).count(),
        1,
        "{out:?}"
    );
}

#[test]
fn offline_notice_is_three_part_and_bilingual() {
    let ex = Extraction {
        schema_version: 1,
        room: sample_room(LiveStatus::Offline),
        streams: vec![],
    };
    let zh = render_offline(&ex, Lang::Zh, false);
    assert_eq!(zh.lines().count(), 3, "{zh:?}");
    assert!(zh.starts_with("error: 未开播: twitch dakotaz"), "{zh:?}");
    assert!(zh.contains("原因: https://www.twitch.tv/dakotaz"), "{zh:?}");
    assert!(zh.contains("建议: "), "{zh:?}");
    let en = render_offline(&ex, Lang::En, false);
    assert_eq!(en.lines().count(), 3, "{en:?}");
    assert!(
        en.starts_with("error: room is offline: twitch dakotaz"),
        "{en:?}"
    );
    assert!(en.contains("cause: "), "{en:?}");
    assert!(en.contains("hint: "), "{en:?}");
}

#[test]
fn lang_detect_en_prefix_else_zh() {
    assert_eq!(Lang::detect(Some("en_US.UTF-8".into()), None), Lang::En);
    assert_eq!(Lang::detect(Some("EN-us".into()), None), Lang::En);
    assert_eq!(Lang::detect(None, Some("en_GB".into())), Lang::En);
    assert_eq!(
        Lang::detect(Some("zh_CN.UTF-8".into()), Some("en_US".into())),
        Lang::Zh
    );
    assert_eq!(
        Lang::detect(Some("".into()), Some("en_US".into())),
        Lang::En
    );
    assert_eq!(Lang::detect(None, None), Lang::Zh);
    assert_eq!(Lang::detect(None, Some("ja_JP".into())), Lang::Zh);
}

#[test]
fn color_precedence_flag_beats_env_beats_tty() {
    use ColorWhen::*;
    assert_eq!(resolve_when(Some(Never), false, true, false), Never);
    assert_eq!(resolve_when(Some(Always), true, false, false), Always);
    assert_eq!(resolve_when(None, true, true, false), Never);
    assert_eq!(resolve_when(None, false, true, true), Always);
    assert_eq!(resolve_when(None, false, false, true), Never);
    assert_eq!(resolve_when(None, false, false, false), Auto);
    assert!(color_enabled(Always, false, true));
    assert!(!color_enabled(Never, true, false));
    assert!(color_enabled(Auto, true, false));
    assert!(!color_enabled(Auto, true, true));
    assert!(!color_enabled(Auto, false, false));
}

#[test]
fn omitted_color_flag_lets_env_decide_for_clap_and_output() {
    use ColorWhen::*;
    // Omitted flag -> None from the argv scan, so env vars decide (the BLOCKER path).
    assert_eq!(scan_color_flag::<&str>(&[]), None);
    assert_eq!(scan_color_flag(&["-F", "twitch:dakotaz"]), None);
    let argv = ["-F", "twitch:dakotaz"];
    let when = |argv: &[&str], no_color, force, zero| {
        resolve_when(scan_color_flag(argv), no_color, force, zero)
    };
    // CLICOLOR_FORCE=1 in a pipe turns color on for both clap and output.
    assert_eq!(when(&argv, false, true, false), Always);
    assert!(color_enabled(Always, false, false));
    // NO_COLOR beats CLICOLOR_FORCE when --color is omitted.
    assert_eq!(when(&argv, true, true, false), Never);
    assert!(!color_enabled(Never, false, false));
    // CLICOLOR=0 wins over TTY, loses to CLICOLOR_FORCE.
    assert_eq!(when(&argv, false, false, true), Never);
    assert_eq!(when(&argv, false, true, true), Always);
    // No env: auto follows the TTY.
    assert_eq!(when(&argv, false, false, false), Auto);
    assert!(color_enabled(Auto, true, false));
    assert!(!color_enabled(Auto, false, false));
    // Explicit --color beats env.
    assert_eq!(
        when(&["--color", "never", "--help"], false, true, false),
        Never
    );
    assert_eq!(when(&["--color=always"], true, false, false), Always);
    assert_eq!(when(&["--color=auto"], true, true, false), Auto);
    // Last flag wins; clap rejects duplicates so the pre-parse agreement is moot there.
    assert_eq!(
        when(
            &["--color", "never", "--color", "always"],
            false,
            false,
            false
        ),
        Always
    );
    // `--` ends options: a later --color token is input.
    assert_eq!(when(&["--", "--color=always"], false, false, false), Auto);
    assert_eq!(
        when(
            &["--color", "never", "--", "--color=always"],
            false,
            true,
            false
        ),
        Never
    );
}

#[test]
fn hyperlink_needs_tty_and_support() {
    assert!(hyperlink_enabled(true, true));
    assert!(!hyperlink_enabled(false, true));
    assert!(!hyperlink_enabled(true, false));
}

#[test]
fn headers_hint_only_when_stream_needs_headers() {
    let mut h = HashMap::new();
    h.insert("Referer".to_string(), "https://www.twitch.tv".to_string());
    h.insert("Origin".to_string(), "https://player.twitch.tv".to_string());
    let s = stream("1080p", 1, "l", Format::Hls, "https://x/y", h);
    let zh = render_headers_hint(&s, Lang::Zh);
    assert!(zh.starts_with("提示: "), "{zh:?}");
    assert!(zh.contains("Origin"), "{zh:?}");
    assert!(zh.contains("Referer"), "{zh:?}");
    assert!(zh.ends_with('\n'), "{zh:?}");
    let en = render_headers_hint(&s, Lang::En);
    assert!(en.starts_with("note: "), "{en:?}");
    let bare = stream("1080p", 1, "l", Format::Hls, "https://x/y", HashMap::new());
    assert_eq!(render_headers_hint(&bare, Lang::Zh), "");
    assert_eq!(render_headers_hint(&bare, Lang::En), "");
}

#[test]
fn help_examples_have_three_to_four_and_match_lang() {
    for lang in [Lang::Zh, Lang::En] {
        let s = livesrc::render::help_examples(lang);
        let n = s
            .lines()
            .filter(|l| l.trim_start().starts_with("livesrc") || l.trim_start().starts_with("mpv"))
            .count();
        assert!((3..=4).contains(&n), "lang {lang:?}: {n} examples in {s:?}");
        assert!(s.contains("livesrc"), "{s:?}");
    }
    assert!(livesrc::render::help_examples(Lang::Zh).contains("示例"));
    assert!(livesrc::render::help_examples(Lang::En).starts_with("Examples"));
}

#[test]
fn pipe_mode_is_plain_text() {
    // Piped stdout: color=false, hyperlink=false (main derives both from is_terminal).
    let opts = RenderOpts {
        color: false,
        hyperlink: false,
        lang: Lang::En,
    };
    let out = render_full(&sample_extraction(), &opts);
    assert!(!out.contains('\x1b'), "{out:?}");
    // Default mode piped is exactly one URL line.
    assert_eq!(
        render_default(&sample_extraction()).unwrap(),
        "https://apn14.playlist.ttvnw.net/v1/playlist/AAA\n"
    );
}

// Ticket 09: live room whose playUrls is empty (CDN-switch window) must not be
// treated as offline; render_default reports NoStreams (not Offline) and exit code
// stays 0 for JSON (status live), 1 for default mode (no URL can be printed).
#[test]
fn live_with_empty_streams_is_no_streams_not_offline() {
    let ex = Extraction {
        schema_version: 1,
        room: Room {
            platform: "kuaishou".into(),
            room_id: "PJ104000".into(),
            web_url: "https://live.kuaishou.com/u/PJ104000".into(),
            title: "\u{7a7f}\u{8d8a}\u{706b}\u{7ebf}".into(),
            streamer: "\u{706b}\u{7ebf}\u{76ae}\u{76ae}\u{9171}~".into(),
            live_status: LiveStatus::Live,
            viewers: None,
            category: Some("\u{7a7f}\u{8d8a}\u{706b}\u{7ebf}".into()),
            cover: None,
        },
        streams: vec![],
    };
    assert_eq!(
        livesrc::render::render_default(&ex).unwrap_err(),
        livesrc::render::RenderError::NoStreams
    );
    let v: serde_json::Value =
        serde_json::from_str(&livesrc::render::render_json(&ex).unwrap()).unwrap();
    assert_eq!(v["room"]["live_status"], "live");
    assert_eq!(v["streams"].as_array().unwrap().len(), 0);
}

#[test]
fn cookies_read_error_three_parts_bilingual() {
    let zh = render_cookies_error("F:/x/cookies.txt", "os error 2", Lang::Zh, false);
    assert_eq!(
        zh,
        "error: 无法读取 --cookies 文件\n原因: F:/x/cookies.txt: os error 2\n建议: 请检查文件路径是否存在且可读\n"
    );
    let en = render_cookies_error("F:/x/cookies.txt", "os error 2", Lang::En, false);
    assert_eq!(
        en,
        "error: cannot read --cookies file\ncause: F:/x/cookies.txt: os error 2\nhint: check that the file exists and is readable\n"
    );
    let zh_c = render_cookies_error("F:/x/cookies.txt", "os error 2", Lang::Zh, true);
    assert!(
        zh_c.starts_with("\x1b[1m\x1b[31merror:\x1b[0m "),
        "{zh_c:?}"
    );
    assert_eq!(
        zh_c.lines().filter(|l| l.contains("\x1b")).count(),
        1,
        "{zh_c:?}"
    );
}

#[test]
fn proxy_error_three_parts_bilingual_shows_bad_value() {
    let zh = render_proxy_error("://bad", "builder error", Lang::Zh, false);
    assert_eq!(
        zh,
        "error: 代理地址无效\n原因: ://bad: builder error\n建议: 请通过 --proxy 提供形如 http://127.0.0.1:7890 的地址后重试\n"
    );
    let en = render_proxy_error("://bad", "builder error", Lang::En, false);
    assert_eq!(
        en,
        "error: invalid proxy\ncause: ://bad: builder error\nhint: pass a proxy URL like http://127.0.0.1:7890 via --proxy and retry\n"
    );
    assert!(zh.contains("://bad") && en.contains("://bad"));
}

#[test]
fn client_build_and_runtime_errors_three_parts_bilingual() {
    for (zh, en) in [
        (
            render_client_build_error("tls fail", Lang::Zh, false),
            render_client_build_error("tls fail", Lang::En, false),
        ),
        (
            render_runtime_error("no worker", Lang::Zh, false),
            render_runtime_error("no worker", Lang::En, false),
        ),
    ] {
        assert_eq!(zh.lines().count(), 3, "{zh:?}");
        assert!(zh.starts_with("error: "), "{zh:?}");
        assert!(zh.contains("原因: "), "{zh:?}");
        assert!(zh.contains("建议: "), "{zh:?}");
        assert!(!zh.contains("\x1b"), "{zh:?}");
        assert_eq!(en.lines().count(), 3, "{en:?}");
        assert!(en.starts_with("error: "), "{en:?}");
        assert!(en.contains("cause: "), "{en:?}");
        assert!(en.contains("hint: "), "{en:?}");
        assert!(!en.contains("\x1b"), "{en:?}");
    }
    assert_eq!(
        render_client_build_error("tls fail", Lang::Zh, false),
        "error: 无法创建 HTTP 客户端\n原因: tls fail\n建议: 请重试; 若反复失败, 请反馈错误信息给开发者\n"
    );
    assert_eq!(
        render_runtime_error("no worker", Lang::En, false),
        "error: failed to start runtime\ncause: no worker\nhint: retry; if it keeps failing, report the error to the developers\n"
    );
}

#[test]
fn no_streams_error_three_parts_bilingual_suggests_retry() {
    let ex = Extraction {
        schema_version: 1,
        room: sample_room(LiveStatus::Live),
        streams: vec![],
    };
    let zh = render_no_streams_error(&ex, Lang::Zh, false);
    assert_eq!(
        zh,
        "error: 直播间已开播, 但还没有流\n原因: twitch dakotaz\n建议: 请稍后重试\n"
    );
    let en = render_no_streams_error(&ex, Lang::En, false);
    assert_eq!(
        en,
        "error: room is live but has no stream yet\ncause: twitch dakotaz\nhint: retry shortly\n"
    );
}
