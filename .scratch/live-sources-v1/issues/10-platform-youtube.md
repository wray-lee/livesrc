# 10: YouTube

**What to build:** 用户把 YouTube 的 watch 链接、/@handle/live 或频道页交给 livesrc，就能拿到当前直播的各个清晰度。流程：先把输入解析成 videoId；主路径用 ANDROID innertube 的 player 接口拿 hlsManifestUrl，网页抓取作为备用；把 HLS 主播放列表拆成各个清晰度。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] handle、频道页、/live 这几种链接都能解析成当前直播的 videoId；没在直播时报未开播
- [ ] player 接口返回 UNPLAYABLE、需要登录、地区限制时，分别映射到对应的错误类别
- [ ] PO token 或 n 参数导致的失败，归到"平台接口已变更"
- [ ] 在播、未开播、地区限制三种情况都有 fixture 测试；有默认跳过的联网冒烟测试
