# Kuaishou live (live.kuaishou.com) — stream URL research

Date of source reads and live probes: 2026-12-16. Method: gh api / raw.githubusercontent reads plus anonymous curl probes from the dev machine. UNVERIFIED items are marked inline.

## Verdict

- The working current path is the web SSR page: GET https://live.kuaishou.com/u/<roomId>, parse the embedded JS object "window.__INITIAL_STATE__", then read liveroom.playList[].liveStream.playUrls. No JS execution, no signature computation, no login needed in the sources read. [June6699/dart_simple_live simple_live_core/lib/src/kuaishou_site.dart, getRoomDetail/_parseRoomDetail]
- playUrls is now an object keyed by codec, not an array. Live probe 2026-12-16 (anonymous, no cookies sent): keys "h264" and "hevc"; "hevc" value was an empty object in all 3 sampled live rooms, and h264.adaptationSet.representation[] held the FLV URLs. The same page also carries a single liveStream.hlsPlayUrl (one .m3u8, not a master playlist).
- Freshest source that works: June6699/dart_simple_live (kuaishou_site.dart last commit 2026-10-05 per GitHub atom feed for that path). ihmily/streamget kuaishou module is next (repo HEAD commit 2026-09-05T08:09:46Z, SHA 016a8d6f; the kuaishou file itself was last touched 2026-03-28T08:36:18Z, SHA 9d98e6ac; file module read at streamget/platforms/kuaishou/live_stream.py). ihmily/DouyinLiveRecorder src/spider.py last commit 2025-10-25. Borber/seam crates/core/src/live/ks.rs last commit 2023-09-22 (repo pushed 2024-01-22) and uses the obsolete array form, so treat it as broken reference only.

## Sources read

| Source | Path | Freshness evidence |
|---|---|---|
| June6699/dart_simple_live (primary, port source) | simple_live_core/lib/src/kuaishou_site.dart; simple_live_core/lib/src/common/kuaishou_live_link.dart; simple_live_core/lib/src/common/platform_identity.dart | path atom feed updated 2026-10-05T15:05:29Z |
| ihmily/streamget | streamget/platforms/kuaishou/live_stream.py (KwaiLiveStream) | repo HEAD 2026-09-05T08:09:46Z (SHA 016a8d6f); kuaishou file last commit 2026-03-28T08:36:18Z (SHA 9d98e6ac); raw file HTTP 200 on master |
| ihmily/DouyinLiveRecorder | src/spider.py get_kuaishou_stream_data + get_kuaishou_stream_data2 (lines 316-404 as read) | path atom feed updated 2025-10-25T07:17:50Z |
| Borber/seam (Rust, stale) | crates/core/src/live/ks.rs | path atom feed updated 2023-09-22T06:24:50Z; repo pushed_at 2024-01-22 |
| yt-dlp | yt_dlp/extractor/_extractors.py (grep kuaishou/kwai: no hits, 2026-12-16); yt_dlp/extractor/kuaishou.py and kwai.py return 404 on master; code search q=kuaishou repo:yt-dlp/yt-dlp total_count=0 (2026-12-16) | conclusion: no dedicated Kuaishou extractor anywhere in the repo; UNVERIFIED whether the generic extractor extracts anything useful from these URLs |
| streamlink | src/streamlink/plugins/kuaishou.py returns 404 on master (2026-12-16); code search q=kuaishou repo:streamlink/streamlink total_count=0 (2026-12-16) | conclusion: no dedicated plugin; alternate-filename risk largely closed by the empty code search |

## Accepted URL forms and room id

From KuaishouLiveLink.roomIdFromUri / publicRoomUri / isShortLink in June6699/dart_simple_live:simple_live_core/lib/src/common/kuaishou_live_link.dart:

- https://live.kuaishou.com/u/<roomId> — canonical. roomId pattern ^[A-Za-z0-9_-]+$ (e.g. vivi55520, PJ104000, 3xxkpb8vs3mgzj2 in live probes).
- Mobile host: https://m.chenzhongtech.com/fw/live/<roomId> and subdomains of m.chenzhongtech.com with path /fw/live/<roomId>.
- Short links: host v.kuaishou.com is recognized as short link / trusted redirect target, but roomIdFromUri returns null for it, so resolution requires following HTTP redirects and then extracting /u/<id> from the final URL. UNVERIFIED: exact redirect target of a real share short link (root probe of https://v.kuaishou.com/ redirected to https://www.kuaishou.com/new-reco, which is not a room).
- Bare roomId string is the internal API form (all sources take roomId separately from the URL).
- Not a roomId: liveStream.url inside INITIAL_STATE is https://m.gifshow.com/fw/live/<eid> with a different eid (live probe 2026-12-16); do not parse roomId from it. m.gifshow.com is not in the known-host list above.

streamget and DouyinLiveRecorder both extract the id by splitting on "https://live.kuaishou.com/u/" [ihmily/streamget streamget/platforms/kuaishou/live_stream.py get_user_info; ihmily/DouyinLiveRecorder src/spider.py get_kuaishou_stream_data2]. seam hardcodes URL prefix https://live.kuaishou.com/u/ [Borber/seam crates/core/src/live/ks.rs].

## Exact request sequence (web path, primary)

SimpleLive getRoomDetail (June6699/dart_simple_live simple_live_core/lib/src/kuaishou_site.dart):

1. GET https://live.kuaishou.com/u/<roomId> once with a cookie jar purely to harvest server-set cookies (_getCookie). Headers: _headersWithCookie (Windows Chrome UA from PlatformIdentity.kuaishouUserAgent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36", plus accept text/html..., sec-ch-ua Chrome 120, sec-ch-ua-platform Windows, Sec-Fetch-* navigate headers).
2. POST DID registration if a "did" cookie exists (_registerDid): POST https://log-sdk.ksapisrv.com/rest/wd/common/log/collect/misc2?v=3.9.49&kpn=KS_GAME_LIVE_PC with header _headers and JSON body from _buildMisc2Data(did) (common.identity_package.device_id = did, need_encrypt "false", logs[0].event_package.task_event... page GAME_DETAL_PAGE). Errors swallowed. UNVERIFIED whether this step affects subsequent room responses; it is best-effort telemetry-shaped, not needed to parse the page.
3. GET https://live.kuaishou.com/u/<roomId> again (anonymous headers first, _loadRoomDetail with _headers). If the parsed detail is not live and a cookie header exists, retry the same GET with Cookie header merged from user-supplied customCookie + harvested jar (_currentCookieHeader). Either success short-circuits.
4. Parse INITIAL_STATE from the HTML (below). Optional, danmaku-only: if liveStream.id present but token/websocketUrls missing, GET https://live.kuaishou.com/live_api/liveroom/websocketinfo?liveStreamId=<id> with header Kww = resolveServerKww(cookie) — out of scope for stream URLs, listed here because it explains the kwfv1 cookie below.

streamget KwaiLiveStream.fetch_web_stream_data / DouyinLiveRecorder get_kuaishou_stream_data do the minimum: one GET of the room URL with a desktop UA (streamget: Chrome/145 Edge UA + accept-language zh-CN + referer https://live.kuaishou.com/profile/cym030000; recorder: Firefox/115 UA + accept-language; optional Cookie header only if user supplied cookies), then regex out INITIAL_STATE. Live probe 2026-12-16 with a single cookieless curl GET (Chrome 120 UA) returned HTTP 200, INITIAL_STATE present, and populated playUrls for live rooms, confirming step 1-2 above are not strictly required for a first fetch from this machine.

Cookies observed live (Set-Cookie on GET https://live.kuaishou.com/u/yall1102, 2026-12-16): did=web_<hex> (1 year), clientid=3, client_key=65890b29, kpn=GAME_ZONE, and kuaishou.live.bfb1s=<hex> (httponly, no expires shown). No ttwid or buvid appears in any Kuaishou source read (those belong to Douyin/Bilibili flows in the same projects). A reqwest cookie store harvesting the room-page (or homepage) response reproduces the anonymous set.

Cookie with a signing-like role: "kwfv1". SimpleLive resolveServerKww extracts kwfv1 from the merged cookie header, URI-decodes it, and sends it as the "Kww" header value "<decoded>###ssrc" to the websocketinfo endpoint only; fallback is a client-supplied customKww described in code as "The kwfv1 value generated by the Kuaishou web client". Not used for the room page or any stream URL. UNVERIFIED whether kwfv1 is server-set or JS-generated, because no source in the read set fetches it.

### Mobile API fallback (DouyinLiveRecorder get_kuaishou_stream_data2)

- POST https://livev.m.chenzhongtech.com/rest/k/live/byUser?kpn=GAME_ZONE&captchaToken= (captchaToken left empty in code)
- Body JSON: {"source": 5, "eid": <roomId from /u/ tail>, "shareMethod": "card", "clientType": "WEB_OUTSIDE_SHARE_H5"}
- Headers: iOS app UA "ios/7.830 (ios 17.0; ; iPhone 15 (A2846/A3089/A3090/A3092))", a hardcoded share Referer, content-type application/json, and a hardcoded Cookie "did=web_e988652e11b545469633396abe85a89f; didv=1796004001000" unless user cookies override.
- Response fields used: liveStream.user.user_name, liveStream.living, liveStream.hlsPlayUrl, liveStream.playUrls[0].url, liveStream.multiResolutionHlsPlayUrls[0].urls, liveStream.multiResolutionPlayUrls[0].urls.
- Dispatcher resolved 2026-12-16 (ihmily/DouyinLiveRecorder main.py:609-616): the live recorder flow calls spider.get_kuaishou_stream_data (web scraper) directly; get_kuaishou_stream_data2 is not called from main.py (code search hits only spider.py itself and demo.py, which also uses data). data2 is effectively dead code that is only reached if invoked directly, where it falls back to data on failure. UNVERIFIED: whether the byUser endpoint still responds in late 2026. It was not probed live in this research.

### User-info live-status API (streamget, cookies-present branch only)

GET https://live.kuaishou.com/live_api/baseuser/userinfo/byid?__NS_hxfalcon=&caver=2&principalId=<uid from URL tail>, headers = pc_headers + Cookie. Parses data.userInfo.name and data.userInfo.living; data.result == 2 with a name is treated as "account abnormal, triggering risk control". __NS_hxfalcon is sent empty; no computation in source. [ihmily/streamget streamget/platforms/kuaishou/live_stream.py get_user_info]

## Signature / encryption

- Web room path: none computed by the client in any source read. The page HTML embeds INITIAL_STATE server-side. STREAM urls themselves carry server-issued CDN auth query params (live probes 2026-12-16: FLV URLs on hw-origin.pull.yximgs.com with hwTime/hwSecret params; HLS URL with auth_key=...&tsc=origin&oidc=edgeWm&sidc=... on ali-origin.hlspull.yximgs.com, or wsTime/wsSecret/stat params on ws-origin.hlspull.yximgs.com). These expire with the session; just print/use them verbatim.
- No JS is fetched or executed for stream extraction in SimpleLive, streamget, DouyinLiveRecorder, or seam. rquickjs not needed for this path.
- Only signature-adjacent artifacts anywhere: (a) kwfv1 -> Kww header for the danmaku websocketinfo endpoint (SimpleLive, above); (b) empty __NS_hxfalcon / captchaToken params in the two API calls above. Both UNVERIFIED as load-bearing for stream URLs; the cookieless live probe succeeded without either.

## Response -> model mapping (verified live 2026-12-16)

Location: HTML contains "window.__INITIAL_STATE__=<JS object literal>;(function(){var s;..." (suffix confirmed in probes). The literal is JS, not strict JSON: SimpleLive does text.replaceAll("undefined", "null") before jsonDecode [kuaishou_site.dart _parseRoomDetail]. Note that naive replaceAll also rewrites the substring inside string values; string-aware replacement is safer in Rust.

Extraction pitfall (verified live): a balanced-brace scan (respecting strings/escapes) from the first "{" parses cleanly, and is the robust choice. Verification note 2026-12-16: on the vivi55520 page the lazy first-semicolon and exact-suffix lazy regexes both happened to parse OK; only greedy variants (capture to the last semicolon) failed JSON.parse with trailing characters. Do not rely on a greedy capture; the earlier "all 3 rooms fail" framing for lazy regexes was not reproduced on this page. SimpleLive uses regex window.__INITIAL_STATE__=(.*?); (single-line dot) which relies on the first ";" terminating the object; the recorder/streamget regex requires the exact suffix ";(function(){var s;" [ihmily/DouyinLiveRecorder src/spider.py line: re.search('<script>window.__INITIAL_STATE__=(.*?);\(function\(\)\{var s;', html)]. A balanced-brace scan is the robust choice.

Object shape (liveroom.playList[0], live probe):
- playList[0] keys: liveStream, author, gameInfo, isLiving, authToken, config, websocketInfo, status.
- author: id (the roomId), name, avatar, description.
- gameInfo: id, name (game/category name, e.g. "黑神话悟空" in probe — not the room title), poster, watchingCount.
- Room title: SimpleLive resolveRoomTitle tries, in order, room.caption, room.title, liveStream.caption, liveStream.title, gameInfo.name, author.name. In all 3 live game-room probes caption/title were absent (undefined), so title fell back to gameInfo.name. Expect entertainment rooms to populate caption; UNVERIFIED (not sampled).
- liveStream keys: id, poster, playUrls, url, hlsPlayUrl, location, type ("live" in probes), liveGuess, expTag, privateLive, dynamicLayoutEnable.

playUrls (the quality x codec enumeration):
- Current form is a map: playUrls: { "h264": {...}, "hevc": {...} } (live probe). Each codec value has keys hideAuto, autoDefaultSelect, cdnFeature, businessType, freeTrafficCdn, version ("2.0"), type ("dynamic"), adaptationSet. adaptationSet has keys gopDuration, representation.
- representation[] fields (live probe): bitrate (kbps int), qualityType (e.g. HIGH, BLUE_RAY), level (int), hidden, enableAdaptive, defaultSelect, id (index), url (single .flv URL with CDN auth params), name (Chinese label), shortName.
- Observed anonymous representations: 高清 level 30 bitrate 1000; 超清 level 50 bitrate 2000; 蓝光 4M level 70 bitrate 4000; 蓝光 质臻 level 130 bitrate 8000. Per-room counts varied (1, 2, and 4 reps across the 3 probes) — enumeration is whatever the server lists, sorted by level descending in SimpleLive getPlayQualites, by bitrate descending in streamget fetch_stream_url (which maps requested OD/BD/UHD/HD/SD/LD to bitrate ceilings 99999/4000/2000/1000/800/600).
- Lines/CDNs: in the web INITIAL_STATE each representation carries exactly one url; there is no per-quality multi-line list. The CDN appears only as the URL host (hw-origin.pull.yximgs.com for FLV in probes). cdnFeature was [] and freeTrafficCdn false in probes. So the web path yields a codec x quality matrix with one FLV line each, not quality x line x format. Multi-line listing exists only in the mobile API shape multiResolutionPlayUrls[0].urls / multiResolutionHlsPlayUrls[0].urls [DouyinLiveRecorder src/spider.py get_kuaishou_stream_data2]; the internal structure of those urls arrays was UNVERIFIED (endpoint not probed).
- Formats: FLV = representation.url (.flv). HLS = liveStream.hlsPlayUrl, a single media-playlist .m3u8 at one quality (probe examples: ..._GameAvcHdL0.m3u8, ..._GameAvcSdL0.m3u8 — i.e. the lowest-ish rung naming, not a master). No source read parses an HLS master playlist for Kuaishou, and none derives other qualities' .m3u8 URLs. Deriving sibling .m3u8 URLs by swapping the FLV basename suffix is UNVERIFIED and should not be shipped without a live test.
- Empty-codec case: hevc was {} in all 3 probed rooms, so generic enumeration must skip codec entries lacking adaptationSet.representation. SimpleLive getPlayQualites only reads playUrls["h264"]["adaptationSet"]["representation"] inside try/catch — hevc representations, when populated, would be missed by a straight port; enumerate map entries generically instead.
- Old form (broken): playUrls[0].adaptationSet.representation (array). Used by seam ks.rs (2023) and retained as a dead branch in the recorder with comment "Old version which not working at 20241128" [ihmily/DouyinLiveRecorder src/spider.py get_kuaishou_stream_data]. Do not implement the array form except possibly as a defensive fallback.

## Live-status detection

- Primary (SimpleLive resolveLiveStatus): first playList entry (filtered by author.id == roomId when possible, preferring an entry that resolves live) is live if "isLiving" or "living" is truthy (true/1/"true"/"1") OR liveStream.id is non-empty. Code comment (translated): during CDN switch / push-address refresh Kuaishou may briefly omit playUrls, but a valid liveStream.id still means currently live. playList empty -> offline detail with status false. getLiveStatus simply calls getRoomDetail.
- streamget/recorder web path (weaker): live iff liveStream.playUrls present (and h264 adaptationSet exists); misses the playUrls-omitted window above. Recorder additionally treats missing liveStream as "IP banned. Please change device or network." and surfaces errorType.title/content when present.
- Mobile API: liveStream.living boolean [get_kuaishou_stream_data2]. User-info API: userInfo.living [streamget get_user_info].
- Live probes agreed: isLiving === true and liveStream.id non-empty with playUrls populated.

## Anonymous limits, geo, risk control

- Anonymous max quality (verified 2026-12-16 from the dev machine, cookieless curl): full representation list including 蓝光 质臻 level 130 / 8000 kbps for rooms that offer it. No login gate observed on the web path. This is one egress IP at one time; treat "anonymous gets everything the server lists" as probable, not proven for all regions/rooms.
- Geo/region: UNVERIFIED. No source read documents a geo block, and no China-proxy requirement is stated for the web scrape; both recorders accept an optional proxy_addr parameter for all requests generically. The mobile endpoint host (livev.m.chenzhongtech.com) may behave differently outside CN; not probed.
- Risk control signals in sources: empty liveStream -> recorder prints "IP banned. Please change device or network."; userinfo result==2 -> streamget raises risk-control error; failure to register DID / missing kwfv1 are tolerated (swallowed errors) in SimpleLive. Rate limits for hammering the room page: UNVERIFIED.

## Known recent breakages / fragility

- playUrls array -> codec-keyed map change killed the old parsing by 2024-11-28 per the recorder comment; seam (last ks.rs change 2023-09-22) still implements only the array form and must be considered broken against current pages.
- INITIAL_STATE capture regexes are brittle against format changes (exact ";(function(){var s;" suffix in recorder/streamget; first-semicolon termination in SimpleLive). Balanced-brace extractionrecommendation above.
- Title often absent for game rooms (caption undefined in probes); title falls back to game name/author, so a UI must tolerate empty/generic titles.
- playUrls can be briefly absent while live (CDN switch) — status detection must not equate missing playUrls with offline, and stream listing must handle empty reps gracefully.
- hevc key present but empty in sampled rooms: enumerating codecs blindly yields phantom formats unless empty adaptationSets are skipped.

## Test rooms (status at probe time 2026-12-16 ~12:12 UTC)

Verified live with populated playUrls via anonymous GET (use these first):
- https://live.kuaishou.com/u/vivi55520 (天龙八部小甜椒; reps: 超清 L50, 蓝光 质臻 L130)
- https://live.kuaishou.com/u/PJ104000 (火线皮皮酱~; reps: 高清 L30, 超清 L50, 蓝光 4M L70, 蓝光 质臻 L130)
- https://live.kuaishou.com/u/3xxkpb8vs3mgzj2 (小岛东哥; reps: 超清 L50 only)

Example URLs from docs, live status UNVERIFIED at probe time (pages returned 200 with INITIAL_STATE but status not parsed):
- https://live.kuaishou.com/u/yall1102 (example in ihmily/DouyinLiveRecorder README)
- https://live.kuaishou.com/u/cym030000 (hardcoded referer profile in ihmily/streamget live_stream.py)

Room ids for fresh live rooms can be harvested anonymously from GET https://live.kuaishou.com/live_api/home/list (probed 2026-12-16, 200; author.id fields in data.list[].gameLiveInfo[].liveInfo[].author.id) following SimpleLive getRecommendRooms.

## Recommended Rust approach

1. Parse input URL: follow redirects (short links v.kuaishou.com), then extract roomId from live.kuaishou.com/u/<id> (pattern [A-Za-z0-9_-]+) or *.m.chenzhongtech.com/fw/live/<id>; also accept a bare roomId.
2. reqwest blocking + rustls with cookie_store(true); one GET of the room page both harvests anonymous cookies (did/clientid/client_key/kpn) and returns the HTML to parse — skip SimpleLive's separate cookie-only GET and DID registration POST (best-effort telemetry, errors swallowed there).
3. Headers: single modern Windows Chrome UA (Chrome 120+ string per PlatformIdentity.kuaishouUserAgent) plus the accept/sec-fetch navigate set from SimpleLive _headers; no Referer needed on the room GET.
4. Extract INITIAL_STATE by balanced-brace scan from "window.__INITIAL_STATE__=", then string-aware replace undefined->null, parse with serde_json. Do not regex to the first semicolon.
5. Navigate liveroom.playList: pick entry with author.id == roomId (else first live-resolving entry); empty playList means offline. Live iff isLiving/living truthy OR liveStream.id non-empty.
6. Enumerate playUrls as a generic map: for each codec key, for each adaptationSet.representation[], emit (codec, name, level, bitrate, url) skipping empty codecs; sort by level/bitrate descending. This covers h264 today and hevc whenever populated.
7. Emit liveStream.hlsPlayUrl as the single HLS entry (quality label unknown/none). Do not parse a master playlist (none is provided) and do not fabricate sibling .m3u8 URLs without a separate live verification.
8. Load an optional Netscape cookies file into the jar before requesting; mirror SimpleLive by retrying with cookies only if the anonymous parse yields offline/empty while a cookie header exists. No login flow, no kwfv1/Kww (danmaku-only), no JS engine.
9. Treat missing playUrls/empty reps during an otherwise-live room as transient (report live with no streams) rather than offline or error.
10. Print room title/streamer/status then a grouped quality x codec table with copyable FLV and HLS URLs, plus a --json mode emitting the same matrix for scripting.

Skipped: probing the mobile byUser endpoint and non-CN egress (rate-limited GitHub search also left alternate yt-dlp/streamlink filenames unverified). Risk: anonymous completeness and hevc population are single-network, single-day observations.

## Verification

Adversarial re-check 2026-12-16. Method: re-read the cited source files at current master via gh api contents; checked per-path and repo HEAD commit dates; ran ONE small cookieless live request (curl, timeout 20s, no HTTPS_PROXY set in this shell) to https://live.kuaishou.com/u/vivi55520 with the Chrome 120 UA from PlatformIdentity.kuaishouUserAgent. No git clone, no WSL.

### Confirmed

- Core path exists in source exactly as claimed. June6699/dart_simple_live simple_live_core/lib/src/kuaishou_site.dart getRoomDetail: _getCookie (page GET into a cookie jar), _registerDid, anonymous _loadRoomDetail with _headers, cookie retry via _headersWithCookie only when the anonymous detail is not live; _parseRoomDetail regex window.__INITIAL_STATE__=(.*?); plus replaceAll("undefined","null"); resolveLiveStatus (isLiving/living truthy OR non-empty liveStream.id, CDN-switch comment present); resolveRoomTitle order caption/title/liveStream.caption/liveStream.title/gameInfo.name/author.name; getPlayQualites reads only playUrls["h264"]["adaptationSet"]["representation"] (hevc blind spot confirmed); websocketinfo fallback with Kww header from resolveServerKww (kwfv1 cookie, URI-decoded + "###ssrc") only when isLiving and token/websocketUrls missing. KuaishouLiveLink (common/kuaishou_live_link.dart) roomId pattern ^[A-Za-z0-9_-]+$, hosts v.kuaishou.com / live.kuaishou.com / m.chenzhongtech.com and subdomains, /u/<id> and /fw/live/<id> forms, isShortLink, publicRoomUri all as reported.
- streamget (streamget/platforms/kuaishou/live_stream.py KwaiLiveStream) and DouyinLiveRecorder get_kuaishou_stream_data (src/spider.py:316-363) match the report: cookies-present userinfo gate (byid, empty __NS_hxfalcon, result==2 risk-control), exact-suffix INITIAL_STATE regex, playUrls h264 map branch with dead ['url'][0] array fallback, recorder "IP banned" on empty liveStream, errorType surfacing, mobile byUser data2 shape (liveStream.living, hlsPlayUrl, playUrls[0].url, multiResolutionHlsPlayUrls[0].urls, multiResolutionPlayUrls[0].urls, hardcoded did cookie, WEB_OUTSIDE_SHARE_H5 body). Recorder old-version comment "not working at 20241128" present verbatim.
- seam (crates/core/src/live/ks.rs) still uses only playUrls[0].adaptationSet.representation (array form) and caption as title; stale claim holds.
- Freshness: dart_simple_live kuaishou_site.dart last commit 2026-10-05T15:05:29Z (SHA 980fba82) confirmed; DouyinLiveRecorder src/spider.py last commit 2025-10-25T07:17:50Z confirmed; seam ks.rs last commit 2023-09-22T06:24:50Z and repo pushed_at 2024-01-22 confirmed. No newer commits changed the approach since the report.
- yt-dlp: _extractors.py grep kuaishou/kwai empty; kuaishou.py and kwai.py 404 on master; code search q=kuaishou repo:yt-dlp/yt-dlp total_count=0. streamlink: plugins/kuaishou.py 404; code search q=kuaishou repo:streamlink/streamlink total_count=0. No dedicated extractor on either.
- Live probe 2026-12-16 ~12:14 UTC, cookieless GET https://live.kuaishou.com/u/vivi55520: HTTP 200, 94,800 bytes, INITIAL_STATE present. Balanced-brace extract + undefined->null parsed cleanly. playList[0] keys liveStream/author/gameInfo/isLiving/authToken/config/websocketInfo/status; author.id vivi55520, name \u5929\u9f99\u516b\u90e8\u5c0f\u751c\u69d2. isLiving true, caption/title undefined, gameInfo.name \u9ed1\u795e\u8bdd\u609f\u7a7f (title fallback confirmed). liveStream keys and values as reported: id VfIFT72cyQM, type live, privateLive false, url https://m.gifshow.com/fw/live/3xp5vvikcruk4vc (different eid, confirmed not a roomId source), single hlsPlayUrl on ali-origin.hlspull.yximgs.com (..._GameAvcHdL0.m3u8 with auth_key/tsc/oidc/sidc params). playUrls is a codec map {h264, hevc}: h264 keys hideAuto/autoDefaultSelect/cdnFeature/businessType/freeTrafficCdn/version 2.0/type dynamic/adaptationSet; adaptationSet keys gopDuration/representation; representations \u8d85\u6e05 level 50 bitrate 2000 HIGH and \u84dd\u5149 \u8d28\u81fb level 130 bitrate 8000 BLUE_RAY, each with fields bitrate/qualityType/level/hidden/enableAdaptive/defaultSelect/id/url/name/shortName and exactly one .flv URL on hw-origin.pull.yximgs.com with hwTime/hwSecret params; cdnFeature [] and freeTrafficCdn false. hevc is {} (empty, no adaptationSet). Object suffix after the closing brace is ";(function(){var s;" as reported. Anonymous Set-Cookie on this response: kuaishou.live.bfb1s (httponly, no expires), clientid=3, did=web_<hex>, client_key=65890b29, kpn=GAME_ZONE (the latter four httponly, 1-year expires), matching the report.
- Recorder dispatcher resolved: main.py:609-616 calls spider.get_kuaishou_stream_data directly for live.kuaishou.com URLs; demo.py likewise. get_kuaishou_stream_data2 is referenced only inside spider.py (its own fallback call to data) and is not wired into the live flow. See Corrected below.

### Corrected

- streamget freshness conflation: 2026-09-05 is the repo HEAD commit date, not the kuaishou file date. The kuaishou file last changed 2026-03-28T08:36:18Z (SHA 9d98e6ac). The "next freshest" ordering still holds (2026-03-28 > recorder 2025-10-25), but the file is ~6 months older than claimed. Fixed in Verdict and Sources table.
- INITIAL_STATE extraction pitfall overstated: the report claimed lazy/greedy capture up to ";(function" failed JSON.parse in all 3 probed rooms. On vivi55520 (2026-12-16) the lazy first-semicolon regex and the exact-suffix lazy regex both parsed OK; only greedy captures to the last semicolon failed (trailing characters). Balanced-brace extraction remains the right recommendation, but the failure is greedy-specific, not lazy. Fixed in Response section. Whether lazy regexes fail on other rooms remains possible but was not reproduced here.
- Mobile data2 dispatcher UNVERIFIED resolved, and it changes the weight the report gives data2: main flow never calls it. Fixed in Mobile API fallback section. data2 should be treated as dead/reference code, not a fallback the recorder actually uses.
- yt-dlp/streamlink alternate-filename UNVERIFIED largely closed: GitHub code search (which succeeded this pass) returns total_count=0 for kuaishou in both repos. Fixed in Sources table. Generic-extractor usefulness remains UNVERIFIED.

### Still unverified

- Mobile byUser endpoint liveness and the internal structure of multiResolutionPlayUrls[0].urls / multiResolutionHlsPlayUrls[0].urls (not probed; data2 is dead code in the recorder main flow, which lowers its priority).
- Whether hevc representations ever populate, and their exact shape; whether entertainment (non-game) rooms populate caption/title (only game rooms sampled, in both the original probes and this re-check).
- Geo/region behavior and non-CN egress anonymous completeness (single egress IP; this re-check used the same dev-machine network, HTTPS_PROXY unset).
- Exact redirect target of real v.kuaishou.com share short links; whether anthropo-DID registration (misc2 POST) or kwfv1 ever gates room-page responses under risk control; whether kwfv1 is server-set or JS-generated.
- Whether sibling-quality .m3u8 URLs can be derived from the single hlsPlayUrl (not tested; do not ship).
- Rate limits for hammering the room page; generic yt-dlp extractor behavior on these URLs.
- The other two original test rooms (PJ104000, 3xxkpb8vs3mgzj2) were not re-probed in this pass (one-request budget spent on vivi55520); their representation lists are carried from the original report only.
