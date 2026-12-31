# Windows x64 SQLCipher 本地依赖

`e_sqlcipher.dll` 来自 NuGet 的 [SQLitePCLRaw.lib.e_sqlcipher 2.1.11](https://www.nuget.org/packages/SQLitePCLRaw.lib.e_sqlcipher/2.1.11)，包内路径 `runtimes/win-x64/native/e_sqlcipher.dll`。构建前请从上述官方包中取出指定文件，放在本说明同目录下，核对下方 SHA256。请勿提交 DLL。包元数据标记 Apache-2.0，Copyright 2014–2024 SourceGear, LLC。包作者声明原生 SQLCipher 构建为非官方、无官方支持版本。上游 [SQLCipher](https://github.com/sqlcipher/sqlcipher) 社区版本另有许可证。

- 实测 `PRAGMA cipher_version` 为 `4.5.2 community`。
- NuGet 原包 SHA256 为 `461ef5dd142784b44b22662f853dd5de7a2d28e9c98e0165f26733d81a355696`。
- DLL SHA256 为 `895c0f5203352446f159d7780021b69b280dec6347c434c7a643ad6b7d0d883b`。

构建脚本和应用均核对 DLL 哈希。仅加载同目录固定名称文件，缺失、错误、缺少 SQLCipher 导出或版本检查失败均停止。
