# YouTube Live — Stream URL Research (late 2026 snapshot)

> Task: how a Rust CLI (single binary, blocking reqwest+rustls, optional rquickjs, GPL-3.0) given a
> live-room URL prints room info + every quality x line(CDN) x format(flv/hls) URL, no download/danmaku/login.
> Date of sources: 2026-12-16. All claims cite repo path/URL read via `gh api repos/.../contents/...`.
> Facts only; unverified items marked UNVERIFIED.

## Sources read (freshness)

| Source | Path read | `pushed_at` |
|---|---|---|
| yt-dlp | `yt-dlp/yt-dlp` `yt_dlp/extractor/youtube/_base.py`, `_video.py`, `_tab.py` | 2026-12-14 |
| Streamlink | `streamlink/streamlink` `src/streamlink/plugins/youtube.py` | 2026-12-15 |
| ihmily/streamget | `ihmily/streamget` `streamget/platforms/youtube/live_stream.py`, `streamget/platforms/base.py` | 2026-12-01 |
| Borber/seam (Rust, stale) | `Borber/seam` `crates/core/src/live/mod.rs` + tree `crates/core/src/live/*.rs` | 2024-01-22 (no YouTube module at all) |

Freshest: **Streamlink (2026-12-15) ≈ yt-dlp (2026-12-14)**; streamget 2026-12-01. Seam pushed 2024-01-22 and never had a YouTube extractor (platforms: afreeca, bili, cc, douyin, douyu, flex, huajiao, huya, inke, kk, ks, mht, now, panda, qf, twitch, wink, yqs — no `youtube.rs` in `crates/core/src/live/`). So for YouTube, seam has nothing to port; its `Node{rid,title,cover,anchor,head,urls:Vec<Url{format,url}>}` / `Format::{Flv,M3U,Rtmp,Other}` model (`crates/core/src/live/mod.rs`) is still a usable output shape.

## Accepted URL forms and room-id resolution

Room id = **videoId (11 chars)** for lives; channel id/handle is only a redirector to the current live videoId.

- `youtube.com/watch?v=<11>`, `/live/<11>`, `/v/<11>`, `youtu.be/<11>`, `/embed/<11>`, `/shorts/<11>` — videoId direct.
  - Streamlink matchers: `src/streamlink/plugins/youtube.py:32,44,49` (default/embed/shorthand).
  - yt-dlp `YoutubeIE._VALID_URL` `_video.py:87ff` covers the same plus many host aliases.
- `/channel/<UC...>/live`, `/c/<name>/live`, `/user/<name>/live`, `/@<handle>/live`, bare `/@<handle>` / `/<channel>` (channel-tab page) — resolve to current videoId by HTTP redirect / canonical link / first live renderer.
  - Streamlink channel matcher `youtube.py:38`; canonicalization `__init__`: shorthand/embed->`watch?v={video_id}`, embed-channel->`channel/{id}/live` (`youtube.py:94-95`); if channel URL without `/live`, it scrapes `ytInitialData` for the first `videoRenderer/gridVideoRenderer.videoId` (`_data_video_id`, `youtube.py:371ff`) then re-requests `watch?v=...`.
  - yt-dlp: `YoutubeTabIE` (`_tab.py:1074,2276,2302`) maps tab `live`->`streams`; live entries carry `videoId` + badges (see live-status). Test URLs in `_tab.py:1483,1518,1521,1524` confirm `/channel/.../live`, `/user/.../live`, `/c/.../live` forms.
- `/embed/live_stream?channel=<UC...>` — channel-live embed (Streamlink `youtube.py:44`).

Practical resolution for the CLI: GET the URL (follow redirects); parse `<link rel="canonical" href="...watch?v=...">` (Streamlink `_schema_canonical`, `youtube.py` schema) or read `videoDetails.videoId` from `ytInitialPlayerResponse`. That yields the room id. UNVERIFIED: whether `/channel/.../live` 302s directly to `watch?v=` in all regions (Streamlink comment says it translates URLs "to avoid unnecessary HTTP redirects", implying redirects do happen).

## Exact request sequence

Two working anonymous patterns exist in the wild. Both end at an HLS master playlist; neither needs login for public lives (see limits).

### Pattern A — page scrape only (streamget / Streamlink first half)

1. `GET <watch_or_live_url>` with a desktop Chrome UA.
   - streamget: PC headers `UA: Mozilla/5.0 (Windows NT 10.0; Win64; x64) ... Chrome/121.0.0.0 Safari/537.36 Edg/121.0.0.0`, `accept-language: zh-CN,...`, optional `cookie: <user cookies>` (`streamget/platforms/base.py:36-48`). No Referer set.
   - Streamlink: `User-Agent: useragents.CHROME` (`youtube.py:__init__`).
2. Regex out `var ytInitialPlayerResponse = {...};var meta=...` (streamget `live_stream.py` `fetch_web_stream_data`) or `var ytInitialPlayerResponse = (...); var <x> =` (Streamlink `_re_ytInitialPlayerResponse`). Parse JSON.
3. Read `videoDetails{videoId,author,title,isLive,...}` and `streamingData.hlsManifestUrl`. Live-probe correction (2026-12-16): the anonymous WEB watch page for a currently live video contained streamingData but NO hlsManifestUrl; Pattern B below was required. Treat Pattern A step 3 as best-effort, not reliable.
4. `GET hlsManifestUrl` (same UA headers) -> master playlist -> variant lines (see mapping).
   - streamget `base.py:get_play_url_list`: collect lines starting `https://` (fallback: lines ending `m3u8`), zip with `BANDWIDTH=(\d+)` matches, sort desc bandwidth.
   - Streamlink: `HLSStream.parse_variant_playlist(session, hls_manifest, name_key="pixels")` (`youtube.py:_get_streams` tail).

Caveat: consent wall. Streamlink handles `consent.youtube.com` redirect by POSTing the consent form (`_get_res` + `_schema_consent`, `youtube.py`). A Rust port should at minimum detect the consent redirect and error clearly (or mimic the form POST). UNVERIFIED: frequency from CN IPs.

### Pattern B — Innertube player API (Streamlink second half; yt-dlp generalized)

1. GET watch page once (for `INNERTUBE_API_KEY` regex `INNERTUBE_API_KEY\s*:\s*"..." `, fallback hardcoded `AIzaSyAO_FJ2SlqU8Q4STEHLGCilw_Y9_11qcW8` in Streamlink `_get_data_from_api`).
2. `POST https://www.youtube.com/youtubei/v1/player?key=<api_key>`, `Content-Type: application/json`, body:
   `{"videoId":"<11>","contentCheckOk":true,"racyCheckOk":true,"context":{"client":{"clientName":"ANDROID","clientVersion":"21.08.266","platform":"DESKTOP","clientScreen":"EMBED","clientFormFactor":"UNKNOWN_FORM_FACTOR","browserName":"Chrome"},"user":{"lockedSafetyMode":"false"},"request":{"useSsl":"true"}}}`
   (Streamlink `_get_data_from_api` verbatim.)
3. Response `streamingData{hlsManifestUrl, formats[], adaptiveFormats[]}` + `playabilityStatus{status,reason}` + `videoDetails{...}`.
   Streamlink metadata (author/title/category/isLive) still comes from the page's `ytInitialPlayerResponse` because the ANDROID API response lacks category (`youtube.py:_get_streams` comment).

yt-dlp generalizes B: `POST /youtubei/v1/player` per Innertube client with `INNERTUBE_CONTEXT.client{clientName,clientVersion,userAgent,visitorData,...}`, `playbackContext.contentPlaybackContext.signatureTimestamp`, and per-client PO-token policies (`_base.py:97ff INNERTUBE_CLIENTS`, `_video.py:_extract_player_response:3015ff, _extract_player_responses:3129ff`). Default anonymous clients as of this snapshot: `_DEFAULT_CLIENTS=('tv_samsung','visionos')`, JS-less fallback `('visionos',)`, webpage `web/web_safari` (`_video.py:144-150`). WARN (verbatim in code): "YouTube extraction without a JS runtime has been deprecated, and some formats may be missing" (`_video.py:_get_requested_clients`).

### Cookies / anonymous session

- No platform-specific bootstrap cookie (no ttwid/buvid equivalent) is required by any of the three YouTube implementations. streamget passes an optional user-supplied cookie string through (`base.py:47` `'cookie': self.cookies or ''`) and raises "Please log in... configure cookies" if `videoDetails` is absent (`live_stream.py`) — i.e. cookies are a manual workaround for bot-gated pages, not a fetched token.
- yt-dlp obtains `visitorData` from ytcfg/responseContext (`_base.py:_extract_visitor_data`) and reuses it across Innertube calls; no pre-flight cookie fetch. It also supports a Netscape cookie file for authenticated clients, and skips clients without `SUPPORTS_COOKIES` when authenticated (`_video.py:3114ff`).
- UNVERIFIED: whether a fresh anonymous visitorData/session is needed per process in 2026 (yt-dlp treats it as per-extraction state).

## Signature / encryption

Two distinct mechanisms; both can force JS in yt-dlp:

1. **Stream URL signing (nsig / signatureCipher)** — applies to `formats/adaptiveFormats[].url` and `signatureCipher` entries (VOD-style googlevideo URLs).
   - yt-dlp: extracts `signatureTimestamp` (sts) from the player `base.js` via regex `(signatureTimestamp|sts):(\d{5,8})` (`_video.py:_extract_signature_timestamp:2314ff`), sends it in playback context, and solves the `n` challenge by executing player JS functions (`jsc` director, `_video.py:26-30,1981,3073,3163`). Player JS is fetched **live** per video: URL `/s/player/<id>/<variant path>` e.g. `player_ias.vflset/en_US/base.js` (`_video.py:1895ff player variants`, `_construct_player_url:2198ff`, `_load_player:2282ff` with disk cache keyed by player id). Size: UNVERIFIED (multi-MB base.js typical; not measured here). A JS runtime (deno by default; node/deno/qjs/quickjs providers under `jsc/_builtin/`) is required for full format coverage — yt-dlp warns deprecation without it.
   - Streamlink does **not** decipher: it accepts only formats whose `url` is already present; `url is None` (ciphered) => `protected` flag => error "does not support protected videos, try yt-dlp instead" (`youtube.py:_get_streams`). For lives this is mostly moot because the HLS manifest path is used.
2. **HLS/DASH manifest `n` challenge + PO Token** — yt-dlp (`_video.py:_extract_formats_and_subtitles`, manifest block):
   - If `hlsManifestUrl` path contains `/n/<challenge>`, the challenge must be solved via the same JS runtime (`get_manifest_n_challenge`, cache `_load_player_data_from_cache('n',...)`, replace `/n/<in>` with `/n/<out>`); unsolved => formats skipped.
   - PO Token: per-client `GvsPoTokenPolicy{required,recommended}` per protocol (HTTPS/HLS/DASH) in `_base.py:71ff WEB_PO_TOKEN_POLICIES` + client table. If required/recommended, yt-dlp fetches a token (pot director/providers `pot/_builtin/`, guide `PO_TOKEN_GUIDE_URL`) and appends `/pot/<token>` to the manifest path (HLS) or `?pot=` to format URLs (HTTPS). Premium/authenticated sessions are exempt for GVS (`_video.py:147` comment, `gvs_pot_required:3414ff`).
   - Streamlink/streamget do neither: they fetch `hlsManifestUrl` as-is. UNVERIFIED: how often YouTube now serves `n`-challenged or PO-gated HLS manifests to anonymous ANDROID/WEB clients (yt-dlp notes "Since 2026.07, HLS formats are only returned with some logged-in or trusted sessions" for `web_safari`, `_base.py` comment — i.e. the tide is moving toward gating).

**For this CLI's scope (live HLS only):** the minimal viable path is Pattern A/B to obtain `hlsManifestUrl`, then GET it verbatim. Expect occasional breakage when manifests carry `/n/` challenges or require PO tokens; that is the point at which `rquickjs` execution of the live-fetched `base.js` n-function (.yt-dlp `jsc` design) or a PO-token provider becomes unavoidable. Budget for it as a follow-up, not v1.

## Response -> model mapping

YouTube has **no "line/CDN" axis and no FLV** for lives: there is exactly one `hlsManifestUrl` per live videoId. "Quality" = HLS variants inside the master playlist; "format" = HLS only (plus, for non-live, DASH/googlevideo formats that this CLI should ignore). This differs from CN platforms (flv+m3u8 per CDN line) — the CLI's quality × line × format matrix collapses to quality × {hls}.

- Master playlist MUST be parsed: variants are `#EXT-X-STREAM-INF:BANDWIDTH=...,RESOLUTION=...\n<variant-url>` lines (tv/progressive vs audio/video-split representations vary by client). streamget sorts by BANDWIDTH desc (`base.py:get_play_url_list`); Streamlink names streams by `pixels` (RESOLUTION) via `parse_variant_playlist(name_key="pixels")` and additionally exposes muxed adaptive pairs only for non-live (`_create_adaptive_streams`, itag map `adp_video{137:1080p,299:1080p60,264:1440p,308:1440p60,266/138:2160p,315:2160p60,302:720p60,135:480p,133:240p,160:144p}`, `adp_audio{140:128,...,251:160}`).
- yt-dlp enumerates formats by fetching the manifest itself: `_extract_m3u8_formats_and_subtitles(hls_manifest_url,...)` (`_video.py` manifest block) and DASH via `_extract_mpd_formats_and_subtitles`; per-format `itag` parsed from path `/itag/(\d+)`. For lives it specifically tries muxed m3u8 (commit "[ie/youtube] Try to get muxed m3u8 formats for livestreams (#18251)", recent commits list).
- Room info mapping: `videoDetails.title` -> title, `videoDetails.author` -> streamer, `microformat.playerMicroformatRenderer.category` -> category (Streamlink `_schema_videodetails`). streamget: `anchor_name=videoDetails.author`, `title=videoDetails.title`, `is_live=videoDetails.isLive`, `m3u8_url=streamingData.hlsManifestUrl`, `play_url_list=[variants]`.

## Anonymous limits

- Public non-DRM lives: anonymous works in all three projects (streamget raises only when `videoDetails` missing, commonly bot/consent gating; Streamlink works without account for HLS lives). Max quality anonymous: whatever variants the master playlist contains — commonly up to 1080p60/1440p/2160p for lives that offer them (`adp_video` itag table). UNVERIFIED: a hard anonymous cap (e.g. 720p) — no source states one; yt-dlp's 2026-07 note (above) suggests HLS availability is becoming session-trust-dependent, quality cap not stated.
- Login-gated/age-gated/premium/DRM: `playabilityStatus.status != OK` or reason set => error (Streamlink). yt-dlp: "Give clear warnings for gated videos (#18202)" (recent commit). PO-token-required formats are skipped/reported `MISSING POT` (`_video.py:_report_pot_format_skipped:3342ff`).
- Geo/region: UNVERIFIED from these sources (no geo logic in Streamlink/streamget YouTube code; yt-dlp sets `_GEO_BYPASS=False` for this extractor, `_video.py:152`). Country-blocked lives will surface as playability errors, not silent empties.
- China access: UNVERIFIED from sources (nothing in the three codebases discusses CN/proxy for YouTube; streamget exposes an optional `proxy_addr` parameter threaded to requests, `live_stream.py`/`base.py`). Practically youtube.com is not directly reachable from mainland CN — the CLI should accept an optional proxy (reqwest `Proxy::all`) and document that a proxy/VPN is required there. Mark as UNVERIFIED operationally.

## Live-status detection

- Primary: `videoDetails.isLive` (+ `isLiveContent`, `isLiveDvrEnabled`, `isLowLatencyLiveStream`) in `ytInitialPlayerResponse` (Streamlink `_schema_videodetails`, streamget `live_stream.py`).
- yt-dlp full derivation (`_video.py:_list_formats:4019ff`): `isLive` else microformat `liveBroadcastDetails.isLiveNow`; then `post_live=isPostLiveDvr`, `is_upcoming=isUpcoming`, `was_live=isLiveContent` => `live_status in {post_live,is_live,is_upcoming,was_live,not_live,None}`.
- Listing pages (channel/stream tabs): renderer badges — `overlay_style=='LIVE'` / `BadgeType.LIVE_NOW` / thumbnail badge `THUMBNAIL_OVERLAY_BADGE_STYLE_LIVE`, "streamed" text => `was_live` (`_tab.py:121ff,391ff`).
- Only treat as live when `hlsManifestUrl` present AND `isLive==true`; `isLiveContent` alone means VOD-rerun/was-live (no live HLS). UNVERIFIED: DVR-window behaviour (post_live) for finished lives — presence of `hlsManifestUrl` is the practical gate.

## Known recent breakages (from commit history read)

yt-dlp (recent commits touching `_video.py`): "Rework player JS handling (#18135)", "Adjust default player clients (#18187)", "Fix webpage client extraction (#18196)", "Fix tv_simply client extraction (#18199)", "Give clear warnings for gated videos (#18202)", "Try to get muxed m3u8 formats for livestreams (#18251)", plus `web_safari` note "Since 2026.07, HLS formats are only returned with some logged-in or trusted sessions" (`_base.py`). Streamlink: "plugins.youtube: fix live streams", "plugins.youtube: bump API clientVersion" (messages via `gh api .../commits?path=src/streamlink/plugins/youtube.py`). Interpretation: the churn axis is (a) which Innertube client yields un-gated HLS, (b) JS `n`-challenge solving, (c) PO tokens. The page-scrape `ytInitialPlayerResponse.hlsManifestUrl` path (streamget) is the most brittle to page-format changes but needs no JS.

## Test rooms (from yt-dlp test fixtures — verify liveness at test time)

1. `https://www.youtube.com/watch?v=jfKfPfyJRdk` — Lofi Girl continuous livestream, `live_status=is_live` fixture (`_video.py:1247ff`, channel `UCSJ4gkVC6NrvII8umztf0Ow`, `@LofiGirl`). Was marked best always-on candidate; live probe 2026-12-16: UNPLAYABLE post-live/off-air (isLiveContent:true, isLiveNow:false, no hlsManifestUrl). Do not use as the live smoke test; use a channel /live that resolves to a currently-live watch?v= (probe: UCQvWX73GQygcwXOTSf_VDVg/live resolved to a live videoId with isLive:true).
2. `https://www.youtube.com/channel/UCoMdktPbSTixAyNGwb-UYkQ/live` — `is_live` fixture (`_tab.py:1483ff`).
3. `https://www.youtube.com/channel/UCQvWX73GQygcwXOTSf_VDVg/live` — `is_live` fixture (`_tab.py:1982ff`).
Negative tests: `https://www.youtube.com/user/numberphile/live` (not-live channel, `_tab.py:1527ff`); `https://www.youtube.com/channel/UCEH7P7kyJIkS_gJf93VYbmg/live` (channel with real live tab — must NOT force-redirect to a stream, `_tab.py:1818ff`).

## Recommended Rust approach

- Parse input URL with regexes mirroring Streamlink matchers (watch/live/v/embed/youtu.be -> videoId; channel/c/user/@handle -> resolve via canonical link or ytInitialData first videoId).
- GET watch page with desktop Chrome UA (reqwest blocking, rustls); handle consent.youtube.com redirect (error out v1 with clear message; form-POST mimic as stretch).
- Extract `ytInitialPlayerResponse` JSON via string search (find `var ytInitialPlayerResponse = `, then balance braces — do not regex the whole object); fields: videoDetails{videoId,author,title,isLive,isLiveContent}, streamingData.hlsManifestUrl.
- If `hlsManifestUrl` missing, fallback: POST `/youtubei/v1/player` ANDROID context (Streamlink body above, api key scraped from page, hardcoded fallback key) and read `streamingData.hlsManifestUrl` + playabilityStatus.
- GET `hlsManifestUrl` verbatim (same UA); parse master playlist: pair `#EXT-X-STREAM-INF` (BANDWIDTH, RESOLUTION, FRAME-RATE, CODECS) with following URI line; relative URI -> resolve against manifest URL.
- Output model: room{title,author/videoId,is_live,live_status}, urls = one entry per variant {quality=RESOLUTION(+fps), format=hls, url, bandwidth} sorted desc; skip VOD DASH/formats entirely for lives.
- Live gate: `isLive && hlsManifestUrl present`; `isLiveContent` without isLive => "not live (VOD)"; playabilityStatus != OK => surface status+reason as error.
- Optional single Netscape cookies file pass-through (`Cookie` header + visitorData not needed v1); optional `--proxy` (reqwest Proxy::all) — required in practice from CN (UNVERIFIED).
- Do NOT implement signatureCipher/nsig deciphering or PO tokens in v1; if a manifest path contains `/n/<challenge>/` or returns 403, surface a distinct error code — that is the trigger to add rquickjs execution of the live-fetched player base.js n-function (yt-dlp jsc design) later.
- No FLV and no CDN-line axis for YouTube: emit format=hls only and state so in help text (do not fake flv rows).
## Verification

Verified 2026-12-16 by an adversarial re-read (fresh gh api raw fetches + commit lists) plus small live curl probes (20s timeout, no proxy env set; temp files under /tmp deleted after). Live URLs below are shapes/counts only; signed manifest URLs are not reproduced.

### Confirmed (re-read in source)

- Freshness unchanged: yt-dlp pushed_at 2026-12-14, Streamlink 2026-12-15, streamget 2026-12-01, seam 2024-01-22 with no youtube.rs (tree crates/core/src/live/*.rs has 19 modules, none YouTube; crates/core/src/live/mod.rs Node/Format::{Flv,M3U,Rtmp,Other} as cited).
- Streamlink (src/streamlink/plugins/youtube.py): matchers default/channel/embed/shorthand; __init__ URL translation to avoid redirects; Chrome UA; _get_res + _schema_consent (consent.youtube.com/s|save form); _data_video_id first videoRenderer/gridVideoRenderer.videoId then re-request watch?v=; INNERTUBE_API_KEY regex with hardcoded fallback key AIzaSyAO_FJ2SlqU8Q4STEHLGCilw_Y9_11qcW8; ANDROID 21.08.266 POST body verbatim; metadata from ytInitialPlayerResponse because API lacks category (line 390 comment); protected when any format url is None then PluginError try yt-dlp; HLS via parse_variant_playlist(name_key=pixels); itag maps as cited.
- streamget (streamget/platforms/youtube/live_stream.py, base.py:36-48,153-178): PC UA Chrome/121 Edg/121, optional cookie header, ytInitialPlayerResponse regex ending at var meta document.createElement, videoDetails absent raises login/cookies error, isLive gate then streamingData.hlsManifestUrl, get_play_url_list collects https:// lines (fallback lines ending m3u8), zips BANDWIDTH matches, sorts desc. Exactly as documented.
- yt-dlp (_base.py, _video.py, _tab.py): _VALID_URL at _video.py:87; _DEFAULT_CLIENTS=(tv_samsung, visionos), _DEFAULT_JSLESS_CLIENTS=(visionos,), _WEBPAGE_CLIENTS=(web, web_safari), _GEO_BYPASS=False (_video.py:144-152); JS-runtime deprecation warning (_video.py:3099); sts regex + base.js variants incl. player_ias.vflset/en_US/base.js, _load_player/_construct_player_url; manifest /n/<challenge> rewriting (get_manifest_n_challenge, lines 3439/3851-3856); PO append /pot/<token> (lines 3864/3902), gvs_pot_required premium exemption (line 3418), MISSING POT reporting; live-status derivation in _list_formats (isLiveNow/isPostLiveDvr/isUpcoming, line 4019ff); tab live->streams mapping (_tab.py:2302), LIVE badge logic (_tab.py:105-124,391-393); fixtures jfKfPfyJRdk/UCSJ4gkVC6NrvII8umztf0Ow, UCoMdktPbSTixAyNGwb-UYkQ/live, UCQvWX73GQygcwXOTSf_VDVg/live, numberphile/live, UCEH7P7kyJIkS_gJf93VYbmg/live all present.
- Commit currency: no approach change after the snapshot. Streamlink youtube.py latest substantive commits still 2026-03-04 bump API clientVersion and 2026-01-18 fix live streams (only chore commits since). yt-dlp _video.py recent commits match the cited list (#18251 muxed m3u8, #18202 gated warnings, #18187 default clients, #18135 player JS rework, plus #18247/#18223 player-JS fixes of the same axis). The 2026.07 HLS gating note is verbatim in _base.py:110.

### Corrected in place

- Signature section header: only-the-second-forces-JS was wrong (contradicted its own text). yt-dlp needs the JS runtime for signature/nsig deciphering too. Fixed to both-can-force-JS.
- Pattern A reliability: the anonymous WEB page scrape did NOT yield hlsManifestUrl in the live probe (see below), so Pattern A step 3 is now marked best-effort with Pattern B as the required fallback, not a routine path.
- Test room 1 (jfKfPfyJRdk, Lofi Girl): no longer presented as best always-on candidate. Live probe shows it off-air/post-live right now. Use a resolving channel /live instead.

### Live probe (2026-12-16, curl -m 20, Chrome UA, no proxy env)

- GET youtube.com/watch?v=jfKfPfyJRdk: HTTP 200, ytInitialPlayerResponse present, hlsManifestUrl count 0, playabilityStatus=UNPLAYABLE (post-live recording unavailable), isLiveContent:true, isLiveNow:false. Confirms the playability gate and that this fixture is currently not live.
- GET youtube.com/channel/UCQvWX73GQygcwXOTSf_VDVg/live: HTTP 200 (no 302 to watch?v=; page embeds the live videoId), resolved to a currently-live watch page (isLive:true, playabilityStatus=OK).
- That live watch page (WEB, anonymous): streamingData present but hlsManifestUrl count 0. So Pattern A alone would fail for a genuinely live room today.
- POST youtubei/v1/player ANDROID context (Streamlink body + fallback key) for the same videoId: HTTP 200, exactly one hlsManifestUrl (manifest.googlevideo.com/api/manifest/hls_variant/.../source/yt_live_broadcast/.../itag/0/playlist_type/DVR/...) and one dashManifestUrl; no /n/<challenge> segment and no /pot/ segment observed in that single response. Pattern B shapes confirmed live.

### Still unverified

- Frequency of /n/ challenges and PO-token gating for anonymous ANDROID/WEB clients (one clean ANDROID response does not bound the rate; yt-dlp 2026.07 note says HLS is increasingly session-trust-gated, so expect breakage in the field).
- Consent-wall frequency from CN IPs; mainland-CN reachability/proxy requirement (probe ran with no proxy env and reached youtube.com directly from this host; that says nothing about mainland CN).
- Whether /@handle/live and /c/<name>/live 302, canonicalize, or embed identically to /channel/<id>/live in all regions (only the channel form was probed live).
- Anonymous quality caps, DVR/post_live manifest lifetime, and base.js size (not measured).

