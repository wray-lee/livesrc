<p align="center">
  <img src="assets/icon.png" width="128" height="128" alt="livesrc アイコン">
</p>

<h1 align="center">livesrc</h1>

<p align="center">コマンド 1 つでライブ配信の実際のストリーム URL を取得し、mpv、PotPlayer、VLC、ffmpeg、または自作のスクリプトに渡します。</p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg" alt="License: GPL-3.0-or-later"></a>
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/rust-stable-orange.svg" alt="Rust stable"></a>
</p>

<p align="center"><a href="README.md">English</a> · <b>日本語</b> · <a href="README.zh-CN.md">简体中文</a></p>

```console
$ livesrc https://www.huya.com/660000
https://al-game.flv.huya.com/src/...imgplus.flv?wsSecret=...

$ mpv $(livesrc https://live.bilibili.com/545068)
```

livesrc は単一の実行ファイルで、Rust で書かれています。すべてのプラットフォームの署名は Rust で再実装しており、Python、Node.js、組み込みの JS エンジンには依存しません。ログインなしでも使えます。cookie を渡すと、ログイン時のみ利用できる画質を取得できます。

## 対応プラットフォーム

| プラットフォーム | 入力できるもの | コンテナ形式 |
|---|---|---|
| ビリビリ (bilibili) | `live.bilibili.com/<ルーム番号>`（短縮番号を含む）、`b23.tv` の短縮リンク | FLV、HLS |
| 斗魚 (Douyu) | `douyu.com/<ルーム番号>`（バニティ番号を含む） | FLV |
| 虎牙 (Huya) | `huya.com/<ルーム番号またはエイリアス>` | FLV、HLS（すべての CDN 回線） |
| 抖音 (Douyin) | `live.douyin.com/<ルーム番号>`、`v.douyin.com` の短縮リンク、アプリの「共有」でコピーしたテキスト全体 | FLV、HLS |
| 快手 (Kuaishou) | `live.kuaishou.com/u/<ユーザー>`、`v.kuaishou.com` の短縮リンク | FLV、HLS |
| YouTube | `watch?v=`、`youtu.be`、`/@handle`、`/@handle/live`、`/channel/<id>/live` | HLS（画質ごとに分割） |
| Twitch | `twitch.tv/<チャンネル>` | HLS（解像度ごとのティアと audio_only を含む） |
| Kick | `kick.com/<チャンネル>` | HLS（画質ごとに分割） |

すべてのプラットフォームで `プラットフォーム:ルーム番号` の省略形を使えます（例: `huya:660000`、`twitch:dakotaz`）。プラットフォーム名には上の表の英語 id（`bilibili`、`douyu`、`huya`、`douyin`、`kuaishou`、`youtube`、`twitch`、`kick`）を使います。数字だけの入力がどのプラットフォームか推測されることはありません。

## インストール

[Releases](https://github.com/wray-lee/livesrc/releases/latest) からお使いのシステム向けのアーカイブをダウンロードして展開し、`livesrc`（Windows では `livesrc.exe`）を `PATH` の通った場所に置いてください。ビルド済みバイナリは Windows x64、Linux x64 / arm64（musl 静的リンク）、macOS（Apple Silicon / Intel）向けがあります。macOS 版は署名していないため、Gatekeeper にブロックされた場合は `xattr -d com.apple.quarantine livesrc` を実行してください。

ソースからビルドする場合は、[Rust](https://www.rust-lang.org/tools/install) の stable ツールチェーンをインストールしてから、次を実行します。

```sh
cargo install --git https://github.com/wray-lee/livesrc livesrc
```

またはリポジトリをクローンしてビルドします。

```sh
git clone https://github.com/wray-lee/livesrc
cd livesrc
cargo build --release
# 実行ファイルは target/release/livesrc にあります
```

## 使い方

```text
livesrc <入力> [-F | --json] [-q 画質] [--line 回線] [--format flv|hls]
               [--cookies ファイル] [--proxy URL] [--color auto|always|never] [-v]
```

### 既定: URL を 1 行出力

引数を付けない場合、stdout にはストリーム URL が 1 行だけ出力されるので、コマンドに直接埋め込めます。livesrc は最も高い画質を選びます。同じ画質では FLV を優先します（Twitch、YouTube、Kick は HLS のみ）。回線はプラットフォームが推奨する最初のものを使用します。

```sh
mpv $(livesrc https://www.douyu.com/24422)
ffmpeg -i "$(livesrc huya:660000)" -c copy out.flv
```

このストリームを再生するために特定のリクエストヘッダーが必要な場合、livesrc は stderr に 1 回だけ通知します。stdout には影響しません。

```console
$ livesrc https://www.huya.com/660000
https://al-game.flv.huya.com/src/...imgplus.flv?wsSecret=...
note: this stream needs request headers (Origin, Referer, User-Agent), set them in your player
```

### `-F`: すべての画質と回線を表示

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

上が抜粋で、URL の中央部分は省略されています。実際の出力では各 URL が省略されずに 1 行を占め、色コードも挿入されないので、そのままコピーできます。端末では LIVE のマークに色が付き、画質名は太字になります。ハイパーリンクに対応した端末（Windows Terminal、VS Code など）では、ルーム番号をクリックして Web ページを開けます。

### `--json`: スクリプト向け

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

- `schema_version` は構造が変わると増えるので、スクリプト側で互換性の確認に使えます。
- `streams` は画質の高い順に並んでいます。
- `headers` はこのストリームの再生に必要なリクエストヘッダーで、空の場合もあります。
- `live_status` は `live`、`offline`、`rerun`（斗魚のループ配信や録画の再放送）のいずれかです。

リクエストヘッダーを mpv に渡すには（[jq](https://jqlang.org/) が必要です）:

```sh
s=$(livesrc --json huya:660000 | jq -c '.streams[0]')
mpv --referrer="$(jq -r '.headers.Referer // empty' <<<"$s")" \
    --user-agent="$(jq -r '.headers["User-Agent"] // empty' <<<"$s")" \
    "$(jq -r .url <<<"$s")"
```

### フィルター

| 引数 | 役割 |
|---|---|
| `-q, --quality` | `best`、`worst`、プラットフォーム側の元の名前（例: `原画`、`1080p60`）、または解像度の数字（`720` は `720p` と `720p60` に一致） |
| `--line` | 回線名。`-F` に表示される名前を使います（例: `TX`） |
| `--format` | `flv` または `hls` |

`-q` だけを指定した場合、回線と形式は既定の規則で自動的に選ばれます。要求した画質が存在しないとき、livesrc はエラーを返し、別の画質に黙って置き換えることはありません。ビリビリ、斗魚、Twitch、Kick はエラー内に利用できる画質を列挙します。それ以外のプラットフォームでは `-F` で確認してください。

```sh
livesrc -q 720 https://www.twitch.tv/dakotaz
livesrc -q worst --format hls huya:660000
```

### 終了コード

| 終了コード | 意味 |
|---|---|
| 0 | 成功 |
| 1 | エラー（ネットワーク、レート制限、ルームが存在しない、プラットフォームの API 変更など） |
| 2 | 引数の使い方の誤り |
| 3 | ライブ中ではない、またはループ配信や録画の再放送だけである |

```sh
if url=$(livesrc huya:660000); then mpv "$url"; elif [ $? -eq 3 ]; then echo "还没开播"; fi
```

## エラーメッセージ

メッセージは「エラー、原因、ヒント」の 3 段構成で stderr に書き出されます。

```console
$ livesrc https://example.com/x
error: unsupported input
cause: unsupported input: unrecognized live-room URL: https://example.com/x (supported platforms: twitch, huya, douyu, bilibili, kuaishou, douyin, youtube, kick)
hint: provide a room URL or shorthand like huya:660000
```

解析に失敗するときは、`-v` を付けて再実行してください。stderr に各リクエストのメソッド、URL、ステータスコード、所要時間が表示されます。cookie と token はマスクされるので、そのまま issue に貼れます。

## Cookie、プロキシ、設定ファイル

### Cookie

一部の画質はログインしないと取得できません。ブラウザーの拡張機能で Netscape 形式の cookie ファイルを書き出し（yt-dlp の `--cookies` と同じ形式です）、次のように渡します。

```sh
livesrc --cookies cookies.txt https://live.bilibili.com/545068
```

各プラットフォームには、そのプラットフォーム自身のドメインの cookie だけが送られます。ビリビリのログイン状態が斗魚に送られることはありません。斗魚には `acf_*` と `dy_did` だけを送ります。

> [!WARNING]
> cookie ファイルはログイン認証情報と同じものです。git リポジトリに入れたり、issue に貼ったりしないでください。

### プロキシ

中国国内から YouTube、Twitch、Kick にアクセスするにはプロキシが必要です。優先度は高い順に:

1. `--proxy http://127.0.0.1:7890`
2. 設定ファイルの `proxy`
3. 環境変数 `HTTPS_PROXY`、次に `ALL_PROXY`

### 設定ファイル

場所（上から順に探し、最初に見つかったファイルを使います）:

| 優先順 | パス |
|---|---|
| 1 | 環境変数 `LIVESRC_CONFIG`（このパスのみ、フォールバックなし） |
| 2 | `$XDG_CONFIG_HOME/livesrc/config.toml` |
| 3 | `~/.config/livesrc/config.toml`（`HOME`、Windows で未設定時は `USERPROFILE`） |
| 4 | `%APPDATA%\livesrc\config.toml`（Windows） |

設定ファイルがなくても通常どおり動作します。

リポジトリ直下の [`config.example.toml`](config.example.toml) に、対応しているすべてのキーが説明コメント付きで、すべてコメントアウトした状態で載っています。上のパスにコピーしてから、使う行のコメントを外してください:

```sh
# Linux、macOS
mkdir -p ~/.config/livesrc && cp config.example.toml ~/.config/livesrc/config.toml
```

```powershell
# Windows (PowerShell)
New-Item -ItemType Directory -Force "$env:APPDATA\livesrc" | Out-Null
Copy-Item config.example.toml "$env:APPDATA\livesrc\config.toml"
```

よく使う設定は次のとおりです:

```toml
proxy = "http://127.0.0.1:7890"
format = "hls"      # 既定のコンテナ形式の好み: flv または hls
color = "auto"      # auto、always、never

[cookies]
# プラットフォームごとに 1 行。値はブラウザーのリクエストヘッダーにある Cookie 文字列そのまま
bilibili = "SESSDATA=...; bili_jct=..."
douyin = "sessionid=..."
```

コマンドラインの `--cookies` は、設定ファイルにある同じプラットフォームの cookie を上書きします。

### 言語と色

- `LC_ALL` または `LANG` が `en` で始まるときは UI が英語、それ以外は中国語です。UI は中国語と英語しかないため、日本語環境で英語表示にしたい場合は、例えば `LANG=en_US.UTF-8` のように `LANG` または `LC_ALL` を `en` で始まる値に設定してください（`LC_ALL` が空でない場合は `LC_ALL` が優先されます）。
- stdout が端末でないとき（パイプ、リダイレクト）は、色や制御文字を含まないプレーンテキストを自動的に出力します。
- 色は `--color` で決まります。指定がない場合は `NO_COLOR`、`CLICOLOR_FORCE`、`CLICOLOR=0` の環境変数を順に見て、最後に設定ファイルを見ます。
- spinner とメッセージは stderr にだけ書き出され、stdout には常にデータだけが出力されます。

## 既知の制限

- 快手と抖音は同じ IP からのリクエスト頻度に敏感で、短時間に繰り返しリクエストすると一時的にレート制限されます。そのとき livesrc は rate limited（中国語 UI では「被风控」）と表示します。数分待ってから再試行してください。
- ログイン後に高い画質を取得する機能は実装済みですが、まだ実アカウントで十分に検証していません。
- 虎牙は WUP `getCdnTokenInfoEx` インターフェースを実装しておらず、現在は Web ページのデータから anti-code を再計算しています。4K 画質の取得に必要な `dMod` パラメーターも扱っていないため、4K の URL は再生できない場合があります。
- 引数を書き間違えたときに clap が出力する使い方のヒントは英語のままです。
- YouTube は ANDROID クライアントのインターフェースに依存しています。YouTube が PO token の要件を厳格化すると動作しなくなる可能性があり、その場合は platform API may have changed（中国語 UI では「平台接口可能已变更」）と表示されます。

## 今後の予定

v2 では次を追加する予定です。

- Web フロントエンド。ブラウザー内で再生し、コメント（弾幕）を重ねて表示できます
- mpv、PotPlayer などのプレーヤーをワンクリックで起動
- 配布物を CLI のみの版とフロントエンド付きの full 版に分け、full 版では Docker イメージを提供

## ライブラリとして使う

`crates/livesrc-core` は UI から独立したコアライブラリで、公開されている入口は非同期関数 `livesrc_core::extract(session, input, selection)` の 1 つだけです。上の JSON に対応する `Extraction` 型を返します。現在は crates.io に公開されていないため、git 依存として参照できます。呼び出し方は `crates/livesrc/src/main.rs` を参考にしてください。

## 開発

```sh
cargo test                      # オフラインテスト。録画したプラットフォームの応答を再生して実行
cargo clippy --all-targets -- -D warnings
```

各プラットフォームには既定でスキップされるネットワークに接続するスモークテストもあり、ルーム番号は環境変数で渡します。

```sh
LIVESRC_HUYA_ROOM=660000 cargo test -p livesrc-core --test smoke_huya -- --ignored
```

使える環境変数: `LIVESRC_BILIBILI_ROOM`、`LIVESRC_DOUYU_ROOM`、`LIVESRC_HUYA_ROOM`、`LIVESRC_DOUYIN_ROOM`、`LIVESRC_KUAISHOU_ROOM`、`LIVESRC_YOUTUBE_ROOM`、`LIVESRC_TWITCH_CHANNEL`、`LIVESRC_KICK_CHANNEL`。

設計ドキュメント:

- [GLOSSARY.md](GLOSSARY.md): 用語集
- [docs/spec/v1-live-sources.md](docs/spec/v1-live-sources.md): v1 仕様
- [docs/adr/](docs/adr/): アーキテクチャ決定記録

Windows で Git Bash の `/usr/bin/link` が MSVC の `link.exe` より先に見つかってしまう場合は、GNU ツールチェーンに切り替えられます: `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu cargo build --release`。

テストデータ（fixture）をコミットする前に、本物の cookie、token、IP、デバイス ID が含まれていないことを確認してください。

## 謝辞

各プラットフォームのインターフェースと署名は、次のプロジェクトを参考にしています。

- [dart_simple_live](https://github.com/June6699/dart_simple_live)（GPL-3.0）
- [yt-dlp](https://github.com/yt-dlp/yt-dlp)（Unlicense）
- [streamlink](https://github.com/streamlink/streamlink)（BSD-2-Clause）
- [streamget](https://github.com/ihmily/streamget)（MIT）
- [biliup](https://github.com/biliup/biliup)（MIT）

## 免責事項

本プロジェクトは公開されているライブストリームの URL を解析するだけで、有料、DRM、地域制限を回避しません。各プラットフォームの利用規約を守り、個人での視聴にのみ使ってください。

## ライセンス

[GPL-3.0-or-later](LICENSE)
