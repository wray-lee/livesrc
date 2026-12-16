# Twitch live stream URL research (late 2026)

Date checked: 2026-12-16. All claims cite repo path or URL. UNVERIFIED = not in a cited source.

## Freshest sources

| Source | Last push | Relevance |
|---|---|---|
| streamlink/streamlink src/streamlink/plugins/twitch.py | repo pushed 2026-12-15; latest twitch.py commit 34ac0c5f 2026-11-18 (ty tooling, no flow change); prior 2026-11-09 (auth-token), 2026-09-04 (portrait), 2026-03-01/02-25 (usher v2) | Freshest for live; only source documenting Client-Integrity fallback in a real browser |
| yt-dlp/yt-dlp yt_dlp/extractor/twitch.py | repo pushed 2026-12-14; latest twitch.py commit 28d35b77 2026-08-27 (clips only); twitch:stream fix 2025-11-10 | Fresh; simplest anonymous flow (no integrity token) |
| ihmily/streamget streamget/platforms/twitch/live_stream.py | repo pushed 2026-12-01; twitch file last 2026-01-13 (audio-only) | Actively maintained, China-oriented; still uses usher v1 path |
| Borber/seam (Rust) crates/core/src/live/twitch.rs | pushed 2024-01-22, stale | Baseline only. Lacks usher v2, AV1/HEVC naming, portrait, restricted-bitrate parsing, client-integrity |
| ihmily/DouyinLiveRecorder | no twitch path in tree (checked 2026-12-16 via gh api) | Not a Twitch source |

Meta via gh api repos/<o>/<r>: yt-dlp 2026-12-14, streamlink 2026-12-15, streamget 2026-12-01, seam 2024-01-22.

## Accepted URL forms and room id

- Live: https://www.twitch.tv/<login>, also go./m. subdomains, player.twitch.tv/?channel=<login>. yt-dlp TwitchStreamIE._VALID_URL (www/go/m + player.twitch.tv/?channel=); streamlink live matcher `https://(?:(?!clips.)[\w-]+\.)?twitch.tv/(?P<channel>(?!v(?:ideos?)?/|clip/)[^/?]+)/?(?:\?|$)` — note streamlink's live matcher does not match player.twitch.tv (that is its separate player matcher).
- Login lowercased for all API calls (yt-dlp: _match_id(url).lower(); seam: to_ascii_lowercase(); streamget: rsplit path then lower in queries).
- Room id = login string. No numeric lookup needed. Numeric stream.id only in metadata response.
- VOD twitch.tv/videos/<id> and clips clips.twitch.tv/<slug> are separate extractors, out of scope.

## Exact request sequence (anonymous)

Base: POST https://gql.twitch.tv/gql, header Client-ID, Content-Type: text/plain;charset=UTF-8 (yt-dlp _download_base_gql).
Client-IDs (public web clients, differ per project):
- yt-dlp default ue6666qo983tsx6so1t0vnawi233wa (TwitchBaseIE._CLIENT_ID, overridable via extractor arg client_id)
- streamlink/streamget/seam kimne78kx3ncx6brgo4mv6wki5h1ko (streamlink TwitchAPI.CLIENT_ID)

### Step 1: metadata GQL (title/status)

yt-dlp TwitchStreamIE._real_extract batches 3 persisted queries in one POST:
- StreamMetadata vars {channelLogin, includeIsDJ:true} hash ad022ca32220d5523d03a23cbcb5beaa1e0999889c1f8f78f9f2520dafb5cae6 -> data.user.stream.{id,type,createdAt,viewers}; live iff stream non-null, is_live = (type==live), rerun distinguished.
- ComscoreStreamingQuery vars {channel, clipSlug:'', isClip:false, isLive:true, isVodOrCollection:false, vodID:''} hash e1edae8122517d013405f237ffcc124515dc6ded82480a88daef69c83b53ac01 -> displayName, broadcastSettings.title.
- VideoPreviewOverlay vars {login} hash 9515480dee68a77e667cb19de634739d33f243572b007e98e67184b1a5d8369f -> previewImageURL.

streamlink metadata_channel: ChannelShell hash fea4573a7bf2644f5b3f2cbbdcbee0d17312e48d2e55f080589d053aad353f11 vars {login} + StreamMetadata hash b57f9b910f8cd1a4659d894fe7550ccc81ec9052c01e438b290fd66a040b9b93 (differs from yt-dlp hash for same op - hashes rotate). Returns (stream.id, displayName, game.name, lastBroadcast.title); title falls back to lastBroadcast.title when offline.
streamget uses only ComscoreStreamingQuery. seam uses ChannelShell (field differs: seam/streamlink read data via userOrError in current streamlink schema; seam code reads metadata[0]["data"]["userOrError"]["displayName"] for anchor and metadata[1] StreamMetadata for title/status) + StreamMetadata with stale hashes 580ab410... and 252a46e3...; seam StreamMetadata variables omit includeIsDJ (channelLogin only), and seam token request uses Content-Type application/json (not text/plain).
Persisted envelope: [{operationName, variables, extensions:{persistedQuery:{version:1, sha256Hash}}}].

### Step 2: playback access token

POST same endpoint. yt-dlp _download_access_token(channel,'stream','channelName') raw query: streamPlaybackAccessToken(channelName:'<login>', params:{platform:'web', playerBackend:'mediaplayer', playerType:'site'}) { value signature }. Response data.streamPlaybackAccessToken.{value,signature}.
streamlink TwitchAPI.access_token: persisted PlaybackAccessToken hash ed230aa1e33e07eebb8928504583da78a5173989fadfb1ac94be06a04f3cdbe9 vars {isLive:true, login, isVod:false, vodID:'', playerType:'embed', platform:'site'} (playerType/platform overridable via --twitch-access-token-param). Returns (signature, value).
Headers: yt-dlp only Client-ID + Content-Type, plus Authorization: OAuth <auth-token cookie> if present. streamlink: Client-ID, default UA (issue 6574, only on the access_token call), optional Authorization: OAuth from --twitch-auth-token (added 2026-11-09 a523ff56); on retry adds Device-Id + Client-Integrity; usher requests use Referer/Origin https://player.twitch.tv. streamget: client-id kimne78..., random 16-char device-id, client-integrity header (access_token param or empty string, sent even when empty), Firefox/115 UA, referer https://www.twitch.tv/, optional cookie header (empty string when unset). seam: Referer/Origin https://www.twitch.tv, Client-ID, UA; token call sets Content-Type application/json.

### Step 3: usher master playlist (the stream URL)

streamlink usher v2 (switched 2026-02-25 commit 00168fce): GET https://usher.ttvnw.net/api/v2/channel/hls/<login>.m3u8?platform=web&p=<0..999999>&allow_source=true&allow_audio_only=true&playlist_include_framerate=true&multigroup_video=true&supported_codecs=h264&sig=<sig>&token=<token>&fast_bread=true ; headers Referer/Origin https://player.twitch.tv. Token JSON may carry chansub.restricted_bitrates and debug fields adblock/geoblock_reason/hide_ads/server_ads/show_ads.
yt-dlp v1 path api/channel/hls/<login>.m3u8 params: allow_source=true, allow_audio_only=true, allow_spectre=true, p=random 1000000..10000000, platform=web, player=twitchweb, supported_codecs=av1,h265,h264, playlist_include_framerate=true, sig, token. 403 JSON errors: vod_manifest_restricted, unauthorized_entitlements.
streamget v1 params add: acmb=e30=, browser_family=firefox, browser_version=124.0, cdm=wv, fast_bread=true, os_name=Windows, os_version=NT 10.0 (urlencoded NT%2010.0), p=3553732 (fixed, not random), play_session_id=<1 of 2 hardcoded>, player_backend=mediaplayer, player_version=1.28.0-rc.1, reassignments_supported=true, transcode_mode=cbr_v1. Note streamget fetches the token BEFORE room info and does not lower-case uid for the usher path (uid from URL verbatim; lower only inside Comscore variables).
seam stale v1: cdm=wv, allow_source=true, fast_bread=true, player_backend=mediaplayer, player_version=1.23.0, playlist_include_framerate=true, reassignments_supported=true, supported_codecs=avc1, sig, token; keeps only lines starting https:// from the master playlist (these are variant playlist URLs), no quality parsing.
No FLV/RTMP for Twitch live in any source. HLS only, so flv column empty for Twitch.

## Signature / encryption

- No client-side signing. signature+value are opaque server strings from step 2, passed verbatim as sig/token to usher. No JS needed in happy path (yt-dlp, streamget, seam).
- Exception Client-Integrity (KPSDK/Kasada): streamlink TwitchClientIntegrity.acquire loads live script https://k.twitchcdn.net/149e9513-01fa-4fb0-aad4-566afd725d1b/2d206a39-8ed7-437e-a3be-862e0f06eea3/p.js (167396 bytes, HEAD re-checked 2026-12-16 during verification, Content-Length 167396, max-age=600) in real Chromium via CDP (CDPClient.launch), configures KPSDK for POST gql.twitch.tv/integrity, sends x-device-id, gets {token, expiration} (schema validates token:str, expiration:int; expiration/1000 epoch seconds). Streamlink tries WITHOUT integrity first unless --twitch-force-client-integrity (comment: web player did same on 2023-05-31), retries only when the no-integrity response != "token" (any error/empty, not only HTTP errors), with Device-Id+Client-Integrity headers; device_id is random_token(32) generated by streamlink (not by KPSDK); cached until expiry; --twitch-purge-client-integrity clears. Correction to the compressed summary: integrity device-id is streamlink-generated, KPSDK only produces the token.
- Verdict: do NOT add rquickjs for Twitch. Pure reqwest works per yt-dlp/streamget. If no-integrity starts failing, rquickjs alone cannot reproduce KPSDK browser fingerprinting; fallback = headless browser or accept failure. UNVERIFIED whether no-integrity still works from datacenter/CN IPs late 2026.

## Response -> model mapping

Usher returns HLS master playlist. Variants MUST be parsed:
- streamlink parse_variant_playlist(check_streams=True): names from STABLE-VARIANT-ID (720p60, audio_only, <name>_portrait when IVS-GROUPS=portrait), checks media playlist reachability.
- yt-dlp _extract_m3u8_formats parses master; _prefer_source marks chunked/Source highest; AV1 variants flagged.
- streamget get_play_url_list: GROUP-ID/NAME from EXT-X-MEDIA, BANDWIDTH/RESOLUTION from EXT-X-STREAM-INF, next https line = variant URL, is_audio_only=(group_id==audio_only), sorted bandwidth desc.
- seam: collects https lines only, no quality parsing. Insufficient.
Project mapping: quality = STABLE-VARIANT-ID/NAME (strip _portrait into flag), line/CDN = variant URL host/path (verified live 2026-12-16: variant URLs look like https://<edge>.playlist.ttvnw.net/v1/playlist/<opaque>.m3u8, edge varies per request e.g. apn11/apn14; parse generically, do not assume a fixed host), format = hls for all. No separate CDN enumeration API. supported_codecs=h264,h265,av1 to get all codecs (streamlink default h264 only). Ads (EXT-X-DATERANGE twitch-stitched-ad, EXT-X-TWITCH-PREFETCH) appear only in media playlists, not the master; they do not affect URL printing. Correction: on v2, portrait is NOT a suffix on STABLE-VARIANT-ID in the raw master — the master carries IVS-GROUPS="portrait" (or "landscape"); streamlink synthesizes the _portrait suffix itself (TwitchM3U8Parser.get_playlist). Project code should read IVS-GROUPS directly rather than expecting a _portrait ID from usher.

## Cookies / auth

- Anonymous needs NO cookies. Grep (re-run 2026-12-16): ttwid 0 hits in yt-dlp twitch.py, streamlink twitch.py, streamget live_stream.py, seam twitch.rs; flv/rtmp 0 hits in all four. Streamget sends optional cookie (empty string when unset) + random device-id + empty client-integrity, but yt-dlp/streamlink prove not required.
- Optional cookies file: cookie auth-token (gql.twitch.tv) -> Authorization: OAuth <value> (yt-dlp _download_base_gql; streamlink --twitch-auth-token). Also used by yt-dlp login flow (out of scope) and sub-only 403 messages. buvid is Bilibili, N/A for Twitch.

## Anonymous limits, geo, China

- allow_source=true requests source, but token chansub.restricted_bitrates lists subscriber-only bitrates omitted by usher for anon tokens. Streamlink warns per restricted quality, returns rest. Anon max = source unless restricted.
- Geo: token field geoblock_reason exists (streamlink UsherService). Country list UNVERIFIED.
- China: reachability UNVERIFIED from sources. Streamget accepts proxy_addr on all requests (designed for CN users). Assume proxy needed from CN; expose flag/env, do not hardcode. Datacenter-IP GQL 403 frequency UNVERIFIED. Verification probe on 2026-12-16 ran without any proxy (HTTPS_PROXY unset) from a JP egress (token user_ip country JP, USER-COUNTRY=JP in usher session data) and the full anonymous flow succeeded, which only proves the no-integrity path is alive from that egress, not from CN/datacenter ranges.

## Live-status detection

1. Metadata: StreamMetadata data.user.stream==null => offline (yt-dlp UserNotLive, seam SeamError::None, streamget status bool). user==null => channel does not exist (yt-dlp error). Offline title: lastBroadcast.title (streamlink) / broadcastSettings.title (Comscore).
2. GQL flag can lag ~1 minute (streamlink _get_hls_streams comment). Streamlink also treats usher/media 4xx/5xx as no-streams (returns None) and parses playlist error JSON [{type:error,error:...}].
3. Token empty (streamlink data[0] is None) => NoStreamsError. Use metadata for status display, token+usher success for URLs; never cache live across runs.

## Recent breakages / churn

- 2026-02-25 streamlink 00168fce switch to usher v2 (/api/v2/channel/hls/, multigroup_video=true); 2026-03-01 variant names changed to STABLE-VARIANT-ID based. v1 still works in yt-dlp/streamget Dec 2026, duration UNVERIFIED.
- 2026-11-09 streamlink --twitch-auth-token to prevent ads (anon tokens get ads more).
- yt-dlp: twitch:stream fix 2025-11 (#14988), vod #14999, playlist #15008; live_status fix 2025-09-26 #14457; clips repeatedly broken/fixed to 2026-08.
- Persisted sha256 hashes rotate (StreamMetadata hash already differs streamlink vs yt-dlp). Prefer raw queries for token; expect metadata hash updates.
- AV1/HEVC since yt-dlp 2024 (#9158); streamlink --twitch-supported-codecs h264/h265/av1 default h264; portrait streams streamlink 2026-09-04.

## Test rooms (UNVERIFIED liveness, check metadata first)

- https://www.twitch.tv/monstercat - 24/7 music, in yt-dlp TwitchStreamIE._TESTS with is_live True (historical fixture). Verified 2026-12-16: OFFLINE at probe time (StreamMetadata stream:null, lastBroadcast stale); usher returns 404 [{"error":"Can not find channel"}] on both v1 and v2 for offline channels. Not a reliable live fixture — prefer a channel confirmed live via StreamMetadata immediately before the usher call (verification used cloakzy/dakotaz, both live then).
- https://www.twitch.tv/shroud - large, frequent live (UNVERIFIED current).
- https://www.twitch.tv/riotgames - official, in yt-dlp VOD tests (UNVERIFIED schedule).
Offline test: any ended channel; expect stream:null + empty token.

## Recommended Rust approach

- Parse login from URL (strip subdomain/query/fragment, lowercase); reject clips/vod paths.
- One reqwest blocking client (rustls), modern UA, optional proxy flag/env, optional Netscape cookies -> only auth-token -> Authorization OAuth on GQL.
- Client-ID kimne78kx3ncx6brgo4mv6wki5h1ko, Content-Type text/plain;charset=UTF-8.
- POST persisted StreamMetadata+ComscoreStreamingQuery batch for title/displayName/status; user==null (not found) vs stream==null (offline, lastBroadcast title) distinct.
- POST raw streamPlaybackAccessToken(channelName, params platform web/playerBackend mediaplayer/playerType site) for {value,signature}; surface authorization.isForbidden and chansub.restricted_bitrates.
- GET usher v2 https://usher.ttvnw.net/api/v2/channel/hls/<login>.m3u8 with sig,token,allow_source,allow_audio_only,playlist_include_framerate,multigroup_video,supported_codecs=h264,h265,av1,p=random; Referer/Origin player.twitch.tv. Fallback v1 api/channel/hls with yt-dlp params on 4xx. Parse 403 JSON error.
- Parse master: per EXT-X-STREAM-INF take following URI; quality from STABLE-VARIANT-ID/NAME, bandwidth/resolution/framerate attrs, audio-only via EXT-X-MEDIA GROUP-ID, portrait flag. Emit quality x variant-host(line) x hls. No FLV.
- No rquickjs, no cookie jar, no ttwid/device-id in v1. On integrity errors print actionable message referencing streamlink CDP+KPSDK (~167KB live script); do not fake it.
- Fixture: one captured master playlist (cloakzy/dakotaz captures from verification, 2026-12-16: v2 carries STABLE-VARIANT-ID + IVS-GROUPS, v1 carries EXT-X-MEDIA GROUP-ID/NAME + VIDEO attr); assert parser sorts by bandwidth, separates audio-only, reads IVS-GROUPS portrait flag. Do not fixture on monstercat liveness.

## Sources

- https://github.com/yt-dlp/yt-dlp/blob/master/yt_dlp/extractor/twitch.py
- https://github.com/streamlink/streamlink/blob/master/src/streamlink/plugins/twitch.py
- https://github.com/ihmily/streamget/blob/main/streamget/platforms/twitch/live_stream.py
- https://github.com/Borber/seam/blob/master/crates/core/src/live/twitch.rs (stale since 2024-01-22)
- https://k.twitchcdn.net/149e9513-01fa-4fb0-aad4-566afd725d1b/2d206a39-8ed7-437e-a3be-862e0f06eea3/p.js (167396 bytes, HEAD re-checked 2026-12-16 during verification)
- Verification probes (2026-12-16, anonymous, no proxy, JP egress): POST https://gql.twitch.tv/gql StreamMetadata (yt-dlp hash ad022ca3... and streamlink hash b57f9b91...) -> 200; raw streamPlaybackAccessToken -> 200 {value,signature}; usher v2 and v1 for live cloakzy/dakotaz -> 200 master playlists; usher for offline monstercat -> 404 Can not find channel. See Verification section.

## Verification

Verified 2026-12-16 by independently re-reading current HEAD of all four sources via gh api (repos/streamlink/streamlink:src/streamlink/plugins/twitch.py, repos/yt-dlp/yt-dlp:yt_dlp/extractor/twitch.py, repos/ihmily/streamget:streamget/platforms/twitch/live_stream.py, repos/Borber/seam:crates/core/src/live/twitch.rs), re-checking commit history and repo pushed_at, and running live anonymous probes (no proxy set; HTTPS_PROXY empty; egress country JP per token/usher session data; 20s timeouts).

### Confirmed (source + live where noted)

- Freshness: streamlink pushed 2026-12-15, yt-dlp 2026-12-14, streamget 2026-12-01, seam 2024-01-22 (gh api repos/<o>/<r> pushed_at). No newer twitch-flow commits than those cited: streamlink twitch.py history ends 34ac0c5f 2026-11-18 (ty tooling only, touches twitch.py + tests/plugins/test_twitch.py, no flow change) after a523ff56 2026-11-09 auth-token, cedd6e78 2026-09-04 portrait, 00168fce 2026-02-25 usher v2, c2d2326c 2026-03-01 v2 stream names. yt-dlp twitch.py latest is 28d35b77 2026-08-27 clips-only, then aaa1c789 2026-06-09 rechat removal; twitch:stream fix 7eff6761 2025-11-10 (#14988) stands. streamget twitch file latest d69f93bf 2026-01-13 audio-only. DouyinLiveRecorder recursive tree grep for twitch: no hits (exit 1).
- Client-IDs, persisted hashes (StreamMetadata ad022ca3 yt-dlp vs b57f9b91 streamlink; Comscore e1edae81; ChannelShell fea4573a streamlink vs 580ab410 seam; PlaybackAccessToken ed230aa1 streamlink), raw token query shape, usher v1 (yt-dlp/streamget/seam) and v2 (streamlink) endpoints and params, restricted_bitrates/geoblock_reason token fields, no ttwid (0 hits all four files), no flv/rtmp (0 hits all four files): all match HEAD source as written, with the corrections below.
- Client-Integrity: streamlink TwitchClientIntegrity loads the cited p.js in real Chromium via CDP, POSTs gql.twitch.tv/integrity with x-device-id, expects {token, expiration}; tries no-integrity first (unless --twitch-force-client-integrity), retries on any non-token response with Device-Id+Client-Integrity, caches until expiry, --twitch-purge-client-integrity clears. p.js HEAD re-check 2026-12-16: 200, Content-Length 167396, Cache-Control max-age=600.
- Live probes 2026-12-16 (anonymous, no cookies, no Client-Integrity, both Client-ID ue6666... and kimne78...): (1) POST https://gql.twitch.tv/gql StreamMetadata with yt-dlp hash ad022ca32220d5523d03a23cbcb5beaa1e0999889c1f8f78f9f2520dafb5cae6 -> 200 for monstercat/shroud/riotgames/cloakzy/dakotaz; streamlink hash b57f9b91... + ChannelShell fea4573a... -> 200; streamlink persisted PlaybackAccessToken ed230aa1... -> 200. (2) Raw streamPlaybackAccessToken -> 200 {value,signature}; inner token JSON keys include authorization{forbidden,reason}, chansub.restricted_bitrates, geoblock_reason, adblock/show_ads/server_ads/hide_ads, ci_gb (new vs report: also device_id:null, maximum_resolution, maximum_video_bitrate_kbps and *_reasons; not load-bearing). (3) Usher v2 /api/v2/channel/hls/<login>.m3u8 AND v1 /api/channel/hls/<login>.m3u8 both -> 200 master playlists for live cloakzy and dakotaz (v2: EXT-X-SESSION-DATA header block + STABLE-VARIANT-ID/IVS-NAME/IVS-GROUPS/IVS-VARIANT-SOURCE on variants; v1: EXT-X-TWITCH-INFO + EXT-X-MEDIA GROUP-ID/NAME + VIDEO attr; variant URLs https://<edge>.playlist.ttvnw.net/v1/playlist/<opaque>.m3u8). (4) Offline monstercat: StreamMetadata stream:null, token still issued, usher v1+v2 -> 404 [{"error":"Can not find channel"}] — confirms offline handling and that token issuance does not imply liveness. Conclusion: the no-integrity anonymous happy path still works from this egress; FLV absence and HLS-only claim hold.

### Corrected in place

- Freshest-sources table: added streamlink 34ac0c5f 2026-11-18 (tooling only) and yt-dlp 28d35b77 2026-08-27 (clips only) as latest twitch.py commits; the original table omitted them (dates/pushes were still right).
- URL forms: streamlink live matcher does not cover player.twitch.tv (separate player matcher); yt-dlp _VALID_URL is (www|go|m).twitch.tv + player.twitch.tv/?channel= only. Original wording conflated the two.
- seam details: StreamMetadata variables omit includeIsDJ; token Content-Type is application/json (seam deviates from text/plain); anchor read from userOrError.displayName, title from lastBroadcast.title; usher params also include player_backend, playlist_include_framerate, reassignments_supported (original list incomplete).
- streamget details: token fetched before room info; uid not lower-cased for usher path; os_name/os_version params (original said "os Windows NT 10.0"); player_backend=mediaplayer omitted originally; p=3553732 is fixed.
- Client-Integrity: device_id is streamlink-generated via random_token(32), KPSDK returns only {token, expiration} (expiration/1000); retry triggers on any response != "token", and --twitch-force-client-integrity skips the no-integrity attempt (original summary implied KPSDK issues the device id and retry is error-only).
- Portrait: raw v2 masters carry IVS-GROUPS="portrait|landscape" (verified live on dakotaz: landscape); the _portrait suffix is synthesized by streamlink's parser, not emitted by usher. Recommendation updated to parse IVS-GROUPS.
- CDN/line: variant host pattern now verified live (<edge>.playlist.ttvnw.net/v1/playlist/...), was UNVERIFIED.
- Test rooms: monstercat was offline during verification (stream:null; usher 404 both paths) despite its _TESTS is_live fixture; replaced as recommended fixture target with cloakzy/dakotaz-style confirmed-live captures. riotgames appears only in VOD tests (yt_dlp/extractor/twitch.py lines 249+), not live tests; shroud not in current _TESTS (original UNVERIFIED tags were honest, now annotated).
- streamlink usher Referer/Origin player.twitch.tv made explicit; default UA applies to the access_token call only (issue 6574).

### Remains unverified

- Whether the no-integrity token request still succeeds from mainland-CN or datacenter IPs in late 2026 (probe egress was JP residential-range; USER-COUNTRY=JP). Geoblock country list behind geoblock_reason UNVERIFIED. Datacenter-IP 403 frequency UNVERIFIED.
- How long usher v1 /api/channel/hls/ survives (alive 2026-12-16 alongside v2; no deprecation notice in sources).
- Current validity window of each persisted sha256 hash beyond the probed StreamMetadata/ChannelShell/PlaybackAccessToken hashes (Comscore/VideoPreviewOverlay hashes source-confirmed only, not probed live).
- Subscriber restricted-bitrate behavior with a real subscribed token, and whether auth-token actually suppresses ads in usher output (source claims only; not probed with credentials).
- Portrait-stream variant naming from a live portrait channel (IVS-GROUPS=portrait inferred from streamlink parser code; no portrait channel probed).
- Audio-only variant shape on v2 (streamlink parser maps variant_id starting "audio" to audio_only; not observed in cloakzy/dakotaz masters).
