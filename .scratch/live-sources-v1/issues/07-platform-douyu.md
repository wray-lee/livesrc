# 07: 斗鱼

**What to build:** 用户把斗鱼直播间（包括靓号）交给 livesrc，就能拿到各清晰度、各线路的流地址。用 V1 签名流程，即 getEncryption 加迭代 MD5，时间戳取响应的 Date 头，不执行任何 JS（ADR 0001）。did 由程序生成并持久保存。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** 01

**Status:** ready-for-agent

- [x] betard 返回的数据能正确映射为直播间信息；开播判定用在播房间实测确认（各来源对轮播字段的说法有冲突），并把结论写进工单
- [x] 每个清晰度和线路的组合都重新取加密参数，生成对应的流地址
- [x] 斗鱼 auth 有已知答案测试，测试向量取自 streamlink 或 biliup
- [x] 凭据只发送 acf_* 和 dy_did，绝不发送 LTP0（有测试）
- [x] 实测确认 ver 字段可以填哪个值，并记录下来
- [x] 在播、未开播、轮播、房间不存在四种情况都有 fixture 测试；有默认跳过的联网冒烟测试

## Verification log

### Live probes (2026-12-16, this machine, anonymous, Chrome/131 UA)
- S1 betard 24422: HTTP 200, show_status=1, videoLoop=0, nickname=pigff, title=PUBG全新版本现已开启，room_biz_all.hot="3012816" (string)。
- S2 ver test (rid 24422, rate=0, cdn=""): ver="Douyu_new" -> error 0; ver="219032101" -> error 0; ver="" -> error 0。结论：新旧值均被接受，本实现固定填 Douyu_new（与 biliup HEAD 一致）。
- S3 per-cell: rate 0 请求返回 data.rate=4（蓝光4M），即匿名被降档到 4M（multirates 首项原画2K60 rate=0/bit=16224 未实际下发）；rate=3 -> rate 3/2000；rate=2 -> rate 2/900。
- S4 CDN 请求对 24422 无效：cdn=ws-h5|hw-h5|hs-h5|"" 四者均返回 rtmp_cdn=ws-h5、同一 rtmp_url（https://ws1a.douyucdn.cn/live）。因此 All 模式按 URL path 去重后只剩每清晰度一条（线路名取广告的 cdnsWithName 首条线路1）。当服务端真的按 cdn 下发不同 host 时去重键不同，仍会逐线路输出。
- S5 开播判定（冲突结论）：betard 24422 = show_status 1, videoLoop 0（真直播，流可播 1920x1080）；6979222 = show_status 1, videoLoop 1，且 getH5PlayV1 直接请求 rate=0 与 rate=3 都返回 error=0 的可播 URL（rtmp_url https://ws3.douyucdn.cn/live）。即 videoLoop=1 的房间服务器仍下发流地址，属公开轮播/重放。结论：live = show_status==1 && videoLoop!=1；videoLoop==1 -> Rerun，不输出流（与 biliup #1748 回滚后的判定一致；streamlink/streamget 只看 show_status 会把轮播当直播，本实现不跟随）。
- S6 未开播：betard 1158103 show_status=2, videoLoop=0；play 返回 {"error":-5,"msg":"房间未开播","data":""}。
- S7 不存在：betard 999999999 返回 HTTP 200 HTML 提示页（非 JSON，1490 字节）；play 返回 error=-3 房间不存在、data=""。本实现：betard 非 JSON/无 room -> RoomNotFound；play -3 -> RoomNotFound；-5 -> PlatformChanged（房间在 betard 阶段已判离线，不会走到 play）。
- S8 靓号：GET https://m.douyu.com/pigff -> 200, 页面含 "rid":24422（vike_pageContext）。www 页无 $ROOM.room_id（已失效）。本实现 alias 走 m.douyu.com。
- S9 betard 字段：无人类可读分类名（只有 cate_id/cate1_id 类数字 id 与 second_lvl_name=热门游戏）；category 置 None。viewers 取 room_biz_all.hot（字符串数字）。
- 独立参考实现：F:/Projects/live-wt/scratch-t07/probe.py..probe6.py、capture.py、kat.py（python3, hashlib.md5；命令 python <file>）。getEncryption 响应 Date 头解析为 tt（与返回 enc_data 内嵌 ts 一致），auth 算法与捕获到的真实请求逐项复现 error=0。

### Release binary live verification
- Command: F:/Projects/live-wt/t07/target/release/livesrc.exe --json "douyu:24422" -> exit 0, live_status=live, 4 streams（原画2K60/蓝光4M/超清/高清，各线路1，flv）。
- ffprobe: timeout 60 ffprobe -v error -headers "Referer: https://www.douyu.com/" -show_entries stream=codec_type,width,height -of compact <url> -> stream codec_type=video width=1920 height=1080, codec_type=audio（exit 0）。注：原画2K60 档位实际下发 4000k 码率流、1920x1080。
- Command: ... --json "douyu:6979222" -> live_status=rerun, streams=[]（不下发轮播流）。
- Command: ... --json "douyu:1158103" -> live_status=offline, streams=[]。
- Command: ... "douyu:24422"（默认模式）-> 输出一条 ws FLV URL。
- 匿名清晰度上限（实测 24422）：广告 multirates 含 原画2K60(rate0)，匿名请求 rate=0 实际返回 rate=4（蓝光4M，_4000.flv）。疑似登录墙降档；带 acf_* 凭据时预期可拿更高档，未实测（无账号 cookie）。

### Gate
- cargo fmt --check: clean (run after fmt)
- cargo clippy --all-targets -- -D warnings: clean
- cargo test: all green (douyu seam 9 passed; smoke_douyu ignored, set LIVESRC_DOUYU_ROOM)

