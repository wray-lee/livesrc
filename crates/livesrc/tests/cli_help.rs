//! Binary-level --help localisation: zh mode prints Chinese about, option
//! help and headings; en mode keeps the English text. Checked with color off
//! so the assertions are plain substrings.
use std::process::{Command, Output};

fn run_help(lang: &str) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_livesrc"));
    for k in ["NO_COLOR", "CLICOLOR", "CLICOLOR_FORCE", "LC_ALL"] {
        cmd.env_remove(k);
    }
    cmd.env("TERM", "dumb").env("LANG", lang);
    cmd.args(["--color=never", "--help"])
        .output()
        .expect("spawn livesrc")
}

#[test]
fn help_zh_is_fully_chinese_with_blank_line_before_examples() {
    let out = run_help("zh_CN.UTF-8");
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let s = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(s.contains("打印可播放的直播流地址"), "{s:?}");
    assert!(s.contains("用法"), "{s:?}");
    assert!(s.contains("参数"), "{s:?}");
    assert!(s.contains("选项"), "{s:?}");
    assert!(s.contains("显示全部清晰度"), "{s:?}");
    assert!(s.contains("输出完整结构化结果为 JSON"), "{s:?}");
    assert!(s.contains("代理地址"), "{s:?}");
    assert!(s.contains("打印帮助"), "{s:?}");
    assert!(s.contains("打印版本"), "{s:?}");
    assert!(!s.contains("Print help"), "{s:?}");
    assert!(!s.contains("Print version"), "{s:?}");
    assert!(s.contains("\n\n示例:"), "{s:?}");
    assert!(!s.contains("Usage"), "{s:?}");
    assert!(!s.contains("Arguments"), "{s:?}");
    assert!(!s.contains("Options"), "{s:?}");
    assert!(!s.contains("Print playable"), "{s:?}");
    assert!(!s.contains("\x1b"), "color=never must stay plain: {s:?}");
}

#[test]
fn help_en_keeps_english_with_blank_line_before_examples() {
    let out = run_help("en_US.UTF-8");
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let s = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(s.contains("Print playable live stream URLs"), "{s:?}");
    assert!(s.contains("Usage:"), "{s:?}");
    assert!(s.contains("Arguments:"), "{s:?}");
    assert!(s.contains("Options:"), "{s:?}");
    assert!(s.contains("Show all qualities"), "{s:?}");
    assert!(s.contains("Print help"), "{s:?}");
    assert!(s.contains("Print version"), "{s:?}");
    assert!(s.contains("\n\nExamples:"), "{s:?}");
    assert!(!s.contains("用法"), "{s:?}");
    assert!(!s.contains("\x1b"), "color=never must stay plain: {s:?}");
}

#[test]
fn help_zh_color_always_keeps_ansi_headings() {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_livesrc"));
    for k in ["NO_COLOR", "CLICOLOR", "CLICOLOR_FORCE", "LC_ALL"] {
        cmd.env_remove(k);
    }
    cmd.env("TERM", "xterm-256color").env("LANG", "zh_CN.UTF-8");
    let out = cmd
        .args(["--color=always", "--help"])
        .output()
        .expect("spawn livesrc");
    assert_eq!(out.status.code(), Some(0));
    let s = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        s.contains("\x1b"),
        "zh --help with --color=always lost ANSI: {s:?}"
    );
    assert!(s.contains("用法"), "{s:?}");
    assert!(!s.contains("Usage"), "{s:?}");
}
