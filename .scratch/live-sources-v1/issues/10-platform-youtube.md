# 10: YouTube

**What to build:** 用户把 YouTube 的 watch 链接、/@handle/live 或频道页交给 livesrc，就能拿到当前直播的各个清晰度。流程：先把输入解析成 videoId；主路径用 ANDROID innertube 的 player 接口拿 hlsManifestUrl，网页抓取作为备用；把 HLS 主播放列表拆成各个清晰度。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** 01

**Status:** done

- [x] handle、频道页、/live 这几种链接都能解析成当前直播的 videoId；没在直播时报未开播
- [x] player 接口返回 UNPLAYABLE、需要登录、地区限制时，分别映射到对应的错误类别
- [x] PO token 或 n 参数导致的失败，归到"平台接口已变更"
- [x] 在播、未开播、地区限制三种情况都有 fixture 测试；有默认跳过的联网冒烟测试

## Verification log

2026-12-16, release binary `F:/Projects/live-wt/t10/target/release/livesrc.exe`, live room found by
fetching `https://www.youtube.com/channel/UCQvWX73GQygcwXOTSf_VDVg/live` (embedded first videoId
`AZYURNlGjdA`, isLive:true, playability OK; watch page anonymous has streamingData but NO
hlsManifestUrl, so ANDROID innertube player main path was required as predicted by research).

- `livesrc 'https://www.youtube.com/watch?v=AZYURNlGjdA'` -> exit 0, one 1080p60 HLS URL (1222 chars).
- `livesrc --json 'https://www.youtube.com/watch?v=AZYURNlGjdA'` -> 6 streams:
  1080p60/5552610, 720p60/2922155, 480p/1282517, 360p/962461, 240p/507418, 144p/269034 (all h264, line
  manifest.googlevideo.com, headers User-Agent + Referer https://www.youtube.com/).
- `livesrc --json 'https://www.youtube.com/channel/UCQvWX73GQygcwXOTSf_VDVg/live'` -> exit 0, room_id
  AZYURNlGjdA, live, 6 streams.
- `livesrc 'youtube:AZYURNlGjdA'` -> exit 0, same URL shape.
- Offline: `livesrc --json 'https://www.youtube.com/watch?v=jfKfPfyJRdk'` (post-live) -> exit 3,
  live_status offline, streams []. `/@Google/live` and `/user/numberphile/live` -> exit 3, offline room
  (channel id + streamer name from page), streams [].
- ffprobe on the default (best, 1080p60) URL:
  `timeout 60 ffprobe -v error -show_entries stream=codec_type,width,height -of compact <url>` ->
  `stream|codec_type=video|width=1920|height=1080` + audio, exit 0. Same with
  `-headers $'User-Agent: ...\r
Referer: https://www.youtube.com/\r
'` -> exit 0, 1920x1080.
  (Headers were sent as the Stream.headers map; ffprobe also succeeded without them on this host.)
- Ignored live smoke: `LIVESRC_YOUTUBE_ROOM=AZYURNlGjdA cargo test -p livesrc-core --test smoke_youtube -- --ignored` -> ok.
- Anonymous quality ceiling observed: all 6 variants up to 1080p60 h264 were served anonymously;
  the manifest carried no `/n/` challenge or `/pot/` segment on this room.
- Offline suite: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` all green.

Fixtures: crates/livesrc-core/tests/fixtures/youtube/*.json recorded from real responses and sanitized
(signed googlevideo URLs replaced by placeholders, visitorData removed, no cookies/IPs/device ids).


## Rework verification (2026-12-16)

Findings fixed: UTF-8 slice panic (youtube.rs live_video_id_from_channel_page), /embed/live_stream
routing, channel_offline_room trailing /live fallback, watch-scrape RegionRestricted guard.
Channel-page live detection now also covers the watch-style /live redirect (ytInitialPlayerResponse
isLive), modern lockup badges (THUMBNAIL_OVERLAY_BADGE_STYLE_LIVE via animationActivationTargetId),
and the legacy gridVideoRenderer badge. Fixtures regenerated from real recorded responses
(compact JSON, signed googlevideo URLs replaced by placeholders, no cookies/IPs/device ids);
channel fixtures now span over 12 KB of multibyte text and reproduce the old panic offline.

Red first: cargo test -p livesrc-core --test seam_a_youtube gave 7 failures including panic at
youtube.rs:207 (end byte index is not a char boundary). Green after: 17 passed.

Live check with release binary F:/Projects/live-wt/t10/target/release/livesrc.exe (2026-12-16 23:5x JST):
- /@NASA/live, /channel/UCLA_DiR1FfKNvjuUpBHmylQ/live, /watch?v=1NnJYU17ulc -> live, room_id
  1NnJYU17ulc, streams 720p60/480p/360p/240p/144p (anonymous ceiling on this room: 720p60).
- /@LofiGirl/live -> live, room_id 4t4AQ15yj1M, 1080p/720p/480p/360p/240p/144p; ffprobe on best URL
  with Stream.headers (User-Agent, Referer https://www.youtube.com/) -> exit 0, audio + video 1920x1080.
- /embed/live_stream?channel=UCQvWX73GQygcwXOTSf_VDVg -> live (resolved via channel /live), 6 streams.
- /@SkyNews/live -> live, 6 streams up to 1080p60.
- /@SeraphDazzlegarden/live and bare /@SeraphDazzlegarden -> no panic (previously exit 101);
  stream had ended by verification time, reported offline with correct channel id and streamer.
- bare /@NASA -> offline room (no live lockup on home page at probe time), no panic.

Anonymous-quality ceiling observed: NASA room tops at 720p60 anonymously; LofiGirl and Sky News
serve 1080p(/60) anonymously. No /n/ or /pot/ segment seen on these rooms.
"
## Verification log (rework: bare-handle lockup fix)

- 2026-12-17 rework. BLOCKER: first_valid_id took split('"').nth(1) (= the JSON key) plus an rsplit fallback; on real pages it returned garbage/offline. Fixed by id_after_key (strip the \"key\":\" prefix, read up to closing quote, validate), and forward contentId probe (lockupViewModel puts contentId ~10KB after the LIVE badge, not before).
- Red first: regenerated channel_live_bare.json from a real @LofiGirl page (sanitized excerpt: badge, animationActivationTargetId, contentId 10278 bytes later, 4023 bytes trailing JSON after contentId; video id swapped to fixture id 1NnJYU17ulc same length). Old code FAILED bare_handle_resolves_via_modern_live_lockup; fixed code passes.
- Live check (release binary): livesrc https://www.youtube.com/@LofiGirl -> manifest id/rFZHOHl-L8A; livesrc https://www.youtube.com/@SkyNews -> id/shwi1t301peepA style live id. ffprobe on the LofiGirl variant: stream codec_type=video width=1920 height=1080 (plus audio), exit 0. No quality ceiling observed anonymously (1080p present).
- Suite: fmt OK, clippy -D warnings clean, cargo test all green (17 youtube seam tests).

## Verification log (rework: fixture IP scrub + gate verification)

2026-12-17 rework of review findings [MAJOR fixture hygiene, MAJOR gate verification not executed].

- Fixture hygiene: `channel_live_bare.json` carried 2x `ip=<client IPv4>` inside tracking URLs. Scrubbed both to the RFC 5737 documentation placeholder `192.0.2.0` (same masking style as earlier fixtures). Re-audit of all 14 youtube fixtures: no remaining `ip=` / `ip%3D` real values; the only IPv4-shaped strings left in any fixture are the `192.0.2.0` placeholders (2x in channel_live_bare.json). `cargo test -p livesrc-core --test seam_a_youtube` after scrub: 17 passed (bare_handle_resolves_via_modern_live_lockup included).
- Offline gate (worktree F:/Projects/live-wt/t10, RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-gnu CARGO_BUILD_JOBS=3): `cargo fmt --check` exit 0; `cargo clippy --all-targets -- -D warnings` exit 0; `cargo test` exit 0 (37 passed, 0 failed, 2 live smoke ignored).
- Live check (release binary F:/Projects/live-wt/t10/target/release/livesrc.exe, 2026-12-17): `livesrc --json 'https://www.youtube.com/@LofiGirl/live'` -> exit 0, room 4t4AQ15yj1M live, 6 streams (1080p/720p/480p/360p/240p/144p h264), best Stream.headers = {User-Agent, Referer}. `timeout 60 ffprobe -v error -headers '<Stream.headers>' -show_entries stream=codec_type,width,height -of compact <best url>` -> exit 0, `stream|codec_type=video|width=1920|height=1080` + audio.
- Anonymous quality ceiling observed: none on this room; 1080p served anonymously (no /n/ or /pot/ segment in the manifest URL).
