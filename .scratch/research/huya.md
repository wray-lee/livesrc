# Huya (huya.com) live stream URL research — late 2026

Research date: 2026-12-16. Method: source reading only (no clone), plus two HEAD/small GET probes from this host. Facts are cited per claim; anything not in a cited source or not probed is marked UNVERIFIED.

## Sources read, freshness

- June6699/dart_simple_live (primary port source): simple_live_core/lib/src/huya_site.dart, simple_live_core/lib/src/common/platform_identity.dart, simple_live_core/lib/src/model/tars/{get_cdn_token_ex_req,get_cdn_token_ex_resp,huya_user_id}.dart — https://github.com/June6699/dart_simple_live/blob/master/simple_live_core/lib/src/huya_site.dart | repo pushed_at 2026-12-10 | huya_site.dart last commit 2026-10-31 'revert(huya): 撤回4K档位dMod参数修改 (#156)'.
- biliup/biliup (Rust, actively maintained): crates/biliup/src/downloader/live/huya.rs and huya_wup.rs — https://github.com/biliup/biliup/blob/main/crates/biliup/src/downloader/live/huya.rs | repo pushed_at 2026-12-16 | huya.rs last commit 2026-09-22; live-downloader refactor 2026-05-31.
- yt-dlp/yt-dlp: yt_dlp/extractor/huya.py — https://github.com/yt-dlp/yt-dlp/blob/master/yt_dlp/extractor/huya.py | repo pushed_at 2026-12-14 | huya.py last functional commit 2025-06-25 '[ie/huya:live] Fix extractor (#13520)'.
- streamlink/streamlink: src/streamlink/plugins/huya.py — https://github.com/streamlink/streamlink/blob/master/src/streamlink/plugins/huya.py | repo pushed_at 2026-12-15 | huya.py last commit 2026-03-02 (generic chore, no Huya logic change).
- ihmily/streamget: streamget/platforms/huya/live_stream.py — https://github.com/ihmily/streamget/blob/master/streamget/platforms/huya/live_stream.py | repo pushed_at 2026-12-01 | last commit 2026-03-12 (style).
- ihmily/DouyinLiveRecorder: no Huya code of its own in tree; delegates to streamget (README line 487 credits streamget; Huya example URL at README lines 139-140) — https://github.com/ihmily/DouyinLiveRecorder | pushed_at 2026-04-01.
- Borber/seam (Rust, stale): crates/core/src/live/huya.rs — https://github.com/Borber/seam/blob/main/crates/core/src/live/huya.rs | pushed_at 2024-01-22 | huya.rs last commit 2023-08-21.

Freshest Huya logic: biliup (WUP/TARS port + web-page parser, repo pushed the day of this research) and SimpleLive (Oct 2026 fix/revert pair on the Huya file). Repo-level pushed_at is misleading for yt-dlp/streamlink: their Huya files are much older than their repos.

Convergence: 5 of 6 working sources scrape a room page (web www.huya.com or mobile m.huya.com), parse embedded JSON containing sFlvUrl/sFlvAntiCode/sStreamName per CDN line plus a bitrate list, then recompute the anti-code query params natively. The 2 newest sources (SimpleLive, biliup) additionally/alternatively fetch a fresh token from Huya's WUP (TARS) service getCdnTokenInfoEx.

## Accepted URL forms and room id resolution

- yt-dlp _VALID_URL accepts https?://(www.|m.)?huya.com/ followed by a first path segment (excluding video/play/), tests: https://www.huya.com/572329 (numeric, is_live true at test-writing time) and https://www.huya.com/xiaoyugame (alias, only_matching). Source: yt_dlp/extractor/huya.py.
- Streamlink matcher: https?://(www.)?huya.com/(channel) — no m. alternative (src/streamlink/plugins/huya.py).
- biliup regex covers (www|m).huya.com, takes first path segment; if all-digits it is the room id, otherwise fetches the room page and extracts TT_ROOM_DATA.profileRoom as the real numeric id, cached in-process alias-to-numeric (huya.rs resolve_room_id).
- streamget fetch_app_stream_data takes last path segment; if it contains a letter, fetches mobile page and regexes ProfileRoom before sPrivateHost, else raises asking for numeric room URL (live_stream.py).
- SimpleLive takes a roomId argument directly (its search/list APIs return numeric room_id/profileRoom) and builds https://m.huya.com/<roomId> and https://www.huya.com/<roomId> (huya_site.dart).

Rule: take first path segment; if numeric it is the room id (profileRoom); if alias, one page fetch to resolve profileRoom first. Strip query/fragment. Reject /video/play/ (VOD, different extractor).

## Exact request sequence

### Path A — web room page (yt-dlp, Streamlink, biliup web mode, streamget web mode)

1. GET https://www.huya.com/<id>. No cookies are set or required by any of these sources (no cookie code exists in their Huya implementations). biliup sends UA 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36' plus Referer = room URL (huya.rs fetch_room_page); yt-dlp/Streamlink send library defaults (exact page UA UNVERIFIED — neither sets one).
2. Parse embedded JSON, three variants:
   - yt-dlp: search 'stream:' JSON, then data[0].gameLiveInfo, data[0].gameStreamInfoList, sibling vMultiStreamInfo (huya.py).
   - Streamlink: XPath for script containing 'var hyPlayerConfig = {', regex captures stream blob as either base64-of-JSON or inline JSON ending at '};', schema-validates data[0].gameLiveInfo{liveId,nick,roomName}, data[0].gameStreamInfoList[{sCdnType,sStreamName,sFlvUrl,sFlvUrlSuffix,sFlvAntiCode html-unescaped}], and vMultiStreamInfo[{iBitRate}] (plugins/huya.py).
   - biliup: TT_ROOM_DATA JSON (for state, alias resolution) plus a balanced-brace scanner starting after 'stream: ' to extract the stream JSON (huya.rs extract_stream_json / find_json_value_end; its tests show a naive regex-to-first-closing-brace breaks because player-config fields follow).
3. Fields used: gameLiveInfo.{introduction,roomName,screenshot,avatar180,totalCount,bitRate,nick,contentIntro,screenType,liveSourceType}; gameStreamInfoList[].{sFlvUrl,sHlsUrl,sFlvUrlSuffix,sHlsUrlSuffix,sFlvAntiCode,sHlsAntiCode,sStreamName,sCdnType,lPresenterUid,iLineIndex,iWebPriorityRate}; vMultiStreamInfo[].{sDisplayName,iBitRate}.

### Path B — mobile room page (SimpleLive primary, seam)

1. GET https://m.huya.com/<roomId> with UA 'Mozilla/5.0 (Linux; Android 11; Pixel 5) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/90.0.4430.91 Mobile Safari/537.36 Edg/117.0.0.0' (SimpleLive PlatformIdentity.huyaUserAgent, platform_identity.dart). Seam uses an older Android 5 / Chrome 75 mobile UA (crates/core/src/live/huya.rs) — stale.
2. Extract the window.HNF_GLOBAL_INIT = {...} script block via regex, strip embedded function bodies (replaced with empty string), JSON-decode (huya_site.dart _getRoomInfo). Also regex-scrapes lChannelId/lSubChannelId for topSid/subSid (danmaku pid; signing presenterUid is topSid if >0 else subSid, possibly 0, with a nested key search fallback when the regex yields 0).
3. Fields: roomInfo.tLiveInfo.{sIntroduction,sRoomName,sScreenshot,lTotalCount,lProfileRoom,iGid,iGameId,sGameFullName,iBussType}; roomInfo.tProfileInfo.{sNick,sAvatar180}; roomInfo.roomInfo.tLiveInfo.tLiveStreamInfo.vStreamInfo.value[].{sFlvUrl,sHlsUrl,sFlvAntiCode,sHlsAntiCode,sStreamName,sCdnType}; roomInfo.roomInfo.tLiveInfo.tLiveStreamInfo.vBitRateInfo.value[].{sDisplayName,iBitRate} (entries whose display name contains HDR are skipped); roomInfo.eLiveStatus; legacy roomProfile.liveLineUrl (base64) which SimpleLive stores but the current play path does not use.

### Path C — mini-program API (streamget fetch_app_stream_data, biliup optional mobile_api mode)

GET https://mp.huya.com/cache.php?m=Live&do=profileRoom&roomid=<numeric>&showSecret=1 (biliup sets Referer = room URL + Chrome/120 UA; streamget sends generic PC headers). Response: status==200; data.{profileInfo.nick, liveStatus (biliup mobile mode reads only liveStatus; streamget reads realLiveStatus instead), liveData.{introduction,screenshot,avatar180,bitRate,bitRateInfo (JSON string),gameHostName}, stream.baseSteamInfoList[].{same s* fields including sHlsUrl/sHlsAntiCode}}. streamget picks a single preferred CDN (the last TX entry in the list, since its loop never breaks on a match; otherwise the first entry) and rewrites ctype=tars_mp to huya_webh5 and fs=bhct to bgct for TX/HW — recorder-oriented, not enumeration; biliup uses this path only when configured (huya_mobile_api).

### Path D — WUP token fetch (SimpleLive current, biliup preferred)

POST TARSv3 uni-packet (4-byte big-endian total-length prefix) to https://wup.huya.com (SimpleLive uses http://wup.huya.com, servant 'liveui', func 'getCdnTokenInfoEx', via its tupClient with headers Origin: https://m.huya.com/, Referer: https://m.huya.com/, UA 'HYSDK(Windows, 30000002)_APP(pc_exe&7060000&official)_SDK(trans&2.32.3.5646)' — huya_site.dart; platform_identity.dart huyaHysdkUserAgent). biliup POSTs to a coin-flip of https://wup.huya.com or mirror https://snmhuya.yst.aisee.tv/liveui/getCdnTokenInfoEx with no special UA header (huya.rs get_cdn_token_info_ex; constants WUP_MAIN_URL / WUP_YST_URL in huya_wup.rs).

RequestPacket fields: iVersion=3, cPacketType=0, iMessageType=0, iRequestId=1, sServantName='liveui', sFuncName='getCdnTokenInfoEx', sBuffer = map<string,bytes>{'tReq': encoded GetCdnTokenExReq}, iTimeout=0, context/status = empty maps.
GetCdnTokenExReq: tag0 sFlvUrl='', tag1 sStreamName, tag2 iLoopTime=0, tag3 tId:UserId{lUid=0,sGuid='',sToken='',sHuYaUA,sCookie='',iTokenType=0,sDeviceInfo='',sQIMEI=''}, tag4 iAppId=66 (get_cdn_token_ex_req.dart; huya_user_id.dart; biliup huya_wup.rs encode_get_cdn_token_ex with golden-byte tests).
sHuYaUA value: SimpleLive fixed 'pc_exe&7060000&official' (getCndTokenInfoEx in huya_site.dart); biliup randomizes per call among formats 'adr&13.1.0.<3000-5000>&official&<28-36>', 'ios&13.1.0&official', 'huya_nftv&2.6.10.<3000-5000>&official&<28-36>', 'pc_exe&7000000&official' (huya_wup.rs random_hyapp_ua).
Response: sBuffer map key 'tRsp' -> GetCdnTokenExResp{tag0 sFlvToken, tag1 iExpireTime} (get_cdn_token_ex_resp.dart; biliup decode_get_cdn_token_ex). sFlvToken is a fresh anti-code query string; biliup's golden test value: 'wsSecret=abc123&wsTime=66f&fm=dGVzdF9zdHJlYW0%3D&ctype=huya_live&t=100&fs=bgct' (huya_wup.rs tests).

Biliup caches one token/anti-code per room: comment in huya.rs build_stream_urls says all CDNs of a room share stream_name so the anti-code is computed once. SimpleLive fetches per line in getPlayUrl but lines share streamName in practice.

Fallback order (biliup): if mobile_api and imgplus, use page anti-code directly; else WUP token rebuilt via build_anticode; on WUP error, fall back to page anti-code rebuilt via build_anticode (huya.rs build_stream_urls).

### Cookies / login

No source requires any cookie (there is no ttwid/buvid-style cookie for Huya in any code read — those are Douyin/Bilibili concepts). The only anonymous-login call anywhere is POST https://udblgn.huya.com/web/anonymousLogin with JSON body {appId:5002, byPass:3, context:'', version:'2.4', data:{}} returning data.uid (SimpleLive getAnonymousUid; seam get_anonymous_uid). Seam's legacy anti-code used that uid; SimpleLive defines it but its current play path does not call it. Our optional Netscape cookies file is therefore pass-through only; whether any CDN line ever demands a cookie is UNVERIFIED.

### Headers for the playback URL itself (matters to downstream fetchers, not to URL construction)

Sources disagree: yt-dlp returns http_headers {Origin: https://www.huya.com, Referer: https://www.huya.com/}; Streamlink sets the same pair on its session; biliup health-check uses Referer: https://www.huya.com + Chrome/120 UA; SimpleLive returns only {user-agent: HYSDK_UA}. Which subset each CDN line enforces is UNVERIFIED.

## Signature / anti-code algorithm (no JS execution anywhere)

Every source reimplements this natively (MD5 + base64); none fetches or executes JS at runtime. streamget's comment cites the original: https://hd.huya.com/cdn_libs/mobile/hysdk-m-202402211431.js (around line 32657, obfuscated base64) — provenance only; algorithm transcribed statically (live_stream.py get_anti_code).

Page sFlvAntiCode / sHlsAntiCode are query strings carrying wsSecret (stale), wsTime (hex expiry epoch), fm (URL-encoded base64 blob), ctype (e.g. huya_live, huya_pc_exe, tars_mobile, tars_mp), t (platform id: 100 = PC, 103 = WAP), fs (e.g. bgct), sometimes exsphd.

Modern recomputation (SimpleLive buildAntiCode; biliup build_anticode — near-identical):

    seqid        = uid + now_ms
    secretHash   = md5_hex(seqid + '|' + ctype + '|' + t)
    fmDecoded    = base64_decode(url_decode(fm))
    secretPrefix = fmDecoded.split('_')[0]
    calcUid      = uid if t==103 else rotl8_low32(uid)
                   where rotl8_low32(x) = ((x & 0xFFFFFFFF) << 8 | (x & 0xFFFFFFFF) >> 24) & 0xFFFFFFFF | (x & ~0xFFFFFFFF)
    wsSecret     = md5_hex(secretPrefix + '_' + calcUid + '_' + streamName + '_' + secretHash + '_' + wsTime)
    output params: wsSecret, wsTime, seqid, ctype, ver=1, fs, fm (url-encoded), t
      plus if t==103: uid=<raw uid>, uuid=<derived>; else: u=<calcUid>

Mechanics / edge cases from sources:

- biliup refreshes an expiring wsTime: if hex(wsTime) < now+20min, replace with hex(now+24h) (huya.rs build_anticode). SimpleLive reuses server wsTime as-is.
- uid source disagrees across sources, suggesting the server does not strictly validate it as long as seqid/u/wsSecret are internally consistent (UNVERIFIED inference): SimpleLive uses presenterUid = topSid (fallback subSid); biliup/yt-dlp use the stream's lPresenterUid (biliup falls back to random 1234xxxx or 140000xxxxxxx if 0); Streamlink uses random 12340000..12349999; streamget uses random 1400000000000..1400009999999. yt-dlp is the odd one out: it only re-signs when screenType is falsy and liveSourceType in (0,8,13), deriving u and seqid from a random-walked ct (huya.py encrypt) — treat the Streamlink/biliup form as canonical.
- streamget computes a fresh wsTime = hex((now_ms+110624)//1000) instead of reusing the server's (comment: max error must not exceed 240000 ms) and emits extra params uuid, sv=2403051612, sdk_sid, codec=264 (live_stream.py). SimpleLive's legacy (now unused) processAnticode forces t=103, ctype=tars_mobile and emits dMod=mseh-0, sdkPcdn, sv=202411221719, sdk_sid=1732862566708, a_block=0.
- seam (2023, presumed broken) uses the older fm-template form: replace $0->uid, $1->streamName, $2->secretHash, $3->wsTime in decoded fm, md5 the whole string, sv=2110211124, seqid=uid+now_ms*1000 (huya.rs). Modern sources only use split('_')[0] of fm, implying fm format changed since seam's era; seam stale since 2024-01-22 fits it never adapting. UNVERIFIED by live test (not run).

Final URL shape (all sources): {sFlvUrl|sHlsUrl}/{sStreamName}.{sFlvUrlSuffix|sHlsUrlSuffix}?{antiCode}&codec=264 then &ratio=<iBitRate> when bitrate > 0. Suffix comes from server fields, not hard-coded flv/m3u8 — except SimpleLive's current path which hard-codes .flv (see below).

## Response to model mapping (quality x line x format enumeration)

- Lines/CDNs = gameStreamInfoList (web) / vStreamInfo.value (mobile) entries; each entry is one CDN line identified by sCdnType (values seen: TX, HW, HY/HUYA/HYZJ in biliup's filter). Per-line fields: sFlvUrl, sHlsUrl, sFlvUrlSuffix, sHlsUrlSuffix, sFlvAntiCode, sHlsAntiCode, sStreamName, sCdnType, lPresenterUid.
- Qualities = vMultiStreamInfo[] (web) / vBitRateInfo.value[] (mobile): {sDisplayName, iBitRate}. iBitRate==0 means source/original (原画): Streamlink names it {cdn}_source, others omit ratio. Display-name to resolution mapping in yt-dlp: 蓝光=1920x1080, 超清=1280x720, 流畅=800x480 (huya.py _RESOLUTION; other names unmapped). If iBitRate missing, yt-dlp parses a trailing (<n>)M from sDisplayName x1000, else drops ratio. biliup: missing/0 -> gameLiveInfo.bitRate (max_bitrate), optionally caps by configured max_ratio picking largest bitrate <= cap (add_ratio). SimpleLive skips display names containing HDR, and if the bitrate list is empty falls back to synthetic [原画:0, 高清:2000] (huya_site.dart getPlayQualites).
- Formats: FLV keys sFlvUrl/sFlvUrlSuffix/sFlvAntiCode, HLS keys sHlsUrl/sHlsUrlSuffix/sHlsAntiCode (biliup HuyaProtocol::{Flv,Hls}; seam/streamget build both). yt-dlp live and Streamlink are likewise FLV-only: neither file contains any sHls* field (Streamlink's schema validates only sFlvUrl/sFlvUrlSuffix/sFlvAntiCode), so they never emit .m3u8 URLs for live rooms. Exception: SimpleLive's current play path emits FLV only — getRoomDetail only accepts lines with non-empty sFlvUrl and getPlayUrl builds {line}/{streamName}.flv?{antiCode}&codec=264[&ratio=] (huya_site.dart); its older both-formats code is commented out. Treat that as a SimpleLive simplification, not a platform limitation.
- Cartesian product: lines x bitrates x formats, anti-code computed once per (format) per room and reused across lines sharing streamName (biliup), ratio appended per quality. streamget additionally encodes quality in an exsphd segment of the page anti-code (regex (?<=264_)digits -> UHD/HD/SD/LD mapping) — an alternative quality encoding no other source uses; UNVERIFIED if still valid (live_stream.py fetch_stream_url).
- HLS master playlists: no live source parses variants for enumeration. Qualities come from the bitrate list; the .m3u8 URL is printed with the same anti-code (+ratio in streamget's construction). Only biliup touches playlist content, and only to health-check: fetch m3u8, take first #EXT-X-STREAM-INF variant URI, verify reachable (huya.rs check_url_healthy / first_m3u8_variant), noting in comment that an HTTPS live stream allows only one connection, so a health check consumes it and the profile must be re-fetched afterwards. yt-dlp parses m3u8 variants only for VOD (video/play), not live. Whether appending &ratio= to a live .m3u8 changes the served variant is UNVERIFIED in all sources.
- biliup filters lines: skip iWebPriorityRate < 0, drop CDN types HY|HUYA|HYZJ, sort by priority desc (huya.rs build_stream_urls). Whether those filtered lines are unplayable generally or just unsuitable for recording is UNVERIFIED; for a print-all CLI, listing them with the filter noted is safer than silently dropping.

## Anonymous limits, geo

- Login: none required by any source for page scrape, WUP token, or anti-code recomputation (see Cookies section).
- Max quality anonymous: sources routinely enumerate the iBitRate=0 source tier anonymously (Streamlink yields {cdn}_source with max weight; yt-dlp emits a rate-less format; SimpleLive fallback even synthesizes 原画). Caveat: SimpleLive commits 2026-10-31 'fix(huya): 4K档位缺少dMod参数被CDN 403掐流 (#156)' followed same day by 'revert(huya): 撤回4K档位dMod参数修改 (#156)' — a 4K tier existed, got 403s without a dMod param, and the fix was reverted (reason for revert UNVERIFIED). So original/HD tiers anonymous-OK in sources; 4K tier availability/params UNVERIFIED and possibly entitlement-gated.
- Geo/region: no source mentions geo-blocking, region restrictions, or needing a China proxy for Huya (streamget's proxy_addr is generic plumbing). Probes from this host on 2026-12-16: curl -I https://www.huya.com/660000 -> HTTP 200; curl https://m.huya.com/660000 -> body contains HNF_GLOBAL_INIT. That proves reachability from one egress only; behaviour outside China is UNVERIFIED.

## Live-status detection

- Mobile page: roomInfo.eLiveStatus == 2 (SimpleLive getLiveStatus / getRoomDetail; seam same).
- Web page: TT_ROOM_DATA.state == 'ON' plus non-empty bitrate list (biliup extract_room_profile); yt-dlp treats empty gameStreamInfoList as 'Video is offline'; Streamlink just yields nothing.
- Mini-program API: liveStatus == 'ON' (biliup mobile mode checks only this field; streamget checks realLiveStatus instead), plus non-empty baseSteamInfoList (streamget, biliup mobile mode).
- biliup additionally treats titles beginning or ending (first/last 3 chars) with 回放/重播 as replay -> offline (huya.rs is_replay_title), and page containing '找不到这个主播' or '该主播涉嫌违规，正在整改中' as room-unavailable errors (huya.rs fetch_room_page).

## Known recent breakages / fragility

- SimpleLive 2026-10-31: 4K tier CDN 403 without dMod param; fix then revert same day (commit messages above). Current SimpleLive code throws semantic errors for exactly this class of breakage: '虎牙房间数据结构变更，请联系开发者适配' when tLiveInfo/tProfileInfo missing (comment cites a past incident where gameStreamInfoList moved), and '虎牙页面数据结构变更或访问受限' when HNF_GLOBAL_INIT absent (huya_site.dart getRoomDetail / _getRoomInfo). Mobile-page JSON shape is the fragile point.
- yt-dlp: last Huya fix 2025-06-25 (#13520); open issue #12770 (2025-03-28) '[huya:live] Downloading a livestream only yields the first segment'. https://github.com/yt-dlp/yt-dlp/issues/12770
- biliup open issues (may be recorder-side, not extraction): #1604 (2026-03-05) '虎牙直播录制出错，部分直播间无法录制'; #1816 (2026-10-19) '无法边录边传虎牙直播'. https://github.com/biliup/biliup/issues/1604
- Web-page JSON extraction brittleness: biliup needed a balanced-brace scanner because the stream JSON is followed by more player-config fields (tests in huya.rs). SimpleLive strips function bodies from HNF_GLOBAL_INIT before JSON parse — the page currently embeds JS functions inside the JSON blob.
- WUP fingerprinting arms race: SimpleLive PlatformIdentity header comment says risk control is a continuous cat-and-mouse game (citing Huya WUP UA version bumps) and every value may be used as a fingerprint. biliup randomizes sHuYaUA per request. Fixed UA strings in either source (pc_exe&7060000 vs pc_exe&7000000) will rot; treat as config, expect periodic bumps.
- DouyinLiveRecorder README changelog (historic entries): fixes for '虎牙直播录制2分钟断流问题', '虎牙录制 60帧最高画质问题', and '虎牙一起看频道有特殊限制，有时无法录制' — suggests short-lived URLs / special-channel restrictions historically; current relevance UNVERIFIED.
- seam (stale since Jan 2024): old fm-template signing + sv=2110211124 + m.huya.com scrape; likely broken against current fm format (see signing section). Do not port from seam except as history.

## Test rooms

These ids appear in maintained sources; current live status/popularity UNVERIFIED (not probed for liveness):

- 660000 — seam's test room (macros::gen_test!(660000) in crates/core/src/live/huya.rs); also used in the probes above (page 200, HNF_GLOBAL_INIT present; live-vs-offline not checked).
- 572329 — yt-dlp live test case with is_live true expectation (huya.py _TESTS).
- 52333 — DouyinLiveRecorder README Huya example: https://www.huya.com/52333.
- xiaoyugame — yt-dlp alias (only_matching) test; good for alias-resolution testing.

## Recommended Rust approach

- Parse URL: first path segment after optional www./m. prefix; reject /video/play/; numeric segment = profileRoom id, alias = resolve via one web fetch of TT_ROOM_DATA.profileRoom (biliup pattern, cached per run).
- Primary fetch GET https://www.huya.com/<id> (Chrome/120 UA, Referer room URL, no cookies); extract TT_ROOM_DATA (state/title/nick) and the stream JSON with a balanced-brace/string-aware scanner ported from biliup find_json_value_end — never a regex to first closing brace.
- Fallback fetch GET https://m.huya.com/<id> (Pixel-5 Chrome-90 Edg UA) parsing window.HNF_GLOBAL_INIT (strip embedded function bodies) for tLiveInfo/vStreamInfo/vBitRateInfo + topSid/subSid, used when the web parse yields nothing live.
- Live check: state=='ON' / eLiveStatus==2 plus non-empty stream and bitrate lists; treat 回放/重播-headed titles as replay (print room info, no streams) following biliup.
- Token: port biliup's minimal TarsV3 uni-packet codec (huya_wup.rs, includes golden-byte tests) — POST getCdnTokenInfoEx (servant liveui, iAppId=66, randomized sHuYaUA in biliup's 4 formats) to https://wup.huya.com, fallback mirror https://snmhuya.yst.aisee.tv/liveui/getCdnTokenInfoEx; cache sFlvToken per streamName.
- Anti-code: implement build_anticode once (MD5 chain above; uid = lPresenterUid else random 1234xxxx; rotl8-low32 convertUid; t=103 branch; wsTime refresh if under 20min to expiry) and use it for both the WUP token and, as fallback on WUP failure, the page's own sFlvAntiCode/sHlsAntiCode (biliup's exact fallback order).
- Enumerate cartesian: gameStreamInfoList x vMultiStreamInfo x {flv,hls} -> {base}/{streamName}.{suffix}?{antiCode}&codec=264 plus &ratio=<iBitRate> when >0 (0/missing -> omit, meaning source); skip HDR-named qualities (SimpleLive) and note, don't silently drop, biliup's iWebPriorityRate<0 / HY|HUYA|HYZJ line filters.
- Do not fetch/parse HLS playlists for enumeration (no source does for live); print .m3u8 URLs symmetrically and document that variant selection inside the playlist is the player's job (ratio-on-m3u8 effect UNVERIFIED).
- No JS engine (rquickjs unnecessary — signing is pure MD5/base64 and all ports agree), no login, no cookies; blocking reqwest + rustls, one client for page+WUP; optional Netscape cookie file passed through to page/WUP requests only.
- Error taxonomy: distinguish room-not-found/violation page text, offline (status != live), page-structure-changed (parse miss on a 200 page), and WUP-failed-but-page-token-used, so breakages like SimpleLive's are diagnosable from the CLI alone.

## Verification

Verified 2026-12-16 by re-reading the cited sources via `gh api repos/.../contents/... | base64 -d` (June6699/dart_simple_live huya_site.dart + platform_identity.dart + model/tars/{get_cdn_token_ex_req,get_cdn_token_ex_resp,huya_user_id}.dart, biliup/biliup huya.rs + huya_wup.rs, yt-dlp/yt-dlp huya.py, streamlink/streamlink huya.py, ihmily/streamget live_stream.py, Borber/seam huya.rs, ihmily/DouyinLiveRecorder README/tree) and re-checking per-file commit history and repo pushed_at. Live probe: one GET https://m.huya.com/660000 (timeout 20s, no HTTPS_PROXY set in this environment) returned HTTP 200, 59,069 bytes, containing HNF_GLOBAL_INIT, eLiveStatus":2, sFlvAntiCode and vStreamInfo; one HEAD https://www.huya.com/660000 returned HTTP 200. Probe file deleted after inspection. No WUP binary request was sent.

Confirmed:
- Freshness: repo pushed_at and per-file last commits match the "Sources read, freshness" section. No newer Huya-file commits exist as of this verification (biliup/huya.rs still 2026-09-22, huya_wup.rs 2026-07-13; SimpleLive/huya_site.dart still the 2026-10-31 fix+revert pair c36166f2/a30b7394; yt-dlp 2025-06-25; streamlink 2026-03-02 chore; streamget 2026-03-12 style; seam file 2023-08-21 / repo pushed 2024-01-22). Newer repo commits on biliup main (2026-12-16 danmaku fix) and SimpleLive main (2026-12-10) do not touch Huya logic.
- WUP getCdnTokenInfoEx: SimpleLive http://wup.huya.com, servant liveui, Origin/Referer https://m.huya.com/, HYSDK UA, fixed sHuYaUA pc_exe&7060000&official, iAppId=66, UserId tag layout exactly as written (get_cdn_token_ex_req.dart/huya_user_id.dart/get_cdn_token_ex_resp.dart). biliup coin-flips https://wup.huya.com vs https://snmhuya.yst.aisee.tv/liveui/getCdnTokenInfoEx and randomizes sHuYaUA among adr&13.1.0.<3000-5000>&official&<28-36>, ios&13.1.0&official, huya_nftv&2.6.10.<3000-5000>&official&<28-36>, pc_exe&7000000&official (huya_wup.rs random_hyapp_ua); golden test token wsSecret=abc123&wsTime=66f&fm=dGVzdF9zdHJlYW0%3D&ctype=huya_live&t=100&fs=bgct reproduced verbatim.
- Anti-code algorithm: buildAntiCode (SimpleLive) and build_anticode (biliup) match the formula block, including seqid=uid+now_ms, secretHash md5(seqid|ctype|t), fm base64-decode split('_')[0], rotl8-low32 convertUid, t==103 raw-uid branch, and output params. biliup wsTime refresh (<now+20min -> hex(now+24h)) and SimpleLive reuse-as-is both confirmed. Legacy SimpleLive processAnticode (dead code; only a commented-out caller remains) forces t=103/ctype=tars_mobile and emits dMod=mseh-0, sdkPcdn, sv=202411221719, sdk_sid=1732862566708, a_block=0, exactly as written. streamget sv=2403051612, fresh wsTime=(now_ms+110624)//1000, hysdk-m-202402211431.js citation, and random uid range 1400000000000..1400009999999 confirmed. seam sv=2110211124, $0-$3 fm-template substitution, seqid=uid+now*1000 and anonymousLogin body {appId:5002,byPass:3,context:'',version:'2.4',data:{}} confirmed in both seam and SimpleLive; SimpleLive getAnonymousUid has exactly one occurrence (its definition, no caller).
- Page paths and fields: biliup Chrome/120 UA + Referer=room URL, TT_ROOM_DATA + balanced-brace stream extraction, resolve_room_id alias caching, iWebPriorityRate<0 skip, post-sort HY|HUYA|HYZJ drop, imgplus/mobile_api/WUP-fallback order, is_replay_title first/last-3-chars rule, not-found/violation page strings, and health-check (Referer https://www.huya.com + Chrome/120 UA, first m3u8 variant fetched, profile re-fetched afterwards) all confirmed. SimpleLive mobile HNF_GLOBAL_INIT extraction (function bodies stripped to ""), HDR skip, synthetic [原画:0, 高清:2000] fallback, FLV-only getPlayUrl ({line}/{streamName}.flv?{antiCode}&codec=264[&ratio=]), per-line getCndTokenInfoEx with no caching, and semantic error strings confirmed. yt-dlp re_secret condition (not screenType and liveSourceType in (0,8,13)), _RESOLUTION map, 572329 test, and pending issue #12770 (open, 2025-03-28) confirmed; biliup issues #1604/#1816 confirmed open with the cited titles/dates. DouyinLiveRecorder tree contains no Huya file and its README credits streamget and lists https://www.huya.com/52333.
- Playback headers disagreement: yt-dlp {Origin, Referer https://www.huya.com/}, Streamlink session Origin/Referer pair, biliup health-check Referer+Chrome/120, SimpleLive {user-agent: HYSDK_UA} only, all confirmed in code.
- Live shape still works: the m.huya.com/660000 probe above shows HNF_GLOBAL_INIT with vStreamInfo/sFlvAntiCode present and eLiveStatus==2, so test room 660000 was live at probe time on 2026-12-16 (updating the earlier "live-vs-offline not checked" note for this room only).

Corrected in this file:
- Path B stream/bitrate nesting was written as roomInfo.tLiveStreamInfo...; the code reads tLiveInfo["tLiveStreamInfo"][...] where tLiveInfo = roomInfo["roomInfo"]["tLiveInfo"]. Fixed to the full path.
- Path B presenterUid wording: it is not a generic fallback; signing presenterUid is topSid if >0 else subSid (possibly 0), with a nested key search (_firstPositiveIntByKeys) when the lChannelId/lSubChannelId regex yields 0. Wording fixed.
- Mini-program live-status attribution was conflated: biliup mobile mode checks only data.liveStatus == 'ON'; streamget checks data.realLiveStatus. Both the Path C response description and the Live-status section now attribute each field to its source.
- streamget CDN preference was described as "TX first"; its loop assigns on every TX match without breaking, so it keeps the last TX entry, else the first entry. Fixed.
- Formats section now states explicitly that yt-dlp live and Streamlink are FLV-only (zero sHls* occurrences in either file; Streamlink schema validates only sFlv* fields), alongside SimpleLive's FLV-only current path.

Remains UNVERIFIED:
- Whether appending &ratio= to a live .m3u8 URL changes the served HLS variant (no source does this for live enumeration; not probed).
- 4K tier availability/params and the reason SimpleLive's 2026-10-31 dMod fix was reverted the same day (commit messages only).
- Geo/region behaviour outside China and whether any CDN line demands a cookie; the probe proves reachability from this host only.
- Whether biliup-filtered lines (iWebPriorityRate<0, HY/HUYA/HYZJ) are unplayable generally or only recorder-unsuitable.
- WUP getCdnTokenInfoEx liveness: not exercised live in this verification (page probe only); token freshness/fingerprint behaviour of the fixed and randomized sHuYaUA values remains UNVERIFIED.
- streamget exsphd-based quality encoding still valid against current pages (UNVERIFIED); streamget fetch_web_stream_data regex path not probed live either.
- Current live status of test rooms 572329, 52333 and xiaoyugame (only 660000 probed); yt-dlp VOD m3u8-variant parsing was not re-read in this pass.
