# OmniShop CLI

面向 Windows x64 的电商只读命令行工具，支持抖店、拼多多、快手和旺店通的账号管理及按需查询。

## 开始使用

1. 安装 PowerShell 7、Rust（Windows GNU 工具链）和 Node.js 24 或更新版本。
2. 按[本地依赖说明](item223-http/r2/native/README.md)准备 SQLCipher。首次运行 `pwsh -File .\dev.ps1 -Setup`，后续运行 `pwsh -File .\dev.ps1` 构建。
3. 运行 `.\shop-data.exe --help` 查看命令，使用 `account list` 查看本机绑定。

本仓库不分发第三方平台 SDK 或预编译 DLL。拼多多、罗盘部分查询需要额外的平台依赖，缺失时相应功能不可用。请仅在获得平台授权的账号及数据范围内使用。请勿提交登录档案或业务数据。


账号管理和业务查询都使用命令行。用户或调用程序按需发起查询，CLI 核对身份后通过独立 HTTP 读取数据并返回 JSON。仅在明确指定导出时保存结果。

项目不提供定时任务、业务数据入库或飞书自动同步。账号绑定、加密登录会话和必要的验证状态保存在本机。

[账号管理和会话有效期](docs/账号与会话改造待办.md) · [业务接口清单](docs/电商CLI业务接口清单.csv)。运行 `.\shop-data.exe account list` 可查看本地绑定。

**项目硬性约束：所有平台的业务查询只允许独立 HTTP。** 浏览器仅用于登录、选店和登录复验。禁止添加可见或无头浏览器取数、页面网络监听取数、第三方浏览器查询入口及失败回退。新增功能和排障前请阅读 [开发规范与回归检查](AGENTS.md)。

缺少平台 SDK 的离线测试仅使用模拟数据验证请求处理，不代表平台实测成功。

## 账号管理

在项目根目录打开 PowerShell。按需选择一个平台登录，账号列表和状态只读本地记录。

~~~powershell
.\shop-data.exe account list
.\shop-data.exe account login --platform douyin
.\shop-data.exe account login --platform pinduoduo
.\shop-data.exe account login --platform kuaishou
.\shop-data.exe account login --platform wangdiantong
~~~

多店登录可加 `--shop "完整店名"`。抖店在终端输入邮箱和密码或手机号，输入时不回显。短信、扫码和安全验证在官网窗口完成。复验和重登时，将下方示例中的平台和编号替换为实际值。

~~~powershell
.\shop-data.exe account check --platform douyin --binding 绑定编号
.\shop-data.exe account relogin --platform douyin --binding 绑定编号
~~~

## 平台查询

旺店通使用企业绑定。多企业查询使用 `--binding` 指定，旧版会话迁移和复验见[旺店通 CLI](docs/旺店通CLI.md)。

请将业务导出保存在仓库之外。账号库、登录档案、市场类目配置和实店核对记录仅供本机使用。请使用虚构数据编写测试和示例。

拼多多旧档案可用 `pdd check --shop "店铺全名"` 复验。命令行运行 `.\shop-data.exe pdd shops` 和 `.\shop-data.exe pdd list`，用独立 HTTP 只读查询。报表、业务列表、多多客服聊天记录及实店核对范围见[拼多多 CLI](docs/拼多多CLI.md)。

抖店工作台使用 `.\shop-data.exe douyin list` 查看订单、包裹中心、售后、评价、发票和飞鸽 33 个只读查询项，见[工作台命令与统计口径](docs/抖店工作台CLI.md)。与罗盘分开登录。

飞鸽客服报表可单独运行 `.\shop-data.exe feige list` 和 `.\shop-data.exe feige get "daily,staff" --all-shops`。查看聊天记录用 `feige sessions --shop "店铺全名" --with-messages`，单条详情用 `feige session-detail`。见[飞鸽取数与核对](docs/飞鸽CLI.md)。

从根目录运行 `.\shop-data.exe compass list` 查看 10 个业务板块和接口短名。Windows PowerShell 5.1 和 PowerShell 7 均可直接使用，无需调整执行策略。单店、多店、按接口取数和导出 JSON 见 [罗盘 CLI](docs/罗盘CLI.md)。

当前抖店经营采集按电商罗盘 **10 个业务板块** 执行，含交易，跳过首页和数据工厂。详见 [登录、复验与查询说明](item223-http/r2/login/README.md)。

本机开发用 PowerShell 7 在项目根目录运行 `pwsh -File .\dev.ps1 -Test`。首次安装依赖加 `-Setup`。详见 [开发环境与源码分析](开发环境与源码分析.md)。

当前开发入口为 `item223-http/r2/rust-client` 和 `item223-http/r2/login`。构建和测试步骤见[本机开发说明](开发环境与源码分析.md)。

## 许可证

本项目采用 [Apache License 2.0](LICENSE)（`Apache-2.0`），版权归属见 [NOTICE](NOTICE)。第三方组件按各自的许可证使用，详见[第三方依赖说明](THIRD_PARTY_NOTICES.md)。
