<p align="center">
  <img src="assets/icon.png" width="128" height="128" alt="livesrc icon">
</p>

<h1 align="center">livesrc</h1>

<p align="center">Get the real stream URL of a live room with one command, then hand it to mpv, PotPlayer, VLC, ffmpeg, or your own script.</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg" alt="License: GPL-3.0-or-later"></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/rust-stable-orange.svg" alt="Rust stable"></a>
</p>

<p align="center"><b>English</b> · <a href="README.ja.md">日本語</a> · <a href="README.zh-CN.md">简体中文</a></p>

```console
$ livesrc https://www.huya.com/660000
https://al-game.flv.huya.com/src/...imgplus.flv?wsSecret=...

$ mpv $(livesrc https://live.bilibili.com/545068)
```

livesrc is a single executable written in Rust. Every platform signature is reimplemented in Rust, with no dependency on Python, Node.js, or an embedded JS engine. It works without logging in; with a cookie, you also get the qualities that are only available to logged-in users.

## Supported platforms

| Platform | Accepted input | Container formats |
|---|---|---|
| Bilibili | `live.bilibili.com/<room id>`, including short ids; `b23.tv` short links | FLV, HLS |
| Douyu | `douyu.com/<room id>`, including vanity ids | FLV |
| Huya | `huya.com/<room id or alias>` | FLV, HLS, all CDN lines |
| Douyin | `live.douyin.com/<room id>`; `v.douyin.com` short links; the entire share text copied from the app's "Share" button | FLV, HLS |
| Kuaishou | `live.kuaishou.com/u/<user>`; `v.kuaishou.com` short links | FLV, HLS |
| YouTube | `watch?v=`, `youtu.be`, `/@handle`, `/@handle/live`, `/channel/<id>/live` | HLS, split by quality |
| Twitch | `twitch.tv/<channel>` | HLS, including each resolution tier and audio_only |
| Kick | `kick.com/<channel>` | HLS, split by quality |

All platforms accept the `platform:room` shorthand, for example `huya:660000` or `twitch:dakotaz`. The platform name is the English id: `bilibili`, `douyu`, `huya`, `douyin`, `kuaishou`, `youtube`, `twitch`, `kick`. livesrc never guesses a platform from a bare number.

## Installation

Download the archive for your system from [Releases](https://github.com/wray-lee/livesrc/releases/latest), extract it, and put `livesrc` (`livesrc.exe` on Windows) somewhere on your `PATH`. Prebuilt binaries cover Windows x64, Linux x64 and arm64 (static musl), and macOS Apple Silicon and Intel. The macOS binaries are not signed; if Gatekeeper blocks one, run `xattr -d com.apple.quarantine livesrc`.

To build from source, install the [Rust](https://www.rust-lang.org/tools/install) stable toolchain, then:

```sh
cargo install --git https://github.com/wray-lee/livesrc livesrc
```

Or clone the repository and build:

```sh
git clone https://github.com/wray-lee/livesrc
cd livesrc
cargo build --release
# the executable is at target/release/livesrc
```

## Usage

```text
livesrc <input> [-F | --json] [-q quality] [--line line] [--format flv|hls]
                [--cookies file] [--proxy URL] [--color auto|always|never] [-v]
```

### Default: print one URL

With no options, stdout contains only the stream URL on a single line, so it can be embedded directly in a command. livesrc picks the highest quality; for the same quality it prefers FLV (Twitch, YouTube, and Kick only have HLS), and it uses the first line recommended by the platform.

```sh
mpv $(livesrc https://www.douyu.com/24422)
ffmpeg -i "$(livesrc huya:660000)" -c copy out.flv
```

If the stream needs specific request headers to play, livesrc prints a note to stderr once, such as `note: this stream needs request headers (Origin, Referer, User-Agent), set them in your player`; stdout is not affected.

### `-F`: list all qualities and lines

```console
$ livesrc -F huya:660000
● LIVE huya 660000
Title    【预告】29日4点 S16瑞士轮第五日
Streamer 虎牙英雄联盟赛事
Category 英雄联盟  viewers 194312
Room     https://www.huya.com/660000

legend: first line in each group is FLV (.flv), second is HLS (.m3u8)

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

The output above is an excerpt; the middle of each URL is omitted. In the actual output every URL appears in full on its own line, with no truncation and no color codes, so it can be copied directly. In a terminal, the live badge is colored and quality names are bold; in terminals that support hyperlinks (Windows Terminal, VS Code, etc.), clicking the room id opens the web page.

### `--json`: for scripts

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

- `schema_version` is incremented when the structure changes, so scripts can use it to check compatibility.
- `streams` is sorted by quality from highest to lowest.
- `headers` are the request headers needed to play this stream; it may be empty.
- `live_status` is `live`, `offline`, or `rerun` (Douyu rerun loop or recorded rebroadcast).

Pass the request headers to mpv (requires [jq](https://jqlang.org/)):

```sh
s=$(livesrc --json huya:660000 | jq -c '.streams[0]')
mpv --referrer="$(jq -r '.headers.Referer // empty' <<<"$s")" \
    --user-agent="$(jq -r '.headers["User-Agent"] // empty' <<<"$s")" \
    "$(jq -r .url <<<"$s")"
```

### Filtering

| Option | Effect |
|---|---|
| `-q, --quality` | `best`, `worst`, the platform's original quality name (such as `原画`, `1080p60`), or a resolution number (`720` matches `720p` and `720p60`) |
| `--line` | Line name as shown by `-F`, such as `TX` |
| `--format` | `flv` or `hls` |

When only `-q` is given, the line and format are chosen automatically by the default rules. If the requested quality does not exist, livesrc returns an error rather than silently substituting another one. Bilibili, Douyu, Twitch, and Kick list the available qualities in the error message; for other platforms, use `-F` to see them.

```sh
livesrc -q 720 https://www.twitch.tv/dakotaz
livesrc -q worst --format hls huya:660000
```

### Exit codes

| Exit code | Meaning |
|---|---|
| 0 | Success |
| 1 | Error (network, rate limiting, room does not exist, platform API changed, etc.) |
| 2 | Invalid command-line usage |
| 3 | Not live, or only a rerun loop or recorded rebroadcast |

```sh
if url=$(livesrc huya:660000); then mpv "$url"; elif [ $? -eq 3 ]; then echo "not live yet"; fi
```

## Error messages

Errors are written to stderr in three parts: error, cause, and hint.

```console
$ livesrc https://example.com/x
error: unsupported input
cause: unsupported input: unrecognized live-room URL: https://example.com/x (supported platforms: twitch, huya, douyu, bilibili, kuaishou, douyin, youtube, kick)
hint: provide a room URL or shorthand like huya:660000
```

When parsing fails, rerun with `-v`. stderr then lists the method, URL, status code, and elapsed time of each request, with cookies and tokens redacted, so you can paste it straight into an issue.

## Cookies, proxy, and config file

### Cookies

Some qualities require logging in. Export a Netscape-format cookie file with a browser extension (the same format as yt-dlp's `--cookies`), then:

```sh
livesrc --cookies cookies.txt https://live.bilibili.com/545068
```

Each platform only receives cookies for its own domain, so Bilibili login state is never sent to Douyu. For Douyu, livesrc sends only `acf_*` and `dy_did`.

> [!WARNING]
> A cookie file is equivalent to your login credentials. Do not put it in a git repository, and do not paste it into an issue.

### Proxy

Accessing YouTube, Twitch, and Kick from mainland China requires a proxy. Priority from highest to lowest:

1. `--proxy http://127.0.0.1:7890`
2. `proxy` in the config file
3. The `HTTPS_PROXY` environment variable, then `ALL_PROXY`

### Config file

Locations (checked in order; first existing file wins):

| Priority | Path |
|---|---|
| 1 | `LIVESRC_CONFIG` environment variable (exact path, no fallback) |
| 2 | `$XDG_CONFIG_HOME/livesrc/config.toml` |
| 3 | `~/.config/livesrc/config.toml` (uses `HOME`, then `USERPROFILE` on Windows) |
| 4 | `%APPDATA%\livesrc\config.toml` (Windows) |

Without a config file, everything works as usual.

The repo root has [`config.example.toml`](config.example.toml), which lists every supported key with a comment, all commented out. Copy it to the path above, then uncomment the lines you need:

```sh
# Linux, macOS
mkdir -p ~/.config/livesrc && cp config.example.toml ~/.config/livesrc/config.toml
```

```powershell
# Windows (PowerShell)
New-Item -ItemType Directory -Force "$env:APPDATA\livesrc" | Out-Null
Copy-Item config.example.toml "$env:APPDATA\livesrc\config.toml"
```

The most common settings look like this:

```toml
proxy = "http://127.0.0.1:7890"
format = "hls"      # default container format preference: flv or hls
color = "auto"      # auto, always, never

[cookies]
# one line per platform; the value is the Cookie string from the browser request headers
bilibili = "SESSDATA=...; bili_jct=..."
douyin = "sessionid=..."
```

`--cookies` on the command line overrides the cookie for the same platform in the config file.

### Language and color

- The interface is in English when `LC_ALL` or `LANG` starts with `en` (for example, `LANG=en_US.UTF-8`; a non-empty `LC_ALL` takes precedence), and in Chinese in all other cases. English and Chinese are the only interface languages.
- When stdout is not a terminal (pipes, redirection), plain text is output automatically, without colors or control characters.
- Color is controlled by `--color`; when the flag is not given, livesrc checks `NO_COLOR`, `CLICOLOR_FORCE`, and `CLICOLOR=0` in that order, and finally the config file.
- The spinner and hints are written only to stderr; stdout holds only data.

## Known limitations

- Kuaishou and Douyin are sensitive to request frequency from the same IP. Repeated requests within a short period are temporarily rate limited, and livesrc reports "rate limited". Wait a few minutes and try again.
- Fetching higher qualities after logging in is implemented, but has not yet been fully tested with a real account.
- Huya does not implement the WUP `getCdnTokenInfoEx` interface; it currently recomputes anti-code from web page data. The `dMod` parameter needed for the 4K tier is also not handled, so 4K URLs may not play.
- When an option is invalid or misspelled, the usage message printed by clap is still in English.
- YouTube relies on the ANDROID client interface. If YouTube tightens PO token requirements, this may stop working, and livesrc will then report "platform API may have changed".

## Planned

v2 is planned to add:

- A web frontend to play streams and overlay danmaku in the browser
- One-click handoff to players such as mpv and PotPlayer
- Releases split into a command-line-only build and a full build with the frontend; the full build will have a Docker image

## Using as a library

`crates/livesrc-core` is the UI-independent core library. Its only public entry point is the async function `livesrc_core::extract(session, input, selection)`, which returns the `Extraction` type corresponding to the JSON above. It is not published to crates.io yet; you can reference it as a git dependency. See `crates/livesrc/src/main.rs` for how to call it.

## Development

```sh
cargo test                      # offline tests, replaying recorded platform responses
cargo clippy --all-targets -- -D warnings
```

Each platform also has a network smoke test that is skipped by default; the room id is passed in through an environment variable:

```sh
LIVESRC_HUYA_ROOM=660000 cargo test -p livesrc-core --test smoke_huya -- --ignored
```

Available variables: `LIVESRC_BILIBILI_ROOM`, `LIVESRC_DOUYU_ROOM`, `LIVESRC_HUYA_ROOM`, `LIVESRC_DOUYIN_ROOM`, `LIVESRC_KUAISHOU_ROOM`, `LIVESRC_YOUTUBE_ROOM`, `LIVESRC_TWITCH_CHANNEL`, `LIVESRC_KICK_CHANNEL`.

Design documents:

- [GLOSSARY.md](GLOSSARY.md): glossary
- [docs/spec/v1-live-sources.md](docs/spec/v1-live-sources.md): v1 spec
- [docs/adr/](docs/adr/): architecture decision records

On Windows, if Git Bash's `/usr/bin/link` shadows MSVC's `link.exe`, you can switch to the GNU toolchain: `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu cargo build --release`.

Before committing test data (fixtures), make sure they contain no real cookies, tokens, IP addresses, or device IDs.

## Acknowledgements

These projects were used as references for platform APIs and signatures:

- [dart_simple_live](https://github.com/June6699/dart_simple_live) (GPL-3.0)
- [yt-dlp](https://github.com/yt-dlp/yt-dlp) (Unlicense)
- [streamlink](https://github.com/streamlink/streamlink) (BSD-2-Clause)
- [streamget](https://github.com/ihmily/streamget) (MIT)
- [biliup](https://github.com/biliup/biliup) (MIT)

## Disclaimer

This project only resolves publicly accessible live stream URLs and does not bypass payment, DRM, or regional restrictions. Follow each platform's terms of service and use it for personal viewing only.

## License

[GPL-3.0-or-later](LICENSE)
