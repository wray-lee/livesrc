# 02: 终端界面：-F、颜色、spinner、错误文案、中英文、帮助

**What to build:** 用户在终端里运行 `livesrc -F <url>`，看到排版好的房间信息头，下面按清晰度分组、每组按线路列出全部流地址；请求过程中 stderr 上有 spinner；出错时看到"错误、原因、建议"三段式提示；`--help` 带配色，末尾附示例。输出到管道时自动变成纯文本。界面默认中文，LANG 以 en 开头时显示英文。效果图参考 .scratch/research/cli-ui.md 第 7 节。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** 01

**Status:** ready-for-agent

- [x] `-F` 的排版：开播标记是唯一的强调色；清晰度名加粗；线路名暗色；每条 URL 独占一行，不截断，不加颜色
- [x] 在支持超链接的终端里，房间号是 OSC 8 链接；不支持的终端以及管道模式下输出纯文本
- [x] 信息头里中文字段按显示宽度对齐
- [x] 颜色的决定只做一次：`--color` 高于 NO_COLOR 和 CLICOLOR，再高于 TTY 检测；同一个结果同时交给 clap 和输出流
- [x] spinner 只写 stderr，完成后自动清除；不是 TTY 时完全不出现
- [x] 每个错误类别都有中英文的三段式文案；网络不可达时建议设置代理；平台接口已变更时提示用 `-v` 收集信息并反馈
- [x] 默认模式下，如果选中的流需要请求头，在 stderr 用暗色提示一次
- [x] `--help` 带配色，末尾附 3 到 4 条示例
- [x] Seam B 测试：用期望文本对比默认模式、`-F`、`--json`、各类错误、中英文、管道模式
- [x] 不引入表格 crate，也不引入第二套颜色库

## Verification log

- 2026-12-16, release binary from worktree t02 (gnu toolchain, CARGO_BUILD_JOBS=3): one 1002-char HLS URL for twitch dakotaz, exit 0; stderr once: headers-needed hint (Origin, Referer). Probed xqc/hasanabi/pokimane/shroud offline (exit 3, three-part offline notice).
- ffprobe with Referer/Origin headers on the chosen URL: audio stream + video 1920x1080, exit 0. Anonymous ceiling on Twitch here: 1080p60 source via usher; no lower anonymous cap observed.
- livesrc -F twitch dakotaz: exit 0; LIVE badge header, title/streamer/category/room rows, then every quality grouped by quality with line and one full URL per line. Piped output has no ESC sequences.
- livesrc --json: exit 0 with schema_version 1, streams sorted; offline channel gives exit 3, live_status offline, empty streams.
- --help piped: plain text with 4 example lines (zh default). --color=always --help: red bold headings, dim placeholders, examples appended. LANG=en_US.UTF-8: Examples block. NO_COLOR=1: plain.
- No args: exit 2. Unknown shorthand huya:660000: exit 1, three-part unsupported-input with supported=twitch. LANG=en offline: English three-part, exit 3.
- --color never -F piped: zero ESC bytes. Spinner is indicatif on stderr for non-JSON runs (hidden on non-TTY; pipe captures show no residue).
- Review rework (2026-12-16), release binary rebuilt from worktree t02, piped stdout/stderr, env cleaned per run:
  - Color matrix: `--help` default plain (0 ESC); `CLICOLOR_FORCE=1 --help` 59 ESC; `CLICOLOR=0 CLICOLOR_FORCE=1 --help` 59 ESC; `NO_COLOR=1 CLICOLOR_FORCE=1 --help` plain; `--color never` with `CLICOLOR_FORCE=1` plain; `--color always` with `NO_COLOR=1` 59 ESC. Error path (`12345`): default plain; `CLICOLOR_FORCE=1` 3 ESC; `--color always` with `NO_COLOR=1` 3 ESC; `--color never` with `CLICOLOR_FORCE=1` plain; `-- --color=always` plain (option terminator honoured). `-F twitch:dakotaz`: default plain, `CLICOLOR_FORCE=1` 47 ESC, `NO_COLOR=1 CLICOLOR_FORCE=1` plain. clap and output streams now agree.
  - `-F twitch:dakotaz` live: exit 0, Room row prints `https://www.twitch.tv/dakotaz` as plain text (only the header room id carries OSC 8); 1002-char HLS URL replayed through ffprobe with `Referer: https://www.twitch.tv/` + `Origin: https://player.twitch.tv/` (batch file passing the URL via delayed expansion; MSYS argv mangles long signed URLs): audio + video 1920x1080, exit 0. Anonymous ceiling: 1080p60 / 1080p60-portrait via usher, no lower cap.
- Gates: cargo fmt --check clean, cargo clippy --all-targets -D warnings clean, cargo test green (cli_color 3, Seam B 24, Seam A 12, HLS unit 2; 1 live smoke ignored).
