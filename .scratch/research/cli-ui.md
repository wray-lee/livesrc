# CLI UI research: beautiful but lean (Rust, late 2026)

Scope: single-binary Rust CLI. Input is a live-room URL. Output is room info
plus every quality x line (CDN) x format (flv/hls) stream URL. No download,
no danmaku, no login flow. Spinner and color are decoration; the URLs are the
product. Every cited fact below names its source. Anything not measured is
marked UNVERIFIED.

## Recommendation in one paragraph

Use clap 4 (derive, color, wrap_help) for parsing and help styling, reuse the
anstream/anstyle crates clap already pulls in for our own colored output, use
indicatif only for a stderr spinner while fetching, and use
supports-hyperlinks (47 lines of code) to decide whether OSC 8 links are
safe. Do not add owo-colors, comfy-table, or tabled: owo-colors would be a
second color system next to anstyle, and a table crate is the wrong
container for 300-1000 character signed URLs (see Section 5). Hand-pad the
few short header fields with unicode-width, which is already a transitive
dependency. Skip: JSON output, pager integration, themes, and a table view.
None of those were requested and each adds a second output format to maintain.

## 1. Crate list (versions checked against crates.io on 2026-12-16)

| Crate | Version | Role | Why / source |
| --- | --- | --- | --- |
| clap | 4.6.10 | derive parser, colored help via Styles, ColorChoice | Command::styles(STYLES) with styling::Styles::styled() and AnsiColor exists behind the color feature; ColorChoice::Auto is default and means color only on a TTY [1][2]. jj pins clap 4.6.1 with derive+deprecated+wrap_help+string, and anstream 1.0.0 in its workspace deps [9]. |
| anstream | 1.0.1 | write our own stdout/stderr through an auto-stripping stream | AutoStream automatically strips colors for non-terminal outputs, respects environment variables like NO_COLOR or CLICOLOR, and provides fallback support for Windows consoles where virtual terminal processing is unsupported [3]. Variants: Auto, Always, AlwaysAnsi, Never [3]. |
| anstyle | 1.0.15 | style values (bold, dim, accent color) shared with clap | clap_builder depends on anstyle ^1.0.14 unconditionally, and on anstream only behind its color feature [8]. Using the same crate for help and body output means one styling vocabulary. |
| indicatif | 0.18.6 | spinner on stderr while the room page/config is fetched | ProgressDrawTarget::stderr() is the default target at 20 Hz; term() returns a hidden target when the term is not attended or TERM is dumb, so piped runs stay clean [4]. xh depends on indicatif 0.18 [7]. |
| supports-hyperlinks | 3.2.0 | decide whether to wrap room/CDN labels in OSC 8 links | Whole crate is 47 lines of code, crate_size 8455 bytes [6]. on(Stream::Stdout) requires a TTY (or FORCE_HYPERLINK) plus a known-supporting terminal: DOMTERM, VTE >= 5000, TERM_PROGRAM in Hyper/iTerm.app/terminology/WezTerm/vscode/ghostty/zed, TERM in xterm-kitty/alacritty/alacritty-direct, COLORTERM=xfce4-terminal, or WT_SESSION/KONSOLE_VERSION; FORCE_HYPERLINK=0 forces false [6]. xh uses it too (src/formatting/mod.rs) [7]. |
| unicode-width | 0.2.3 | pad CJK titles/streamer names to visual width | width() counts Ambiguous characters as 1 column; width_cjk() (default cjk feature) counts them as 2, consistent with CJK contexts [5]. Transitive via indicatif's default features, not via clap wrap_help: clap_builder pulls unicode-width only behind its `unicode` feature (wrap_help pulls terminal_size) [8]. If indicatif is used with default-features=false, add unicode-width directly. |
| terminal_size | 0.4.4 (transitive only) | terminal width for clap wrap_help | clap_builder pulls it optionally for help wrapping [8]. Do not depend on it directly; if we ever need width for layout, add it then. |

Not adopted, with reasons:

- owo-colors 4.4.2: zero-allocation, if_supports_color(Stream::Stdout, ...) honors NO_COLOR/FORCE_COLOR, TTY, and CI [10]. Good crate, wrong fit here: clap color feature already brings anstream+anstyle, so owo-colors would be a second color system with its own env-var precedence to reconcile. One system wins.
- comfy-table 8.0.1: presets such as UTF8_FULL plus ContentArrangement::Dynamic wrap cell content to terminal width [11]. Default features pull crossterm 0.29 for TTY detection; default-features=false leaves only unicode-width + unicode-segmentation [12]. Still the wrong container for URLs (Section 5), and its TTY story duplicates anstream.
- tabled 0.22.0: derive-driven tables on papergrid, with Width::wrap(n) for cell/whole-table wrapping [13]. Heavier dependency set (papergrid, ansi-str, ansitok, tabled_derive) [12] for a view this CLI does not need.
- console 0.16.8: bat uses it (0.16.2) alongside unicode-width 0.2.2 and nu-ansi-term 0.50.3 [7]. indicatif already depends on console ^0.16.4 [12], so we get its Term helpers transitively without naming it.

### Binary-size impact (UNVERIFIED estimates, nothing was built for this pass)

These are order-of-magnitude guesses for a stripped release binary, not
measurements. Treat them as a budget to verify with cargo bloat during
implementation, not as facts.

| Addition | Estimated stripped size delta | Basis |
| --- | --- | --- |
| clap derive + color + wrap_help | +250 to 500 KB over a hello-world | clap_builder plus anstream, anstyle, anstyle-parse, terminal_size, unicode-width, strsim [8]. |
| anstream/anstyle as direct deps | ~0 KB marginal | Same crates already compiled for clap color; direct use only adds our call sites [8]. |
| indicatif 0.18.6 | +150 to 350 KB | Non-optional: console (default-features=false, ansi-parsing+std), portable-atomic, unit-prefix. Default features enable unicode-width; unicode-segmentation is only behind improved_unicode, rayon/tokio/vt100/futures-core are optional [12]. Still UNVERIFIED as a size delta until built. |
| supports-hyperlinks 3.2.0 | under 10 KB | 47 lines of code, 8455-byte crate file [6]. |
| comfy-table (default features) | +400 KB to 1 MB, avoid | crossterm is a full terminal-control library [12]. |
| comfy-table (no default features) | +80 to 200 KB, still skip | unicode-width/segmentation only [12], but Section 5 says no table at all. |
| tabled 0.22.0 | largish, skip | papergrid rendering engine plus derive codegen [12][13]. UNVERIFIED exact delta. |

Net: the recommended set adds indicatif and supports-hyperlinks on top of
what clap already brings. That is the lean part of beautiful.

## 2. Color, TTY, and environment variables

One decision, one place. Resolve a single ColorChoice at startup and pass
it to both clap and anstream; do not let two libraries read NO_COLOR
independently and disagree.

- Default Auto: color only when the stream is a TTY. This is clap default
  behavior [2] and anstream behavior for non-terminal output [3].
- Env precedence in anstream Auto (verified in source, see Verification):
  non-empty NO_COLOR > non-empty CLICOLOR_FORCE > CLICOLOR=0 > (TTY and
  TERM-not-dumb, or CI present). Empty NO_COLOR/CLICOLOR_FORCE are ignored
  (anstyle-query uses a non_empty check), and anstream does not read
  FORCE_COLOR at all; FORCE_COLOR is owo-colors vocabulary [10]. An explicit
  Always/Never choice (e.g. from a --color flag) bypasses env entirely.
  State the flag-beats-env rule in --help. clap maps its ColorChoice onto
  anstream ColorChoice directly [2][3].
- Piped stdout (redirect to file, pipe to player args, capture in a script):
  no ANSI and no OSC 8 in the normal case, and no spinner residue. indicatif
  hides itself when not a TTY or TERM=dumb [4]; anstream strips [3].
  Exception found in verification: piped output still gets color when CI is
  set or CLICOLOR_FORCE is non-empty (and NO_COLOR is unset), because
  anstream Auto treats CI as color-capable [3]. If machine-readable piped
  output must be unconditional, --color=never or NO_COLOR must win; do not
  assume pipe implies plain in CI.
- Add a --color auto/always/never flag only if we want the override;
  clap ColorChoice maps directly [2]. Skip it if YAGNI wins; env vars
  already cover CI and dumb terminals.

Color scheme (project antislop constraints: 2-3 core colors plus 1 accent,
no glow everywhere):

- Body text: terminal default (no color). Headings (quality names): bold.
- One accent only: the LIVE badge and error prefix. Dim gray for line/CDN
  labels and the legend. URLs themselves: default color, no underline, no
  color inside the URL string (ANSI inside a URL can break copy in some
  terminals; UNVERIFIED per terminal, but plain is the safe default).
- clap help styles via Styles::styled(): header/usage/literal in the same
  single accent, placeholder dim [1]. Help and body then look like one tool.

## 3. Spinner

Use indicatif ProgressBar::new_spinner() with the default stderr draw
target [4]. Rules:

- stderr only, never stdout. Stdout is data; the moment it is piped to a
  player or a file, spinner frames would corrupt it.
- finish_and_clear() when the fetch completes, so a successful run leaves
  no residue even on a TTY.
- On error, finish the spinner before printing the error to stderr, so the
  error line is not overwritten mid-frame.
- Non-TTY stderr: indicatif hides the bar itself [4]. Do not add our own
  is_terminal pre-check; the crate already does it. That is code we do not
  write.
- Keep the spinner text static and short, for example fetching room info.
  No elapsed-time theater, no animated multi-line status.

Reference convention: xh pairs clap+indicatif+supports-hyperlinks in one
small HTTP tool [7]; bat pairs console with pipes-to-pager-only-on-TTY
behavior [7]. Same principle: TTY gets decoration, pipes get data.

## 4. Windows: Terminal vs legacy conhost

- Windows Terminal sets WT_SESSION; supports-hyperlinks checks
  WT_SESSION and also Konsole [6]. In WT we get VT escape sequences, OSC 8
  links, and 24-bit color.
- Legacy conhost (pre-Windows Terminal console host, still reachable via
  old shortcuts and some IDE terminals): WT_SESSION is absent, so
  supports-hyperlinks on() returns false and we print plain labels [6].
  anstream documents a fallback path for Windows consoles where virtual
  terminal processing is unsupported [3]. Verified mechanism: anstream's
  default-on wincon feature routes through anstyle-wincon, which translates
  ANSI styling into Wincon API calls instead of emitting sequences the
  console would print as garbage; stripping is the Never path, not the
  fallback. Exact rendering per Windows build remains UNVERIFIED, and
  supports-hyperlinks still declines OSC 8 there.
- VS Code integrated terminal sets TERM_PROGRAM=vscode and is in the
  supports-hyperlinks allowlist [6], so links work there.
- Practical rule: never emit OSC 8 unless supports_hyperlinks::on(...) says
  yes for that stream, and never emit color unless anstream in Auto mode
  passes it. Both decisions are per-stream, computed once, cached.

## 5. Long signed URLs: the layout that matters most

Signed stream URLs run 300-1000 characters. This single fact drives the
layout:

1. No tables for URLs. A bordered table cell forces hard-wrapping the URL at
   cell width. Hard-wrapped text copies with embedded newlines in Windows
   Terminal and most terminals, and the border glyphs at line edges get
   selected too. The URL arrives broken in the player. comfy-table and
   tabled both wrap cell content by design [11][13]; that is correct for
   short fields and wrong here.
2. One URL per logical line, printed whole. The terminal soft-wraps it
   visually; soft wraps are not part of the text when copied (standard
   terminal behavior; exact copy semantics vary by terminal, UNVERIFIED in
   the long tail). So: indent, then the full URL, nothing after it.
3. No truncation, no ellipsis, no quoting, no trailing punctuation on URL
   lines. Trailing spaces or a closing bracket become part of a sloppy
   selection.
4. Format is positional plus suffix: within each line group, FLV first
   (path ends .flv before the query), then HLS (.m3u8). State this in a
   one-line legend at the top of the streams block so order is never a
   guessing game. If a future platform returns a URL whose path hides the
   suffix, revisit with explicit FLV/HLS label lines then. Not now.
5. OSC 8 links, when supported, wrap short labels (room title linking to the
   room page), never the URL text itself. If the visible text is the URL,
   the link adds nothing; if the visible text is a label, Ctrl-click-copied
   text loses the URL. Room title as link: useful. Stream URL as link:
   decoration that risks the copy path. Skip it.
6. Piped output keeps the same line structure minus ANSI/OSC 8, so a user
   can extract URLs with a regex or grep. The legend line and headings are
   plain text and greppable too.

Copy/paste test to run during implementation (manual, per terminal):
Windows Terminal, VS Code terminal, conhost, and one pipe to a file. Paste
each URL into a player and confirm it plays unmodified. That test, not this
document, is the evidence.

## 6. CJK alignment pitfalls

Room titles and streamer names on Huya are mostly Chinese. Rules:

- Pad by display width, never by byte length or chars().count(). Use
  unicode_width::UnicodeWidthStr::width_cjk so Ambiguous-width characters
  count as 2 columns, matching CJK terminal rendering [5]. bat 0.27 depends
  on unicode-width 0.2.2 for the same reason [7].
- Emoji and symbols are width-unstable across fonts and missing-glyph in
  conhost. The LIVE marker is plain text (see mock), not an emoji or a
  colored dot whose width differs per terminal. UNVERIFIED: exact width of
  U+25CF in every font; avoiding the question is cheaper than answering it.
- Mixed CJK+ASCII titles: width_cjk handles the sum correctly per character
  class [5]; our header layout uses at most one padded column (labels), and
  titles stay on their own unpadded lines, so worst-case misalignment is
  confined to the label column, never the URLs.
- ANSI codes inside a padded string break naive width math. Pad first, apply
  style to the padded result, or strip with anstream where needed [3].
  UNVERIFIED: comfy-table/tabled ANSI-aware width handling details; another
  reason the header is hand-padded with three lines of code instead.

## 7. Mock: default output (TTY, Huya room, 4 qualities x 3 lines x 2 formats)

Mock values (title, streamer, hosts, tokens) are illustrative only.
UNVERIFIED as real Huya data. In real output every URL is one full line of
300-1000 characters; tokens are abbreviated here so the shape stays readable.
Color described in brackets is not visible in ASCII.

    [LIVE]  虎牙直播 · 房间 12345678
    标题   CSGO-major决赛现场-zonic解说
    主播   zonic忘带键盘
    分区   电子竞技 / CSGO    观众 128.6万

    线路说明: 每组第一行为 FLV (.flv), 第二行为 HLS (.m3u8), 共 4 画质 x 3 线路

    超清 1080p
      aliyun
        https://txalive.flv.huya.com/huya/12345678.flv?wsSecret=<token>&t=<token>
        https://txalive.hls.huya.com/huya/12345678.m3u8?wsSecret=<token>&t=<token>
      tx-flv
        https://txalive2.flv.huya.com/huya/12345678.flv?wsSecret=<token>&t=<token>
        https://txalive2.hls.huya.com/huya/12345678.m3u8?wsSecret=<token>&t=<token>
      tencent
        https://txalive3.flv.huya.com/huya/12345678.flv?wsSecret=<token>&t=<token>
        https://txalive3.hls.huya.com/huya/12345678.m3u8?wsSecret=<token>&t=<token>

    高清 720p
      aliyun
        https://txalive.flv.huya.com/huya/12345678_720p.flv?wsSecret=<token>&t=<token>
        https://txalive.hls.huya.com/huya/12345678_720p.m3u8?wsSecret=<token>&t=<token>
      tx-flv
        https://txalive2.flv.huya.com/huya/12345678_720p.flv?wsSecret=<token>&t=<token>
        https://txalive2.hls.huya.com/huya/12345678_720p.m3u8?wsSecret=<token>&t=<token>
      tencent
        https://txalive3.flv.huya.com/huya/12345678_720p.flv?wsSecret=<token>&t=<token>
        https://txalive3.hls.huya.com/huya/12345678_720p.m3u8?wsSecret=<token>&t=<token>

    标清 480p
      aliyun
        https://txalive.flv.huya.com/huya/12345678_480p.flv?wsSecret=<token>&t=<token>
        https://txalive.hls.huya.com/huya/12345678_480p.m3u8?wsSecret=<token>&t=<token>
      tx-flv
        https://txalive2.flv.huya.com/huya/12345678_480p.flv?wsSecret=<token>&t=<token>
        https://txalive2.hls.huya.com/huya/12345678_480p.m3u8?wsSecret=<token>&t=<token>
      tencent
        https://txalive3.flv.huya.com/huya/12345678_480p.flv?wsSecret=<token>&t=<token>
        https://txalive3.hls.huya.com/huya/12345678_480p.m3u8?wsSecret=<token>&t=<token>

    流畅 360p
      aliyun
        https://txalive.flv.huya.com/huya/12345678_360p.flv?wsSecret=<token>&t=<token>
        https://txalive.hls.huya.com/huya/12345678_360p.m3u8?wsSecret=<token>&t=<token>
      tx-flv
        https://txalive2.flv.huya.com/huya/12345678_360p.flv?wsSecret=<token>&t=<token>
        https://txalive2.hls.huya.com/huya/12345678_360p.m3u8?wsSecret=<token>&t=<token>
      tencent
        https://txalive3.flv.huya.com/huya/12345678_360p.flv?wsSecret=<token>&t=<token>
        https://txalive3.hls.huya.com/huya/12345678_360p.m3u8?wsSecret=<token>&t=<token>

Notes on the mock:

- The [LIVE] badge is the single accent. On a TTY with hyperlink support
  (Windows Terminal, VS Code), the room number in the first line becomes an
  OSC 8 link to the room page [6]. Everywhere else it is plain text.
- Quality headings are bold; line names are dim; URLs are default color.
- When stdout is piped, the identical text prints with no ANSI, no links,
  no badge color [2][3]. The spinner during fetching went to stderr and was
  cleared [4].
- Why no table: 24 URLs in a bordered table would fight the terminal width
  and hard-wrap every address. Grouped headings scannable by eye beat
  columns here. eza and xh both default to grouped/plain lines over boxed
  output for the same reason [7].

## 8. Mock: error output (offline room, stderr, non-zero exit)

Spinner finishes and clears first; then, on stderr only, stdout stays empty
so scripts see a clean failure:

    error: room is offline
    标题 CSGO-major决赛现场-zonic解说
    主播 zonic忘带键盘
    房间 https://www.huya.com/12345678 (status: offline)

- error: prefix in the single accent color on a TTY, plain when stderr is
  redirected; anstream handles the strip [3].
- Title/streamer still print when known from the room page, because offline
  with context beats a bare failure. If nothing is known, print only the
  first and last lines. Live probe 2026-12-16 (Verification): an offline
  Huya room page (liveStatus-off, empty stream list) still exposed
  <title>官方直播间--虎牙直播</title>, so a title line offline is realistic;
  the streamer/host-title field was empty in that probe, so the 主播 line
  should be omitted when absent, never printed as an empty label.
- Exit code: non-zero, suggest 1 for runtime failure and 2 for usage errors
  (clap convention). UNVERIFIED as a requirement; pick one scheme, document
  it in --help, test it.
- Network/parse failures use the same shape: error: plus one cause line,
  no backtrace, no spinner residue, stdout empty.

## 9. Skipped, and risk the user must know

Skipped: building a prototype to measure binary size (estimates above are
UNVERIFIED), per-terminal copy/paste testing, gitoxide convention check
(not fetched), JSON output, pager support, and any table-crate code.

Risk: the two load-bearing unknowns are (a) whether every target terminal
copies soft-wrapped URLs without inserting newlines, and (b) exact
NO_COLOR/CLICOLOR_FORCE precedence inside anstream/clap when env vars
conflict. Both need a 15-minute manual terminal test during implementation,
not more research. If soft-wrap copy fails somewhere we care about, the
fallback is a --raw mode printing URLs with zero decoration at all, which
the piped path already approximates.

## Sources

1. clap Command::styles and Styles::styled() (docs.rs/clap, via Context7 /websites/rs_clap_clap): https://docs.rs/clap/latest/clap/struct.Command.html
2. clap ColorChoice Auto/Always/Never, Auto default = TTY only (docs.rs/clap/enum.ColorChoice.html, via Context7).
3. anstream AutoStream and ColorChoice (docs.rs/anstream, via Context7 /websites/rs_anstream_anstream): https://docs.rs/anstream/latest/anstream/struct.AutoStream.html
4. indicatif ProgressDrawTarget::stderr/term hidden-when-not-TTY (docs.rs/indicatif draw_target.rs, via Context7 /websites/rs_indicatif).
5. unicode-width width vs width_cjk (github.com/unicode-rs/unicode-width, via Context7 /unicode-rs/unicode-width).
6. supports-hyperlinks 3.2.0 README and src/lib.rs (github.com/zkat/supports-hyperlinks), crate metadata via crates.io API (47 lines, 8455 bytes, published 2025-12-17).
7. Reference CLIs via gh api: ducaale/xh Cargo.toml (clap 4.4 derive+wrap_help, indicatif 0.18, supports-hyperlinks 3.0.0, termcolor) and src/formatting/mod.rs hyperlink helpers; sharkdp/bat Cargo.toml 0.27.0 (console 0.16.2, unicode-width 0.2.2, nu-ansi-term 0.50.3); eza-community/eza Cargo.toml (clap 4.5.38 derive+cargo, nu-ansi-term 0.50.1); exa README notes eza fork succession (github.com/ogham/exa).
8. crates.io API dependency listings for clap 4.6.10 and clap_builder 4.6.10 (anstyle unconditional; anstream/terminal_size/unicode-width feature-gated), fetched 2026-12-16.
9. martinvonz/jj workspace Cargo.toml via gh api (clap 4.6.1 derive+wrap_help+string, anstream 1.0.0).
10. owo-colors README (github.com/owo-colors/owo-colors, via Context7 /owo-colors/owo-colors): if_supports_color, NO_COLOR/FORCE_COLOR.
11. comfy-table ContentArrangement and UTF8_FULL preset (docs.rs/comfy-table, via Context7 /websites/rs_comfy-table).
12. crates.io API dependency listings for comfy-table 8.0.1, tabled 0.22.0, indicatif 0.18.6, fetched 2026-12-16; comfy-table Cargo.toml via gh api (default=[tty], tty=dep:crossterm, edition 2024, rust-version 1.88).
13. tabled Width::wrap (github.com/zhiburt/tabled README, via Context7 /zhiburt/tabled).
14. Crate latest versions and download counts via crates.io API, fetched 2026-12-16: clap 4.6.10, anstream 1.0.1, anstyle 1.0.15, owo-colors 4.4.2, supports-color 3.0.2, supports-hyperlinks 3.2.0, indicatif 0.18.6, comfy-table 8.0.1, tabled 0.22.0, unicode-width 0.2.3, console 0.16.8, terminal_size 0.4.4.


## Verification

Adversarial re-check on 2026-12-16. Method: re-read the cited crate metadata
(crates.io API), clap/anstream/indicatif/supports-hyperlinks/unicode-width
source via gh api, recent commits on the cited repos, and one small live
request to a Huya room page. No clone, no WSL, HTTPS_PROXY unset locally
(curl went direct and succeeded).

### Confirmed

- Latest stable versions match the table exactly: clap 4.6.10, anstream
  1.0.1, anstyle 1.0.15, indicatif 0.18.6, supports-hyperlinks 3.2.0,
  unicode-width 0.2.3, terminal_size 0.4.4, owo-colors 4.4.2,
  comfy-table 8.0.1, tabled 0.22.0, console 0.16.8, clap_builder 4.6.10
  (crates.io API, fetched 2026-12-16). No newer stable supersedes the picks;
  clap HEAD (2026-12-01) and indicatif HEAD (2026-12-15) carry no API change
  affecting this design.
- clap_builder 4.6.10 deps: anstyle ^1.0.14 unconditional; anstream ^1.0.0,
  strsim, terminal_size ^0.4.4, unicode-width ^0.2.3 all optional
  (crates.io API and clap_builder/Cargo.toml in clap-rs/clap). The color
  feature enables dep:anstream; wrap_help enables dep:terminal_size;
  unicode-width is only behind the unicode feature. clap 4.6.10 itself
  depends on clap_builder =4.6.10 with default-features=false.
- clap ColorChoice Auto is the default and means TTY-only, mapped 1:1 onto
  anstream ColorChoice in clap_builder/src/output/fmt.rs. Styles::styled()
  and Command::styles exist in clap_builder/src/builder/styling.rs.
- indicatif 0.18.6 draw_target.rs: stderr() draws at 20 Hz; term() hides
  the target when not a TTY or TERM is dumb. Its Cargo.toml: default
  features = unicode-width + wasmbind; unicode-segmentation only under
  improved_unicode; rayon/tokio/vt100/futures-core optional; console is
  non-optional with default-features=false.
- supports-hyperlinks 3.2.0: crates.io linecounts report 47 code lines and
  crate_size 8455, published 2025-12-17; lib.rs allowlist matches the doc
  (DOMTERM, VTE >= 5000, TERM_PROGRAM list incl. vscode/ghostty/zed, TERM
  xterm-kitty/alacritty, WT_SESSION/KONSOLE_VERSION). xh still uses it
  (src/formatting/mod.rs supports_hyperlinks + create_hyperlink OSC 8).
- unicode-width 0.2.3: width() counts Ambiguous as 1, width_cjk() as 2;
  the cjk feature is in default features (unicode-width/Cargo.toml).
- comfy-table 8.0.1 Cargo.toml: default = ["tty"], tty = dep:crossterm
  0.29; no-default-features leaves unicode-width + unicode-segmentation.
  Dynamic arrangement wraps content to terminal width (README and
  src/utils/arrangement/dynamic.rs), so the no-table reasoning stands.
  tabled deps via crates.io: papergrid, ansi-str, ansitok, tabled_derive.
  tabled README documents Width::wrap cell wrapping.
- Reference pins still current: bat master 0.27.0 (console 0.16.2,
  unicode-width 0.2.2, nu-ansi-term 0.50.3); xh master (2026-12-06) clap 4.4
  derive+wrap_help+string, indicatif 0.18, supports-hyperlinks 3.0.0;
  eza 0.23.5 clap 4.5.38, nu-ansi-term 0.50.1.
- Live probe: GET https://www.huya.com/12345678 returned HTTP 200 direct
  (no proxy needed), 47871 bytes. The page was offline: body class
  liveStatus-off, embedded stream data empty (gameStreamInfoList: []),
  yet <title>官方直播间--虎牙直播</title> was present. This confirms the
  offline-error mock shape (title known, no streams) and that the room
  page endpoint still serves HTML without login.

### Corrected in the text above

- unicode-width transitivity claim was wrong: wrap_help does not pull it;
  only indicatif default features (or clap's unicode feature) do. Table row
  and Section 6 rationale fixed; marginal-cost-zero now depends on keeping
  indicatif default features.
- supports-hyperlinks allowlist was incomplete: added alacritty-direct,
  COLORTERM=xfce4-terminal, and FORCE_HYPERLINK=0 forcing false.
- jj clap pin omitted the deprecated feature; added (derive+deprecated+
  wrap_help+string). jj's 2026-12-14 dependency bump did not touch clap.
- NO_COLOR/CLICOLOR_FORCE precedence moved from UNVERIFIED to verified
  source order in anstream (crates/anstream/src/auto.rs choice() +
  anstyle-query): non-empty NO_COLOR wins, then non-empty CLICOLOR_FORCE,
  then CLICOLOR=0, then TTY+TERM or CI. Corrected two loose claims: empty
  NO_COLOR is ignored (not "any value" disables), and anstream never reads
  FORCE_COLOR (that is owo-colors only).
- "Piped means plain" was overstated: with CI set (or CLICOLOR_FORCE
  non-empty and NO_COLOR unset) anstream Auto emits color into a pipe.
  Section 2 now states the exception and the --color=never guard.
- Windows fallback description was vague: verified it is wincon
  translation via anstyle-wincon (anstream default features auto+wincon),
  not stripping; per-build rendering still UNVERIFIED.
- indicatif size basis corrected: unicode-segmentation is not a default
  dependency; only improved_unicode enables it.

### Still unverified

- Binary-size deltas (all rows): estimates only, nothing was built.
- Soft-wrap copy semantics per terminal (Windows Terminal, VS Code,
  legacy conhost): needs the manual paste-and-play test in Section 5.
- Exact wincon rendering on legacy conhost builds, and U+25CF width per
  font (avoided by using plain [LIVE] text).
- Whether a --color flag ships at all (YAGNI open question), and the
  exit-code scheme (1 runtime / 2 usage is still a proposal).
- Huya live-room stream URL shape (qualities x lines x flv/hls, signed
  token length 300-1000 chars): the probed room was offline, so no live
  stream URLs were observed. UNVERIFIED here; belongs to the platform
  research, not this UI doc.
- comfy-table/tabled ANSI-aware width details: not re-derived; irrelevant
  once tables are rejected for URLs.
