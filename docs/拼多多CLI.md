# 拼多多商家后台与多多客服

**只允许独立 HTTP 业务查询。** 订单、商品、聊天正文和客服指标也遵守此规则。遇到 `40002`、`54001` 等业务拒绝时，按响应记录错误并停止，不得切换可见或无头浏览器、监听页面响应取数或调用外部浏览器采集工具。

在电商 CLI 目录运行 `.\omnishop.exe`。拼多多命令是 `pdd`，也可以写 `pinduoduo`。登录、选店及复验使用本机正式版 Chrome。经营、订单、聊天、发票等查询使用独立 HTTP，不会打开窗口。不会导出浏览器登录凭证，不自动上线接待、发送消息、发货、退款、开票或写飞书。

## 登录和选店

用 `.\omnishop.exe account add --platform pdd` 添加。账号输入时可见，密码默认显示为星号，按 F2 可显示或隐藏。回车确认后会清空输入行并进入官网，不用提前提供店名。

- 旧版登记的店铺可以直接使用 `pdd check --shop "店铺全名"` 复验。程序按本机店铺表找到该店独立档案，不复制旧密码，不删除旧登记。
- 新账号在官方窗口完成登录。滑块或短信由本人处理。首次绑定由本人选店，重登时只恢复已核验的原店。
- 首次登录后，工具关闭并重新打开该账号的独立浏览器，核对商家资料中的店名和店铺 ID。通过后才保存。新账号登录信息用当前 Windows 用户保护的本地加密库保存，HTTP 会话按绑定编号和店铺 ID 加密存储。扫码模式不保存密码。新档案与旧登记同名时优先显示新档案。移除新档案后，原登记仍在。
- shops 中 httpSaved 为 true 表示已保存，实际有效性由平台确认。业务查询遇到过期、限频、验证或权限不足时停止，不自动打开网页。

```powershell
$shop = "示例店甲"
.\omnishop.exe pdd shops
.\omnishop.exe pdd check --shop $shop
.\omnishop.exe pdd list
.\omnishop.exe pdd list 客服

```

## 经营数据

```powershell
# 默认北京时间昨天。逗号分隔多个项目
.\omnishop.exe pdd get "trade,quality" --shop $shop
.\omnishop.exe pdd get "overview,staff" --shop $shop --date 2026-12-27

# 只读日报，另存为新文件，已有文件不会被覆盖
.\omnishop.exe pdd get daily --shop $shop --output .\拼多多日报.json

# 依次查询多家店，可用 --all-shops 代替重复的 --shop
.\omnishop.exe pdd get trade --shop "示例店甲" --shop "示例店乙"
```

`daily` 包含下表前 6 项及退货退款申请数 `returns`。`customer` 包含客服概况、客服绩效、历史聊天对象数。`all` 包含全部 17 个查询项。三个组合都不会带出历史聊天正文。可在 `pdd list` 查看页面路径和接口路径。

| 短名 | 取数口径 |
|---|---|
| trade | 交易概况的日数据。成交按支付时间，成功退款按退款成功时间，金额为元 |
| quality | 售后质量日明细与同日趋势对照，含近 30 日比率 |
| service | 客服质量日数据，响应时长为秒，客服销售额从分转元 |
| score | 最新服务体验分和分项，取平台 readyDate，可能与所选日期不同 |
| stars | 综合体验星级和排名，取 pt 对应日期 |
| dsr | 所选日的近 90 日评价数及排名原值 |
| overview | 多多客服按日趋势，昨天另核对“近 1 天”汇总，仅补同日缺失值 |
| staff | 客服绩效单日记录，金额从分转元，回复率从小数转百分数 |
| history | 历史聊天对象数 |
| products | 当前在售商品快照，预售和发货时效筛选沿用在售页默认值 |
| reviews | 按评价日期查询评价与已有回复 |
| aftersales | 售后申请日列表，申请金额不可视为实际退款 |
| returns | 完整售后列表中类型为 2 的退货退款申请，按申请时间统计 |
| orders | 按订单下单时间查询，使用 groupStartTime 和 groupEndTime |
| parcels | 按发货时间过滤自然日，检查是否覆盖全天和重复包裹 |
| invoices | 发票中心按申请日查询当前仍待开票的记录 |
| pending | 含查询当天的近 180 天待开票队列，忽略 --date |


## 运行依赖

仓库已包含拼多多所需的两个 [SDK 文件](../README.md#平台-sdk)，无需单独下载。遇到 `anti_content_unavailable` 时，请检查 `packages/pinduoduo/` 下的两个文件是否齐全。查询失败时不会打开浏览器补采数据。

## 客服接口抓取与汇总口径

客服报表使用以下只读接口。

| 页面 | 接口 | 说明 |
|---|---|---|
| 客服质量 | `POST /sydney/api/customer/querySpecifiedDayServiceQuality` | 指定日客服质量；`inqorUsrCnt1dRatio` 为 0–1 小数 |
| 客服质量 | `POST /sydney/api/customer/queryServiceTrend` | 近 30 日趋势，缺失的转化率保持为空 |
| 客服绩效 | `GET /chats/csReportDetail?starttime=&endtime=` | 客服个人绩效；`uid=999999`、`cs_name=店铺总计` 为全店汇总行 |
| 客服绩效 | `GET /chats/csReport/overview` | 当日成团金额榜，不含转化率 |
| 客服概况 | `POST /desert/stat/mallServiceOverviewData` | 仅 9 项，无全店询单转化率字段 |

- `staff` 输出把汇总行单独放在 `total`，`rows` 只含员工；`total.inquiry_group_rate` 即店铺级询单转化率。
- `inquiry_group_rate` 平台已返回百分数（如 `25`），不再乘 100；回复率仍为小数需乘 100。
- `service` 的 `cfmOrdrAmt3d` 原始单位为分，`metrics` 按元输出。旧版将分直接标成元，非零金额会放大 100 倍。复核历史报表时请用新版重新查询。`checks` 中的原始值由 `sourceUnit` 标记为分。
- `service` 的询单转化率缺失时，补查同店同日客服明细。如果确认没有询单，转化率记为 `notApplicable`。`staff` 中没有接待的客服，其三分钟回复率缺失时计入 `notApplicableCounts`。不适用的指标保持为空。
- `invoices` 按申请日期过滤。指定日期的空列表不表示待开票队列为空。

默认只返回各业务列表前 10 条，可用 `--limit` 调整到 1 至 500。超过输出范围会标注 `truncated`。包裹中心直接请求完整自然日，最多检查 50 个自然页。未覆盖全天、重复或时间缺失时，不把部分数量当成总数。日期类查询仅采用与指定日期匹配的记录。

## 售后、包裹和待开票明细

```powershell
$shop = "示例店乙"
.\omnishop.exe pdd get "aftersales,returns" --shop $shop --limit 100
.\omnishop.exe pdd get parcels --shop $shop --limit 500
.\omnishop.exe pdd get "products,reviews" --shop $shop --limit 100
.\omnishop.exe pdd get invoices --shop $shop --date 2026-12-28

# 读取近 180 天队列中第一份申请的详情，订单和申请日来自同一行
$queue = .\omnishop.exe pdd get pending --shop $shop | ConvertFrom-Json
$row = $queue.data.shops[0].endpoints[0].rows | Select-Object -First 1
if ($row.orderId -and $row.time) {
    $day = ([DateTimeOffset]$row.time).ToOffset([TimeSpan]::FromHours(8)).ToString('yyyy-MM-dd')
    .\omnishop.exe pdd invoice-detail --shop $shop --date $day --order-id $row.orderId
}
```

日期查询与近 180 天队列使用同一张待开票列表，按平台分页自动读取。列表保留订单号、申请号、申请时间和金额。只有显式调用 `invoice-detail` 才会输出该订单在所选申请日的申请明细，包含平台提供的抬头、税号、商品、票种、开票期限等。抬头或税号可能包含个人信息，请妥善保管。明细来自列表已返回的申请行，未打开国补确认窗口、未开票、未同步飞书。队列无匹配不表示历史上没有申请。日期维度与订单状态代码分开处理。


## 查看聊天原文


```powershell
$shop = "示例店乙"
$day = "2026-12-28"

# 只列聊天对象
$list = .\omnishop.exe pdd sessions --shop $shop --date $day | ConvertFrom-Json
$list.data.sessions | Format-Table conversationId,buyerName

# 从同日同店列表中选第一位。查第 2 页时两条命令都带上 --page 2
if ($list.data.sessions.Count -gt 0) {
    $id = $list.data.sessions[0].conversationId
    $chat = .\omnishop.exe pdd session-detail --shop $shop --date $day --conversation-id $id | ConvertFrom-Json
    $chat.data.sessions[0].messages | Format-Table time,role,staffName,type,text -Wrap
}

# 一页带正文，先少量试读
.\omnishop.exe pdd sessions --shop $shop --date $day --page-size 3 --with-messages

# 在本页可读正文中找关键词
.\omnishop.exe pdd sessions --shop $shop --date $day --with-messages --keyword "退款"

# 按订单查询当天聊天
$order = Read-Host "完整拼多多订单号"
.\omnishop.exe pdd order-history --shop $shop --date $day --order-id $order
```

- 一次只查一家店。可以用 `--binding` 代替 `--shop`。在会话列表和详情里可用 `--staff` 传入平台客服编号 mmsId。当前 HTTP 模式不支持昵称查找。两条命令使用相同的日期、客服、页码和每页条数。`chat` 是 `session-detail` 的别名。
- `conversationId` 由店铺编号、北京时间日期、平台的买家编号拼成，请原样传递。一个买家当天可能有多段聊天。不能把聊天对象数、客服接待人数和接待会话量互相替换。
- `--page` 从 1 开始，`--page-size` 默认为 10，可选 1 至 20。最多检查 50 个自然页。关键词只检查本次读取的一页，`total` 是页面原始总数，`matchedOnPage` 是当前页命中数量，`unverified` 列出无法完整检查的对象。
- 消息按北京时间从早到晚排列。`buyer`、`staff`、`robot`、`merchant`、`system`、`unknown` 分别代表买家、客服、机器人、商家、系统、未识别。昵称和文字保留平台返回的内容，不重复打码。非文本消息仅保留平台提供的类型及文字，不下载附件。
- `messageCount` 是平台返回的消息总数，缺失时保留 null。若 `nextOffset` 有数值，单条详情或按订单查询可以用 `--offset` 续读。分页或时间无从核实时检查 `warnings`。按订单查询的 `orderEchoed=false` 表示请求使用了指定订单号，但响应未独立回显订单号。空列表仅代表本次筛选无匹配。
- 加 `--output 文件名.json` 可另存到本地。聊天、订单和评价可能含个人信息，请妥善保管。
