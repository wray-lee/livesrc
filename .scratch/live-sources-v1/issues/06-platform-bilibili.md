# 06: B 站

**What to build:** 用户把 B 站直播间（包括 196 这种短号）交给 livesrc，就能拿到各清晰度下各条线路的 FLV 和 HLS 地址。流程：从 finger/spi 拿 buvid，用 room_init 解析出真实房间号，按清晰度逐个请求 getRoomPlayInfo，请求之间间隔 450ms，遇到 429 重试；v1 的 playUrl 接口作为备用。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] 短号能解析成真实房间号
- [ ] 在播、未开播、房间不存在三种情况都有 fixture 测试
- [ ] 只要一条流时，只请求需要的那个清晰度
- [ ] WBI 签名有已知答案测试
- [ ] 有默认跳过的联网冒烟测试；手动实测时记录匿名状态下能拿到的最高清晰度
