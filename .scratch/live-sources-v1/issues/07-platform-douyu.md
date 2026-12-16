# 07: 斗鱼

**What to build:** 用户把斗鱼直播间（包括靓号）交给 livesrc，就能拿到各清晰度、各线路的流地址。用 V1 签名流程，即 getEncryption 加迭代 MD5，时间戳取响应的 Date 头，不执行任何 JS（ADR 0001）。did 由程序生成并持久保存。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] betard 返回的数据能正确映射为直播间信息；开播判定用在播房间实测确认（各来源对轮播字段的说法有冲突），并把结论写进工单
- [ ] 每个清晰度和线路的组合都重新取加密参数，生成对应的流地址
- [ ] 斗鱼 auth 有已知答案测试，测试向量取自 streamlink 或 biliup
- [ ] 凭据只发送 acf_* 和 dy_did，绝不发送 LTP0（有测试）
- [ ] 实测确认 ver 字段可以填哪个值，并记录下来
- [ ] 在播、未开播、轮播、房间不存在四种情况都有 fixture 测试；有默认跳过的联网冒烟测试
