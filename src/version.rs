// 版本号唯一来源：Cargo.toml 的 package.version（SemVer 三段式）。
// 由 Cargo 在编译期注入，改版本号只需改 Cargo.toml 一处，这里自动同步，不要硬编码。
// 规则：每完成一轮对话任务，最后一段 +1；每段满 10 就向前一段进一。
// 例：1.2.5 -> 1.2.6 -> ... -> 1.2.9 -> 1.3.0 -> ... -> 1.9.9 -> 2.0.0
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
