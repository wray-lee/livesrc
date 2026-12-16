# 08: 抖音

**What to build:** 用户把抖音直播间或分享链接交给 livesrc，匿名就能拿到高清流。流程：拿 ttwid（先走 union/register，失败时用内置值），本地生成 odin_ttid、__ac_nonce、msToken，主路径请求带 a_bogus 签名的 web/enter，备用路径是 reflow。a_bogus 用 Rust 实现，即 SM3 加 RC4，参照 biliup 和 streamget。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] a_bogus 有已知答案测试：固定时间和随机数，结果与参照实现一致
- [ ] 登录墙、已下播、假原画三种情况能被识别，并映射到对应的错误类别或开播状态
- [ ] web/enter 失败时会改走 reflow
- [ ] 在播、未开播、登录墙三种情况都有 fixture 测试；有默认跳过的联网冒烟测试；手动实测一次可以播放
