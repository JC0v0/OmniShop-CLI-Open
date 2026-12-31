# Windows x64 SQLCipher 依赖

默认在项目根目录运行 `pwsh -File .\scripts\dev.ps1 -Setup`。脚本仅在缺少 `native/e_sqlcipher.dll` 时下载 NuGet 包。它先检查包的 SHA-256，再将 Windows x64 DLL 提取到临时文件，校验通过才移到目标位置。已有 DLL 校验失败时会停止并保留原文件。

## 离线准备与校验

如果构建机器无法访问 NuGet，可在其他联网设备上完成前两步。

1. 下载 [SQLitePCLRaw.lib.e_sqlcipher 2.1.11](https://www.nuget.org/packages/SQLitePCLRaw.lib.e_sqlcipher/2.1.11)，用 `Get-FileHash -Algorithm SHA256` 核对下方 NuGet 原包哈希。
2. 将 `.nupkg` 作为 ZIP 打开，仅提取 `runtimes/win-x64/native/e_sqlcipher.dll`。将 DLL 放到构建机器的项目目录 `native/`，不要覆盖已有文件。
3. 在项目根目录运行 `Get-FileHash -Algorithm SHA256 .\native\e_sqlcipher.dll`，核对下方 DLL 哈希。任何一项不匹配都应停止使用该文件。
4. 其他依赖已安装时执行 `pwsh -File .\scripts\dev.ps1` 即可离线构建。首次安装其他依赖仍需联网运行 `-Setup`。

- 实测 `PRAGMA cipher_version` 为 `4.5.2 community`。
- NuGet 原包 SHA256 为 `461ef5dd142784b44b22662f853dd5de7a2d28e9c98e0165f26733d81a355696`。
- DLL SHA256 为 `895c0f5203352446f159d7780021b69b280dec6347c434c7a643ad6b7d0d883b`。

构建脚本和应用均核对 DLL 哈希。仅加载同目录固定名称文件，缺失、错误、缺少 SQLCipher 导出或版本检查失败均停止。

## 来源与维护状态

仓库不提交 DLL。本项目沿用与运行时校验匹配的版本，NuGet 已将该包标记为停止维护。包元数据标记 Apache-2.0，Copyright 2014–2024 SourceGear, LLC。包作者声明原生 SQLCipher 构建为非官方、无官方支持版本。上游 [SQLCipher](https://github.com/sqlcipher/sqlcipher) 社区版本另有许可证。
