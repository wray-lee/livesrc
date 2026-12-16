# 01: 工程骨架 + Twitch 端到端打通

**What to build:** 用户执行 `livesrc https://www.twitch.tv/<频道>`，stdout 输出一条能直接交给 mpv 播放的 HLS 地址；加 `--json` 输出完整的解析结果；直播间未开播时退出码为 3。这一张票要搭好之后所有工单共用的骨架：Cargo workspace（核心库 livesrc-core 和命令行 livesrc，许可证 GPL-3.0-or-later）、领域类型（解析结果、直播间、流地址、清晰度、线路、封装格式，JSON 带 schema_version）、带错误类别的错误类型、会话上下文（可注入的传输层、时钟、随机源，不能有全局可变状态，以便将来在服务里并发调用）、真实网络和 fixture 回放两种传输层、HLS 主播放列表解析、平台 trait 和按域名分派。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

- [x] `livesrc <twitch 频道 URL>` 对在播频道输出一条 HLS URL，可以用 mpv 播放（手动验证一次，并在工单里记录）
- [x] `--json` 输出的直播间包含平台、房间号、标题、主播、开播状态，以及按清晰度排序的流地址列表，其中包括 source 和 audio_only
- [x] 未开播的频道：退出码为 3；`--json` 中开播状态为未开播，流地址列表为空
- [x] 退出码：0 成功，1 错误，2 用法错误，3 未开播
- [x] 核心库对外只公开一个解析入口和领域类型，平台实现不公开
- [x] 核心库的会话上下文满足 Send + Sync，并有测试证明可以在多个 tokio 任务中并发调用
- [x] Seam A 测试：用 fixture 回放覆盖 Twitch 的在播、未开播、频道不存在三种情况
- [x] HLS 主播放列表解析有单元测试，覆盖分辨率、码率、名称、audio_only
- [x] 有一个默认跳过的 Twitch 联网冒烟测试，频道名从环境变量读取
- [x] `cargo test` 和 `cargo clippy -- -D warnings` 全部通过

## Verification log

- 2026-12-16, release binary (gnu toolchain, CARGO_BUILD_JOBS=8): `target/release/livesrc.exe https://www.twitch.tv/dakotaz` -> exit 0, stdout one HLS variant URL (1002 chars).
- `ffprobe -v error -show_entries format=format_name -of default=noprint_wrappers=1 <url>` -> `format_name=hls`, exit 0.
- `livesrc https://www.twitch.tv/dakotaz --json` -> exit 0; room twitch/dakotaz/Dakotaz/live/Fortnite; 11 streams sorted by rank desc (1080p60 first, audio_only last, rank -1), all format hls.
- `livesrc https://www.twitch.tv/shroud` (offline) -> exit 3, stderr `error: room is offline (twitch shroud)`; `--json` -> exit 3, live_status offline, streams [].
- `livesrc` (no args) -> exit 2 (usage).
- Fixtures recorded with curl 2026-12-16 (dakotaz live / shroud offline / nonexistent channel); Set-Cookie stripped, placeholder session data removed; token user_ip zeroed; playback signatures left but expired. Stored under crates/livesrc-core/tests/fixtures/twitch/.
- Gates: cargo fmt --check clean, cargo clippy --all-targets -- -D warnings clean, cargo test green (5 Seam A + 5 Seam B + 2 HLS unit; 1 live smoke ignored by default).
