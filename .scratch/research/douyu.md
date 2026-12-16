`` Douyu (douyu.com) live stream URL research — late 2026

Research date: 2026-12-16. Method: read upstream source via gh api / raw.githubusercontent.com (no clone). Every claim cites repo path or URL. UNVERIFIED = not confirmed in a cited source.

## Freshness verdict (which source is freshest)

| Source | Douyu code freshness | Notes |
|---|---|---|
| **biliup/biliup** (crates/biliup/src/downloader/live/douyu.rs, douyu_signature.rs, douyu_cookie.rs) | **Freshest for Douyu specifically.** Repo pushed 2026-12-16; douyu.rs commits 2026-05-31 to 2026-11-07 in the checked per_page=25 window (earlier history not enumerated) (App API fallback #1748 2026-09-25, ws expire=0 2026-09-23, login management 2026-10-18). Web V1 + App fallback, pure Rust MD5, no JS engine. |
| June6699/dart_simple_live (simple_live_core/lib/src/douyu_site.dart, simple_live_core/lib/src/scripts/douyu_sign.dart) | Active (pushed 2026-12-10; douyu commits 2026-09-24 to 2026-11-13) but still on the **legacy JS signer** (ub98484234 via dart_quickjs). Best reference for cookie/did handling and legacy fallback. |
| streamlink/streamlink (src/streamlink/plugins/douyu.py) | Plugin **re-introduced 2026-06-20 "with new implementation"**, timestamp fix 2026-08-30. Uses new V1 MD5 flow, no JS. Short and clean; best minimal reference. |
| ihmily/streamget (streamget/platforms/douyu/live_stream.py) | Pushed 2026-12-01, but the douyu file itself last changed 2026-01-14. New V1 MD5 flow, plus a WeChat-mini-program fallback (fetch_app_stream_data via wxapp.douyucdn.cn/api/wechatsearch/nc/search/multiv2). |
| ihmily/DouyinLiveRecorder (src/spider.py, src/stream.py) | Repo pushed 2026-04-01, but Douyu path is older: legacy JS via PyExecJS (get_token_js), hardcoded stale login cookie in source. Treat as legacy corroboration only. |
| yt-dlp/yt-dlp (yt_dlp/extractor/douyutv.py) | Repo pushed 2026-12-14, but Douyu extractor last functional change **2024-07-03** (cleanup only since). Uses PhantomJS + externally downloaded CryptoJS. **Stale; do not port.** |
| Borber/seam (crates/core/src/live/douyu.rs, Rust) | Repo pushed 2024-01-22; douyu.rs last touched 2023-10-01. Parses homepage HTML, regex-extracts/obfuscation-reverses an inline script, runs it through an external eval helper. Superseded by the V1 flow below. |

**Bottom line:** Douyu now has two signing generations. The current official web flow (V1, getEncryption + iterated MD5, **no JS execution**) is what streamlink / streamget / biliup use. The legacy flow (fetch homeH5Enc JS, execute ub98484234) is what SimpleLive / yt-dlp / DLR / seam use. Prefer V1; keep legacy only as fallback.

## Accepted URL forms and how to get room id

Accepted (cited):

- https://www.douyu.com/<roomId digits> — streamlink pluginmatcher regex https?://(?:www.)?douyu.com/(?:topic/)?(?P<rid>digits) (streamlink/src/streamlink/plugins/douyu.py); seam URL = "https://www.douyu.com/" + rid.
- https://www.douyu.com/<short alias> (e.g. /pigff, /xiaocang) — yt-dlp DouyuTVIE._VALID_URL with tests https://www.douyu.com/pigff, http://www.douyu.com/xiaocang (yt-dlp/yt_dlp/extractor/douyutv.py).
- https://www.douyu.com/topic/<word>?rid=<digits> — yt-dlp test https://www.douyu.com/topic/ydxc?rid=6560603; streamlink matcher allows optional topic/.
- http://www.douyutv.com/<digits> — legacy domain, yt-dlp tests (douyutv.py).
- https://m.douyu.com/<alias or rid> — mobile host used for alias resolution (below).
- https://v.douyu.com/show/<id> / vmobile.douyu.com/show/... — VOD ("show"), **not** live room (yt-dlp DouyuShowIE in same file).

Room-id resolution:

1. If path segment is all digits, it **is** the rid (streamget/platforms/douyu/live_stream.py:get_room_id: re.search douyu.com/(digits)).
2. Else if query has rid=<digits>, use it (streamget rid= regex; biliup resolve_room_id checks rid query param first; DLR get_douyu_info_data same).
3. Else (short alias): fetch the mobile page and extract rid:
   - streamget: GET https://m.douyu.com/<path>, regex "rid":(digits).
   - biliup: GET https://m.douyu.com/<short_id>, regex roomInfo ... "rid":(digits) (room_id_from_mobile_page), cached per URL; falls back to the numeric short id itself.
   - DLR: GET https://m.douyu.com/<rid>, parse script id="vike_pageContext" JSON, pageProps.room.roomInfo.roomInfo.rid (src/spider.py:get_douyu_info_data).
   - yt-dlp (www page): regex $ROOM.room_id = (digits) on the room HTML.
4. streamlink additionally honors ?dyshid=<did> in the input URL as device-id override (params.get("dyshid") or self.DID).

## Exact request sequence

### A. Room info — GET https://www.douyu.com/betard/{rid}

Used by every source (SimpleLive _getRoomInfo, streamlink _URL_BETARD, streamget fetch_web_stream_data, biliup fetch_room_info_text, seam BETARD_URL).

- Headers: desktop UA (below), Referer: https://www.douyu.com/ (biliup) or https://www.douyu.com/{rid} (SimpleLive _getRoomInfo uses Edg room UA + room referer).
- Response JSON: { "room": { "room_id": int, "room_name": str, "nickname"/"owner_name": str, "owner_avatar", "room_pic", "show_status": int, "videoLoop": int, "cate_name"/"cate1Name"... } }.
- Mapping (SimpleLive getRoomDetail, biliup RoomInfo): title=room_name, streamer=owner_name (SimpleLive) / nickname (streamlink schema, DLR, streamget), cover=room_pic, avatar=owner_avatar, online=room_biz_all.hot, intro=show_details.
- **Live check: show_status == 1 && videoLoop != 1** (SimpleLive getLiveStatus; biliup RoomInfo::is_live: show_status == 1 && video_loop == 0; DLR videoLoop == 0 and show_status == 1). videoLoop == 1 = VOD loop, not live, per SimpleLive/biliup HEAD/DLR. CONFLICT: biliup #1700 (2026-09-20, 5ec63167) removed the video_loop check claiming the API returns videoLoop=1 for normal live streams, then #1748 (2026-09-25, d9d7ed3d) re-added is_live() with video_loop==0 and a test (betard_video_loop_is_not_live). Streamlink uses show_status==1 only (douyu.py:92) and streamget uses show_status==1 only, prefixing the title with a loop marker when videoLoop==1 (live_stream.py:121-124). Treat videoLoop semantics as UNVERIFIED and surface the field separately.

### B. Current flow — V1 whitelist encryption (**recommended, no JS**)

Cited identically by streamlink (_URL_ENCRYPTION, _get_encryption, _compute_auth, _request_stream), streamget (_update_white_key, _fetch_web_stream_url), biliup (get_web_play_response_at, web_signature_auth).

1. GET https://www.douyu.com/wgapi/livenc/liveweb/websec/getEncryption?did={did}
   - Headers: UA + Referer: https://www.douyu.com/{rid} (biliup). No cookie required anonymously (streamlink/streamget send none).
   - Response: { "error": 0, "data": { "key": str, "rand_str": str, "enc_time": int, "enc_data": str, "is_special": int } }.
   - **Timestamp ts must come from the response Date header**, parsed as RFC2822, falling back to local time (streamlink _get_encryption: parsedate_to_datetime(res.headers.get("date", "")).timestamp(); biliup same via reqwest header DATE). streamget uses int(time.time()) — the Date-header variant is the fix for clock-skew error -9 (see Breakages). UNVERIFIED whether server rejects reused (ts, auth) pairs; streamlink/streamget/biliup each fetch fresh encryption **per play request**, so do the same.
2. Compute auth (iterated MD5, exact algorithm in all three):

   f = rand_str; repeat enc_time times: f = md5_hex(f + key); suffix = "" if is_special == 1 else f"{rid}{ts}"; auth = md5_hex(f + key + suffix)

   (streamlink Douyu._compute_auth; biliup web_signature_auth with guard enc_time <= 10000, non-empty key/rand_str/enc_data; streamget same inline.)
3. POST https://www.douyu.com/lapi/live/getH5PlayV1/{rid} (also seen on playweb.douyucdn.cn/lapi/live/getH5PlayV1/{rid} in streamget PLAY_DOMAIN)
   - Content-Type: application/x-www-form-urlencoded, UA, Referer: https://www.douyu.com/{rid}.
   - Form fields (union of sources): enc_data, tt={ts}, did, auth, cdn (streamlink: empty string; streamget: only when a cdn is requested; biliup: configured value, not necessarily empty), rid (streamget only), rate (0 = source / -1 = default; see Qualities), ver (Douyu_new biliup / 219032101 streamget — UNVERIFIED which values server still accepts; biliup value still in HEAD; streamget value unchanged since its douyu file last changed 2026-01-14), iar=0, ive=0, hevc=0, fa=0, sov=0.
   - Response: { "error": int, "msg"?, "data": { "rtmp_url", "rtmp_live", "rtmp_cdn", "rate", "multirates": [{"name","rate","bit"}], "cdnsWithName": [{"cdn",...}], "player_1"?, "is_mixed"?, "mixed_url"?, "mixed_live"? } } (biliup PlayInfo/StreamQuality parse rtmp_url/rtmp_live/player_1/multirates/rate/is_mixed/mixed_url/mixed_live but have no cdnsWithName/rtmp_cdn field; streamlink schema parses rtmp_url/rtmp_live/multirates only; cdnsWithName parsing is evidenced by streamget, SimpleLive and seam).
   - Stream URL = {rtmp_url}/{rtmp_live} (HTML-unescape rtmp_live — SimpleLive).
4. Repeat step 1–3 **once per (rate, cdn) combination** needed (streamlink _request_stream calls _get_encryption every time; streamget _fetch_web_stream_url calls _update_white_key every time).

Error codes from play response (biliup play_info_from_response): -5 = [closeRoom] not live; -9 = [room_bus_checksevertime] local timestamp wrong; 126 = copyright/region block; other = generic with msg. Note data may be "" instead of null/object on errors (#1680 in biliup comments) — parse tolerantly.

### C. Legacy flow — homeH5Enc JS signing (fallback only)

Cited by SimpleLive (_getFreshPlayArgs, getPlayUrl), yt-dlp (DouyuBaseIE, _get_sign_func), DLR (get_token_js), seam.

1. GET https://www.douyu.com/swf_api/homeH5Enc?rids={rid} with UA + Referer: https://www.douyu.com/{rid} gives data["room{rid}"] is a JS string.
2. Execute JS: ub98484234('{rid}', '{did}', '{time_seconds}') gives query-string form body (v=...&did=...&tt=...&sign=...).
   - Requires a JS engine: Dart dart_quickjs with **statically bundled CryptoJS** (SimpleLive douyu_sign.dart: file is 48,852 bytes, kCryptoJs string constant + flutterJs.eval(html) then eval the call; memoryLimit 4 MiB); yt-dlp PhantomJS + downloads CryptoJS MD5 at runtime from cdnjs/unpkg (cached, min_ver='2024.07.04'); DLR PyExecJS (Node) + regex surgery on the fetched script; seam in-process boa_engine eval + regex surgery on the homepage script (crates/core/src/util.rs eval()).
   - Two fetch variants exist: SimpleLive and the yt-dlp fallback fetch the homeH5Enc script per room; DLR, seam and the yt-dlp primary path extract an inline script from the room homepage (DLR get_token_js fetches https://www.douyu.com/{rid} and regex-extracts around ub98484234; seam regex-extracts script blocks containing a 12-digit v). CryptoJS is the only static part (SimpleLive bundles it; yt-dlp fetches it). SimpleLive also falls back to previously captured play args (detail.data) if the fresh fetch/sign fails, before erroring.
   - Internal algorithm of ub98484234 (from DLR/seam deobfuscation): third stage effectively substitutes md5_hex(rid + did + tt + v) for a CryptoJS.MD5(cb) call, then string assembly ending in sign=... — i.e. replace-the-MD5 trick rather than reimplementing the whole obfuscated function. Porting this faithfully is the fragile part; V1 avoids it entirely.
3. POST https://www.douyu.com/lapi/live/getH5Play/{rid} (note: **no V1**) with the signed body plus e.g. SimpleLive getPlayQualites: &cdn=&rate=-1&ver=Douyu_223061205&iar=1&ive=1&hevc=0&fa=0, then per quality/cdn &cdn={cdn}&rate={rate}. Response fields same as V1 (rtmp_url, rtmp_live, cdnsWithName, multirates).

Signed args expire: SimpleLive comments that reusing args captured earlier yields a **timestamp error after ~10 minutes** for high-quality anonymous streams, hence _getFreshPlayArgs refetch before every getPlayUrls. DLR comments sign 10-minute validity. **Always sign immediately before POST.**

### Headers / UA / Referer (all flows)

- UA examples shipped in Dec 2026 code: Chrome 126 Windows (SimpleLive PlatformIdentity.douyuUserAgent), Chrome 131 (streamget), Chrome 120 (biliup DOUYU_USER_AGENT), Edg/114 variants for Douyu room/search endpoints (SimpleLive douyuRoomUserAgent/douyuSearchUserAgent — comment: server uses UA version as risk-control fingerprint, verify against live web values before changing).
- Referer: https://www.douyu.com/ for general/betard; Referer: https://www.douyu.com/{rid} for encryption/play (biliup, SimpleLive). Stream playback URL itself is fetched by players with Referer: https://www.douyu.com/ (streamlink HTTPStream headers) — relevant only if CLI prints headers for external players; our CLI only prints URLs.
- TLS note (streamlink): some Douyu CDN hosts are incompatible with OpenSSL SECLEVEL=2 / contain underscores; plugin mounts its own TLSPartialVerifyAdapter (subclass of TLSSecLevel1Adapter from streamlink.session.http; assert_hostname=False set in init_poolmanager, douyu.py:23,31-43, mounted at :207; mechanism changed 2026-07-23 no assert_hostname in HTTPAdapter) for https. With rustls this class of failure does not apply the same way (UNVERIFIED for specific CDN hosts; rustls is stricter on hostname — flag as risk).

### Cookies: anonymous did, and optional login

No ttwid/buvid — those are Bilibili cookies. Douyu device identity is did:

- Default shared did in code: 10000000000000000000000000001501 (streamlink DID, streamget DEFAULT_DID, biliup web default, SimpleLive fallback). Variants exist (biliup App ...01511, DLR ...03306) — UNVERIFIED if server distinguishes them.
- **Anonymous recipe that works today (SimpleLive):** generate a persistent random 32-hex did per install; send cookies dy_did={did}; acf_did={did}; pass the same did to the signer/encryption call. Rationale in code comments: thousands of users sharing one hardcoded fake did is a risk-control signature; a stable per-device did avoids throttling. Priority orders differ. SimpleLive _deviceDid (douyu_site.dart:91-100): cookie acf_did, then App-injected deviceId, then a per-process random 32-hex fallback; the shared default ...01501 appears only as the DouyuSign.getSign fallback when did is empty. Biliup device_id (douyu.rs:361-388): explicit config, then cookie dy_did then acf_did (Web) or acf_did (App), then shared defaults (...01501 Web, ...01511 App), with a guard that the id is at most 36 alphanumeric chars.
- How to obtain anonymously: **generate it yourself** (32 hex chars, persist it). No server round-trip needed — getEncryption?did= accepts the supplied value in all cited implementations without prior registration (streamlink/streamget send no cookie at all).
- Login cookies (optional, only raises quality ceiling — see Limits): web auth set is acf_uid, acf_auth, acf_did, dy_did (biliup cookie guide + web_playback_cookie_header: for playback it forwards **only** acf_* and dy_did — sending a full browser export can trigger HTTP 403 even when logged in). the ~7 day JWT expiry lives in the acf_jwt_token cookie, not acf_auth (douyu_passport.dart:25,367-385 isCookieExpired reads acf_jwt_token exp; douyu_site.dart:40-43 _ensureFreshCookie). A renewed cookie without acf_jwt_token is judged by acf_uid + acf_auth being non-empty (douyu_passport.dart:332-342). Passport renewal ticket is a different cookie, LTP0 on passport.douyu.com (with its own dy_did) — **never send LTP0 to playback APIs** (biliup normalize_cookie_header removes it).
- For our CLI: optional Netscape cookies file, parse host-scoped douyu.com entries, forward only acf_* + dy_did (and use its acf_did/dy_did as did) — matches biliup precisely. Login flow/renewal is out of scope per task context.

## Response to model mapping (qualities × lines × formats)

One play response (first call with cdn="", rate=0 or -1) enumerates everything:

- **Qualities** from data.multirates[]: {name: str (e.g. 蓝光4M), rate: int, bit: int (kbps)} (biliup StreamQuality; streamlink schema name/rate/bit). rate=0 is source/original (streamlink: if rate == 0 use first_data; weight maxsize; name f"{bit}k" if bit else "source").
- **Lines/CDNs** from data.cdnsWithName[]: [{cdn: str, ...}] plus data.rtmp_cdn = the line the first response actually used. SimpleLive sorts scdn* lines last; streamget iterates all except rtmp_cdn and re-requests each (dedup by URL); seam only iterates extra CDNs when a cookie is present (UNVERIFIED whether that gating is still real — streamlink doesn't gate).
- **Per-cell URL:** for each rate in multirates and each cdn, POST again with that rate/cdn, giving {rtmp_url}/{rtmp_live}. Different rates give different rtmp_live; different CDNs give different rtmp_url host. yt-dlp does exactly this loop (rates only); SimpleLive does qualities first, then URLs per cdn at fixed rate.
- **Formats:** the URL is a direct FLV link in the overwhelmingly common case (.flv suffix on rtmp_live). yt-dlp additionally handles .m3u8 if returned (determine_ext: m3u8 gives protocol m3u8_native, ext reported mp4). **No cited source parses an HLS master playlist or enumerates HLS variants** — if rtmp_live ends in .m3u8, emit it as-is (UNVERIFIED whether Douyu currently returns master playlists via V1; biliup/SimpleLive/streamlink V1 code treats the result as a single direct URL). HEVC: request hevc=1; URL may appear as separate field player_1 (biliup select_stream_url; warn + fallback to AVC if empty). Mixed streams: if is_mixed, prefer {mixed_url}/{mixed_live} (biliup).
- **ws-line expiry hack (important, two independent implementations):** Wangsu (ws* host / fcdn=ws) URLs carry a single expire=300; the CDN honors the **last** expire for lifetime but validates wsAuth against the **first**. Appending &expire=0 at the end (without touching the original) extends the link past 5 minutes; rewriting/deleting the original yields 403 (biliup with_ws_expire_override/strip_ws_expire_override comments; SimpleLive credits SlotSun v1.8.13 issue #177 and applies expire=0 when expire=300 && fcdn=ws). Implement: append only if exactly one expire param, value != "0", and Wangsu host per biliup is_wangsu_stream (host starts with ws and ends with .douyucdn.cn or .douyucdn2.cn, or fcdn=ws; douyu.rs:859-868).

## Anonymous limits, geo, live status

- **Anonymous quality cap:** SimpleLive header comment on cookie: "Anonymous playback remains supported, but Douyu may cap anonymous high-quality streams after a short period." biliup guide: set douyu_rate=0 to request highest; some rooms downgrade anonymous to lower tiers; returned data.rate may differ from requested — log/compare actual. App fallback may limit login quality. So: anonymous gets *a* stream; highest tier may require login cookie. Exact cap values: UNVERIFIED (room/account dependent).
- **Geo/region:** play error 126 = region not allowed due to copyright (biliup). No source implements geo-unlock; several support an HTTP proxy parameter (streamget/DLR proxy_addr) — i.e. use a China-exit proxy if you hit 126/timeouts from outside CN. Whether a CN proxy is *required* generally: UNVERIFIED (depends on room rights + CDN reachability; ws overseas disconnect issue #177 suggests overseas anon is flaky).
- **Live status:** betard gives show_status == 1 && videoLoop != 1 (above). Play-level confirmation: error -5 closeRoom. yt-dlp additionally treats webpage $ROOM.show_status == 2 / api show_status == 2 as offline — note the encoding difference (1=live in betard vs 2=offline checks in yt-dlp's older api path); show_status==1 is unanimous among betard consumers; the extra videoLoop!=1 condition is not unanimous (see conflict above).

## Known recent breakages / churn

1. **2026-06-20 streamlink:** Douyu plugin removed then re-introduced with new implementation — the old JS/homepage approach was abandoned for getEncryption+V1 MD5. This is the migration signal.
2. **2026-08-30 streamlink:** use timestamp from API date header — local-clock tt caused failures (error -9).
3. **2026-09-23 biliup #1713:** ws direct links dropped every 5 min (expire=300), fix append &expire=0 (append-only; rewrite gives 403).
4. **2026-09-25 biliup #1748:** added Android App play API (/lapi/live/appGetPlayer/stream/{rid} on playclient.douyucdn.cn, headers aid: android1, channel: 447, User-Device: base64({did}|v8.2.2.0), signed csign/amd/auth in douyu_signature.rs, ~138 KB of SBOX/SALTS tables) as fallback when web V1 fails at protocol level or returns error=0 without data (get_play_info_at, douyu.rs:336-355); server rejection of the encryption request (WebPlayError::Rejected) is terminal and does not fall back, and parsed play errors -5/-9/126 do not fall back either.
5. **2026-10 SimpleLive:** signed-args reuse gives timestamp error ~10 min (refetch per use); shared hardcoded did gives risk-control throttling (fix: persistent per-device did + dy_did/acf_did cookies); full-cookie 403 (fix: filter to acf_*/dy_did, biliup same finding).
6. **yt-dlp Douyu frozen since 2024-07** (PhantomJS deprecated upstream; JS fetched from CDNs after a supply-chain incident #10347). Expect breakage; included here only as legacy corroboration.
7. **seam frozen since 2024-01:** homepage-script regex + eval(strc) surgery + in-process boa_engine eval (crates/core/src/util.rs). Anything Douyu changed in page/JS structure since breaks it. Note seam also only fetched alternate CDNs when logged in — possibly obsolete gating.

## Test rooms (popular / used as fixtures in cited sources)

Live status varies by time; verify with betard before blaming the parser.

- https://www.douyu.com/pigff gives rid **24422** (yt-dlp _TESTS; alias form). Live at verification time 2026-12-16: GET /betard/24422 returned HTTP 200 with show_status=1, videoLoop=0 (see Verification).
- https://www.douyu.com/topic/ydxc?rid=6560603 gives rid **6560603** (yt-dlp _TESTS; topic+rid form). UNVERIFIED currently-live.
- rid **6979222** (biliup web_signature_matches_official_algorithm_fixture + encryption fixture; good fixed-vector test for web_signature_auth). UNVERIFIED currently-live/popular — fixture use only.
- rid **3125893** appears as DLR's hardcoded referer example (src/spider.py headers) — UNVERIFIED popularity.

## Recommended Rust approach (blocking reqwest + rustls)

- Skip rquickjs entirely: implement V1 (getEncryption + iterated MD5) — pure md5 crate, ~30 lines (streamlink/biliup algorithm above). Keep legacy homeH5Enc+QuickJS only as an optional fallback if V1 ever rejects.
- Flow: resolve rid (digits, then rid=, then mobile-page scrape); GET /betard/{rid} for title/streamer/status (show_status==1; videoLoop semantics conflict across sources, see Verification); per play request: fresh getEncryption?did=, auth via iterated MD5 using response Date header as tt, POST /lapi/live/getH5PlayV1/{rid} (enc_data,tt,did,auth,cdn,rate,ver=Douyu_new (UNVERIFIED live, see B),iar/ive/hevc/fa/sov=0, UA Chrome-Windows, Referer: https://www.douyu.com/{rid}).
- device id: if cookies file provides acf_did/dy_did use it; else generate+persist random 32-hex did and send Cookie: dy_did=..; acf_did=... Never forward LTP0 or unrelated cookies.
- Enumerate: first response gives multirates[{name,rate,bit}] × cdnsWithName[{cdn}] (+rtmp_cdn); re-POST per cell; emit {rtmp_url}/{rtmp_live} (unescape HTML entities), dedup URLs, sort scdn* last.
- Apply ws expiry fix: if ws host/fcdn=ws and exactly one non-zero expire, append &expire=0.
- Map errors: -5 offline, -9 clock skew (rely on Date header), 126 region-blocked (surface distinctly; suggest CN proxy), tolerate data:"" on errors.
- Optional extras only if time permits: hevc=1 gives player_1 URL; is_mixed gives mixed_url/mixed_live; App-API fallback is **not** worth porting initially (large signature tables in biliup douyu_signature.rs).

## Sources

- SimpleLive: github.com/June6699/dart_simple_live/blob/master/simple_live_core/lib/src/douyu_site.dart ; .../src/scripts/douyu_sign.dart (note: task's scripts/douyu_sign.dart path does not exist; actual path is simple_live_core/lib/src/scripts/douyu_sign.dart) ; identity UAs in simple_live_core/lib/src/common/platform_identity.dart.
- streamlink: github.com/streamlink/streamlink/blob/master/src/streamlink/plugins/douyu.py
- yt-dlp: github.com/yt-dlp/yt-dlp/blob/master/yt_dlp/extractor/douyutv.py (task path extractor/douyu.py does not exist).
- streamget: github.com/ihmily/streamget/blob/main/streamget/platforms/douyu/live_stream.py
- DouyinLiveRecorder: github.com/ihmily/DouyinLiveRecorder/blob/main/src/spider.py (get_token_js, get_douyu_stream_data, get_douyu_info_data), src/stream.py.
- biliup: github.com/biliup/biliup/blob/master/crates/biliup/src/downloader/live/douyu.rs (+ douyu_signature.rs, douyu_cookie.rs), guide docs/content/docs/tutorials/douyu-cookie-guide.md
- seam: github.com/Borber/seam/blob/master/crates/core/src/live/douyu.rs

## Verification

Verified 2026-12-16 by re-reading HEAD sources via gh api contents (no clone) and commit histories for biliup/biliup, streamlink/streamlink, June6699/dart_simple_live, ihmily/streamget, yt-dlp/yt-dlp, Borber/seam and ihmily/DouyinLiveRecorder. One live request was made in total (budget: one small request, timeout 20s): curl GET https://www.douyu.com/betard/24422 with Chrome/120 UA and Referer https://www.douyu.com/ returned HTTP 200 in 0.78s, 105210 bytes. Response room fields: room_id 24422, show_status 1, videoLoop 0, nickname pigff, owner_name pigff, room_pic avif URL, owner_avatar jpg URL. So the betard endpoint and shape still work, and the yt-dlp pigff test room (rid 24422) was live under the show_status==1 and videoLoop==0 reading at probe time. Proxy env vars could not be read reliably in the shell (escaping failed); curl was invoked without an explicit proxy and succeeded directly. The getEncryption and getH5PlayV1 endpoints were NOT live-tested (the single-request budget was spent on betard).

Confirmed:
- V1 auth algorithm identical in streamlink (_compute_auth, douyu.py:98-103), biliup (web_signature_auth, douyu.rs:734-753, guard enc_time <= 10000 plus non-empty key/rand_str/enc_data) and streamget (live_stream.py:147-154): iterate md5(f+key) enc_time times from rand_str, then md5(f+key+suffix), suffix empty iff is_special==1 else rid+ts.
- Date-header ts in streamlink (_get_encryption, douyu.py:105-135) and biliup (douyu.rs:425-433, RFC2822 Date header, fallback unix_now). Streamget diverges: ts = int(time.time()) local clock (live_stream.py:149).
- ver values in HEAD: biliup Douyu_new (douyu.rs:455), streamget 219032101 (live_stream.py:158). Streamlink sends no ver field at all (douyu.py:155-165).
- Error mapping -5 closeRoom, -9 room_bus_checksevertime, 126 region/copyright in biliup play_info_from_response (douyu.rs:818-835); data:"" tolerance (#1680, douyu.rs:839) and streamlink schema allowing "" data (douyu.py:173).
- Betard fields title/streamer/cover/avatar as reported (biliup RoomInfo douyu.rs:956-998; SimpleLive getRoomDetail douyu_site.dart:437-457; live probe above).
- ws expire=0 append-only logic in biliup (douyu.rs:38-43, 857-894 with tests) and the simpler SimpleLive contains(expire=300 and fcdn=ws) form (douyu_site.dart:266-271, crediting SlotSun issue #177).
- Biliup playback cookie filter acf_* plus dy_did only (web_playback_cookie_header douyu.rs:711-723; guide douyu-cookie-guide.md:127) and LTP0 removal in normalize_cookie_header (douyu_cookie.rs:16-19). Biliup betard requests still send the full normalized cookie (douyu.rs:278-281); filtering applies to playback calls.
- SimpleLive legacy flow: _getFreshPlayArgs fetches homeH5Enc, DouyuSign.getSign evals bundled CryptoJS then the fetched script and calls ub98484234(rid, did, time) with memoryLimit 4MiB (douyu_sign.dart; API contents size 48852 bytes, matching the report). Comment at douyu_site.dart:255-258 supports the ~10 minute signed-args expiry for high-quality anonymous streams; DLR carries the same note at spider.py:599.
- Seam legacy mechanics: homepage fetch, $ROOM.room_id regex, 12-digit v regex, eval(strc) rewrite, CryptoJS.MD5(cb) replacement with md5(rid+DID+dt+v) (douyu.rs:91-107), cookie-gated extra CDN fetch (douyu.rs:145-165). The eval runtime is boa_engine in-process (crates/core/src/util.rs eval()), not an external binary.
- DLR legacy mechanics: get_token_js fetches the room homepage and regex-extracts the inline ub98484234 script, replaces CryptoJS.MD5(cb).toString() with md5(rid+did+t10+v) (spider.py:524-544); hardcoded cookie and did ...03306 at spider.py:551-552,585,589-590; videoLoop==0 and show_status==1 live test at spider.py:575.
- Freshness dates: biliup pushed 2026-12-16; douyu.rs key commits #1698 2026-09-14 (server Date tt, empty data tolerance), #1700 2026-09-20 (see Corrected), #1713 2026-09-23 (ws expire=0), #1748 2026-09-25 (App API on playclient.douyucdn.cn, aid android1, channel 447, User-Device base64 did|v8.2.2.0, time/auth headers; douyu_signature.rs SBOX plus 200 SALTS plus DEFAULT_DEVICE_ID ...01511, 138536 chars decoded), #1811 2026-10-18 (login management). Streamlink douyu.py commits 2026-06-20 re-introduction, 2026-07-23 adapter change, 2026-08-30 Date-header ts; pushed 2026-12-15. SimpleLive pushed 2026-12-10, douyu_site.dart commits 2026-09-24 to 2026-11-13. Streamget pushed 2026-12-01. Yt-dlp douyutv.py: 2024-07-03 (#10347 dangerous JS) then 2025-06-09 cleanup only. Seam pushed 2024-01-22, douyu.rs last commit 2023-10-01. DouyinLiveRecorder pushed 2026-04-01.
- Fixtures: yt-dlp tests pigff id 24422 and topic rid 6560603 (douyutv.py:60-122); biliup fixed vector rid 6979222 (douyu.rs:1446-1467). DLR referer example rid 3125893 (spider.py:551).

Corrected in the body:
1. Live check: report now flags the biliup video_loop oscillation (#1700 removed the check, #1748 re-added it five days later with a test) and that streamlink/streamget gate on show_status only. Semantics UNVERIFIED; the single live probe (videoLoop=0 on a live room) does not settle the #1700 claim.
2. V1 form field union: cdn is empty only in streamlink, conditional in streamget, configured in biliup; rid field is streamget-only and was missing from the union; streamlink sends no ver/iar/sov.
3. Response struct attribution: biliup/streamlink V1 structs do not parse cdnsWithName/rtmp_cdn; line enumeration evidence is streamget (V1) plus SimpleLive/seam (legacy).
4. Legacy script fetch: homeH5Enc per room (SimpleLive, yt-dlp fallback) vs homepage-inline extraction (DLR, seam, yt-dlp primary). Seam eval is in-process boa_engine, not external.
5. Cookie expiry: the ~7 day JWT is acf_jwt_token exp, not acf_auth.
6. Device-id priority: split SimpleLive vs biliup orders; SimpleLive fallback is per-process random, shared default only inside getSign; biliup adds the at-most-36 alphanumeric guard.
7. Streamlink TLS: TLSPartialVerifyAdapter subclass detail and the 2026-07-23 mechanism change.
8. Biliup App fallback trigger: protocol failure or error=0 without data only; Rejected encryption errors and parsed play errors -5/-9/126 do not fall back.
9. Biliup douyu.rs commit range lower bound (2026-08-30 was wrong for douyu.rs; checked window starts 2026-05-31) and streamget douyu-file freshness (2026-01-14, not December).
10. ws host rule spelled out (ws prefix plus douyucdn.cn/douyucdn2.cn suffix, or fcdn=ws).
11. Test room 24422 marked live at probe time instead of UNVERIFIED.
12. Recommended flow bullets now carry the videoLoop and ver UNVERIFIED flags inline.

Remains unverified:
- Whether getEncryption plus getH5PlayV1 still accept requests today, and whether ver Douyu_new (biliup) vs 219032101 (streamget) is accepted live. Not probed (single-request budget spent on betard/24422).
- Whether the server rejects reused (ts, auth) pairs. All sources refetch encryption per play request; treat fresh-per-request as required.
- Full rate-by-cdn matrix: no cited source POSTs the full matrix (streamlink varies rate at cdn empty; streamget varies cdn at one rate; SimpleLive enumerates qualities then varies cdn at one rate). Matrix behavior is inference.
- Whether Douyu returns .m3u8 master playlists via V1 today. No cited source parses HLS variants (yt-dlp only classifies .m3u8 URLs, douyutv.py:144-149; seam match_format only classifies, util.rs).
- Exact anonymous quality caps per room/account, whether a CN proxy is generally required, and whether shared default did vs per-device did affects V1 throttling (SimpleLive comment targets the legacy flow).
- rustls behavior for Douyu CDN hosts with underscores or low SECLEVEL requirements (streamlink workaround is OpenSSL-specific, douyu.py:31-43,204-207).
- Live status of test rooms 6560603 and 6979222, and videoLoop semantics for normal live rooms (the #1700 vs #1748 contradiction above).
- Streamget app-vs-web dispatch (fetch_app_stream_data vs fetch_web_stream_data selection lives outside live_stream.py; the package __init__.py is empty; not traced).
