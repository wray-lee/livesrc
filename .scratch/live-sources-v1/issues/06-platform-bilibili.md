# 06: B 站

**What to build:** 用户把 B 站直播间（包括 196 这种短号）交给 livesrc，就能拿到各清晰度下各条线路的 FLV 和 HLS 地址。流程：从 finger/spi 拿 buvid，用 room_init 解析出真实房间号，按清晰度逐个请求 getRoomPlayInfo，请求之间间隔 450ms，遇到 429 重试；v1 的 playUrl 接口作为备用。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** 01

**Status:** ready-for-agent

- [x] 短号能解析成真实房间号
- [x] 在播、未开播、房间不存在三种情况都有 fixture 测试
- [x] 只要一条流时，只请求需要的那个清晰度
- [x] WBI 签名有已知答案测试
- [x] 有默认跳过的联网冒烟测试；手动实测时记录匿名状态下能拿到的最高清晰度


## Verification log

- Fixture recording (2026-12-16, curl, buvid-only anonymous): finger/spi, get_info(id=545068 live / id=196 offline / id=999999999 nonexistent code 1), nav wbi_img keys, Master/info, getInfoByRoom (WBI, python-signed, code 0), getRoomPlayInfo enumerate + per-qn 10000/400/250. See crates/livesrc-core/tests/fixtures/bilibili/.
- WBI known-answer: python reference scratch-t06/probe/wbi_ref.py (mixin table from dart_simple_live bilibili_site.dart master) -> mixin ea1db124af3c7062474693fa704f4ff8, w_rid(room_id=545068,wts=1700000000)=4f0253adb273bfd6b293812b7f4f4c90; Rust unit test bilibili::wbi_tests matches. Live getInfoByRoom with python signature returned code 0.
- Anonymous ceiling (room 545068, buvid-only): accept_qn=[10000,400,250] but delivered current_qn is 250 (720p h264/hevc FLAC/HLS) and 400 only for av1 HLS. Highest delivered rank 400 (蓝光/AV1 HLS); no 10000 (原画) stream delivered anonymously. Streams labeled by current_qn.
- Live run: target/release/livesrc.exe --json https://live.bilibili.com/7777 (short id) exit 0, room 545068 live, 42 streams (超清 avc/hevc flv+hls, 蓝光 av1 hls).
- ffprobe FLV avc: exit 0, stream codec_name=h264 width=1280 height=720 (headers Referer+UA from Stream.headers). ffprobe HLS-ts avc: exit 0, h264 1280x720. Commands: ffprobe -v error -headers <Stream.headers> -show_entries stream=codec_type,width,height -of compact <url> (via scratch ffprobe2.py).
- Gates: cargo fmt --check ok, cargo clippy --all-targets -- -D warnings ok, cargo test all green (incl. seam_a_bilibili 7 tests, WBI unit test).
