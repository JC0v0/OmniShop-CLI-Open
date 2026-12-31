![OmniShop CLI](docs/assets/omnishop-cli.svg)

# OmniShop CLI

**在 Windows 上用一套命令管理抖店、拼多多、快手和旺店通账号，按需查询店铺数据。** 查昨日订单和售后、对比各店客服绩效，或按商品编码查库存。结果以 JSON 返回，可直接交给 PowerShell 和其他程序处理。

[平台与功能](#平台与功能) · [安装教程](#安装教程) · [第一次查询](#第一次查询) · [账号管理](#账号管理) · [命令示例](#命令示例) · [读取结果](#读取结果)

[旧版升级](#旧版升级) · [常见问题](#常见问题) · [项目结构](#项目结构) · [参与开发](#参与开发) · [许可证](#许可证)

- **只读查询**　只读取授权范围内的数据，不发送消息、不修改订单、不执行退款或开票。
- **多店管理**　账号和会话保存在本机。可按完整店名或绑定编号选店，支持批量查询的命令还可一次查多店。
- **独立 HTTP**　浏览器只用于登录、选店和身份复验。业务查询遇到验证要求时会停止并返回原因。

> [!IMPORTANT]
> **已包含拼多多和电商罗盘的[平台 SDK](#平台-sdk)。** 构建前仍需单独[准备 SQLCipher](#准备-sqlcipher)。仓库不包含预编译 DLL。

## 平台与功能

四个平台共六个业务入口。登录时用 `account login --platform` 后面的平台名，查数据时用业务命令。点击模块名称可查看参数和指标口径。

| 模块与文档 | 登录平台 | 业务命令 | 查询范围 |
| --- | --- | --- | --- |
| [抖店工作台](docs/抖店工作台CLI.md) | `douyin` | `douyin` | 订单、包裹、售后、评价、发票、飞鸽，6 个板块共 33 项 |
| [电商罗盘](docs/罗盘CLI.md) | 抖店绑定后[单独授权](#电商罗盘) | `compass` | 交易、直播、短视频、商品卡、搜索、商品、营销、体验、人群、市场，10 个板块共 26 项 |
| [飞鸽客服](docs/飞鸽CLI.md) | 复用抖店登录 | `feige` | 客服日报、个人绩效、质检、考试、工单等 20 项报表，另有会话列表与详情 |
| [拼多多](docs/拼多多CLI.md) | `pinduoduo` | `pdd` | 交易、售后质量、体验分、客服、商品、订单、包裹、发票等 17 项，另有聊天与发票详情 |
| [快手小店与快语客服](docs/登录与快手CLI.md) | `kuaishou` | `kuaishou` | 店铺交易、退款、趋势、商品、订单、售后、包裹等 10 项，另有 9 个客服视图 |
| [旺店通 ERP](docs/旺店通CLI.md) | `wangdiantong` | `wdt` | 仓库、库存、订单、货品、规格、组合装、入库、出库、调拨、台账、物流、销售分析 |

飞鸽的 20 项报表已计入抖店工作台的 33 项。旺店通按企业绑定，一家企业可以管理多家店铺。查看[业务接口清单](docs/电商CLI业务接口清单.csv)。

<details>
<summary><strong>查看全部模块的本地查询清单</strong></summary>

~~~powershell
.\omnishop.exe douyin list
.\omnishop.exe compass list
.\omnishop.exe feige list
.\omnishop.exe pdd list
.\omnishop.exe kuaishou list
.\omnishop.exe kuaishou cs --help
.\omnishop.exe wdt --help
~~~

`list` 列出程序已接入的查询项。实际能否取数还取决于本机依赖、平台权限、会话状态和数据发布时间。

</details>

## 安装教程

在 **Windows x64** 上打开 **PowerShell 7**。首次安装按顺序完成环境准备、下载源码、放置 SQLCipher 和构建。已经用过旧目录的用户，请先看[旧版升级](#旧版升级)。

### 准备环境

| 依赖 | 用途 |
| --- | --- |
| [PowerShell 7](https://learn.microsoft.com/zh-cn/powershell/scripting/install/installing-powershell-on-windows) · [Git](https://git-scm.com/install/windows/) | 运行构建脚本、下载源码 |
| [Rustup](https://rustup.rs/) | 管理 Rust 工具链。安装脚本会检查并安装 `stable-x86_64-pc-windows-gnu` |
| [Node.js 24 或更新版本](https://nodejs.org/en/download)（含 npm） | 运行登录和 HTTP 模块、执行离线测试 |
| [Google Chrome](https://www.google.com/chrome/) | 拼多多、快手、旺店通登录使用。抖店和罗盘使用安装脚本下载的 Chromium |

安装工具后重新打开终端，确认以下命令能显示版本号。

~~~powershell
pwsh --version
git --version
rustup --version
node --version
npm.cmd --version
~~~

### 获取源码

~~~powershell
git clone https://github.com/JC0v0/OmniShop-CLI-Open.git
Set-Location .\OmniShop-CLI-Open
~~~

后续命令都在含 `Cargo.toml` 和 `package.json` 的项目根目录运行。

### 平台 SDK

拼多多和电商罗盘的 SDK 随源码提供，无需单独下载。请保留下列文件的原名和目录。

| 模块 | 随仓库提供的文件 |
| --- | --- |
| 拼多多 | [pdd-anti-sdk.js](packages/pinduoduo/pdd-anti-sdk.js) 和 [pdd-anti-process.js](packages/pinduoduo/pdd-anti-process.js) |
| 电商罗盘 | [compass-anti-sdk.js](packages/compass/compass-anti-sdk.js) |

已有 Git 工作副本的用户可在 `main` 分支执行 `git pull --ff-only` 获取这些文件。更新 SDK 不会替代店铺登录或罗盘授权。

### 准备 SQLCipher

从 [NuGet 下载 SQLitePCLRaw.lib.e_sqlcipher 2.1.11](https://www.nuget.org/packages/SQLitePCLRaw.lib.e_sqlcipher/2.1.11)，将 `.nupkg` 作为 ZIP 打开，取出 `runtimes/win-x64/native/e_sqlcipher.dll`，放在 `native/` 下。按[依赖说明](native/README.md)核对 SHA-256，或直接使用下面的脚本完成这一步。

<details>
<summary><strong>用 PowerShell 自动下载、校验并提取 DLL</strong></summary>

脚本校验 NuGet 包和 DLL，不覆盖已有文件。

~~~powershell
$uri = 'https://api.nuget.org/v3-flatcontainer/sqlitepclraw.lib.e_sqlcipher/2.1.11/sqlitepclraw.lib.e_sqlcipher.2.1.11.nupkg'
$package = Join-Path ([IO.Path]::GetTempPath()) ("omnishop-" + [guid]::NewGuid().ToString('N') + '.nupkg')
$dll = Join-Path $PWD 'native\e_sqlcipher.dll'
$packageHash = '461EF5DD142784B44B22662F853DD5DE7A2D28E9C98E0165F26733D81A355696'
$dllHash = '895C0F5203352446F159D7780021B69B280DEC6347C434C7A643AD6B7D0D883B'

try {
    Invoke-WebRequest -Uri $uri -OutFile $package -ErrorAction Stop
    if ((Get-FileHash -LiteralPath $package).Hash -ne $packageHash) {
        throw 'NuGet 包校验失败，请停止安装。'
    }
    $zip = [IO.Compression.ZipFile]::OpenRead($package)
    try {
        $entry = $zip.GetEntry('runtimes/win-x64/native/e_sqlcipher.dll')
        if (!$entry) { throw '包内缺少 Windows x64 DLL。' }
        $stream = $entry.Open()
        try {
            if ((Get-FileHash -InputStream $stream).Hash -ne $dllHash) {
                throw 'DLL 校验失败，请停止安装。'
            }
        } finally { $stream.Dispose() }
        if (!(Test-Path -LiteralPath $dll)) {
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry, $dll)
        }
    } finally { $zip.Dispose() }
    if ((Get-FileHash -LiteralPath $dll).Hash -ne $dllHash) {
        throw '已有 DLL 与项目要求不符，请检查本地依赖说明。'
    }
    'SQLCipher 已就绪'
} finally {
    if (Test-Path -LiteralPath $package) { Remove-Item -LiteralPath $package }
}
~~~

</details>

### 构建并检查安装

首次构建需要联网。`-Setup` 会准备 Rust GNU 工具链、下载 Rust 和 Node.js 依赖、安装 Chromium，并在根目录生成 `omnishop.exe`。

~~~powershell
pwsh -File .\scripts\dev.ps1 -Setup
~~~

看到 `Ready:` 后，执行以下命令检查安装。它们只读取帮助、本机绑定和查询清单，不会登录或请求店铺数据。

~~~powershell
.\omnishop.exe --help
.\omnishop.exe account list
.\omnishop.exe douyin list
~~~

全新安装还没有绑定账号时，第二条命令会返回以下 JSON。

~~~json
{
  "status": "ok",
  "data": {
    "localOnly": true,
    "accounts": []
  }
}
~~~

最后一条命令应返回 `section_count` 为 `6`、`endpoint_count` 为 `33` 的抖店清单。请保留根目录下的 `packages/`、`node_modules/` 和 `native/`，单独复制 EXE 无法完整运行。

## 第一次查询

以**查询一家抖店昨天的下单总量和售后申请**为例，日期按北京时间计算。将示例店名换成后台显示的完整名称，在同一终端中依次执行。

**第一步，登录并选店。** 按终端提示输入邮箱或手机号，输入时不回显。验证码等操作请在平台官方窗口完成。

~~~powershell
$shop = '示例旗舰店'
.\omnishop.exe account login --platform douyin --shop $shop
~~~

**第二步，确认绑定。** 在 `data.accounts` 中核对店名 `shop`、绑定编号 `binding` 和上次记录的会话状态 `httpHealth`。

~~~powershell
.\omnishop.exe account status --platform douyin
~~~

**第三步，查询数据。** 多个查询项用逗号分隔，整组放在引号里。

~~~powershell
.\omnishop.exe douyin get "orders.daily,aftersales.daily" --shop $shop
~~~

如果有同名店铺，把 `--shop $shop` 换成 `--binding $id`，其中 `$id` 是上一步查到的绑定编号。

## 账号管理

其他平台按需选择一条登录命令。拼多多和旺店通登录时用完整平台名，查询时分别用 `pdd` 和 `wdt`。

~~~powershell
.\omnishop.exe account login --platform pinduoduo
.\omnishop.exe account login --platform kuaishou
.\omnishop.exe account login --platform wangdiantong
~~~

`account list` 和 `account status` 只显示本地记录。要确认平台是否仍认可当前身份，请用 `account check`。本机核验默认有效期为 24 小时，普通查询不会续期，平台也可能提前使会话失效。

~~~powershell
# 从列表中找到目标店铺的 binding
.\omnishop.exe account list
$id = '替换为绑定编号'

# 以抖店为例，只复验身份
.\omnishop.exe account check --platform douyin --binding $id
~~~

如果复验提示登录失效，再执行 `.\omnishop.exe account relogin --platform douyin --binding $id`。其他平台请替换 `douyin`。详见[账号与会话管理](docs/账号与会话改造待办.md)。

<details>
<summary><strong>添加另一家抖店或移除本机绑定</strong></summary>

同一账号管理多家抖店时，可用 `.\omnishop.exe account add-shop --platform douyin --binding $id --next` 选择下一家未绑定的店铺。完成后用 `account list` 核对新增记录。

如需移除绑定，请先核对编号，再单独执行 `.\omnishop.exe account remove --platform douyin --binding $id --confirm`。此操作仅删除本机绑定，不会注销平台账号。

</details>

## 命令示例

[抖店与飞鸽](#抖店与飞鸽) · [电商罗盘](#电商罗盘) · [拼多多](#拼多多) · [快手与快语客服](#快手与快语客服) · [旺店通](#旺店通)

支持多店的 `get` 命令可以用 `--shop` 指定完整店名、用 `--binding` 指定绑定编号，或用 `--all-shops` 查询当前平台已绑定的全部店铺。三种方式选一种。各示例中的店名均为虚构。

### 抖店与飞鸽

~~~powershell
# 查看昨天发货和退货的包裹
.\omnishop.exe douyin get "parcels.daily,parcels.returns" --shop "示例旗舰店"

# 查询所有已绑定抖店的客服日报、个人绩效和质检
.\omnishop.exe feige get "daily,staff,quality" --all-shops

# 查看一家店的前 5 条会话，默认不取消息正文
.\omnishop.exe feige sessions --shop "示例旗舰店" --page-size 5
~~~

查看消息正文时才加 `--with-messages`。聊天内容可能包含个人信息，请限制导出范围。

### 电商罗盘

先完成抖店登录。只有在同意使用该绑定的邮箱密码登录罗盘并接受平台协议时，才执行带 `--confirm` 的命令。

~~~powershell
$id = '替换为抖店绑定编号'
.\omnishop.exe auth compass-login --binding $id --confirm
.\omnishop.exe compass get "trade.overview,experience.trend" --binding $id
~~~

市场板块需要单独配置店铺类目，详见[市场类目配置](docs/罗盘CLI.md#市场类目配置)。搜索或体验分数据尚未发布时，检查 `reason` 和平台最近可用日期。

### 拼多多

`pdd list` 无需登录即可查看本地清单。执行 `pdd get` 前，请先用 `account login --platform pinduoduo` 登录并核验店铺。

~~~powershell
# 列出客服相关查询项
.\omnishop.exe pdd list 客服

# 查询交易、客服质量与个人绩效
.\omnishop.exe pdd get "trade,service,staff" --shop "示例店甲"

# 限制每项业务列表的返回条数
.\omnishop.exe pdd get "orders,returns" --shop "示例店甲" --limit 20
~~~

### 快手与快语客服

验证码在登录或重新登录时由本人完成。查询时遇到 `verification_required` 会停止，不会弹出验证窗口。请按[常见问题](#常见问题)中的步骤重新验证后再查。

~~~powershell
# 查询店铺交易、退款与商品分析
.\omnishop.exe kuaishou get "trade,refunds,products" --shop "示例快手店"

# 查看客服名单与个人考核明细
.\omnishop.exe kuaishou cs staff --shop "示例快手店"
.\omnishop.exe kuaishou cs examine --shop "示例快手店" --page 1 --page-size 10

# 查询客服销售明细的第 2 页
.\omnishop.exe kuaishou cs sale --shop "示例快手店" --page 2 --page-size 10
~~~

快语还支持 `core`、`core-trend`、`efficiency`、`realtime`、`consult` 和 `task`。`realtime` 查询当天实时数据。`examine` 和 `sale` 只返回请求的页，汇总个人数据时请排除 `seller: true` 的店铺行。可以用 `staff` 返回的 `staffId` 筛选销售记录。`--staff-id` 只筛选 `sale` 的明细，顶部卡片仍为店铺口径。

### 旺店通

~~~powershell
# 查看仓库，按商家编码或条码查询库存
.\omnishop.exe wdt warehouses
.\omnishop.exe wdt stock --keyword "DEMO-SKU-001" --page 1 --page-size 20

# 查询销售概览和分店明细
.\omnishop.exe wdt sales-analysis --part overview
.\omnishop.exe wdt sales-analysis --part detail --page 1 --page-size 20
~~~

只有一个企业绑定时可以省略编号。多企业使用 `--binding` 选择企业，销售分析里的 `--shop-id` 用来筛选企业内的店铺。

## 读取结果

**直接在 PowerShell 中使用 JSON。** 下面的命令只读取本机查询目录，适合验证脚本能否正确解析输出。

~~~powershell
$result = .\omnishop.exe douyin list | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw $result.error.message }
$result.data.sections | Select-Object name, key
~~~

**导出到文件。** 支持 `--output` 的命令可将结果另存为 UTF-8 JSON。目录需要已存在，已有文件不会被覆盖。

~~~powershell
$out = Join-Path $HOME ("feige-" + (Get-Date -Format 'yyyyMMdd-HHmmss') + ".json")
.\omnishop.exe feige get "daily,staff" --all-shops --output $out
~~~

| 退出码 | 常见状态 | 脚本如何处理 |
| --- | --- | --- |
| `0` | `ok` | 读取 `data`，并检查当前模块的业务状态 |
| `1` | `error` | 查看 `error.code`、`error.message` 或店铺的 `reason` |
| `2` | `partial` | 只使用已核验的结果，检查缺失的店铺与指标 |
| `64` | 参数错误 | 用对应子命令的 `--help` 核对参数 |

> [!TIP]
> 接入脚本时，快语客服还应检查 `data.verified` 和 `data.complete`，旺店通应检查对应返回体的 `ok`。分页结果需结合 `total`、`pageNum` 或 `truncated` 判断是否取全。缺失值不能当作零。

## 旧版升级

如果已经在根目录使用 `omnishop.exe`，且账号保存在 `data/`，更新源码后重新构建即可。依赖有变化时请加 `-Setup`，已有账号无需搬动。

如果旧版账号放在 `item223-http/r2/standard/`，建议在同一台电脑上用原 Windows 用户迁移。

1. 关闭旧程序和登录窗口，备份旧运行目录。将新版安装在独立目录，按[安装教程](#安装教程)构建。
2. 从旧运行目录中找出已有的账号档案文件夹，按下表**整目录复制**到新版 `data/` 下。保留文件名和访问权限，不要只复制数据库文件，也不要复制整个旧运行目录。
3. 在新版根目录执行 `.\omnishop.exe account list`，核对店名和绑定编号。需要复验时按[账号管理](#账号管理)操作。确认可用前请保留原备份。

| 原有账号 | 旧运行目录下的文件夹 | 新版位置 |
| --- | --- | --- |
| 抖店、飞鸽、罗盘 | `douyin-user-v1/` | `data/douyin-user-v1/` |
| 拼多多 | `pdd-user-v1/` | `data/pdd-user-v1/` |
| 快手 | `kuaishou-user-v1/` | `data/kuaishou-user-v1/` |
| 旺店通 | `wdt-user-v1/` | `data/wdt-user-v1/` |

> [!WARNING]
> 新版已有同名账号目录时，请勿覆盖或混合文件。保留现有目录，用登录命令补绑缺少的账号。换机或更换 Windows 用户后，原账号库可能无法解密，建议重新登录。

## 常见问题

| 遇到的情况 | 建议操作 |
| --- | --- |
| 找不到 `omnishop.exe` | 确认在项目根目录运行，并检查构建是否输出 `Ready:`。请保留 `packages/` 和 `native/`。 |
| `Missing SQLCipher` 或 `SQLCipher verification failed` | 重新核对 DLL 的位置、架构和 SHA-256，参见[依赖说明](native/README.md)。 |
| `session_ttl_expired` 或 `login_required` | 用 `account check` 复验对应绑定，必要时使用 `account relogin`。 |
| `verification_required` | 停止查询，手动完成平台验证。快手使用 `account relogin --platform kuaishou --binding 绑定编号`。 |
| `wrong_shop` 或 `identity_mismatch` | 检查店名和绑定编号，重新确认登录的店铺或企业，丢弃不匹配的结果。 |
| `anti_content_unavailable` 或 `compass_sdk_unavailable` | 检查[平台 SDK](#平台-sdk) 文件是否齐全、路径是否正确。若使用旧版源码，请更新后重试。 |
| `--date` 被拒绝 | 多数日报默认按北京时间昨天查询。抖店、飞鸽报表及罗盘的 `get` 只支持昨天，历史会话和其他模块请查看各自的 `--help`。 |

## 项目结构

Rust 负责命令解析、账号管理和平台调用。Node.js 模块按平台组织，登录与业务查询分开执行。程序根据可执行文件的位置定位运行目录。

~~~text
OmniShop-CLI-Open/
├── Cargo.toml             Rust 工程入口
├── package.json           Node.js 依赖与测试命令
├── src/
│   ├── main.rs            CLI 入口
│   ├── args.rs            命令与参数解析
│   ├── auth/              账号绑定、身份核验与会话管理
│   ├── platforms/         平台查询与结果处理
│   └── runtime.rs         定位项目和账号目录
├── packages/
│   ├── douyin/            抖店工作台
│   ├── compass/           电商罗盘
│   ├── feige/             飞鸽客服
│   ├── pinduoduo/         拼多多
│   ├── kuaishou/          快手小店与快语客服
│   ├── wangdiantong/      旺店通 ERP
│   └── shared/            跨平台共用模块
├── native/                SQLCipher 依赖说明与本机 DLL
├── scripts/dev.ps1        安装、构建和测试
├── tests/                 Node.js 测试与 CLI 进程测试
└── docs/                  平台用法、接口清单和指标说明
~~~

构建和运行时还会在本机生成 `omnishop.exe`、`node_modules/`、`target/` 和 `data/`。**`data/` 存放账号和会话，清理编译缓存时请保留它。** 这些文件和目录均不提交到 Git。

## 参与开发

在已完成 `-Setup` 的项目根目录，按需选择命令。只修改源码时可以离线重新构建。

~~~powershell
# 重新构建根目录的 omnishop.exe
pwsh -File .\scripts\dev.ps1

# 检查独立 HTTP 查询和拼多多模块
node --test tests/http-only.test.mjs tests/pdd.test.mjs tests/pdd-wire.test.mjs

# 运行所有 Node.js 测试
npm.cmd test

# 重新构建，运行 Node.js、Rust、控制台和进程测试
pwsh -File .\scripts\dev.ps1 -Test
~~~

完整 Node.js 测试会用 Chrome 和 Chromium 模拟登录。`-Test` 还需要支持 `sqlite3` 和 `ctypes` 的 Python 3。如果 `python.exe` 不在 PATH 中，可用 `-Python` 指定解释器的完整路径。

离线测试使用模拟数据，不能证明真实店铺已有权限或平台接口当前可用。[提交问题](https://github.com/JC0v0/OmniShop-CLI-Open/issues)时请附上脱敏命令、退出码、错误码和预期结果，移除真实店名、账号 ID、会话、订单号及聊天内容。

## 许可证

本项目自有代码采用 [Apache License 2.0](LICENSE)（`Apache-2.0`），版权归属见 [NOTICE](NOTICE)。第三方平台 SDK 的权利归各自权利人所有，使用和再分发请遵守相应平台的授权条款。
