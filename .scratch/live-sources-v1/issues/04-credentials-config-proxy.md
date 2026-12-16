# 04: 凭据、配置文件、代理、诊断日志、fixture 录制

**What to build:** 用户可以用 `--cookies <file>` 传入 Netscape 格式的 cookie 文件，或者在 config.toml 里按平台保存 cookie；cookie 只会发给对应平台的域名。用户可以用 `--proxy`、配置文件或环境变量设置代理。`-v` 时在 stderr 打出请求日志，其中凭据已打码。维护者可以用一个隐藏的录制开关，把真实响应（已去掉凭据）保存成 fixture。规格见 docs/spec/v1-live-sources.md，术语见 GLOSSARY.md，决策见 docs/adr/。平台细节以 .scratch/research/<平台>.md 为准。

**Blocked by:** 01

**Status:** ready-for-agent

- [ ] 能解析 Netscape cookie 文件，并按域名只发给对应平台
- [ ] 没有配置文件时一切照常工作；配置文件在系统配置目录下的 livesrc/config.toml
- [ ] 代理优先级：命令行高于配置文件，配置文件高于 HTTPS_PROXY 和 ALL_PROXY
- [ ] `-v` 日志包含方法、URL、状态码、耗时；cookie、token、签名参数已打码（有测试）
- [ ] 只对 429 和 5xx 做有限次退避重试
- [ ] 录制开关写出的 fixture 中不含 Set-Cookie 和请求凭据（有测试）
- [ ] 凭据无效或过期被识别后，报"凭据无效"错误类别
