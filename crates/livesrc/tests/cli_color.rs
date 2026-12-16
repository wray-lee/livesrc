//! End-to-end color decision for the binary: one resolved choice feeds clap help/errors
//! and the output streams alike. Piped stdout/stderr (not a TTY), so only an explicit
//! flag or env var can turn ANSI on.
use std::process::{Command, Output};

fn run(args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_livesrc"));
    for k in [
        "NO_COLOR",
        "CLICOLOR",
        "CLICOLOR_FORCE",
        "TERM",
        "LANG",
        "LC_ALL",
    ] {
        cmd.env_remove(k);
    }
    cmd.env("TERM", "xterm-256color").env("LANG", "en_US.UTF-8");
    for (k, v) in envs {
        cmd.env(k, v);
    }
    cmd.args(args).output().expect("spawn livesrc")
}

fn has_ansi(bytes: &[u8]) -> bool {
    bytes.contains(&0x1b)
}

// Every case finishes before any network I/O: --help (clap -> stdout, exit 0),
// --nope (clap error -> stderr, exit 2), 12345 (UnsupportedInput -> stderr, exit 1).
const CASES: [(&[&str], i32, bool); 3] = [
    (&["--help"], 0, true),
    (&["--nope"], 2, false),
    (&["12345"], 1, false),
];

#[test]
fn env_and_tty_precedence_agree_between_clap_and_output() {
    for (args, code, ok) in CASES {
        let (envs, color) = (&[("NO_COLOR", "1"), ("CLICOLOR_FORCE", "1")][..], false);
        let out = run(args, envs);
        assert_eq!(out.status.code(), Some(code), "{args:?}");
        assert_eq!(
            has_ansi(&out.stdout),
            ok && color,
            "stdout: {args:?} {envs:?}"
        );
        assert_eq!(
            has_ansi(&out.stderr),
            !ok && color,
            "stderr: {args:?} {envs:?}"
        );

        for (envs, color) in [
            (&[("CLICOLOR_FORCE", "1")][..], true),
            (&[("CLICOLOR_FORCE", "1"), ("CLICOLOR", "0")][..], true),
            (&[("CLICOLOR", "0")][..], false),
            (&[][..], false),
        ] {
            let out = run(args, envs);
            assert_eq!(out.status.code(), Some(code), "{args:?}");
            assert_eq!(
                has_ansi(&out.stdout),
                ok && color,
                "stdout: {args:?} {envs:?}"
            );
            assert_eq!(
                has_ansi(&out.stderr),
                !ok && color,
                "stderr: {args:?} {envs:?}"
            );
        }
    }
}

#[test]
fn color_flag_overrides_env_for_clap_and_output() {
    // Omitted --color means auto, not an explicit choice.
    let out = run(&["--help"], &[("NO_COLOR", "1")]);
    assert!(
        !has_ansi(&out.stdout),
        "--color default acted like an explicit flag"
    );
    let out = run(&["--color", "never", "--help"], &[("CLICOLOR_FORCE", "1")]);
    assert!(
        !has_ansi(&out.stdout),
        "--color never lost to CLICOLOR_FORCE"
    );
    let out = run(&["--color=always", "12345"], &[("NO_COLOR", "1")]);
    assert_eq!(out.status.code(), Some(1));
    assert!(has_ansi(&out.stderr), "--color always lost to NO_COLOR");
}

#[test]
fn color_flag_after_end_of_options_is_input_not_flag() {
    // "--" ends options: --color=always is the input; piped error stays plain.
    let out = run(&["--", "--color=always"], &[]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        !has_ansi(&out.stderr),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
