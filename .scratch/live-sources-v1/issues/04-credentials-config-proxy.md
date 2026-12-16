# 04: 凭据、配置文件、代理、诊断日志、fixture 录制

**What to build:** 用户可以用 `--cookies <file>` 传入 Netscape 格式的 cookie 文件，或者在 config.toml 里按平台保存 cookie；cookie 只会发给对应平台的域名。用户可以用 `--proxy`、配置文件或环境变量设置代理。`-v` 时在 stderr 打出请求日志，其中凭据已打码。维护者可以用一个隐藏的录制开关，把真实响应（已去掉凭据）保存成 fixture。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** 01

**Status:** done

- [x] 能解析 Netscape cookie 文件，并按域名只发给对应平台
- [x] 没有配置文件时一切照常工作；配置文件在系统配置目录下的 livesrc/config.toml
- [x] 代理优先级：命令行高于配置文件，配置文件高于 HTTPS_PROXY 和 ALL_PROXY
- [x] `-v` 日志包含方法、URL、状态码、耗时；cookie、token、签名参数已打码（有测试）
- [x] 只对 429 和 5xx 做有限次退避重试
- [x] 录制开关写出的 fixture 中不含 Set-Cookie 和请求凭据（有测试）
- [x] 凭据无效或过期被识别后，报"凭据无效"错误类别

## Verification log

- 2026-12-17, release binary from worktree t04 (RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu CARGO_BUILD_JOBS=3 cargo build --release). Live rooms probed via GQL streams(first: 12): buster (355k viewers), kato_junichi0817, fps_shaka. Verified with buster.
- `livesrc twitch:buster` -> exit 0, one HLS URL (apn14.playlist.ttvnw.net, 1009 chars); stderr once: headers-needed hint (Origin, Referer) in zh.
- timeout 60 ffprobe -v error -headers "Referer: https://player.twitch.tv" -show_entries stream=codec_type,width,height -of compact <url> -> exit 0; stream|codec_type=video|width=1920|height=1080, audio present.
- `livesrc twitch:buster --json` -> exit 0; room twitch/buster/live; 6 streams [1080p60, 720p60, 480p30, 360p30, 160p30, audio_only]; top stream headers Referer/Origin https://player.twitch.tv.
- `livesrc twitch:buster -q 720p60` -> exit 0; ffprobe exit 0 (video 1920x1080: Twitch serves the source tier on ad-stitched HLS; -q 720 (resolution number) -> exit 1 NoMatch on this main-based branch because pick_quality exact-matches names only; resolution-number matching belongs to ticket 03 / integration and was not ported here).
- `livesrc twitch:buster --cookies <fake Netscape file with auth-token=fake-token-for-log-check-04> -v --json` -> exit 0; stderr -v log lines: `POST https://gql.twitch.tv/gql -> 200 283ms`, `POST https://gql.twitch.tv/gql -> 200 189ms`, `GET https://usher.ttvnw.net/api/v2/channel/hls/buster.m3u8?...&sig=***&token=***... -> 200 209ms`; grep found 0 occurrences of the fake token and 0 of "auth-token=" in stderr.
- `livesrc` (no args) -> exit 2. `livesrc --cookies Z:/missing.txt twitch:buster` -> exit 1 ("cannot read --cookies"). `LIVESRC_CONFIG=<missing> livesrc --help` -> exit 0 (missing config is fine).
- Anonymous-quality ceiling observed: Twitch anonymous yields 1080p60 (source) as top variant; 720p60/480p30/360p30/160p30/audio_only also present. No credential-gated tier on Twitch; the fake auth-token above did not change the ceiling (and did not 401).
- Gates: cargo fmt --check clean, cargo clippy --all-targets -- -D warnings clean, cargo test green (14 new Seam A credentials + 7 new CLI credentials; existing 12 Twitch Seam A, 25 Seam B, 5 Seam B selection, 3 cli_color, 2 HLS unit; 1 live smoke ignored).
- Merge notes: (1) Port Muse -F/--full, clap styles, --color, spinner, three-part errors, map CLI flags from integration/t02+t03 onto this branch (main had the ticket-01 skeleton CLI); keep build_selection(json || full, filter) wiring. (2) The ticket-03 resolution-number quality matching (720 -> 720p60) is not in this branch; merge will bring it. (3) Integration already has a "-v, --verbose (ticket 04)" placeholder flag; this branch wires it to TransportCtx. (4) ManagedTransport retries also cover transient NetworkUnreachable errors; replay "no fixture" errors are never retried.
