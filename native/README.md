# SQLCipher 4.22.0 · Windows / macOS / Linux

[发布文件](https://github.com/JC0v0/OmniShop-CLI-Open/releases/tag/sqlcipher-4.22.0-r1) · [校验清单](SHA256SUMS) · [构建工作流](../.github/workflows/sqlcipher.yml)

OmniShop 从 [SQLCipher Community 4.22.0](https://github.com/sqlcipher/sqlcipher/releases/tag/v4.22.0) 源码构建以下动态库，静态链接 [OpenSSL 3.5.9](https://github.com/openssl/openssl/releases/tag/openssl-3.5.9) 的 libcrypto。Release 附带两份上游许可证。所有版本均由项目自行编译。

| 系统 | 架构 | 文件 |
| --- | --- | --- |
| Windows | x64 | `e_sqlcipher.dll` |
| macOS | Apple 芯片 | `libsqlcipher-macos-arm64.dylib` |
| macOS | Intel | `libsqlcipher-macos-x64.dylib` |
| Linux · glibc | x64 | `libsqlcipher-linux-x64.so` |
| Linux · glibc | ARM64 | `libsqlcipher-linux-arm64.so` |

## 安装和升级

首次安装请按[项目说明](../README.md#构建并检查安装)操作。安装脚本仅下载对应的动态库，下载后与本目录的 `SHA256SUMS` 核对。程序加载前会按编译时嵌入的同一份清单再次校验，不会退回普通 SQLite。自行调用动态库时，应在所有连接关闭后、卸载库之前执行 `sqlite3_shutdown()`。

Windows 从项目原有 4.5.2 升级时，请先关闭 CLI 并备份 `data/`。脚本只有在识别到已知旧版的精确哈希后才会自动替换，并保留 `native/e_sqlcipher-4.5.2.dll`。同名备份已存在或旧文件无法识别时，先将冲突文件移出项目妥善保存，再重新安装。回退时应恢复配套的旧版程序和 DLL。

安装不会迁移账号和密钥。Windows 账号库由原系统用户保护，macOS 和 Linux 的账号库使用本地口令。跨系统请重新绑定。

## 离线准备

1. 在联网设备上下载表格中对应的文件，保留原名。
2. 对照仓库里的 [SHA256SUMS](SHA256SUMS) 校验。Windows 用 `Get-FileHash -Algorithm SHA256 文件名`，macOS 用 `shasum -a 256 文件名`，Linux 用 `sha256sum 文件名`。校验失败请停止安装。
3. 备份已有文件，将新文件放入 `native/`。其他依赖已备齐时，在项目根目录执行 `pwsh -File .\scripts\dev.ps1` 或 `bash scripts/dev.sh` 离线构建。

## 发布新版本

1. 固定工作流中的 SQLCipher 提交、OpenSSL 源码包和 SHA-256，同步测试版本号。每次发布使用新标签。
2. 推送修改了驱动工作流或驱动测试的 `build/sqlcipher-*` 分支，或手动运行 SQLCipher 工作流。五个目标都通过加密读写、重开、错误口令和关闭测试后，Actions 才会生成 Release 草稿。
3. 核对草稿中各文件的 GitHub 摘要和 `SHA256SUMS`，用 `python -I tests/sqlcipher.py 新库路径 旧库路径` 验证旧库建库、新库读写和旧库重开。测试仅用临时模拟数据。
4. 将核对过的清单保存到本目录，更新两个安装脚本的 Release 地址、升级逻辑和文档。验证驱动后发布草稿，再通过各系统的 CLI 安装测试，最后合入主分支。
