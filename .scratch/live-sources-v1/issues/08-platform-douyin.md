# 08: 抖音

**What to build:** 用户把抖音直播间或分享链接交给 livesrc，匿名就能拿到高清流。流程：拿 ttwid（先走 union/register，失败时用内置值），本地生成 odin_ttid、__ac_nonce、msToken，主路径请求带 a_bogus 签名的 web/enter，备用路径是 reflow。a_bogus 用 Rust 实现，即 SM3 加 RC4，参照 biliup 和 streamget。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** 01

**Status:** ready-for-agent

- [x] a_bogus 有已知答案测试：固定时间和随机数，结果与参照实现一致
- [x] 登录墙、已下播、假原画三种情况能被识别，并映射到对应的错误类别或开播状态
- [x] web/enter 失败时会改走 reflow
- [x] 在播、未开播、登录墙三种情况都有 fixture 测试；有默认跳过的联网冒烟测试；手动实测一次可以播放

## Verification log

- Fixtures recorded 2026-12-16 with curl/python (unsigned enter rejected: empty body; signed enter via streamget ab_sign):
  - live: `crates/livesrc-core/tests/fixtures/douyin/live.json` (room 123371129087, status 2, full stream_url).
  - offline: `offline.json` (room 335354047186, status 4).
  - nonexistent: `nonexistent.json` (prompts 该内容暂时无法无法查看).
  - login_wall_reflow: login wall could not be triggered live this session; fixture is enter_mode=1 + recorded reflow_unsigned.json.
  - All fixtures stripped of Set-Cookie/credentials; verified by grep (no ttwid/session values in committed bodies).
- a_bogus KAT: `cargo test -p livesrc-core --lib douyin` — SM3 (4 vectors) + a_bogus (2 vectors) match streamget ab_sign.py (MIT) run offline with pinned time 1700000000.123s and the reference fixed random prefix (vectors.py; source + command in unit test comment).
- Live request check (release binary, worktree):
  - `target/release/livesrc.exe "https://live.douyin.com/123371129087"` → exit 0, prints top FLV URL (or4).
  - `--json` → room live, 7 streams (蓝光/超清/标清/流畅/纯音频, FLV+HLS), each with User-Agent/Referer/Cookie headers.
  - `douyin:123371129087` and `https://www.douyin.com/live/123371129087` → live, streams present.
  - `https://live.douyin.com/68621666216` (offline) → live_status offline, streams [], exit 0 with --json.
- Playback check:
  - `timeout 60 ffprobe -v error -show_entries stream=codec_type,width,height -of compact <flv-url>` (no -headers; this ffprobe build rejects the -headers form) → `stream|codec_type=video|width=720|height=1272` + `stream|codec_type=audio` for tier 超清; origin tier verified via Python probe: 1088x1920.
  - Anonymous ceiling observed: this session top tier 蓝光 served true 1088x1920 (or4 unique_id), i.e. no fake-origin downgrade was observed on this room; fake-tier filter implemented per SimpleLive (unique_id segment dedupe) regardless.
- Not verified: reflow finish_time guard deviates from biliup (reflow sets finish_time==start_time even while live, verified 2026-12-16, so guard would misclassify live reflow rooms as offline; we treat status==2 as live and strip rtm_expr_tag on reflow URLs instead of dropping them).

- Rework 2026-12-16 (findings pass):
  - Seam A fixtures added: `ended.json` (synthetic empty data.data + prompts 直播已结束 + data.user metadata), `fake_origin.json` (derived from live.json: origin/FULL_HD1 unique_id rewritten to hd segment), `audio_tier_uid.json` (synthetic: ao and hd share `_flv`-ending unique_id; only_audio=1 first param), `reflow_first_param.json` (derived from reflow_live.json: rtm_expr_tag first param), `reflow_no_web_rid.json` (derived from reflow_live.json: owner.web_rid removed).
  - `cargo test -p livesrc-core --test seam_a_douyin` → 13 passed (ended→Offline with streamer; fake origin dropped while true origin retained; audio-only no longer collides with video tier; rtm tag / only_audio stripped regardless of position; reflow room_id/web_url fall back to id_str/rid).
  - Release binary re-check 2026-12-16: `target/release/livesrc.exe --json "https://live.douyin.com/123371129087"` → exit 0, live; one run gave 11 streams (top 蓝光 or4, ffprobe with -headers 1088x1920), another gave 7 streams (anonymous downgrade: origin shared hd's unique_id segment and sd shared ld's, so both dropped; top 超清 720x1272). Confirms fake-tier filter runs against real payloads; anonymous ceiling is 超清 when the downgrade response is served, 蓝光 otherwise.
  - `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` → all green.
