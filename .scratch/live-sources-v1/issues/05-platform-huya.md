# 05: 虎牙

**What to build:** 用户把虎牙直播间交给 livesrc，就能拿到全部清晰度、全部线路的 FLV 和 HLS 地址。主路径是 WUP getCdnTokenInfoEx，备用路径是重新计算 anti-code；4K 档位要带 dMod 参数。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] 在播、未开播、房间不存在三种情况都有 fixture 测试
- [ ] 每个清晰度下每条线路都给出 FLV 和 HLS 两种地址
- [ ] anti-code 有已知答案测试，测试向量注明来源（biliup 或 simple_live），并写明生成方法
- [ ] 有默认跳过的联网冒烟测试；手动实测一个在播房间可以播放，并在工单里记录
