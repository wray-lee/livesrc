<p align="center">
  <img src="assets/icon.png" width="128" height="128" alt="livesrc 图标">
</p>

<h1 align="center">livesrc</h1>

<p align="center">用一条命令拿到直播间的真实流地址，交给 mpv、PotPlayer、VLC、ffmpeg 或你自己的脚本。</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg" alt="License: GPL-3.0-or-later"></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/rust-stable-orange.svg" alt="Rust stable"></a>
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.ja.md">日本語</a> · <b>简体中文</b></p>

```console
$ livesrc https://www.huya.com/660000
https://al-game.flv.huya.com/src/...imgplus.flv?wsSecret=...

$ mpv $(livesrc https://live.bilibili.com/545068)
```

livesrc 是单个可执行文件，用 Rust 编写，所有平台签名都用 Rust 重新实现，不依赖 Python、Node.js 或内嵌 JS 引擎。不登录也能用；提供 cookie 后可以拿到登录才开放的清晰度。

## 支持的平台

| 平台 | 可以输入 | 封装格式 |
|---|---|---|
| 哔哩哔哩 | `live.bilibili.com/<房间号>`，包括短号；`b23.tv` 短链 | FLV、HLS |
| 斗鱼 | `douyu.com/<房间号>`，包括靓号 | FLV |
| 虎牙 | `huya.com/<房间号或别名>` | FLV、HLS，全部 CDN 线路 |
| 抖音 | `live.douyin.com/<房间号>`；`v.douyin.com` 短链；App 里"分享"复制出的整段文字 | FLV、HLS |
| 快手 | `live.kuaishou.com/u/<用户>`；`v.kuaishou.com` 短链 | FLV、HLS |
| YouTube | `watch?v=`、`youtu.be`、`/@handle`、`/@handle/live`、`/channel/<id>/live` | HLS，按清晰度拆分 |
| Twitch | `twitch.tv/<频道>` | HLS，包括各分辨率档位和 audio_only |
| Kick | `kick.com/<频道>` | HLS，按清晰度拆分 |

所有平台都支持 `平台:房间号` 简写，例如 `huya:660000`、`twitch:dakotaz`。平台名用上表各平台的英文 id：`bilibili`、`douyu`、`huya`、`douyin`、`kuaishou`、`youtube`、`twitch`、`kick`。纯数字不会被猜测成任何平台。

## 安装

从 [Releases](https://github.com/wray-lee/livesrc/releases/latest) 下载对应系统的压缩包，解压后把 `livesrc`（Windows 上是 `livesrc.exe`）放到 `PATH` 里的目录。预编译版本覆盖 Windows x64、Linux x64 和 arm64（musl 静态链接）、macOS Apple Silicon 和 Intel。macOS 版本没有签名，如果被 Gatekeeper 拦截，运行 `xattr -d com.apple.quarantine livesrc`。

从源码编译：先安装 [Rust](https://www.rust-lang.org/tools/install) stable 工具链，然后：

```sh
cargo install --git https://github.com/wray-lee/livesrc livesrc
```

或者克隆仓库后编译：

```sh
git clone https://github.com/wray-lee/livesrc
cd livesrc
cargo build --release
# 可执行文件在 target/release/livesrc
```

## 用法

```text
livesrc <输入> [-F | --json] [-q 清晰度] [--line 线路] [--format flv|hls]
               [--cookies 文件] [--proxy URL] [--color auto|always|never] [-v]
```

### 默认：输出一条地址

不加参数时，stdout 只有一行流地址，方便直接嵌进命令里。livesrc 会选最高清晰度；同一清晰度下优先 FLV（Twitch、YouTube、Kick 只有 HLS）；线路用平台推荐的第一条。

```sh
mpv $(livesrc https://www.douyu.com/24422)
ffmpeg -i "$(livesrc huya:660000)" -c copy out.flv
```

如果这条流需要特定请求头才能播放，livesrc 会在 stderr 提示一次，stdout 不受影响。

### `-F`：查看全部清晰度和线路

```console
$ livesrc -F huya:660000
● 开播 huya 660000
标题 【预告】29日4点 S16瑞士轮第五日
主播 虎牙英雄联盟赛事
分区 英雄联盟  观众 19.2万
房间 https://www.huya.com/660000

线路说明: 每组第一行为 FLV (.flv), 第二行为 HLS (.m3u8)

2K
  AL
    https://al-game.flv.huya.com/src/...imgplus.flv?wsSecret=...&ratio=14000
    https://al.hls.huya.com/src/...imgplus.m3u8?wsSecret=...&ratio=14000
  TX
    https://tx.flv.huya.com/src/...imgplus.flv?wsSecret=...&ratio=14000
    https://tx.hls.huya.com/src/...imgplus.m3u8?wsSecret=...&ratio=14000

蓝光10M
  AL
    ...
```

上面是节选，URL 中间部分已省略。实际输出里每条 URL 完整地独占一行，不截断，也不插入颜色代码，可以直接复制。在终端里，开播标记有颜色，清晰度名加粗；在支持超链接的终端（Windows Terminal、VS Code 等）里，房间号可以点击打开网页。

### `--json`：给脚本用

```console
$ livesrc --json huya:660000
{
  "schema_version": 1,
  "room": {
    "platform": "huya",
    "room_id": "660000",
    "web_url": "https://www.huya.com/660000",
    "title": "【预告】29日4点 S16瑞士轮第五日",
    "streamer": "虎牙英雄联盟赛事",
    "live_status": "live",
    "viewers": 191570,
    "category": "英雄联盟",
    "cover": "https://..."
  },
  "streams": [
    {
      "quality": { "name": "2K", "rank": 14000, "bitrate_bps": 14000000 },
      "line": "AL",
      "format": "flv",
      "url": "https://al-game.flv.huya.com/src/...",
      "headers": {
        "User-Agent": "Mozilla/5.0 ...",
        "Referer": "https://www.huya.com/",
        "Origin": "https://www.huya.com"
      }
    }
  ]
}
```

- `schema_version` 在结构变化时递增，脚本可以用它检查兼容性。
- `streams` 按清晰度从高到低排列。
- `headers` 是播放这条流需要带的请求头，可能为空。
- `live_status` 是 `live`、`offline` 或 `rerun`（斗鱼轮播、录播重放）。

把请求头交给 mpv（需要 [jq](https://jqlang.org/)）：

```sh
s=$(livesrc --json huya:660000 | jq -c '.streams[0]')
mpv --referrer="$(jq -r '.headers.Referer // empty' <<<"$s")" \
    --user-agent="$(jq -r '.headers["User-Agent"] // empty' <<<"$s")" \
    "$(jq -r .url <<<"$s")"
```

### 筛选

| 参数 | 作用 |
|---|---|
| `-q, --quality` | `best`、`worst`、平台原始名称（如 `原画`、`1080p60`），或分辨率数字（`720` 匹配 `720p` 和 `720p60`） |
| `--line` | 线路名，用 `-F` 里显示的名字，如 `TX` |
| `--format` | `flv` 或 `hls` |

只给 `-q` 时，线路和格式按默认规则自动选。要求的清晰度不存在时，livesrc 会报错，不会悄悄换成别的。哔哩哔哩、斗鱼、Twitch 和 Kick 会在错误里列出可用的清晰度，其它平台请用 `-F` 查看。

```sh
livesrc -q 720 https://www.twitch.tv/dakotaz
livesrc -q worst --format hls huya:660000
```

### 退出码

| 退出码 | 含义 |
|---|---|
| 0 | 成功 |
| 1 | 错误（网络、风控、房间不存在、平台接口变化等） |
| 2 | 参数用法错误 |
| 3 | 未开播，或者只是轮播、录播重放 |

```sh
if url=$(livesrc huya:660000); then mpv "$url"; elif [ $? -eq 3 ]; then echo "还没开播"; fi
```

## 错误提示

错误分三段写到 stderr：错误、原因、建议。

```console
$ livesrc https://example.com/x
error: 不支持的输入
原因: unsupported input: unrecognized live-room URL: https://example.com/x (supported platforms: twitch, huya, douyu, bilibili, kuaishou, douyin, youtube, kick)
建议: 请提供直播间 URL 或形如 huya:660000 的简写
```

遇到解析失败时，加 `-v` 重跑一次。stderr 上会列出每个请求的方法、URL、状态码和耗时，cookie 和 token 已打码，可以直接贴到 issue 里。

## Cookie、代理和配置文件

### Cookie

有些清晰度要登录才能拿到。用浏览器扩展导出 Netscape 格式的 cookie 文件（和 yt-dlp 的 `--cookies` 是同一种格式），然后：

```sh
livesrc --cookies cookies.txt https://live.bilibili.com/545068
```

每个平台只会收到它自己域名下的 cookie，B 站的登录态不会被发给斗鱼。斗鱼只发送 `acf_*` 和 `dy_did`。

> [!WARNING]
> cookie 文件等同于你的登录凭据。不要把它放进 git 仓库，也不要贴到 issue 里。

### 代理

在国内访问 YouTube、Twitch、Kick 需要代理。优先级从高到低：

1. `--proxy http://127.0.0.1:7890`
2. 配置文件里的 `proxy`
3. 环境变量 `HTTPS_PROXY`，然后是 `ALL_PROXY`

### 配置文件

查找顺序（取第一个存在的文件）：

| 优先级 | 路径 |
|---|---|
| 1 | 环境变量 `LIVESRC_CONFIG`（直接指定路径，不 fallback） |
| 2 | `$XDG_CONFIG_HOME/livesrc/config.toml` |
| 3 | `~/.config/livesrc/config.toml`（读 `HOME`，Windows 上未设置时读 `USERPROFILE`） |
| 4 | `%APPDATA%\livesrc\config.toml`（Windows） |

没有配置文件时一切照常工作。

仓库根目录的 [`config.example.toml`](config.example.toml) 列出了所有支持的配置项，每项都带说明，并且全部注释掉了。把它复制到上面的路径，再去掉需要的那几行前面的注释：

```sh
# Linux、macOS
mkdir -p ~/.config/livesrc && cp config.example.toml ~/.config/livesrc/config.toml
```

```powershell
# Windows（PowerShell）
New-Item -ItemType Directory -Force "$env:APPDATA\livesrc" | Out-Null
Copy-Item config.example.toml "$env:APPDATA\livesrc\config.toml"
```

常用的几项如下：

```toml
proxy = "http://127.0.0.1:7890"
format = "hls"      # 默认封装格式偏好：flv 或 hls
color = "auto"      # auto、always、never

[cookies]
# 每个平台一行，值就是浏览器请求头里的 Cookie 字符串
bilibili = "SESSDATA=...; bili_jct=..."
douyin = "sessionid=..."
```

命令行的 `--cookies` 会覆盖配置文件里同一平台的 cookie。

### 语言和颜色

- `LC_ALL` 或 `LANG` 以 `en` 开头时界面是英文，其它情况是中文。
- stdout 不是终端时（管道、重定向）自动输出纯文本，不带颜色和控制字符。
- 颜色由 `--color` 决定；没给时依次看 `NO_COLOR`、`CLICOLOR_FORCE`、`CLICOLOR=0` 环境变量，最后看配置文件。
- spinner 和提示只写 stderr，stdout 永远只有数据。

## 已知限制

- 快手、抖音对同一 IP 的请求频率很敏感，短时间内反复请求会被暂时限流，livesrc 会提示"被风控"。等几分钟再试。
- 登录后拿更高清晰度的功能已经实现，但还没有用真实账号完整实测。
- 虎牙没有实现 WUP `getCdnTokenInfoEx` 接口，目前用网页数据重算 anti-code；也没有处理 4K 档位需要的 `dMod` 参数，4K 地址可能播不了。
- 参数写错时 clap 输出的用法提示还是英文。
- YouTube 依赖 ANDROID 客户端接口。如果 YouTube 收紧 PO token，可能会失效，届时会报"平台接口可能已变更"。

## 计划中

v2 计划加入：

- Web 前端，可以在网页里播放并叠加弹幕
- 一键跳转 mpv、PotPlayer 等播放器
- 发行版分为纯命令行版和带前端的 full 版，full 版提供 Docker 镜像

## 作为库使用

`crates/livesrc-core` 是和界面无关的核心库，公开入口只有一个异步函数 `livesrc_core::extract(session, input, selection)`，返回上面 JSON 对应的 `Extraction` 类型。目前没有发布到 crates.io，可以用 git 依赖引用。调用方式可以参考 `crates/livesrc/src/main.rs`。

## 开发

```sh
cargo test                      # 离线测试，用录制好的平台响应回放
cargo clippy --all-targets -- -D warnings
```

每个平台还有一个默认跳过的联网冒烟测试，房间号通过环境变量传入：

```sh
LIVESRC_HUYA_ROOM=660000 cargo test -p livesrc-core --test smoke_huya -- --ignored
```

可用的变量：`LIVESRC_BILIBILI_ROOM`、`LIVESRC_DOUYU_ROOM`、`LIVESRC_HUYA_ROOM`、`LIVESRC_DOUYIN_ROOM`、`LIVESRC_KUAISHOU_ROOM`、`LIVESRC_YOUTUBE_ROOM`、`LIVESRC_TWITCH_CHANNEL`、`LIVESRC_KICK_CHANNEL`。

设计文档：

- [GLOSSARY.md](GLOSSARY.md)：术语表
- [docs/spec/v1-live-sources.md](docs/spec/v1-live-sources.md)：v1 规格
- [docs/adr/](docs/adr/)：架构决策记录

在 Windows 上，如果 Git Bash 的 `/usr/bin/link` 挡住了 MSVC 的 `link.exe`，可以改用 GNU 工具链：`RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu cargo build --release`。

提交测试数据（fixture）前，请确认里面没有真实的 cookie、token、IP 或设备 ID。

## 致谢

各平台的接口和签名参考了这些项目：

- [dart_simple_live](https://github.com/June6699/dart_simple_live)（GPL-3.0）
- [yt-dlp](https://github.com/yt-dlp/yt-dlp)（Unlicense）
- [streamlink](https://github.com/streamlink/streamlink)（BSD-2-Clause）
- [streamget](https://github.com/ihmily/streamget)（MIT）
- [biliup](https://github.com/biliup/biliup)（MIT）

## 免责声明

本项目只解析公开可访问的直播流地址，不绕过付费、DRM 或地区限制。请遵守各平台的用户协议，仅用于个人观看。

## 许可证

[GPL-3.0-or-later](LICENSE)
