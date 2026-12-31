# 电商 CLI 源码

从项目根目录执行 `pwsh -File .\dev.ps1`，生成的 CLI 和加密库依赖位于 `r2/standard`。

| 目录 | 职责 |
|---|---|
| `r2/rust-client/src` | 命令解析、平台分发、账号管理和旺店通查询 |
| `r2/login` | 登录、身份复验、独立 HTTP 查询和离线用例 |
| `r2/tools` | 命令行启动器与构建辅助工具 |

[安装教程](../README.md#安装教程) · [平台查询命令](../README.md#命令示例) · [参与开发](../README.md#参与开发)
