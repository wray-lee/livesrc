# Bilibili live stream URL research (late 2026)

Scope: given a live.bilibili.com room URL, print room info (title, streamer, live status) and every stream URL by quality x CDN line x format (flv/hls). No download, no danmaku, no login flow. Optional Netscape cookies file only.

## Sources read and freshness

All read via gh api repos/<o>/<r>/contents/<path> --jq .content | base64 -d on 2026-12-16. No clones.

- June6699/dart_simple_live (primary port source): simple_live_core/lib/src/bilibili_site.dart, simple_live_core/lib/src/common/platform_identity.dart. Repo HEAD 2026-12-10. Latest bilibili changes: 2026-10-26 (danmaku -352 fallback), 2026-07-07 (playinfo 429 throttle).
- yt-dlp/yt-dlp: yt_dlp/extractor/bilibili.py class BiliLiveIE. Repo HEAD 2026-12-14. Latest bilibili change 2026-12-12 [ie/bilibili] Fix download errors (#18203).
- streamlink/streamlink: src/streamlink/plugins/bilibili.py. Repo HEAD 2026-12-15, but plugin logic last changed 2024-12-10.
- ihmily/streamget: streamget/platforms/bilibili/live_stream.py. Repo HEAD 2026-09-05.
- ihmily/DouyinLiveRecorder: pushed_at 2026-04-01. Repo description lists Bilibili among 40+ platforms, but no bilibili fetch file was read in the original research; not used. Internals UNVERIFIED.
- biliup/biliup: HEAD 2026-12-16, recording/upload tool per repo description. No live URL extractor used; not a fetch reference. UNVERIFIED.
- Borber/seam (Rust, stale): crates/core/src/live/bili.rs on master. HEAD 2023-11-30.

Freshest play-path logic: dart_simple_live (2026-07-07 play-info 429 throttle; 2026-10-26 danmaku-only -352 fallback) for room detail, WBI signing, buvid handling and 429 handling; yt-dlp bilibili.py live logic last substantively changed 2026-07-03 'Fix API extraction (#13730)'. The 2026-12-12 fix (#18203) only adds http_chunk_size downloader_options (10 MiB) in BilibiliBaseIE and does not touch BiliLiveIE/getRoomPlayInfo (verified by diff, 2026-12-16). Streamlink plugin logic is effectively 2024 vintage despite a fresh repo HEAD (only logger/typing commits since; last logic commits 2024-01-18 v1 re-add and 2024-12-10 MPEG-TS accept).

Citation URLs: https://github.com/June6699/dart_simple_live/blob/main/simple_live_core/lib/src/bilibili_site.dart ; https://github.com/yt-dlp/yt-dlp/blob/main/yt_dlp/extractor/bilibili.py ; https://github.com/streamlink/streamlink/blob/main/src/streamlink/plugins/bilibili.py ; https://github.com/ihmily/streamget/blob/main/streamget/platforms/bilibili/live_stream.py ; https://github.com/Borber/seam/blob/master/crates/core/src/live/bili.rs

## Accepted URL forms and room id resolution

- https://live.bilibili.com/<digits>, short ids allowed (example 196). yt-dlp regex: live.bilibili.com/(?:blanc/)?(?P<id>digits) (yt-dlp/yt-dlp:yt_dlp/extractor/bilibili.py, BiliLiveIE._VALID_URL).
- https://live.bilibili.com/blanc/<digits> also accepted (same regex, test case present).
- Query strings after the id are ignored: ?broadcast_type=0&is_room_feed=1?spm_id_from=... is an only_matching test case in yt-dlp. Streamlink matcher stops at /?# (streamlink/streamlink:src/streamlink/plugins/bilibili.py). Streamget splits on ? then takes the last / segment (ihmily/streamget:streamget/platforms/bilibili/live_stream.py).
- Short id is not the real room id. yt-dlp test: URL live.bilibili.com/196 expected info id 33989 (stale: live get_info on 2026-12-16 returned room_id 263605, short_id 196; the test id/title are historical and hidden behind skip:not live, so do not treat 33989 as the resolution target). Dart resolves the real id from getInfoByRoom response data.room_info.room_id (June6699/dart_simple_live:simple_live_core/lib/src/bilibili_site.dart, getRoomDetail). Seam resolves it from room_init response data.room_id (Borber/seam:crates/core/src/live/bili.rs). Play-info endpoints in yt-dlp and streamlink are nevertheless called with the URL id directly and work, so resolution is needed for display/canonical URL and is safest before quality requests (dart does this).

## Exact request sequence

Required headers on API calls (dart getHeader(), streamget _get_pc_headers()):
- User-Agent: dart default Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/126.0.0.0 Safari/537.36 Edg/126.0.0.0 (June6699/dart_simple_live:simple_live_core/lib/src/common/platform_identity.dart, bilibiliUserAgent). Streamget PC UA is Firefox 115 on Windows; mobile UA is SamsungBrowser 14.2 Android 11 (ihmily/streamget:streamget/platforms/bilibili/live_stream.py).
- Referer: https://live.bilibili.com/ (dart kDefaultReferer). Streamget sends Origin: https://live.bilibili.com and a room Referer https://live.bilibili.com/26066074.
- Cookie: buvid3=<b_3>;buvid4=<b_4>; when anonymous (dart getHeader()).

Step 0 (anonymous cookies, once): GET https://api.bilibili.com/x/frontend/finger/spi returns data {b_3, b_4}; send those as buvid3/buvid4 (dart getBuvid()). If a supplied cookie string already contains buvid3=, dart parses it by regex instead of fetching. Any user cookie (SESSDATA etc. from the optional Netscape file) is appended; dart builds cookie + buvid3 + buvid4 if missing. Streamget PC fallback when no cookie: hardcoded __ac_nonce=064caded4009deafd8b89; (ihmily/streamget:streamget/platforms/bilibili/live_stream.py). UNVERIFIED whether that hardcoded nonce is still accepted in late 2026; do not rely on it.

Step 1 (room info, pick one):
- Unsigned: GET https://api.live.bilibili.com/room/v1/Room/get_info?id=<id> (yt-dlp _call_api room/v1/Room/get_info with {'id': room_id}). Dart getLiveStatus uses the same endpoint with query room_id=<id> and reads data.live_status. Both param names appear in current sources. Verified live 2026-12-16: both id=196 and room_id=196 returned code 0 with identical data (no cookie sent), so either works today; prefer id= per yt-dlp.
- Unsigned alternative: GET https://api.live.bilibili.com/room/v1/Room/room_init?id=<id> returns data {uid, live_status, room_id} (ihmily/streamget fetch_web_stream_data; Borber/seam INIT_URL).
- Rich info (title, cover, online, area, streamer name/avatar, description): GET https://api.live.bilibili.com/xlive/web-room/v1/index/getInfoByRoom?room_id=<id> plus WBI signature (see Signature). Response data.room_info {room_id, title, cover, online, live_status, live_start_time, description, area_id, area_name, parent_area_id, parent_area_name}, data.anchor_info.base_info {uname, face} (dart getRoomInfo / getRoomDetail). Streamget gets uname separately from GET https://api.live.bilibili.com/live_user/v1/Master/info?uid=<uid> and title from getH5InfoByRoom; that is more requests for less data, skip it where getInfoByRoom works.

Step 2 (live check): live_status == 1 means live. 0 offline, 2 round/replay (streamlink constants SHOW_STATUS_OFFLINE=0, SHOW_STATUS_ONLINE=1, SHOW_STATUS_ROUND=2, and streamlink treats != 1 as offline). Sources: yt-dlp raises 'Streamer is not live' when room_data.live_status == 0; dart getLiveStatus returns live_status == 1; streamget checks data.live_status == 0 on the play-info response too.

Step 3 (quality enumeration, one call): GET https://api.live.bilibili.com/xlive/web-room/v2/index/getRoomPlayInfo with room_id=<real_id>&protocol=0,1&format=0,1,2&codec=0,1&platform=web and no qn (dart getPlayQualites). Read data.playurl_info.playurl.g_qn_desc[] {qn, desc} for labels and the union of accept_qn across stream[].format[].codec[]. Dart reads only stream[0].format[0].codec[0].accept_qn; seam takes the max accept_qn across all streams (Borber/seam:crates/core/src/live/bili.rs). Prefer the union/max across all codecs; dart first-codec shortcut is a risk if the first codec is truncated. If the playurl object or accept list is empty, dart throws a user-facing error.

Step 4 (URLs per quality, one call per accepted qn): same endpoint with qn=<qn>&protocol=0,1&format=0,2&codec=0&platform=web (dart getPlayUrls). Yt-dlp instead loops every qn in its hardcoded map and keeps codecs where current_qn == qn, requesting codec=0,1, format=0,2, mask=0, no_playurl=0, protocol=0,1, platform=web (yt-dlp _parse_formats, _real_extract). Streamlink makes a single call with qn=0&no_playurl=0&mask=1&protocol=0,1&format=0,1,2&codec=0,1,2&dolby=5&panorama=1 but its schema then filters to protocol_name=http_hls, format_name in (fmp4, ts), codec_name=avc only (streamlink _get_api_v2_playinfo, _schema_v2_streams); flv is not yielded from v2. Streamget fallback call adds ptype=8&dolby=5&panorama=1&hdr_type=0,1 (ihmily/streamget get_bilibili_stream_data). For a print-everything CLI, request the widest set (protocol=0,1&format=0,1,2&codec=0,1,2) per accepted qn and label output by the returned names; do not copy dart narrower format=0,2&codec=0 or streamlink avc-only filter if the goal is every combination.

Throttle: dart serializes all getRoomPlayInfo calls through a queue with minimum 450ms between requests and retries HTTP 429 after 800ms then 1600ms (dart _throttlePlayInfoRequest / _getRoomPlayInfo, commit 2026-07-07). Adopt the same; a per-qn loop without throttling (yt-dlp) is the risky pattern for a CLI that prints many qualities.

Step 5 (optional fallback, legacy v1; note streamlink actually tries v1 FIRST, then the NEPTUNE page scrape, then the v2 API, the reverse of this recommendation): GET https://api.live.bilibili.com/room/v1/Room/playUrl?cid=<id>&platform=web&quality=4 returns data.durl[].url (streamlink _get_api_v1_playurl). Streamget calls it with qn=10000 first and prefers a URL containing d1--cn-gotcha, else the last durl (ihmily/streamget get_bilibili_stream_data); that host substring heuristic is brittle, UNVERIFIED current. Streamlink HEAD-checks each v1 URL and skips status >= 400. Use v1 only when playurl_info is empty; it carries no quality/format matrix.

Alternative fallback (streamlink page scrape): GET <room page URL>, extract JSON after window.__NEPTUNE_IS_MY_WAIFU__= from the first matching script tag; roomInitRes.data {live_status, playurl_info} and roomInfoRes.data {room_info{live_id,title,area_name}, anchor_info.base_info.uname} (streamlink _get_page_playinfo). Same stream structure as step 3/4. Skip in v1 of our CLI; v1 API fallback is simpler.

Headers to print alongside returned URLs (players need them):
- dart getPlayUrls returns headers Referer: https://live.bilibili.com and User-Agent Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/115.0.0.0 Safari/537.36 Edg/115.0.1901.188 (bilibiliRoomUserAgent in platform_identity.dart).
- yt-dlp output http_headers: {Referer: <room url>}.

## Signature / encryption

- WBI signature, needed only for getInfoByRoom (dart wraps it) and for danmaku info / recommend lists (out of scope). Algorithm is plain MD5, no JS execution, no rquickjs needed (dart getWbiSign / getMixinKey / getWbiKeys):
  1. GET https://api.bilibili.com/x/web-interface/nav with the buvid header; read data.wbi_img.img_url and data.wbi_img.sub_url; img_key/sub_key are the filename without extension.
  2. mixinKey = first 32 chars of the permutation of (img_key + sub_key) by the fixed 64-entry table mixinKeyEncTab in bilibili_site.dart.
  3. Add wts=<unix seconds>, sort params by key, strip characters !'()* from values, build k=urlencode(v)&..., w_rid = md5(query + mixinKey), send params plus wts and w_rid.
  Keys are fetched live from nav and cached in-process (dart static kImgKey/kSubKey). No static JS, nothing to download.
- getRoomPlayInfo, get_info, room_init, v1 playUrl: no signature in any of the four current sources (yt-dlp, streamlink, streamget all send plain query params).
- dart defines getAccessId(): GET https://live.bilibili.com/lol and regex access_id. Grep of current bilibili_site.dart shows it is defined but never called on the play path. Treat as dead code; do not port.
- The window.__NEPTUNE_IS_MY_WAIFU__ page JSON is server-rendered data, not a JS signing challenge.

## Response to model mapping

Play-info shape (all sources agree): data.playurl_info.playurl.stream[] where each stream has protocol_name (http_stream / http_hls in streamlink schema filter), each format[] has format_name (flv in yt-dlp test ext; fmp4, ts accepted by streamlink for HLS), each codec[] has codec_name (streamlink filters to avc), base_url, current_qn, accept_qn[], and url_info[] {host, extra}.

- Stream URL = host + base_url + extra, verbatim, in every source (dart getPlayUrls, yt-dlp _parse_formats, streamlink _get_streams, streamget, seam). Each url_info entry is one CDN line for the same quality/format/codec.
- Line ordering: dart sorts URLs containing mcdn last.
- Quality labels: prefer server g_qn_desc {qn, desc} (dart). Fallback hardcoded map in yt-dlp _FORMATS: 80 low (SD), 150 high_res (HD), 250 ultra_high_res (UHD), 400 blue_ray (BD), 10000 source (OD), 20000 4K, 30000 dolby. Streamget comment lists the same qn meanings.
- The numeric protocol/format/codec request values (0,1 / 0,1,2 / 0,1,2) are not documented in sources; label output from returned protocol_name/format_name/codec_name strings, not from request numbers. UNVERIFIED exact numeric mapping.
- HLS master playlists: no source fetches or parses the .m3u8. Yt-dlp emits the URL as a format, streamlink wraps it in HLSStream (parsing happens inside streamlink, not the plugin), dart hands URLs to the player. UNVERIFIED whether a returned http_hls URL is a master or media playlist; players handle both. CLI should print the URL as-is grouped by qn/format/codec/host and not parse variants. That is the whole surface: quality x line x format is already enumerated by play-info.
- Print live_time / live_start_time as broadcast start if wanted (yt-dlp timestamp from stream_data.live_time; dart showTime from room_info.live_start_time).

## Anonymous limits, geo, risk control

- Seam (2023, stale) comment in code: without cookie only 480P, with cookie source quality (Borber/seam:crates/core/src/live/bili.rs, get_bili_stream_info doc comment).
- Streamget (current code) comment on getRoomPlayInfo fallback: the web page restricts it, a logged-in cookie is needed to get the highest quality (ihmily/streamget:streamget/platforms/bilibili/live_stream.py).
- Dart works anonymous with only buvid3/buvid4 headers (getNologinHeader exists for the danmaku fallback; getHeader with empty cookie sends buvid only) but does not hardcode a quality cap; it prints whatever accept_qn the server returns and errors if none.
- Conclusion: anonymous max quality in late 2026 is UNVERIFIED from sources alone (2023 claim says 480P; streamget says login needed for highest). Design rule: enumerate accept_qn/g_qn_desc from the actual response for the active cookie jar, never assume 10000. 20000 (4K) and 30000 (dolby) availability anonymously is UNVERIFIED. Live probe 2026-12-16: unsigned get_info with no cookie at all returned code 0 (room 196, offline), so buvid is not required for that endpoint from this network; the play-info ceiling is still UNVERIFIED (room offline at probe time).
- Geo/region: no source mentions a geo block for bilibili live or a China proxy requirement (streamget proxy_addr is generic plumbing). UNVERIFIED. Test from the deployment network; outside-CN behavior is not documented in these sources.
- Rate limiting is real for play-info: dart added the 450ms serial throttle + 429 retry on 2026-07-07. Error code -352 (risk control) is documented in dart only for the danmaku info endpoint (commit 2026-10-26, issue #150), not for play-info. UNVERIFIED for play-info.

## Live status detection

- Primary: get_info or room_init or getInfoByRoom live_status == 1 (see Step 2). 2 = round/replay, treat as not live for stream printing but report the raw value.
- Secondary sanity check: play-info response data.live_status (streamget) and empty playurl_info when offline.
- Exit behavior choice for our CLI: print room info with status offline and exit 0; do not error. UNVERIFIED product choice, pick one and keep it.

## Known recent breakages

- yt-dlp: 2026-12-12 [ie/bilibili] Fix download errors (#18203) closing #17847 and #18141: diff inspected 2026-12-16, it adds _DL_OPTS http_chunk_size (10 MiB) downloader_options in BilibiliBaseIE and makes BilibiliAudioBaseIE extend BilibiliBaseIE; no BiliLiveIE/play-info change. 2026-07-03 Fix API extraction (#13730, bilibili.py +93/-28): file stats only, hunk-level breakage still UNVERIFIED. Port live logic from current HEAD, not from memory.
- dart_simple_live: 2026-07-07 Fix Bilibili play info rate limiting (429 on getRoomPlayInfo, hence throttle). 2026-10-26 danmaku getDanmuInfo blocked with -352 for login cookies, fixed by anonymous fallback; danmaku only, out of scope.
- streamlink: 2024-01-18 'add back HTTPStream from v1 API' (ac030af) and 2024-12-10 'accept MPEG-TS HLS streams' (be982f2); the v2 schema filters to http_hls + fmp4/ts + avc, so flv comes via v1 durl. Only logger/typing commits since (2026-02-11/14).
- seam (stale 2023-11-30): uses platform=h5&ptype=8, calls getInfoByRoom unsigned (dart now WBI-signs it, so seam info call likely fails today, UNVERIFIED live), conflates offline with other errors (live_status != 1 returns generic None), single-qn-then-max logic. Do not port seam except the max-accept_qn idea.
- streamget: inherits a brittle v1 host heuristic (d1--cn-gotcha substring) and a hardcoded __ac_nonce fallback cookie; both UNVERIFIED current. Its PC/mobile header sets and endpoint params are the useful parts.

## Test rooms

Only room ids appearing in sources (none source-verified as live at test time; all UNVERIFIED for current popularity):
- https://live.bilibili.com/196 and https://live.bilibili.com/blanc/196: yt-dlp _TESTS canonical cases (test expects skip: not live most of the time).
- https://live.bilibili.com/26066074: streamget hardcoded example Referer room. UNVERIFIED status/popularity.
For a guaranteed-live smoke test, resolve a currently live room at test time from the recommend/area APIs (dart getRecommendRooms getListByArea, getCategoryRooms getRoomList) rather than hardcoding a popular id. UNVERIFIED which rooms are live on any given day.

## Recommended Rust approach

1. Parse input with regex ^https?://live.bilibili.com/(?:blanc/)?(digits) (also accept a bare numeric id); strip query/fragment. Port of yt-dlp _VALID_URL.
2. Blocking reqwest + rustls client, User-Agent = dart Edg 126 string, Referer: https://live.bilibili.com/, Origin: https://live.bilibili.com.
3. Fetch buvid3/buvid4 once from api.bilibili.com/x/frontend/finger/spi, keep in the cookie jar; if the optional Netscape file supplies buvid3, use it. Merge file cookies (SESSDATA etc.) when present.
4. Room info via getInfoByRoom with a pure-MD5 WBI signer (about 40 lines: nav keys, mixin table, wts, sorted params, w_rid). No JS engine, no rquickjs. Fall back to unsigned room/v1/Room/get_info?id= if the signed call fails.
5. Resolve real room_id; if live_status != 1, print title/streamer/status and exit without play requests.
6. One getRoomPlayInfo call (protocol=0,1&format=0,1,2&codec=0,1&platform=web, no qn) to read g_qn_desc plus the union of accept_qn across all codecs.
7. Per accepted qn, re-request play-info with the widest filters (protocol=0,1&format=0,1,2&codec=0,1,2&qn=<qn>); serialize calls at >=450ms intervals, retry 429 at 800ms/1600ms (dart pattern).
8. Build URL = host + base_url + extra for every url_info; group output quality > protocol_name > format_name/codec_name > host; sort hosts containing mcdn last; print the player headers block (Referer + Edg 115 room UA).
9. Fallback only if playurl_info is empty: v1 room/v1/Room/playUrl?cid=<id>&platform=web&quality=4, print data.durl[].url as unknown-quality http_stream. Skip the NEPTUNE page scrape in v1.
10. Treat any code != 0 as a hard error showing the server message (yt-dlp _call_api pattern), and test against room 196 plus its blanc form; record the anonymous accept_qn ceiling observed from a China-network IP before documenting limits.

Skipped: live network probes against bilibili (no requests sent in this research), yt-dlp/streamlink diff inspection for the Dec 2026 fixes, biliup and DouyinLiveRecorder internals (not fetch references). Risk: anonymous quality ceiling could not be verified from sources alone (marked UNVERIFIED above; confirm with one live run against a live room). The get_info id= vs room_id= question was resolved by live probe on 2026-12-16 (both accepted).
## Verification (2026-12-16, adversarial re-read)

Method: re-fetched all six cited source files via gh api repos/<o>/<r>/contents/<path> (no clones); rechecked HEAD and per-file commit dates via gh api; inspected the yt-dlp #18203 diff; made one small live probe (curl, 20s timeout, no proxy env set in this shell, no cookies sent): GET /x/frontend/finger/spi and GET room/v1/Room/get_info for room 196 with both id= and room_id=.

Confirmed:
- Repo freshness dates match current HEADs (dart_simple_live 2026-12-10, yt-dlp 2026-12-14, streamlink 2026-12-15, streamget 2026-09-05, seam 2023-11-30) and per-file latest commits (dart bilibili_site.dart 2026-10-26 danmaku -352 fallback, 2026-07-07 play-info 429 throttle; yt-dlp bilibili.py 2026-12-12, 2026-07-03).
- URL regex with optional blanc/, blanc test case, query-string only_matching case, _FORMATS values (yt-dlp BiliLiveIE).
- dart: buvid b_3/b_4 from finger/spi, cookie-string buvid regex parse, getHeader/getNologinHeader, 450ms serial throttle queue, 429 retry after 800ms then 1600ms, getPlayQualites params (protocol=0,1, format=0,1,2, codec=0,1, platform=web, no qn) reading stream[0].format[0].codec[0].accept_qn, g_qn_desc labels, getPlayUrls params (format=0,2, codec=0, qn), host+base_url+extra, mcdn-last sort, Edg115 room UA plus Referer headers, WBI signing (nav wbi_img keys, mixinKeyEncTab permutation, wts, sorted params, strip !'()* from values, w_rid=md5(query+mixinKey)), getAccessId defined but never called, getLiveStatus using room_id= on get_info, getRoomInfo using WBI-signed getInfoByRoom.
- yt-dlp: get_info with id=, live_status==0 raises 'Streamer is not live', per-qn getRoomPlayInfo loop (codec=0,1, format=0,2, mask=0, no_playurl=0, protocol=0,1), current_qn filter, host+base_url+extra, Referer http_headers, code!=0 error path.
- streamlink: matcher [^/?#]+, status constants 0/1/2 with !=1 treated offline, v1 playUrl (cid, platform=web, quality=4) returning data.durl[].url, HEAD skip for status >=400, NEPTUNE page fields, v2 params (qn=0, no_playurl=0, mask=1, protocol=0,1, format=0,1,2, codec=0,1,2, dolby=5, panorama=1).
- streamget: hardcoded __ac_nonce PC fallback, Referer room 26066074, d1--cn-gotcha preference else last durl, qn comment map, login-needed-for-highest comment, room_init plus Master/info plus getH5InfoByRoom flow, split-on-? room id parse.
- seam: room_init id= resolution, live_status!=1 generic error, unsigned getInfoByRoom, platform=h5 with ptype=8, max accept_qn across streams, 480P-without-cookie comment.
- Live probe 2026-12-16: finger/spi returned code 0 with b_3/b_4; get_info returned code 0 for both id=196 and room_id=196 (identical data, no cookie sent): room_id 263605, short_id 196, live_status 0 (offline), online 0.

Corrected:
- yt-dlp 2026-12-12 fix (#18203) does not touch live/play-info logic (diff: http_chunk_size downloader_options in base class only, plus BilibiliAudioBaseIE extending BilibiliBaseIE). Freshest live-relevant yt-dlp change is 2026-07-03 (#13730); freshest play-path source is dart_simple_live.
- streamlink v1 re-add was 2024-01-18, not 2024-12-10 (that commit only accepts MPEG-TS HLS).
- streamlink v2 yields only http_hls + fmp4/ts + avc (schema filters), not every protocol/format/codec combination; and streamlink tries v1 first, page scrape second, v2 API last.
- yt-dlp test id 33989 for room 196 is stale (live room_id is now 263605).
- get_info id= vs room_id= resolved live: both accepted today (was UNVERIFIED).
- DouyinLiveRecorder description does list Bilibili; internals still unread.

Still unverified:
- getRoomPlayInfo live response shape and accept_qn for a live room (room 196 was offline at probe time; source-verified only).
- Anonymous quality ceiling (2023 seam 480P claim vs streamget login comment; needs a live room with buvid-only headers).
- Whether http_hls URLs are master or media playlists.
- NEPTUNE page scrape and v1 playUrl against live rooms today.
- Hunk-level content of yt-dlp #13730 (2026-07-03); dart throttle commit verified only through current code.
- Geo/region behavior outside China; streamget __ac_nonce fallback acceptance; biliup/DouyinLiveRecorder bilibili internals.
