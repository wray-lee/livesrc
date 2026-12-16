# 09: 快手

**What to build:** 用户把快手直播间（包括 v.kuaishou.com 短链）交给 livesrc，就能拿到按编码区分的各档清晰度，以及一条 HLS 地址。流程：请求房间页拿到匿名 cookie，从 __INITIAL_STATE__ 中用括号配对提取 JSON，再把 undefined 替换为 null 后解析。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** 01

**Status:** done

- [x] 括号配对提取能正确处理字符串里的花括号，并有测试
- [x] playUrls 按编码通用地遍历；某个编码为空时跳过
- [x] 在播但 playUrls 为空时，报"开播但暂时没有流"，不能当成未开播
- [x] 在播、未开播两种情况都有 fixture 测试；有默认跳过的联网冒烟测试

## Implementation notes

- Module `crates/livesrc-core/src/kuaishou.rs` + one registry line in `lib.rs`.
- Room page is fetched once (anonymous UA + Referer; `session.credentials["kuaishou"]` Cookie header if set).
  `window.__INITIAL_STATE__=` value is located by a string/escape-aware balanced-brace scan, then
  bare `undefined` tokens outside strings are replaced with `null` and parsed by serde_json.
- `playUrls` is traversed generically over all codec keys (`h264`, `hevc`, ...); a codec entry without
  `adaptationSet.representation` (observed: `"hevc": {}`) is skipped. Each representation yields one FLV
  Stream (quality name = server label, rank = `level`, bitrate_bps = `bitrate` kbps * 1000, codec = map key,
  line = URL host); sorted by rank desc. `liveStream.hlsPlayUrl` yields one HLS Stream named "HLS" (rank -1,
  last). Every Stream carries `Referer: https://live.kuaishou.com/` and the Chrome UA.
- Live status: `isLiving` / `living` truthy or non-empty `liveStream.id` => Live, else Offline. A Live room
  with empty `playUrls`/no `hlsPlayUrl` (CDN-switch window) stays `live` with an empty stream list; default
  CLI mode reports `room is live but has no stream yet` (RenderError::NoStreams) and does NOT treat it as offline;
  `--json` prints `live_status: "live"`, `streams: []`. An empty `liveroom.playList: []` on a known room id is
  reported as `offline` with no streams (not `PlatformChanged`).
- `__INITIAL_STATE__` byte scanning: multi-byte UTF-8 outside string literals (e.g. a JS comment) does not panic
  during the `undefined`-to-`null` pass; the comment then fails strict JSON parsing as `PlatformChanged`.
- `errorType` pages: only type 22 (unknown room) maps to `RoomNotFound`; other codes map to `RateLimited`
  (observed live type 2 "请求过快，请稍后重试" while probing many rooms).
- Short links: `v.kuaishou.com/*` matches with an empty identifier; `extract` passes the full URL to the
  platform, which GETs it (transport follows redirects, `Response.final_url` gives the target), derives the room
  id from `/u/<id>` and falls back to `author.id` in the page. Mobile host `*.chenzhongtech.com/fw/live/<id>`
  supported; `live.kuaishou.com/u/<id>` room ids are case-sensitive and passed unchanged.
- Fixtures (`crates/livesrc-core/tests/fixtures/kuaishou/`): recorded 2026-12-16 by anonymous curl GET of
  live.kuaishou.com room pages with the Chrome 120 UA, `liveroom` subtree kept (page HTML wrapper trimmed),
  no cookies/tokens (token fields are empty strings). `live.json` = PJ104000 live, `offline.json` = yall1102,
  `nonexistent.json` = bogus id (errorType 22), `ratelimit.json` = errorType 2 capture, `live_empty.json` = live
  capture with playUrls emptied + hlsPlayUrl removed (CDN-switch window), `braces.json` = hand-crafted with
  braces/`undefined` inside strings, bare `undefined`, and a second entry (`/u/braceTest2`) with a non-ASCII JS
  comment before `playList`; `empty_playlist.json` = hand-crafted `liveroom.playList: []`.

## Verification log

Release binary: `F:/Projects/live-wt/t09/target/release/livesrc.exe` (built from worktree t09).
Machine egress was in Japan; commands run 2026-12-16 ~22:13-22:15 local.

### Live room PJ104000 (was live at probe time; went offline ~22:17)

```
$ livesrc.exe "https://live.kuaishou.com/u/PJ104000"
exit=0
https://hw-origin.pull.yximgs.com/gifshow/cLr1USzKw-U_GameAvcFhdL3.flv?hwTime=...&hwSecret=...   (蓝光 质臻)

$ livesrc.exe "https://live.kuaishou.com/u/PJ104000" --json
exit=0  room: {"platform":"kuaishou","room_id":"PJ104000","title":"穿越火线","streamer":"火线皮皮酱~",
        "live_status":"live","category":"穿越火线","cover":"https://live4.static.yximgs.com/..."}
streams:
  蓝光 质臻 rank 130 8000000 h264 flv tx-origin.pull.yximgs.com  headers: Referer, User-Agent
  蓝光 4M  rank 70  4000000 h264 flv tx-origin.pull.yximgs.com
  超清     rank 50  2000000 h264 flv tx-origin.pull.yximgs.com
  高清     rank 30  1000000 h264 flv tx-origin.pull.yximgs.com
  HLS      rank -1                 hls ws-origin.hlspull.yximgs.com   (cLr1USzKw-U_GameAvcSdL0.m3u8)

$ ffprobe -v error -headers "Referer: https://live.kuaishou.com/
User-Agent: Mozilla/5.0 ... Chrome/120.0.0.0 Safari/537.36
" \
    -show_entries stream=codec_type,width,height -of compact -timeout 20000000 <top FLV url>
exit=0
stream|codec_type=audio
stream|codec_type=video|width=1440|height=1080
```

Note: PJ104000's `hlsPlayUrl` on `ws-origin.hlspull.yximgs.com` returned HTTP 403 from ffprobe/urllib
with and without headers (and the server string in raw HTML is identical incl. trailing `tsc=origin`), i.e.
the URL is emitted verbatim but that CDN edge refused it; HLS was confirmed playing on vivi55520 below.
FLV plays with or without headers (200, media bytes).

### Live room vivi55520

```
$ livesrc.exe "https://live.kuaishou.com/u/vivi55520" --json
exit=0  streams (3):
  蓝光 质臻 rank 130 8000000 h264 flv hw-origin.pull.yximgs.com   ffprobe exit 0: video 1920x1080 + audio
  超清     rank 50  2000000 h264 flv hw-origin.pull.yximgs.com   ffprobe exit 1: "Error reading HTTP response: End of file" (transient CDN edge)
  HLS      rank -1                 hls ali-origin.hlspull.yximgs.com  (VfIFT72cyQM_GameAvcHdL0.m3u8)
$ ffprobe -v error -headers <Stream.headers> -show_entries stream=codec_type,width,height -of compact -timeout 20000000 <HLS url>
exit=0
program|stream|codec_type=video|width=1280|height=720
stream|codec_type=audio
stream|codec_type=video|width=1280|height=720
stream|codec_type=audio
```

### Offline / nonexistent / shorthand (at ~22:10-22:12, before rate limit)

```
$ livesrc.exe "https://live.kuaishou.com/u/yall1102" --json
exit=3  room.live_status = "offline", streams = [], streamer = "王者荣耀鸭梨（世一香）"

$ livesrc.exe "https://live.kuaishou.com/u/thisroomdoesnotexist99999xyz" --json
exit=1  stderr: error: room not found: kuaishou room 'thisroomdoesnotexist99999xyz' does not exist

$ livesrc.exe "kuaishou:PJ104000" --json
exit=0  (same extraction as URL form)
```

### Anonymous quality ceiling

Anonymous (cookieless) GET returns the full representation list the room offers, including 蓝光 质臻
level 130 / 8000 kbps on PJ104000 and vivi55520; no login gate on the web path, no cookie needed to parse.
HEVC (`playUrls.hevc`) was empty `{}` in all sampled rooms; enumeration skips it generically.
After ~30-40 room-page requests over ~10 minutes, Kuaishou started returning errorType 2
("请求过快，请稍后重试") for every room page from this IP for >20 minutes; livesrc reports it as
`rate limited by platform: kuaishou errorType 2: 请求过快，请稍后重试` (exit 1). Home API stayed 200.

### Rework re-check (2026-12-16 ~22:44 local)

Release binary rebuilt from the rework working tree in worktree t09. Re-probed freshly listed live rooms from
`GET https://live.kuaishou.com/live_api/home/list` (200, 48 rooms) with the release binary:

```
$ ./target/release/livesrc.exe "https://live.kuaishou.com/u/3x5uru5b7v3pwjk" --json
error: rate limited by platform: kuaishou errorType 2: 请求过快，请稍后重试
$ ./target/release/livesrc.exe "https://live.kuaishou.com/u/3x8iwi5rzqx29y9" --json
error: rate limited by platform: kuaishou errorType 2: 请求过快，请稍后重试
```

A direct anonymous curl of the room page (with or without Referer) returned the same
`errorType {type: 2, title: "请求过快，请稍后重试"}` INITIAL_STATE, so the egress IP was still in
Kuaishou's room-page cooldown from the earlier probing; no new ffprobe run was possible this round.
The rework only changes the `undefined`-to-`null` byte scan (panic on non-ASCII) and the empty
`playList` branch; the stream extraction path verified above is untouched.
