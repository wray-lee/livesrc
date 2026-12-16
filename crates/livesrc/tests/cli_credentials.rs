//! Seam B for ticket 04 CLI wiring: --cookies/--proxy/-v flags exist, missing
//! cookie file is a clean error, -v shows a redacted request log on stderr,
//! and config.toml is honoured when present but optional when absent.
use std::io::Write;
use std::process::Command;

fn run(args: &[&str], envs: &[(&str, &str)]) -> std::process::Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_livesrc"));
    for k in [
        "NO_COLOR",
        "CLICOLOR",
        "CLICOLOR_FORCE",
        "TERM",
        "LANG",
        "LC_ALL",
        "HTTPS_PROXY",
        "https_proxy",
        "ALL_PROXY",
        "all_proxy",
        "LIVESRC_CONFIG",
    ] {
        cmd.env_remove(k);
    }
    cmd.env("TERM", "xterm-256color")
        .env("LANG", "en_US.UTF-8")
        .env("NO_COLOR", "1");
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.args(args).output().expect("spawn livesrc")
}

fn tmpfile(name: &str, content: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join("livesrc-t04-tests");
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    let mut f = std::fs::File::create(&p).unwrap();
    f.write_all(content.as_bytes()).unwrap();
    p
}

#[test]
fn help_lists_cookies_proxy_and_verbose_flags() {
    let out = run(&["--help"], &[]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(s.contains("--cookies"), "help missing --cookies: {}", s);
    assert!(s.contains("--proxy"), "help missing --proxy: {}", s);
    assert!(s.contains("verbose"), "help missing -v: {}", s);
}

#[test]
fn missing_cookies_file_is_clean_error_exit_1() {
    let out = run(
        &[
            "--cookies",
            "Z:/no-such-cookies-file-04.txt",
            "twitch:dakotaz",
        ],
        &[],
    );
    assert_eq!(out.status.code(), Some(1));
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(err.contains("cannot read --cookies"), "stderr: {}", err);
}

#[test]
fn invalid_proxy_is_clean_error_exit_1() {
    // No network: proxy validation happens before any request.
    let out = run(&["--proxy", "not a url", "twitch:dakotaz"], &[]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn unknown_flag_is_usage_error_exit_2() {
    let out = run(&["--nope-04", "twitch:dakotaz"], &[]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn missing_config_keeps_cli_working() {
    let missing = std::env::temp_dir().join("livesrc-no-config-04.toml");
    let _ = std::fs::remove_file(&missing);
    let out = run(
        &["--help"],
        &[("LIVESRC_CONFIG", missing.to_str().unwrap())],
    );
    assert_eq!(out.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&out.stdout).contains("--cookies"));
}

#[test]
fn config_file_is_read_without_error() {
    let cfg = tmpfile("config-04.toml", "color = \"never\"\nproxy = \"http://127.0.0.1:9\"\n[credentials]\ntwitch = \"auth-token=config-token-value\"\n");
    let out = run(&["--help"], &[("LIVESRC_CONFIG", cfg.to_str().unwrap())]);
    assert_eq!(
        out.status.code(),
        Some(0),
        "stderr: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn verbose_flag_shows_redacted_request_log() {
    // Uses an offline room from the live fixture channel if reachable; when
    // the network is unavailable the log still shows the attempt error.
    // The key assertions (log present, credential absent) hold either way:
    // -v writes method/URL lines to stderr before/while the request runs.
    let cookies = tmpfile(
        "cookies-04.txt",
        ".twitch.tv\tTRUE\t/\tFALSE\t1893456000\tauth-token\tcli-secret-token-04\n",
    );
    let out = run(
        &[
            "twitch:dakotaz",
            "--cookies",
            cookies.to_str().unwrap(),
            "-v",
        ],
        &[],
    );
    let err = String::from_utf8_lossy(&out.stderr).to_string();
    let code = out.status.code().unwrap_or(-1);
    // exit 0 (live), 3 (offline) or 1 (network error) are all acceptable here;
    // what matters is the log went to stderr with credentials hidden.
    assert!(code == 0 || code == 1 || code == 3, "code {}", code);
    assert!(
        err.contains("gql.twitch.tv"),
        "expected request log, stderr: {}",
        err
    );
    assert!(
        !err.contains("cli-secret-token-04"),
        "credential leaked to stderr: {}",
        err
    );
    assert!(!err.contains("auth-token="), "auth-token leaked: {}", err);
}
