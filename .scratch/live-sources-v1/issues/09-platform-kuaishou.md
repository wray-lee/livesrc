# 09: 快手

**What to build:** 用户把快手直播间（包括 v.kuaishou.com 短链）交给 livesrc，就能拿到按编码区分的各档清晰度，以及一条 HLS 地址。流程：请求房间页拿到匿名 cookie，从 __INITIAL_STATE__ 中用括号配对提取 JSON，再把 undefined 替换为 null 后解析。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] 括号配对提取能正确处理字符串里的花括号，并有测试
- [ ] playUrls 按编码通用地遍历；某个编码为空时跳过
- [ ] 在播但 playUrls 为空时，报"开播但暂时没有流"，不能当成未开播
- [ ] 在播、未开播两种情况都有 fixture 测试；有默认跳过的联网冒烟测试
