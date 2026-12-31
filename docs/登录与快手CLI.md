# 平台登录与查询

在交互终端运行 `omnishop account add` 添加店铺，运行 `omnishop account manage` 管理原有登录。详见[账号管理](../README.md#账号管理)。菜单显示本机状态，复验和重登需要本人选择。业务查询不会代为登录。

## 独立 HTTP 查询

浏览器仅用于登录、选店或复验。业务入口从本机加密库读取对应店铺的会话，独立请求接口。已移除页面采集和页面比较模式。

### 快手小店登录与查询

运行 `.\omnishop.exe account login --platform kuaishou`，在终端输入账号和密码。首次选店和安全验证在官方窗口完成，恢复登录时按已绑定身份核对。

```powershell
.\omnishop.exe kuaishou list
.\omnishop.exe kuaishou shops
.\omnishop.exe kuaishou check --binding 绑定编号
.\omnishop.exe kuaishou relogin --binding 绑定编号
.\omnishop.exe kuaishou get "trade,refunds,orders,aftersales,returns,goods,trend,refundTrend,products" --shop "快手店铺全名"
.\omnishop.exe kuaishou get packages --shop "快手店铺全名" --date YYYY-MM-DD
.\omnishop.exe kuaishou get compass --shop "快手店铺全名" --date YYYY-MM-DD
```

`trade` 与 `refunds` 使用同一日的全店卡片，`refunds` 明确返回 `refundBasis=refund-day`。`products` 按固定 `shopId`、日期范围和每页 10 条分页读取，最多读取 50 页。`orders` 按 `orderCreateTime` 查询所选日下单；`aftersales` 与 `returns` 按 `applyTimeRange` 共用售后分页，`returns` 只统计 `handlingWayDesc` 含“退货退款”的申请；`goods` 分页读取当前在售商品；`packages` 读取包裹中心视图计数，并按 `startTime/endTime` 分页读取发货单。`compass` 是数据罗盘别名，展开为交易、退款、成交趋势、退款趋势、商品分析和在售商品六项。`s.kwaixiaodian.com` 的订单、售后、商品和包裹接口会在独立 HTTP 上下文中先刷新 `KS-CSRF-Token` 与 `ks-s-ctn`，CSRF 失效时只刷新并重试一次。

### 快手客服端（快语客服工作台）

快语客服工作台 `im.kwaixiaodian.com` 的只读数据走独立 HTTP 网关：沿用 `kuaishou check` 已核验会话里的 `.im.kwaixiaodian.com` cookie（`cs_app_key`），不打开页面。

```powershell
.\omnishop.exe kuaishou cs staff --shop "快手店铺全名"
.\omnishop.exe kuaishou cs core --shop "快手店铺全名" --date YYYY-MM-DD
.\omnishop.exe kuaishou cs core-trend --shop "快手店铺全名" --date YYYY-MM-DD
.\omnishop.exe kuaishou cs efficiency --shop "快手店铺全名" --date YYYY-MM-DD
.\omnishop.exe kuaishou cs realtime --shop "快手店铺全名"
.\omnishop.exe kuaishou cs examine --shop "快手店铺全名" --date YYYY-MM-DD --page 1 --page-size 10
.\omnishop.exe kuaishou cs sale --shop "快手店铺全名" --date YYYY-MM-DD --page 1 --page-size 10 --staff-id 客服elementId
.\omnishop.exe kuaishou cs consult --shop "快手店铺全名" --date YYYY-MM-DD
.\omnishop.exe kuaishou cs task --shop "快手店铺全名" --date YYYY-MM-DD
```

| 视图 | 页面 | 主要请求 |
|---|---|---|
| `staff` | 接待数据-客服昵称筛选 | `POST /gateway/business/cs/get/data/center/reception/staff/list` |
| `core` | 接待数据-核心指标 | `POST /gateway/business/get/cs/reception/core/data`（`serviceCode=getCsCoreCardV3Data`） |
| `core-trend` | 接待数据-核心指标趋势 | `POST /gateway/business/get/cs/core/data/trend`（`getCsCoreTrendData`） |
| `efficiency` | 接待数据-服务指标（效率卡片） | `POST /gateway/business/get/cs/reception/core/data`（`getCsEfficiencyCardV2Data`） |
| `realtime` | 实时数据 | `getCsRealTimeDataMergeServiceV2`、`/gateway/business/cs/get/real/info`、`/gateway/business/cs/get/real/time/staff/group/info` |
| `examine` | 数据-客服考核 | `/gateway/business/cs/get/examine/index`、`/gateway/business/cs/get/data/center/examine/detail`（36 个 queryField） |
| `sale` | 数据-销售数据 | `/gateway/business/cs/table/index/get`、`getCsSellerOrderDataCardMergeService`、`/gateway/business/cs/get/data/center/order/detail`、`/gateway/business/cs/get/data/center/ask/order/staff/list` |
| `consult` | 数据-咨询聚类 | `getCsSellerClusterTopData`、`getCsSellerClusterMergeDataDetail`、`/gateway/business/cs/data/question/get/categoryList` |
| `task` | 数据-任务单数据 | `merchantCsIssueData`、`merchantCsIssueDataTrend` |

`--date` 缺省北京时间昨天，`--page`/`--page-size` 用于 `examine` 与 `sale` 明细分页（默认 1 / 10），`--staff-id` 用于 `sale` 的 `staffIds` 筛客服。`realtime` 的 `dateStr` 固定为今天。`examine` 的 `columns` 来自 `examine/index`（原始为 JSON 字符串，已解析为数组），`sale`/`consult` 的 `columns`/`categories` 同理。返回统一带 `verified`、`complete`、`before`、`after` 和 `rows` 等字段；平台 `result=109` 视为 `login_required`，身份前后不一致返回 `wrong_shop` 并舍弃结果。`--output` 写文件只在 `verified=true` 时落盘。

## 抖店与罗盘

在项目根目录运行 `.\omnishop.exe account login --platform douyin`。无需提前输入店名。在终端输入邮箱和密码或手机号。账号输入时可见，密码默认显示为星号，按 F2 可显示或隐藏。按官网提示处理短信或安全验证，选店后由程序核对身份。首次登录前请阅读平台协议。

工作台与罗盘独立保存会话。工作台登录后，在本人同意罗盘协议并授权使用已保存账号时，运行 `auth compass-login --binding 绑定编号 --confirm` 登录罗盘。复验见[罗盘 CLI](罗盘CLI.md)。


登录阶段写到 `target/douyin-stage.log`，仅记录时间、流程步骤、匹配数量和固定错误码。不会记录账号、密码、Cookie 或页面正文。

## 本地管理

在 项目根目录运行以下命令，将 `编号` 换成列表返回的 binding。命令行参数不包含密码和 Cookie。

```powershell
.\omnishop.exe login --platform douyin --open-official
.\omnishop.exe auth list --windows-user
.\omnishop.exe auth check-session --binding 编号
.\omnishop.exe auth relogin --binding 编号
.\omnishop.exe auth add-shop --binding 编号 --next
.\omnishop.exe auth remove --windows-user --binding 编号 --confirm
```

复验只验证已有会话。重登时如需短信或验证码，由本人处理。移除操作只删除本机绑定。

复用抖店账号添加另一家店时，运行 `account manage --platform douyin`，选择原账号的店铺记录，再选 3。旧命令中的 `--next` 仍可使用，选店改由本人在官网完成。核验成功后另存新绑定，原记录不变。

账号、邮箱密码和适用于抖店后台的会话 Cookie 存于 `data/douyin-user-v1/store/accounts.db`。SQLCipher 用随机密钥加密，`sealed.key` 由当前 Windows 用户的 DPAPI 保护。无需另设口令。同一 Windows 用户下的程序可能访问这些数据，请勿与别人共用 Windows 账号。目录丢失或更换系统账号后可能需要重新登录。旧手动库 `auth223-v1` 不参与此流程。

每次添加账号使用独立的 Chromium 档案，位于同一 store 目录的 `profile-*` 子目录。浏览器文件由 Chromium 管理，并非全部加密在 SQLCipher 库内。不要分享该目录，或只复制账号数据库。移除时会核对档案归属并清理对应目录。

## 快手登录与查询验证

登录或重新登录时在官方窗口完成人工验证。查询遇到验证码时停止并返回 `verification_required`，请运行 `.\omnishop.exe kuaishou relogin --binding 绑定编号`。普通限频返回 `rate_limited`。
