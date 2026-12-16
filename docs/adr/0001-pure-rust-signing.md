# 平台签名全部用 Rust 重写，不嵌入 JS 引擎

参考实现 simple_live 用 QuickJS 执行斗鱼和抖音的签名 JS。我们决定全部用 Rust 重写：斗鱼走 getEncryption + 迭代 MD5 的 V1 流程（streamlink、biliup 已在用，不执行房间页下发的 JS），抖音 a_bogus 是 SM3 + RC4 的纯算法（streamget 有 Python 原生实现，biliup 有 Rust 实现可参照），虎牙 anti-code 和 B 站 WBI 本来就是 MD5。代价是平台改签名时不能直接替换 JS 文件，要改 Rust 代码；换来的是没有 C 依赖、二进制更小、异步运行时里不用管 JS 引擎的线程模型。
