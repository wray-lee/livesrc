//! Seam B for ticket 03: filter flags feed Selection::One in default mode and
//! Selection::All for --json/-F; one picked stream renders as a single URL line.
use livesrc_core::{Extraction, Filter, Format, LiveStatus, Quality, Room, Selection, Stream};
use std::collections::HashMap;
use std::process::Command;

fn room() -> Room {
    Room {
        platform: "huya".into(),
        room_id: "660000".into(),
        web_url: "https://www.huya.com/660000".into(),
        title: "t".into(),
        streamer: "s".into(),
        live_status: LiveStatus::Live,
        viewers: None,
        category: None,
        cover: None,
    }
}

fn stream(name: &str, rank: i64, line: &str, format: Format, url: &str) -> Stream {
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
        headers: HashMap::new(),
    }
}

#[test]
fn default_mode_uses_selection_one_and_full_json_uses_all() {
    let filter = Filter {
        quality: Some("720".into()),
        line: Some("TX".into()),
        format: Some(Format::Flv),
    };
    assert_eq!(
        livesrc::build_selection(false, filter.clone()),
        Selection::One(filter.clone())
    );
    assert_eq!(livesrc::build_selection(true, filter), Selection::All);
}

#[test]
fn render_default_prints_the_single_filtered_url() {
    let ex = Extraction {
        schema_version: 1,
        room: room(),
        streams: vec![stream(
            "720p",
            720000,
            "TX",
            Format::Flv,
            "https://tx.example/660000.flv?ratio=500",
        )],
    };
    assert_eq!(
        livesrc::render::render_default(&ex).unwrap(),
        "https://tx.example/660000.flv?ratio=500\n"
    );
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_livesrc"))
        .args(args)
        .env("NO_COLOR", "1")
        .env("LANG", "en_US.UTF-8")
        .output()
        .expect("spawn livesrc")
}

#[test]
fn cli_help_lists_filter_flags() {
    let out = run(&["--help"]);
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8_lossy(&out.stdout);
    for flag in ["-q", "--quality", "--line", "--format"] {
        assert!(text.contains(flag), "missing {flag} in help:\n{text}");
    }
}

#[test]
fn cli_rejects_unknown_format_as_usage_error() {
    let out = run(&["--format", "mp4", "twitch:dakotaz"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}

#[test]
fn cli_quality_without_value_is_usage_error() {
    let out = run(&["-q"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(out.stdout.is_empty());
}
