# ![OmniShop CLI](docs/assets/omnishop-cli.svg)

**用一套 Windows 命令行查询抖店、拼多多、快手和旺店通。** 你可以查昨天的订单与售后、按客服查看接待和销售数据，或用商品编码查库存。结果以 JSON 返回，可直接交给 PowerShell、脚本或其他程序处理。

[平台与功能](#平台与功能) · [安装教程](#安装教程) · [第一次查询](#第一次查询) · [命令示例](#命令示例) · [读取结果](#读取结果) · [常见问题](#常见问题) · [参与开发](#参与开发)

- **按需查询**　只读取授权范围内的业务数据，不发消息、改订单、退款或开票。
- **多账号管理**　账号绑定和登录会话保存在本机，可按完整店名或绑定编号选择店铺。
- **独立 HTTP**　登录、选店和复验时可能打开浏览器。业务查询不打开页面，遇到验证要求会停止并返回原因。

> [!IMPORTANT]
> **开源版不包含平台 SDK 和预编译 DLL。** 构建前需准备 SQLCipher。缺少平台 SDK 时，拼多多的登录核验和业务查询、罗盘中依赖该 SDK 的查询会受限。可以先用 `account list` 和各模块的 `list` 命令检查安装，均无需登录。

## 平台与功能

四个平台对应六个命令入口。点击模块名称可查看完整参数和指标口径。

| 平台与文档 | 命令 | 可以查询什么 |
| --- | --- | --- |
| [抖店工作台](docs/抖店工作台CLI.md) | `douyin` | 订单、包裹、售后、评价、发票、飞鸽，6 个板块共 33 项 |
| [电商罗盘](docs/罗盘CLI.md) | `compass` | 交易、直播、短视频、商品卡、搜索、商品、营销、体验、人群、市场，10 个板块共 26 项 |
| [飞鸽客服](docs/飞鸽CLI.md) | `feige` | 客服日报、个人绩效、质检、考试、工单等 20 项报表，另有会话列表与详情 |
| [拼多多](docs/拼多多CLI.md) | `pdd` | 交易、售后质量、体验分、客服、商品、订单、包裹、发票等 17 项，另有聊天与发票详情 |
| [快手小店与快语客服](docs/登录与快手CLI.md) | `kuaishou` | 10 项店铺查询，另有客服接待、效率、考核、销售、咨询及任务单等 9 个视图 |
| [旺店通 ERP](docs/旺店通CLI.md) | `wdt` | 仓库、库存、订单、货品、规格、组合装、入库、出库、调拨、台账、物流、销售分析 |

飞鸽的 20 项报表已经包含在抖店工作台的 33 项中。**飞鸽复用抖店登录，罗盘需要单独授权。** 旺店通按企业绑定，一家企业下可以有多家店铺。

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

以下命令在 **Windows x64 的 PowerShell 7** 中执行。首次构建需要联网。安装完成后请保留项目目录结构，根目录的 `omnishop.exe` 会调用 `packages/` 下的 Node.js 模块。

### 1. 准备环境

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

### 2. 获取源码

~~~powershell
git clone https://github.com/JC0v0/OmniShop-CLI-Open.git
Set-Location .\OmniShop-CLI-Open
~~~

后续命令均从项目根目录运行。

### 3. 准备 SQLCipher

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

### 4. 构建并检查安装

~~~powershell
pwsh -File .\scripts\dev.ps1 -Setup
~~~

看到 `Ready:` 后，运行以下两条命令。以后只改了源码时，用 `pwsh -File .\scripts\dev.ps1` 重新构建即可。

~~~powershell
.\omnishop.exe --help
.\omnishop.exe account list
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

## 第一次查询

以**查询一家抖店昨天的订单和售后**为例。将示例店名换成后台显示的完整名称，在同一终端中依次执行。

**第一步，登录并选店。** 按终端提示输入邮箱或手机号，输入时不回显。验证码等操作请在平台官方窗口完成。

~~~powershell
$shop = '示例旗舰店'
.\omnishop.exe account login --platform douyin --shop $shop
~~~

**第二步，确认绑定。** 查看 `data.accounts` 中的 `shop`、`binding` 和 `httpHealth`。同名店铺建议使用绑定编号。

~~~powershell
.\omnishop.exe account status --platform douyin
~~~

**第三步，查询数据。** 多个查询项用逗号分隔，整组放在引号里。

~~~powershell
.\omnishop.exe douyin get "orders.daily,aftersales.daily" --shop $shop
~~~

其他平台从下面选择一条登录命令，按提示完成绑定即可。

~~~powershell
.\omnishop.exe account login --platform pinduoduo
.\omnishop.exe account login --platform kuaishou
.\omnishop.exe account login --platform wangdiantong
~~~

<details>
<summary><strong>管理账号、复验登录和移除绑定</strong></summary>

用 `account list` 查看所有平台的绑定。将下面的 `$id` 换成对应记录的 `binding`，并将 `douyin` 改成实际平台。账号管理使用 `pinduoduo` 和 `wangdiantong`，业务命令使用 `pdd` 和 `wdt`。

~~~powershell
$id = '替换为绑定编号'
.\omnishop.exe account check --platform douyin --binding $id
.\omnishop.exe account relogin --platform douyin --binding $id
~~~

本机会话默认有效期为 24 小时，平台也可能提前使其失效。到期后先复验，登录失效时再重登。普通查询不延长有效期。详见[账号与会话管理](docs/账号与会话改造待办.md)。

如需删除本机绑定，先核对编号，再单独执行 `.\omnishop.exe account remove --platform douyin --binding $id --confirm`。此操作不会注销平台账号。

</details>

## 命令示例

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

~~~powershell
# 列出客服相关查询项
.\omnishop.exe pdd list 客服

# 查询交易、客服质量与个人绩效
.\omnishop.exe pdd get "trade,service,staff" --shop "示例店甲"

# 限制每项业务列表的返回条数
.\omnishop.exe pdd get "orders,returns" --shop "示例店甲" --limit 20
~~~

### 快手与快语客服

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

## 常见问题

| 遇到的情况 | 建议操作 |
| --- | --- |
| 找不到 `omnishop.exe` | 确认在项目根目录运行，并检查构建是否输出 `Ready:`。请保留 `packages/` 和 `native/`。 |
| `Missing SQLCipher` 或 `SQLCipher verification failed` | 重新核对 DLL 的位置、架构和 SHA-256，参见[依赖说明](native/README.md)。 |
| `session_ttl_expired` 或 `login_required` | 用 `account check` 复验对应绑定，必要时使用 `account relogin`。 |
| `verification_required` | 停止查询，手动完成平台验证。快手使用 `kuaishou relogin --binding 绑定编号`。 |
| `wrong_shop` 或 `identity_mismatch` | 检查店名和绑定编号，重新确认登录的店铺或企业，丢弃不匹配的结果。 |
| `anti_content_unavailable` 或 `compass_sdk_unavailable` | 对应平台依赖不可用。重新登录无法补齐缺失的 SDK。 |
| `--date` 被拒绝 | 多数日报默认按北京时间昨天查询。抖店、飞鸽报表及罗盘的 `get` 只支持昨天，历史会话和其他模块请查看各自的 `--help`。 |

## 项目结构

| 路径 | 用途 |
| --- | --- |
| `src/` | Rust 主程序、命令解析、账号管理及平台模块 |
| `packages/` | 抖店、罗盘、飞鸽、拼多多、快手、旺店通及共享 Node.js 模块 |
| `native/` | SQLCipher 原生依赖 |
| `scripts/` | 安装、构建与测试脚本 |
| `tests/` | Node.js 离线测试及 CLI 进程测试，Rust 单元测试随源码存放 |
| `docs/` | 平台命令和使用说明 |

运行时从项目根目录加载模块。`data/` 保存本机账号和会话，`target/` 存放编译缓存和诊断日志，两者均不提交。

从旧版升级时，先关闭旧程序和登录窗口，备份原运行目录。将各平台的账号档案目录整体移到新版本的 `data/` 下，保留目录名和文件权限，不要覆盖已有绑定。使用原 Windows 用户运行 `.\omnishop.exe account list` 核对绑定。

## 参与开发

反馈问题时，请附上脱敏命令、退出码、错误码和预期结果，移除真实店名、账号 ID、会话、订单号及聊天内容。

~~~powershell
# 已安装依赖后，运行核心离线测试
node --test tests/http-only.test.mjs tests/pdd.test.mjs tests/pdd-wire.test.mjs

# 完整本地检查另需可运行的 Python 3
pwsh -File .\scripts\dev.ps1 -Test
~~~

离线测试使用模拟数据，不能证明真实店铺已有权限或平台接口当前可用。请将业务导出和账号资料保存在版本控制之外。

[业务接口清单](docs/电商CLI业务接口清单.csv) · [提交问题](https://github.com/JC0v0/OmniShop-CLI-Open/issues)

## 许可证

本项目采用 [Apache License 2.0](LICENSE)（`Apache-2.0`），版权归属见 [NOTICE](NOTICE)。
