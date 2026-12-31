# 第三方依赖说明

OmniShop CLI 的原创代码及文档采用 [Apache License 2.0](LICENSE)。第三方组件各自保留原有版权和许可条款。

## 直接依赖

| 组件 | 许可标识 | 版本依据 |
|---|---|---|
| chrono、clap、getrandom、reqwest、serde、serde_json、sha2、tempfile、windows-sys、zeroize | MIT OR Apache-2.0 | [主程序依赖清单](item223-http/r2/rust-client/Cargo.toml)和[锁文件](item223-http/r2/rust-client/Cargo.lock) |
| playwright-core | Apache-2.0 | [Node.js 锁文件](item223-http/r2/login/package-lock.json) |

兼容入口使用各自的 Cargo.lock。上表列出项目直接引用的第三方包，不涵盖所有传递依赖。发布编译产物时，请按实际包含的依赖版本核对并随附所需的许可文本和归属声明。

## 需单独准备的组件

- SQLCipher 原生库由使用者自行准备。所选 NuGet 包与上游 SQLCipher 各有许可说明，详见[原生依赖说明](item223-http/r2/native/README.md)。
- 本仓库不分发第三方平台 SDK。项目许可证不授予任何平台的账号、接口、数据或商标使用权。
