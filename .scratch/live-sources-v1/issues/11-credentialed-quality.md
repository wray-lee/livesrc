# 11: 凭据提升清晰度（B 站、抖音）

**What to build:** 有账号的用户提供 B 站或抖音的 cookie 后，能拿到原画等匿名状态下拿不到的清晰度；凭据过期时能收到明确提示，而不是在不知情的情况下拿到降级的结果。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** 04, 06, 08

**Status:** ready-for-agent

- [ ] 提供有效的 B 站 cookie 后，清晰度列表比匿名时多（手动实测并记录）
- [ ] 提供有效的抖音 cookie 后能拿到真正的原画；能识别假原画
- [ ] 凭据失效时报"凭据无效"，并建议重新导出 cookie
- [ ] 测试 fixture 中不含任何真实凭据
