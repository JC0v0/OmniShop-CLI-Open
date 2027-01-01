# <a name="omnishop-cli"></a>![OmniShop CLI](docs/assets/omnishop-cli.svg)

<div align="center">

**让 AI 帮你批量查店，不用再逐个打开后台。**<br>
OmniShop CLI 是一款开源电商命令行工具，支持多店铺批量管理和跨平台数据查询。

<table align="center">
  <tr>
    <th align="center" width="170">已支持<br><sub>查看命令</sub></th>
    <td align="center" width="108"><a href="#抖店与飞鸽"><img src="docs/assets/platforms/douyin.png" width="32" height="32" alt="抖店"><br><strong>抖店</strong></a></td>
    <td align="center" width="170"><a href="#拼多多"><img src="docs/assets/platforms/pinduoduo.png" width="32" height="32" alt="拼多多"><br><strong>拼多多</strong></a></td>
    <td align="center" width="108"><a href="#快手与快语客服"><img src="docs/assets/platforms/kuaishou.png" width="32" height="32" alt="快手小店"><br><strong>快手</strong></a></td>
    <td align="center" width="170"><a href="#旺店通"><img src="docs/assets/platforms/wangdiantong.png" width="32" height="32" alt="旺店通 ERP"><br><strong>旺店通</strong></a></td>
  </tr>
  <tr>
    <th align="center">计划中<br><sub>尚未接入</sub></th>
    <td align="center"><img src="docs/assets/platforms/taobao.png" width="32" height="32" alt="淘宝"><br>淘宝</td>
    <td align="center"><img src="docs/assets/platforms/tmall.png" width="32" height="32" alt="天猫"><br>天猫</td>
    <td align="center"><img src="docs/assets/platforms/jd.png" width="32" height="32" alt="京东"><br>京东</td>
    <td align="center"><img src="docs/assets/platforms/xiaohongshu.png" width="32" height="32" alt="小红书"><br>小红书</td>
  </tr>
</table>

**[观看演示](#产品演示)** · 1 分 20 秒

**[让 AI 一键安装](#让-ai-一键安装)** · **[Agent Skill](.agents/skills/omnishop-cli/SKILL.md)** · **[AI 调用指南](docs/助手调用.md)** · **[平台与功能](#平台与功能)**<br>
[安装教程](#安装教程) · [第一次查询](#第一次查询) · [账号管理](#账号管理) · [命令示例](#命令示例) · [读取结果](#读取结果) · [常见问题](#常见问题)<br>
[旧版升级](#旧版升级) · [项目结构](#项目结构) · [参与开发](#参与开发) · [许可证](#许可证)

</div>

## 让 AI 一键安装

把下面这句话复制给**能在你电脑上运行命令的 AI 助手**，让它帮你装好工具、找到店铺。

```text
请打开 OmniShop CLI 项目（本机没有就从 https://github.com/JC0v0/OmniShop-CLI-Open 克隆），按 .agents/skills/omnishop-cli/SKILL.md 安装并验证 CLI 和 Skill，列出已绑定店铺，未绑定时引导我在本机登录选店，再按我的需求批量查询并用中文汇总。
```

首次登录、选店和安全验证由你本人在本机完成。之后说清楚**查哪些平台、哪些店、什么时间、哪些指标**，AI 就能分平台批量查询，按店汇总，并标出没查全的项目。请勿把密码或验证码发给 AI。

## 核心优势

**AI 直接调用**<br>
用自然语言告诉 AI 你想查什么。能在本机运行命令的 AI 助手可以直接调用 OmniShop CLI，帮你查询、汇总和对比各店数据。你不用记命令，也不用手动导表、截图或粘贴数据。

**多平台、多店铺统一管理**<br>
在同一个工具里管理抖店、拼多多、快手小店和旺店通账号。绑定后可集中查看登录状态，按平台、店名或绑定编号选择查询范围，无需来回切换账号。

**多店后台数据批量查询**<br>
查询条件只需设一次，就能批量读取同一平台下多家店铺的数据。结果和查询状态按店铺列出，哪家没查全就跟进哪家，省去逐店打开后台、重复筛选和人工排查的步骤。

## 产品演示

**让 AI 帮你看懂每一家店的生意** · 1 分 20 秒 · 使用模拟数据

看 AI 如何批量查询 3 个平台的 8 家店铺，对比销售表现、分析售后原因、归纳差评里的常见问题，并在授权后抽查客服对话，整理成一份经营日报。

https://github.com/user-attachments/assets/ec850871-bd38-411d-b422-b6e09cadbbcc

## 平台与功能

目前支持 **4 个平台、6 个业务入口**，可在 Windows、macOS 和 Linux 上运行。

- **只读查询**　只读取授权范围内的数据，不发送消息、不修改订单、不执行退款或开票。
- **本机管理**　账号和会话保存在本机。浏览器只用于登录、选店和身份复验。日常查询使用独立 HTTP，遇到验证要求时会停止并返回原因。
- **结构化输出**　AI 助手、PowerShell 和其他程序都可以直接[读取 JSON 结果](#读取结果)。也可以独立使用命令行，无需接入 AI。

首次运行 `account add` 可按数字选平台。指定 `--platform` 时使用表中的登录平台名。点击模块名称可查看参数和指标口径。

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

> [!IMPORTANT]
> 仓库已包含拼多多和电商罗盘的[平台 SDK](#平台-sdk)。首次运行[安装脚本](#构建并检查安装)会从 [GitHub Releases](https://github.com/JC0v0/OmniShop-CLI-Open/releases/tag/sqlcipher-4.22.0-r1) 下载并校验 SQLCipher 4.22.0。

### 准备环境

三个系统都需要 Git、[Rust 稳定版](https://rustup.rs/) 和 [Node.js 24 或更新版本](https://nodejs.org/en/download)（含 npm）。旧版用户请先看[旧版升级](#旧版升级)。

| 系统 | 支持的 CPU | 其他构建依赖 |
| --- | --- | --- |
| Windows | x64 | [PowerShell 7](https://learn.microsoft.com/zh-cn/powershell/scripting/install/installing-powershell-on-windows)、Rustup，脚本会准备 GNU 工具链 |
| macOS | Apple 芯片、Intel | Xcode Command Line Tools、Bash、curl、shasum |
| Linux | x64、ARM64 | glibc、Bash、curl、sha256sum、C 编译器、pkg-config 和 OpenSSL 开发包。Ubuntu 上可安装 `build-essential pkg-config libssl-dev` |

登录时需要图形桌面。抖店和罗盘使用安装脚本下载的 Chromium。拼多多、快手、旺店通需要 [Google Chrome](https://www.google.com/chrome/)。缺少对应架构的浏览器或桌面组件时，相关登录功能受限。

### 构建并检查安装

首次安装需要联网。选用与当前系统对应的一组命令。看到 `Ready:` 后，最后三条命令可检查帮助、本机绑定和查询清单，均无需登录。

**Windows · PowerShell 7**

~~~powershell
git clone https://github.com/JC0v0/OmniShop-CLI-Open.git
Set-Location .\OmniShop-CLI-Open
pwsh -File .\scripts\dev.ps1 -Setup
.\omnishop.exe --help
.\omnishop.exe account list
.\omnishop.exe douyin list
~~~

**macOS 和 Linux · 终端**

~~~bash
git clone https://github.com/JC0v0/OmniShop-CLI-Open.git
cd OmniShop-CLI-Open
bash scripts/dev.sh --setup
./omnishop --help
./omnishop account list
./omnishop douyin list
~~~

[GitHub Actions](.github/workflows/sqlcipher.yml) 从固定版本的源码构建 SQLCipher。脚本按系统和 CPU 下载对应的动态库，使用[仓库内的 SHA-256 清单](native/SHA256SUMS) 校验。已有匹配文件会直接复用。网络受限时参见[离线安装](native/README.md)。

全新安装还没有绑定账号时，`account list` 会返回以下 JSON。

~~~json
{
  "status": "ok",
  "data": {
    "localOnly": true,
    "accounts": []
  }
}
~~~

最后一条命令应返回 `section_count` 为 `6`、`endpoint_count` 为 `33` 的抖店清单。请保留根目录下的 `packages/`、`node_modules/` 和 `native/`，单独复制可执行文件无法完整运行。

### 平台 SDK

拼多多和电商罗盘的 SDK 随源码提供，无需单独下载。请保留下列文件的原名和目录。

| 模块 | 随仓库提供的文件 |
| --- | --- |
| 拼多多 | [pdd-anti-sdk.js](packages/pinduoduo/pdd-anti-sdk.js) 和 [pdd-anti-process.js](packages/pinduoduo/pdd-anti-process.js) |
| 电商罗盘 | [compass-anti-sdk.js](packages/compass/compass-anti-sdk.js) |

已有 Git 工作副本的用户可在 `main` 分支执行 `git pull --ff-only` 获取这些文件。更新 SDK 不会替代店铺登录或罗盘授权。

## 第一次查询

先绑定账号，再选择要查询的店铺和数据。**登录前不用知道店名。** 以下命令使用抖店，查询时请把“示例旗舰店”换成绑定后显示的完整店名。

### 1. 添加店铺

| 终端 | 打开添加向导 | 直接添加抖店 |
| --- | --- | --- |
| Windows PowerShell | `.\omnishop.exe account add` | `.\omnishop.exe account add --platform douyin` |
| macOS / Linux | `./omnishop account add` | `./omnishop account add --platform douyin` |

1. **选择平台**。在向导里按数字选平台，或输入中文平台名。指定了 `--platform` 就会跳过这一步。
2. **登录并验证**。账号输入时可见。密码默认显示为星号，按 <kbd>F2</kbd> 可显示或隐藏，回车确认或按 <kbd>Esc</kbd> 取消后会清空输入行。抖店也支持手机号和短信登录。请在官网窗口完成平台要求的扫码、短信或安全验证。
3. **选择店铺或企业**。首次绑定时，只要官网显示选择页面，即使只列出一家，也请亲自选择并确认。旺店通选择企业。平台直接进入后台时，无需再操作。
4. **核对绑定结果**。等终端显示店铺或企业名称和核验结果。部分平台会自动关闭并重开登录窗口，核对身份后才保存。日常查询复用这份绑定，无需再次选店。

> [!NOTE]
> **Windows** 使用当前用户的 DPAPI 保护密钥。
>
> **macOS 和 Linux** 首次为每个平台建库时，另需设置 16 至 512 字节的本地库口令。要用一条命令读取多个平台，各库需使用同一个独立口令。请勿使用平台登录密码。**程序不会保存本地库口令，遗失后无法恢复。**
>
> 更换操作系统后，请重新绑定账号。

### 2. 确认绑定并查询

**Windows PowerShell**

~~~powershell
.\omnishop.exe account status --platform douyin
.\omnishop.exe douyin get "orders.daily,aftersales.daily" --shop "示例旗舰店"
~~~

**macOS 和 Linux**

~~~bash
./omnishop account status --platform douyin
./omnishop douyin get "orders.daily,aftersales.daily" --shop "示例旗舰店"
~~~

- **确认店铺**　查看第一条命令返回的 `data.accounts`，核对店名 `shop`、绑定编号 `binding` 和上次记录的会话状态 `httpHealth`。遇到同名店铺，请用 `--binding` 和完整编号代替 `--shop`。
- **查询日报**　第二条命令按北京时间查询。多个查询项用逗号分隔，整组放在引号里。

## 账号管理

**新增用 `account add`，已有绑定用 `account manage`。** 以下示例使用 PowerShell，macOS 和 Linux 将 `.\omnishop.exe` 换成 `./omnishop` 即可。

~~~powershell
.\omnishop.exe account manage
~~~

按平台和序号选择已有记录，可通过脱敏账号和 `#` 后的短标记区分同名绑定。菜单中按 `b` 返回，按 `q` 退出。

| 想做什么 | 如何操作 |
| --- | --- |
| 确认原会话还可用 | 选 1 复验，只核对身份。抖店会同时检查已授权的罗盘。 |
| 原会话失效 | 选 2 重登。程序按已绑定的店铺或企业恢复，身份不一致时停止，不覆盖原绑定。平台仍可能要求本人验证。 |
| 同一抖店账号再加一家店 | 选原店，再选 3。到官网手动选择新店，核验成功后另存绑定。 |
| 为拼多多旧登记建立独立登录 | 选择标有“旧登记”的店，再选 2。原登记保留。 |
| 查看本机状态 | `account list` 和 `account status` 只读本机记录。默认核验有效期为 24 小时，普通查询不续期。 |

旺店通按企业保存核验后的会话，不保存密码。飞鸽复用抖店登录，电商罗盘需[单独授权](#电商罗盘)。其他会话规则见[账号与会话管理](docs/账号与会话改造待办.md)。

<details>
<summary><strong>直接调用、脚本输出和移除绑定</strong></summary>

~~~powershell
# 选择需要的命令单独运行
.\omnishop.exe account login --platform pdd
.\omnishop.exe account check --platform 拼多多 --shop "示例旗舰店"
.\omnishop.exe account relogin --platform ks --shop "示例小店"
.\omnishop.exe account list
~~~

平台也可写 `douyin`、`pinduoduo`、`kuaishou`、`wangdiantong`，或简写 `pdd`、`ks`、`wdt`。直接登录时，旧命令里的 `--shop` 仅用于核对最终身份。抖店旧参数 `--next` 仍可使用，选店改由本人完成。

`account add` 和 `account manage` 需要交互终端。直接调用 `account login --platform …`、`account check` 或 `account relogin` 时，标准输出仍为 JSON，`--quiet` 可关闭进度提示。平台要求的人工操作仍需本人完成。不要把密码、验证码或会话内容写入命令参数。

移除前请用 `account list` 核对完整绑定编号，短标记不能代替它。确认后单独运行 `.\omnishop.exe account remove --platform douyin --binding 完整绑定编号 --confirm`，只删除本机绑定，不注销平台账号。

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

`pdd list` 无需登录即可查看本地清单。执行 `pdd get` 前，请先用 `account add --platform pdd` 登录并在官网选店。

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

快语还支持 `core`、`core-trend`、`efficiency`、`realtime`、`consult` 和 `task`。其中 `realtime` 查询当天实时数据。

- **分页与汇总**　`examine` 和 `sale` 只返回请求的页。汇总个人数据时请排除 `seller: true` 的店铺行。
- **按客服筛选**　将 `staff` 返回的 `staffId` 传给 `--staff-id`。该参数只筛选 `sale` 的明细，顶部卡片仍为店铺口径。

### 旺店通

首次添加时依次输入**卖家账号（主账号）**、**用户账号（登录名或手机号）**和**用户密码**。两个账号输入时可见，密码默认显示星号，按 <kbd>F2</kbd> 可切换显示。请在官网完成验证和企业选择。若登录按钮不可用，按终端提示手动完成登录。程序只保存核验后的企业会话。

~~~powershell
.\omnishop.exe account add --platform wdt
.\omnishop.exe wdt warehouses

# 示例编码为虚构数据，使用时替换为你的商家编码
.\omnishop.exe wdt stock --goods-keyword "DEMO-SKU-001" --goods-exact

# 查询可用库存不超过 100 的规格，按库存升序排列
.\omnishop.exe wdt stock --stock-condition available_lte --stock-value 100 --sort stock_asc --fields warehouseName,skuNo,availableNum

# 查询销售概览和分店明细
.\omnishop.exe wdt sales-analysis --part overview
.\omnishop.exe wdt sales-analysis --part detail --page 1 --page-size 20
~~~

- **企业与店铺**　只有一个企业绑定时可以省略编号。多企业使用 `--binding` 选择企业，销售分析里的 `--shop-id` 用来筛选企业内的店铺。
- **库存筛选**　支持按仓库、条码、货品、规格、供应商和库存阈值等条件查找。`--keyword` 用于模糊匹配规格名称，查条码用 `--barcode`。
- **字段与分页**　`--fields` 只筛选 `data.items`，完整分页响应仍在 `data.page`。`data.totalPages` 按 `--filter-json` 合并后的 `pageSize` 计算。接口报错或数据结构异常时命令以非零状态退出。详见[旺店通库存筛选与返回字段](docs/旺店通CLI.md#库存筛选)。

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

Windows 根目录已有 `omnishop.exe` 和 `data/` 时，先关闭 CLI，备份 `data/`，再更新源码并运行 `pwsh -File .\scripts\dev.ps1 -Setup`。从 4.5.2 升级时，原 DLL 会备份为 `native/e_sqlcipher-4.5.2.dll`。安装脚本不会改写账号库。升级与回退详见[驱动说明](native/README.md)。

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
| 找不到 `omnishop.exe` 或 `./omnishop` | 确认在项目根目录运行，并检查构建是否输出 `Ready:`。请保留 `packages/` 和 `native/`。 |
| `Missing SQLCipher` | 重新运行[对应系统的安装命令](#构建并检查安装)，或按[离线说明](native/README.md)准备动态库。 |
| `SQLCipher upgrade required` | 关闭 CLI，运行 `pwsh -File .\scripts\dev.ps1 -Setup` 升级旧驱动。 |
| `SQLCipher verification failed` | 核对[动态库的 SHA-256](native/SHA256SUMS)。如果原文件不匹配，将它移出 `native/` 备份后重新安装。 |
| `session_ttl_expired` 或 `login_required` | 进入 `account manage` 选择原绑定，先复验，必要时重新登录。 |
| `verification_required` | 停止查询，手动完成平台验证。快手使用 `account relogin --platform kuaishou --binding 绑定编号`。 |
| `wrong_shop` 或 `identity_mismatch` | 检查店名和绑定编号，重新确认登录的店铺或企业，丢弃不匹配的结果。 |
| `anti_content_unavailable` 或 `compass_sdk_unavailable` | 检查[平台 SDK](#平台-sdk) 文件是否齐全、路径是否正确。若使用旧版源码，请更新后重试。 |
| `--date` 被拒绝 | 多数日报默认按北京时间昨天查询。抖店、飞鸽报表及罗盘的 `get` 只支持昨天，历史会话和其他模块请查看各自的 `--help`。 |

## 项目结构

Rust 负责命令解析、账号管理和平台调用。Node.js 模块按平台组织，登录与业务查询分开执行。程序根据可执行文件的位置定位运行目录。

~~~text
OmniShop-CLI-Open/
├── .agents/skills/omnishop-cli/  Agent 调用流程、安装指引和分平台查询说明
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
├── native/                SQLCipher 说明、固定校验值与本机动态库
├── scripts/               dev.ps1（Windows）与 dev.sh（macOS、Linux）
├── tests/                 Node.js 测试与 CLI 进程测试
└── docs/                  平台用法、接口清单和指标说明
~~~

构建和运行时还会在本机生成 `omnishop.exe` 或 `omnishop`、`node_modules/`、`target/` 和 `data/`。**`data/` 存放账号和会话，清理编译缓存时请保留它。** 这些文件和目录均不提交到 Git。

## 参与开发

在完成安装的项目根目录，按需选择命令。macOS 和 Linux 运行 `bash scripts/dev.sh` 离线构建，`bash scripts/dev.sh --test` 执行 Rust 和 SQLCipher 测试（需要 Python 3）。[跨平台测试工作流](.github/workflows/cli.yml) 还会检查 CLI 入口和核心 HTTP 测试。Windows 使用以下命令。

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

<details>
<summary>平台图标来源</summary>

平台名称和图标仅用于说明接入状态，相关权利归各自权利人所有。

- 已支持 · [抖店](https://fxg.jinritemai.com/) · [拼多多](https://mms.pinduoduo.com/login/) · [快手小店](https://s.kwaixiaodian.com/) · [旺店通](https://www.wangdian.cn/)
- 计划支持 · [淘宝](https://www.taobao.com/) · [天猫](https://www.tmall.com/) · [京东](https://www.jd.com/) · [小红书](https://www.xiaohongshu.com/)

</details>
