# 03: 输入识别与流筛选

**What to build:** 用户可以直接粘贴抖音的整段分享文字、b23.tv 这类短链、`huya:660000` 这种简写，或者 YouTube 的 /@handle 链接，livesrc 都能识别出平台和直播间；用户可以用 `-q`、`--line`、`--format` 精确选出一条流地址，要求的清晰度不存在时会收到提示和可用清晰度的列表。识别和筛选都在核心库里实现，平台工单只需要声明本平台的域名和短链域名。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** 01

**Status:** done

- [x] 能从任意文本中提取第一个 URL 并识别平台
- [x] 能跟随短链跳转（有次数上限），然后再识别平台
- [x] 支持 `平台:房间号` 简写；平台名大小写不敏感；纯数字输入报"不支持的输入"
- [x] `-q` 的匹配顺序：best 或 worst、完全等于原始名称、等于分辨率数字（720 匹配 720p 和 720p60）
- [x] 自动挑选：清晰度取最高；国内平台优先 FLV；线路取平台推荐的第一条
- [x] 清晰度、线路或格式不存在时报错，并列出当前可用的取值
- [x] 只要一条流时，选择条件会传给平台，由平台决定少发哪些请求
- [x] Seam A 测试覆盖：分享文字、短链、简写、各种筛选组合、取值不存在


## Verification log

- 2026-12-16, release binary in worktree t03 (`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu CARGO_BUILD_JOBS=3 cargo build --release`). Only Twitch is registered on this branch (main = ticket 01 skeleton), so live checks used Twitch; other platforms' input domains/short links are covered by unit/Seam A tests and will be registered by their own tickets.
- Live room found via GQL `streams(first: 10)`: `strogo` (148k viewers, Just Chatting), plus `buster`, `kato_junichi0817`.
- `livesrc twitch:strogo` -> exit 0, one HLS URL (apn14.playlist.ttvnw.net, 998 chars).
- `timeout 60 ffprobe -v error -show_entries stream=codec_type,width,height -of compact <url>` -> exit 0; `stream|codec_type=video|width=1920|height=1080`, audio + data streams present.
- `livesrc twitch:strogo -q 720` -> exit 0; ffprobe with `-headers "Referer: https://player.twitch.tv"` shows video 1920x1080 (Twitch serves the source tier on ad-stitched HLS; `-q 480` -> 852x480, confirming the picked variant differs). `-q 1080` -> 1920x1080.
- `livesrc "【测试】来看看直播 https://www.twitch.tv/strogo 快来"` (URL glued to CJK share text, no spaces) -> exit 0, HLS URL.
- `livesrc https://is.gd/Fbenvn` (real short link created via is.gd pointing to twitch.tv/strogo) -> exit 0, following the 301 and resolving Twitch. Short link to offline room `https://is.gd/fvaJ9e` (-> twitch.tv/dakotaz) -> exit 3 offline.
- `livesrc "Twitch:strogo" -q best --format hls` -> exit 0. `livesrc twitch:strogo --line nope` -> exit 1 with `no matching stream ... available qualities: [1080p60, 720p60, 480p30, 360p30, 160p30, audio_only]; lines: [apn14.playlist.ttvnw.net]; formats: [hls]`. `livesrc twitch:strogo -q 720 --format flv` -> exit 1 listing formats: [hls]. `livesrc twitch:strogo -q 4K` -> exit 1 listing the 6 available qualities.
- `livesrc twitch:strogo --json` -> exit 0; 6 streams sorted 1080p60..audio_only, format hls. `livesrc twitch:strogo --line <line from json>` -> exit 0.
- `livesrc twitch:dakotaz -q 720` (offline) -> exit 3, no NoMatch error. `livesrc 660000` (bare digits) -> exit 1 unsupported input. `livesrc huya:660000` -> exit 1 unsupported platform, supported: twitch. `livesrc --format mp4 twitch:strogo` -> exit 2 usage error. `livesrc -q` -> exit 2.
- Anonymous-quality ceiling observed: Twitch anonymous (no auth-token) yields 1080p60 (source) as the top variant; 720p60, 480p30, 360p30, 160p30 and audio_only also present. No credential-gated tier on Twitch.
- Fixtures for short links recorded 2026-12-16 with curl (is.gd 301 -> twitch.tv/dakotaz; httpbingo 302 -> /get), Set-Cookie stripped; stored under crates/livesrc-core/tests/fixtures/input/.
- Gates: `cargo fmt --check` clean, `cargo clippy --all-targets -- -D warnings` clean, `cargo test` green (24 new Seam A input/selection + 5 new Seam B selection; existing 12 Twitch Seam A, 6 Seam B, 2 HLS unit, 1 live smoke ignored).
- Merge note: ticket 02 adds `-F/--full`; wire its `full` flag into `livesrc::build_selection(json || full, filter)` so `-F` uses `Selection::All`. Platform tickets call `Filter::select(streams, platform, room)` (or `apply_filter` + own NoMatch) so unavailable quality/line/format errors list available values.
