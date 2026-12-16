# 05: 虎牙

**What to build:** 用户把虎牙直播间交给 livesrc，就能拿到全部清晰度、全部线路的 FLV 和 HLS 地址。主路径是 WUP getCdnTokenInfoEx，备用路径是重新计算 anti-code；4K 档位要带 dMod 参数。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** 01

**Status:** ready-for-agent

- [x] 在播、未开播、房间不存在三种情况都有 fixture 测试
- [x] 每个清晰度下每条线路都给出 FLV 和 HLS 两种地址（HDR 命名档位跳过，见日志）
- [x] anti-code 有已知答案测试，测试向量注明来源（biliup 公式，Python 参考实现生成，见 anticode_huya.rs 头注），并写明生成方法
- [x] 有默认跳过的联网冒烟测试（smoke_huya.rs, LIVESRC_HUYA_ROOM）；手动实测 660000 在播可播放，见下日志
## Verification log

- Probe (2026-12-16, this host): `curl https://www.huya.com/660000` -> TT_ROOM_DATA state=ON, gameStreamInfoList 6 lines (AL/TX/AL13/HS/TX15/HS24), vMultiStreamInfo 7 entries incl. HDR-named tiers. 52333 state=OFF (offline fixture); 99999999 profileRoom=0 (nonexistent fixture); 572329 state=REPLAY/isReplay.
- Page-direct anti-code: FLV played (1920x1080), HLS 403 in all header combos. Rebuilt anti-code (biliup formula): HLS played bare; FLV 403 bare but played with Referer+Origin+Chrome UA. Shipped: rebuilt anti-code for both formats + those headers on every Stream.
- `ratio=` on rebuilt HLS (4000) still probed 1080p: ratio effect on .m3u8 unverified (documented in research file).
- Release binary: `livesrc --json https://www.huya.com/660000` -> 60 streams (6 lines x 5 non-HDR qualities x FLV+HLS), room fields correct. ffprobe on best FLV and best HLS (with the Stream.headers): both 2560x1440, rc=0.
- Anonymous ceiling observed: 2K tier (14000 kbps, 2560x1440) plays anonymously; no 4K tier appeared in vMultiStreamInfo for this room. HDR-named tiers are skipped in enumeration (SimpleLive rule); whether the top 2K tier needs login on other rooms unverified.
- WUP getCdnTokenInfoEx NOT implemented: binary TARS body does not fit the current String-bodied transport. Page rebuild path verified live instead. Add WUP when transport grows a bytes body.
