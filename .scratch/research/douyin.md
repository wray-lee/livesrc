# Douyin live (live.douyin.com) - stream URL research

Date: 2026-12-16. Method: source reading only (original author made no live request; verifier made one probe, see Verification).
Anything not directly in a cited source is marked UNVERIFIED.
Note: in this file a section sign stands for a backtick (kept for tooling reasons).

## Sources and freshness

| Source | Douyin logic | Last push | License |
|---|---|---|---|
| June6699/dart_simple_live, files simple_live_core/lib/src/douyin_site.dart and simple_live_core/lib/src/scripts/douyin_sign.dart | Most complete: signed web/enter + HTML fallback + unsigned mobile reflow fallback, fake-quality filtering | 2026-12-10 | GPL-3.0 |
| biliup/biliup, file crates/biliup/src/downloader/live/douyin.rs | Freshest push. Native Rust a_bogus, ttwid union-register fetch, web/enter + H5 reflow fallback | 2026-12-16 | MIT |
| streamlink/streamlink, file src/streamlink/plugins/douyin.py | HTML RSC scrape only, no signing, FLV only | 2026-12-15 | BSD-2-Clause |
| yt-dlp/yt-dlp, file yt_dlp/extractor/tiktok.py | No Douyin live extractor. DouyinIE is VOD only; TikTokLiveIE targets tiktok.com | 2026-12-14 | Unlicense |
| ihmily/streamget, files streamget/platforms/douyin/live_stream.py, ab_sign.py, utils.py | web/enter signed + reflow signed + HTML/RSC variants, native Python a_bogus | 2026-12-01 | MIT |
| ihmily/DouyinLiveRecorder, files src/spider.py, src/ab_sign.py, src/room.py, src/stream.py | Same family as streamget (same author); spider.py header dated 2025-10-23 | 2026-04-01 | MIT |
| Borber/seam, file crates/core/src/live/douyin.rs | Stale (2024-01-22): unsigned enter, origin only. Treat as broken until re-verified (UNVERIFIED) | 2024-01-22 | MIT |

Raw URLs:
- https://raw.githubusercontent.com/June6699/dart_simple_live/master/simple_live_core/lib/src/douyin_site.dart
- https://raw.githubusercontent.com/June6699/dart_simple_live/master/simple_live_core/lib/src/scripts/douyin_sign.dart
- https://raw.githubusercontent.com/biliup/biliup/master/crates/biliup/src/downloader/live/douyin.rs
- https://raw.githubusercontent.com/streamlink/streamlink/master/src/streamlink/plugins/douyin.py
- https://raw.githubusercontent.com/ihmily/streamget/main/streamget/platforms/douyin/live_stream.py
- https://raw.githubusercontent.com/ihmily/DouyinLiveRecorder/main/src/spider.py
- https://raw.githubusercontent.com/Borber/seam/master/crates/core/src/live/douyin.rs

Freshest overall push is biliup (2026-12-16); freshest complete Douyin flow is biliup + SimpleLive together.

## Accepted URL forms and room-id resolution

Two identifiers exist (SimpleLive douyin_site.dart getRoomDetail):
- web_rid: stable per streamer, 11-12 digits (example in code: 416144012050). Heuristic there: length <= 16 means web_rid, else room_id.
- room_id (id_str): 19 digits, regenerated every broadcast (example: 7376429659866598196).

Accepted input forms:
- https://live.douyin.com/<web_rid> - primary form (SimpleLive constructs this everywhere; streamlink matcher douyin.py lines 26-30).
- https://www.douyin.com/live/<web_rid> and https://www.douyin.com/+<web_rid> - biliup web_rid_from_live_url strips leading + and optional live/ prefix (douyin.rs 518-527, tests 1047-1057).
- https://live.douyin.com/<unique_id> where unique_id is the alphanumeric Douyin ID (e.g. yall1102, Recorder README line 130). Resolution: follow redirect to iesdouyin.com/share/user/<sec_uid>, scrape unique_id (Recorder src/room.py get_unique_id; streamget utils.py DouyinUtils.get_unique_id).
- Short/share links https://v.douyin.com/<code>/ : GET with redirect following. Final URL either contains /reflow/<room_id> with sec_user_id query, or redirects to isedouyin.com/share/user with sec_uid (biliup resolve_room_keys v.douyin branch; Recorder src/room.py get_sec_user_id; streamget utils.py get_sec_user_id). With sec_user_id + room_id you can call reflow directly, and reflow returns data.room.owner.web_rid to recover web_rid (streamget utils.py get_live_room_id).
- User home https://www.douyin.com/user/<sec_uid> (sec_uid length 55 or 76 accepted directly by biliup): either use sec_uid against reflow, or GET page and extract web_rid from URL-decoded RENDER_DATA JSON script (biliup resolve_room_keys /user/ branch). No web_rid in RENDER_DATA means streamer not live.
- Raw 19-digit room_id: accepted by reflow endpoint directly (SimpleLive _requestRoomDataByRoomId).
- yt-dlp contrast: DouyinIE valid URL is douyin.com/video/<id> only (tiktok.py 1371-1372), VOD only, no live. TikTokLiveIE (tiktok.py 1574+) handles tiktok.com/@user/live via webcast.tiktok.com, not Douyin.

## Exact request sequence (recommended primary path)

### Step 0 - anonymous cookies (no login)

Only ttwid is required. Three ways sources obtain it:
1. Hardcoded anonymous ttwid constant - SimpleLive kDefaultCookie (douyin_site.dart line 34), Recorder get_douyin_web_stream_data header, streamget _get_web_stream_data header. All three still ship one in Dec 2026.
2. Fresh fetch (biliup fetch_ttwid, douyin.rs 537-563): POST https://ttwid.bytedance.com/ttwid/union/register/ with JSON region=cn, aid=6383, needFid=false, service=https://www.douyin.com, union=true, fid empty; desktop Chrome UA; read ttwid from Set-Cookie. Cached process-wide; on failure fall back to hardcoded DEFAULT_TTWID (do not cache failure).
3. Harvest from room page HEAD response Set-Cookie (ttwid, __ac_nonce, msToken) - SimpleLive _getWebCookie (5 min cache). Streamlink instead invents __ac_nonce = uuid4 hex first 21 chars as request cookie (douyin.py 86-88).

Locally generated extras (biliup ensure_cookie, douyin.rs 136-152): odin_ttid = 160 hex chars, __ac_nonce = 21 hex chars, appended if absent. msToken is a random query param, not a server cookie for this flow: SimpleLive generateMsToken(107) charset alphanumeric; biliup generate_ms_token = 184 chars alphanumeric plus underscore/dash; Recorder/streamget send msToken empty before signing.

If user supplies a full login cookie (our optional Netscape file): SimpleLive resolveRoomEnterCookie uses it verbatim for enter and appends anonymous ttwid only if saved cookie lacks one. Biliup similarly takes douyin_cookie credential and tops it up with ttwid/odin_ttid/__ac_nonce.

### Step 1 - web/enter (primary)

GET https://live.douyin.com/webcast/room/web/enter/?...&a_bogus=<sig>

Query params (SimpleLive _requestRoomDataByApi; biliup common_params + get_web_room_info; streamget _get_web_stream_data):
aid=6383, app_name=douyin_web, live_id=1, device_platform=web, language=zh-CN, browser_language=zh-CN, browser_platform=Win32, browser_name=Chrome, browser_version=<chrome major from UA> (SimpleLive 125.0.0.0, Recorder/streamget 116.0.0.0, biliup derives from UA), web_rid=<web_rid>, is_need_double_stream=false (biliup/streamget), msToken=<random or empty>, then a_bogus=<signature over preceding query string>.

Headers:
- User-Agent: must match UA used for signing. In use: QQBrowser Mozilla/5.0 (Windows NT 10.0; WOW64) AppleWebKit/537.36 Chrome/116.0.5845.97 QQBrowser/19.7.6764.400 (SimpleLive PlatformIdentity.douyinUserAgent, Recorder web), Chrome/142 desktop (biliup DOUYIN_USER_AGENT douyin.rs line 24), Chrome/123 (streamget web).
- Referer: https://live.douyin.com/<web_rid> (SimpleLive) or https://live.douyin.com/ (biliup headers()).
- Cookie: ttwid=... (plus odin_ttid, __ac_nonce; plus full login cookie if configured).

Response shape: {data: {data: [<room>], user: {...}, enter_mode?: 1, prompts?: "..."}}. Empty data.data with enter_mode == 1 = login wall (see fallbacks). data.prompts == live-ended string in Chinese = broadcast ended (biliup get_room_info).

### Step 2a - mobile reflow fallback (anonymous, by sec_uid or room_id)

GET https://webcast.amemv.com/webcast/room/reflow/info/?...

By sec_uid (SimpleLive _getRoomDataByMobileReflow): app_id=1128, live_id=1, verifyFp empty, room_id=2, type_id=0, sec_user_id=<sec_uid>; headers Authority webcast.amemv.com, Referer https://webcast.amemv.com/, UA as above. SimpleLive comment states this endpoint needs no Cookie and no a_bogus signature. Recorder/streamget/biliup nevertheless sign it with a_bogus (biliup also adds verifyFp via gen_verify_fp(), random msToken, aid=6383, version_code=99.99.99); streamget/Recorder legacy code used X-Bogus via execjs x-bogus.js (utils.py get_xbogus, room.py get_xbogus) - superseded by a_bogus in current paths. Whether unsigned variant always works is UNVERIFIED (only SimpleLive relies on it).

By room_id (SimpleLive _requestRoomDataByRoomId): type_id=0, live_id=1, room_id=<19-digit>, sec_user_id empty, version_code=99.99.99, app_id=6383.

Response: {data: {room: {...same room shape...}}}.

### Step 2b - HTML page fallback

GET https://live.douyin.com/<web_rid> (after HEAD cookie harvest above), then extract embedded JSON state:
- SimpleLive _getRoomDataByHtml: regex for escaped state/appStore JSON, unescape, take state.roomStore.roomInfo.room.
- Recorder get_douyin_stream_data / streamget fetch_web_stream_data_v1: regexes over state/common chunks, then roomStore up to linkmicStore.
- Streamlink (only path it has): regex self.__pace_f.push chunks, filter containing state+streamStore, take last, parse state.roomStore.roomInfo.room (douyin.py 83-110).

If HTML room empty and enter_mode=1, SimpleLive falls back to anchor.sec_uid -> reflow (_getRoomDetailByWebRidHtml).

Seam (stale, for contrast): unsigned web/enter with browser_version=94.0.4606.81, comment cookie required but login not required (crates/core/src/live/douyin.rs lines 16-17, 26-37).

## Signature / encryption

- a_bogus is required for web/enter in every maintained source (SimpleLive, biliup, streamget, Recorder). Streamlink avoids it only by scraping HTML. Seam (2024) sent none.
- Algorithm (shared skeleton, two different final steps): SM3-hash the query string and the (empty) body (Rust port appends salt cus before hashing, douyin.rs 708-715; Python derives its cus salt from cus likewise), RC4-encrypt the UA with key bytes [0,1,14], custom-base64 encode, assemble a roughly 72-byte field array (timestamps, options [0,1,14], aid=6383, page id, browser fingerprint string, XOR checksum). Final step differs by port: Python runs RC4 with key chr(121) over the assembled bytes, then result_encrypt with s4 and appends a literal =, (ab_sign.py lines 439, 443-452); the Rust port instead runs transform_bytes (XOR stream over a 256-entry big-array, douyin.rs 717-747) then abogus_encode with alphabet 0 (s4), where = appears only as base64 padding and is not appended literally (douyin.rs 969-979). Reference implementations: SimpleLive embedded JS getABogus (douyin_sign.dart lines 7-444, about 17.3 KB raw string), Recorder/streamget native Python ab_sign(query, ua) (src/ab_sign.py 454 lines / 13697 bytes; streamget copy 453 lines / 13671 bytes), biliup native Rust ABogus::generate_abogus + CryptoUtility (SM3 via libsm, douyin.rs 669-981, tests from 983).
- No JS execution needed in Rust: biliup already proves a pure-Rust port (SM3 + RC4 + custom base64). Port that (MIT) or the Python ab_sign (MIT); SimpleLive JS is GPL-3.0 (compatible with our GPL-3.0, but Rust/Python ports are cleaner).
- Sizes in SimpleLive douyin_sign.dart (10783 lines, 648145 bytes total, fetched 2026-12): kABogus block lines 7-444 (about 17.3 KB, measured raw-string slice), kWebMsSDK block lines 445-10649 (about 625850 bytes), Dart wrapper (getAbogusUrl*, generateMsToken) from line 10650 (4540 bytes).
- MSSDK / X-Bogus / frontierSign (kWebMsSDK, about 626 KB embedded JS via dart_quickjs) is danmaku-only: used for signature param on webcast/im/fetch/ and wss webcast/im/push/v2/ socket (douyin_danmaku.dart _fetchImContext/_buildSocketUrl, DouyinSign.getSignatureForParams over MD5 of live_id=1,aid=6383,...room_id=...). Not needed for room info or play URLs. Our CLI (no danmaku) must not embed it.
- JS is static/embedded, never fetched live, in all sources. Rotation risk: if Douyin rotates custom alphabets/constants, a_bogus breaks until port updated (see breakages).
- msToken: client-random (above); no server issuance needed for enter.

## Response -> model mapping

Room fields (SimpleLive _getRoomDetailByWebRidApi / getRoomDetailByRoomId; biliup check_stream/get_room_info):
- title = room.title
- streamer = room.owner.nickname; when offline web/enter payload has no room owner, use data.user.nickname (SimpleLive) / roomInfo.anchor.nickname (HTML path). Avatar = owner.avatar_thumb.url_list[0] (offline: data.user.avatar_thumb.url_list[0]).
- id_str = per-session room_id; owner.web_rid = stable web_rid; cover.url_list[0]; online count = room_view_stats.display_value; bio = owner.signature.

Stream block = room.stream_url:
- flv_pull_url: map quality-key -> FLV URL (one CDN URL per quality).
- hls_pull_url_map: map quality-key -> HLS (.m3u8) URL.
- hls_pull_url, rtmp_pull_url: single origin URLs (yt-dlp TikTokLive reads these too, tiktok.py 1697-1707).
- live_core_sdk_data.pull_data.stream_data: a JSON string that parses to {data: {<quality>: {main: {flv, hls, sdk_params}}}}; sdk_params is itself a JSON string with VCodec, vbitrate, resolution.
- pull_datas (optional): map of alternative (double-screen / second orientation) entries each with own stream_data. Recorder/streamget prefer first pull_datas entry when present; biliup uses it only under double_screen option; enumerate as extra lines if present.

Enumeration rules that work across sources:
- SimpleLive getPlayQualites: iterate pull_data.options.qualities[] (name, level, sdk_key), join stream_data.data[sdk_key].main flv/hls; fallback when stream_data not JSON-object-shaped: positional index values[length - level] into flv_pull_url / hls_pull_url_map.
- biliup select_stream_url: parse stream_data.data object; quality preference origin > uhd > hd > sd > ld > md with nearest fallback both directions; take /main/flv or /main/hls; force http to https; special ao.main.flv true-origin path strips only_audio=1 param.
- Recorder/streamget: ensure ORIGIN entry by taking stream_data.data.origin.main flv/hls + codec suffix from sdk_params VCodec and merging into flv_pull_url / hls_pull_url_map (Recorder spider.py 127-137; streamget _get_web_stream_data same merge). Without merge origin tier may be missing from maps.
- Streamlink: lowercases flv_pull_url keys as quality names; weights full_hd1 > hd1 > sd2 > sd1, noting no bitrate info in JSON anymore (douyin.py 34-42). Yields FLV only.
- yt-dlp TikTokLive (same upstream shape, different host) iterates stream_data.data items and emits both flv-<quality> and hls-<quality> from main.flv/main.hls, plus flv_pull_url dict entries (tiktok.py 1659-1718).

For our CLI model: for each quality key, emit every distinct URL in (a) flv_pull_url, (b) hls_pull_url_map, (c) parsed stream_data.data[q].main flv/hls (codec suffix handling), (d) pull_datas stream_data equivalents. De-duplicate identical URLs. There is no separate line/CDN list in payload - each quality URL host is its CDN line; maps above are the enumeration.

HLS master playlists do not need variant parsing: every source returns per-quality .m3u8 URL directly and uses it as-is. Recorder get_play_url_list helper (fetch m3u8, sort lines by BANDWIDTH, spider.py 50-65) exists but its call sites are for other platforms, not Douyin. Whether Douyin per-quality .m3u8 is itself a master playlist is UNVERIFIED (we did not fetch one); no source depends on answer.

## Live-status detection

- room.status == 2 means live; 4 means ended/offline (SimpleLive _getRoomDetailByWebRidApi, getRoomDetailByRoomId redirects by web_rid when stale room_id shows 4; streamlink _STATUS_LIVE = 2, douyin.py 32 and 115; Recorder/streamget status == 2 gates; biliup status != 2 means offline).
- SimpleLive also accepts live_status / room_status / status_str candidates (_isDouyinLiveStatus).
- Biliup adds two replay guards: finish_time > 0 means offline even if status == 2, and any chosen URL containing rtm_expr_tag=reflow_room_info is a replay not live (douyin.rs get_room_info, select_stream_url filter + test replay_streams_are_rejected_instead_of_recorded).
- Offline web payloads still carry streamer info via data.user / anchor (above), so title/streamer can be printed with status offline.

## Anonymous limits and login wall

- 2026-11 change (SimpleLive comments, douyin_site.dart lines 30-34, 83-91 and _filterDuplicatedQualities doc): tourist (ttwid-only) requests now receive a fake top tier - labelled origin/Blu-ray stream actually points at lower stream (example given: origin -> hd 720p stream, same unique_id tier suffix). True origin (e.g. or4 tier) only issued to logged-in full-cookie requests. SimpleLive de-duplicates tiers by last segment of URL unique_id param (..._flv_hd vs ..._flv_or4), falling back to full URL path. Practical anonymous ceiling: effectively HD; do not trust origin label without this check.
- With user-supplied full login cookie, enter uses it and true origin can be issued (SimpleLive _roomEnterCookie; biliup douyin_cookie credential).
- Login wall enter_mode == 1: some rooms return no room from web/enter anonymously (only user + QR login prompt). Both SimpleLive and biliup then fall back to reflow via sec_uid (data.user.sec_uid from enter, or anchor.sec_uid from HTML). When wall triggers is UNVERIFIED.
- Risk control signals: empty body means Recorder raises it triggered risk control; HTTP 444 thrown from SimpleLive _getWebCookie; missing data.user + prompts handled by biliup as possible ban/risk-control.
- VR rooms: empty data.data means VR live not supported (Recorder/streamget); missing stream_url means use app share link (Recorder).
- Geo/proxy: Recorder and streamget thread proxy_addr through every Douyin call and Recorder has abroad flag in m3u8 helper, implying author expects some users to need proxy (presumably CN exit). No source states hard geo-block rule; treat proxy needed outside China as UNVERIFIED. Our binary should accept optional proxy env/flag but default direct.

## Known recent breakages / churn

- 2026-11 fake-top-quality for tourists (above) - current, handled by SimpleLive filtering.
- Login-wall enter_mode=1 on web/enter - handled by reflow fallback in SimpleLive/biliup.
- HTML/RSC embedding churn: streamget CHANGELOG 4.0.9 (2026-03-28) Fixed Douyin live stream parsing, added VR live support, stream_orientation; 4.0.8 (2025-08-27) Fix douyin double quotation marks error. Streamlink __pace_f.push regex vs streamget __rsc_f.push regexes show payload format keeps moving - HTML scraping is fragile path; prefer enter/reflow JSON APIs.
- yt-dlp has never had Douyin live (only VOD + TikTok live) - do not model on it.
- Seam (Rust, last push 2024-01-22) predates a_bogus enforcement/login wall/fake-quality handling; its unsigned enter + origin-only extraction is almost certainly broken now (UNVERIFIED without live probe).

## Example room IDs / URLs for testing

These IDs are hard-coded in cited sources tests/examples; current liveness/popularity is UNVERIFIED.
- https://www.douyin.com/live/68621666216 - biliup ignored integration test default URL (douyin.rs test douyin_live_room_resolves_and_streams_flv, env DOUYIN_TEST_URL). Verifier probe 2026-12-16: GET returned HTTP 200 with embedded roomStore/streamStore present but roomInfo empty, so this room was not live at probe time.
- https://live.douyin.com/745964462470 - Recorder README example live room (README lines 115, 128).
- https://live.douyin.com/335354047186 - Referer hard-coded in Recorder spider.py and streamget _get_web_stream_data (suggests commonly-live test room at time of writing, UNVERIFIED).
- Short-link form example: https://v.douyin.com/iQLgKSj/ (Recorder src/room.py line 147 demo).
- Seam test macro uses room macro id 7274955926023686967 (per-session room_id, not web_rid) - not suitable as stable test URL.

## Recommended Rust approach

- Parse input URL: extract web_rid from live.douyin.com/<id>, www.douyin.com/live/<id>, www.douyin.com/+<id>; follow redirects for v.douyin.com short links to harvest room_id/sec_user_id; support /user/<sec_uid> via RENDER_DATA web_rid or sec_uid->reflow; support bare 19-digit room_id via reflow. Use biliup web_rid_from_live_url/resolve_room_keys as model.
- Cookies: implement biliup anonymous bootstrap - POST ttwid union-register, cache it, fall back to shipped constant; synthesize odin_ttid (160 hex) and __ac_nonce (21 hex); if Netscape cookies file given, top it up same way (append ttwid only if missing).
- Signing: port biliup native Rust ABogus (SM3+RC4+custom base64, MIT) - no JS engine, no rquickjs, no MSSDK blob. Keep UA constant and identical between signing and sending (QQBrowser Chrome/116 or biliup Chrome/142 - pick one and keep browser_version param in sync).
- Primary request: signed GET /webcast/room/web/enter/ with Referer https://live.douyin.com/<web_rid>, random msToken (184-char charset fine), is_need_double_stream=false (add true handling later only if pull_datas matters).
- Fallbacks in order: (1) reflow by sec_uid from enter payload data.user.sec_uid (try unsigned first per SimpleLive, retry signed if empty - UNVERIFIED which required), (2) reflow by room_id, (3) HTML scrape of state.roomStore (last resort, fragile).
- Status: status==2 live, 4 offline; apply biliup finish_time>0 and rtm_expr_tag=reflow_room_info replay guards.
- Streams: merge flv_pull_url + hls_pull_url_map + parsed live_core_sdk_data.pull_data.stream_data.data[*].main flv/hls (inject ORIGIN from data.origin.main with codec=VCodec), dedupe by URL, force https, print quality x format(CDN URL) rows; do not fetch/parse HLS playlists.
- Fake-quality guard: drop higher tier whose unique_id last segment (or URL path) matches already-seen lower tier (SimpleLive _filterDuplicatedQualities); label output honestly - anonymous top tier is not true origin.
- Print headers per stream (Referer/UA/Cookie) as sources do for pull requests, in case user feeds URLs to player that needs them; keep CLI print-only (no download).
- Optional full-cookie file: when present send on enter (true origin possible); when absent never prompt for login.
- Tests: unit-test URL parsing (biliup cases), stream_data parsing, replay/fake-tier filters with fixtures like biliup; one ignored live smoke test defaulting to https://www.douyin.com/live/68621666216 gated on actually-live.

## Open questions (unverified)

- Does unsigned reflow (SimpleLive style) still succeed for all rooms, or is a_bogus now required there too?
- Are Douyin per-quality .m3u8 URLs master playlists (needing variant expansion for every quality) or media playlists?
- Is CN-exit proxy required from outside China, or only recommended?
- How often does Douyin rotate a_bogus constants, and what is failure mode (empty body vs error JSON)?
- Current liveness of example room IDs above (68621666216, 745964462470, 335354047186).

## Verification

Verified 2026-12-16 by independent re-read of the cited sources (gh api raw) plus one live probe.

Confirmed (re-read this session):
- Repo freshness matches the table: biliup pushed 2026-12-16, SimpleLive 2026-12-10, streamlink 2026-12-15, yt-dlp 2026-12-14, streamget repo 2026-12-01, Recorder 2026-04-01, seam 2024-01-22. No newer commit changed any cited Douyin approach: latest Douyin-file commits are biliup replay-guard fix 2026-08-22, SimpleLive fake-origin fix 2026-11-29, streamlink douyin schema fix 2026-05-18, streamget orientation 2026-03-28, Recorder spider 2025-10-25.
- biliup douyin.rs: ttwid union-register POST with DEFAULT_TTWID fallback not cached (136-167, 537-563), odin_ttid 160 hex and __ac_nonce 21 hex (565-575), msToken 184 chars, Chrome/142 UA (line 24), web_rid_from_live_url (518-528), signed web/enter with is_need_double_stream=false (248-263), signed reflow app_id 1128 with generated verifyFp and msToken (265-295), replay guards finish_time and rtm_expr_tag=reflow_room_info (351-356, 444-445), native Rust SM3 via libsm and ABogus (669-981).
- SimpleLive douyin_site.dart: kDefaultCookie ttwid-only (33-34), length <= 16 web_rid heuristic (799), Nov 2026 fake-origin comments (30-32, 80-82), enter_mode=1 to sec_uid reflow fallback (980-988, 1248-1253), unsigned reflow comment and params app_id 1128 / room_id 2 (1199-1211), _getWebCookie HEAD harvest with 444 handling (1094-1147), _filterDuplicatedQualities by unique_id last segment (1471-1525), enter browser_version 125.0.0.0 (1285).
- douyin_sign.dart is 648145 bytes (wc -c); kABogus starts line 7, kWebMsSDK line 445, Dart wrapper from 10650. MSSDK is danmaku-only: douyin_danmaku.dart uses getSignatureForParams for im/fetch and the wss push socket (lines 48, 143-149, 255). Skip-MSSDK guidance stands.
- streamget live_stream.py: Chrome/123 enter UA with hardcoded ttwid (77-79), msToken empty (96), ab_sign signing (100-101), signed reflow (255-256), ORIGIN merge with VCodec codec suffix (142-150). Recorder spider.py: header dated 2025-10-23, ORIGIN merge (127-137), signed reflow (167). ab_sign sizes exact: Recorder 13697 bytes / 454 lines, streamget 13671 / 453.
- streamlink douyin.py verbatim: __pace_f.push scrape, _STATUS_LIVE = 2, FLV only, uuid-based __ac_nonce, quality weights full_hd1 > hd1 > sd2 > sd1.
- yt-dlp tiktok.py: DouyinIE video-only (1371-1372), TikTokLiveIE on webcast.tiktok.com (1574, 1657), stream_data and flv_pull_url enumeration (1662-1718). No Douyin live extractor exists.
- seam douyin.rs: unsigned enter with browser_version=94.0.4606.81 and cookie-required-not-login comment (17, 26). Stale assessment stands.

Corrected in place:
- a_bogus final step conflated the Python and Rust ports (see Signature section, rewritten): Python does RC4 key chr(121) then result_encrypt s4 plus literal =; Rust biliup does transform_bytes over a 256-entry big-array then abogus_encode alphabet 0, with = as padding only. Also added the cus salt before SM3 hashing in the Rust port.
- kABogus block size 17572 bytes corrected to about 17.3 KB (measured lines 7-444 slice, 17275 chars).
- License cells corrected: streamlink BSD-2-Clause, yt-dlp Unlicense, seam MIT (GitHub SPDX).
- Example room 68621666216 annotated with the probe result below.

Live probe (one request by verifier, 2026-12-16): GET https://live.douyin.com/68621666216 with no HTTPS_PROXY set (direct connection), HTTP 200, 1039794 bytes. The page still embeds RSC state containing roomStore and streamStore keys, so the HTML-fallback shape is intact. However roomStore.roomInfo was empty and streamStore was empty for this room: 68621666216 was not live at probe time, or anonymous HTML suppresses room data. The signed web/enter endpoint was not probed (it requires a_bogus), so enter and reflow response shapes remain source-confirmed only. No refutation of the primary flow was obtained.

Not re-checked this session, remain UNVERIFIED (as originally cited): URL-resolution minutiae (v.douyin.com short-link redirect targets, /user/ sec_uid lengths 55/76, RENDER_DATA web_rid extraction, unique_id redirect flow), the legacy X-Bogus-via-execjs claim, the exact PlatformIdentity QQBrowser UA string, Recorder msToken-empty detail, biliup URL-parsing test line numbers, whether per-quality m3u8 URLs are master or media playlists, whether a CN-exit proxy is required outside China, whether unsigned reflow works for all rooms, a_bogus rotation cadence, and liveness of 745964462470 and 335354047186.
