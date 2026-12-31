# 飞鸽客服只读查询

从电商 CLI 项目根目录运行。使用抖店账号管理中已保存的商家登录状态。无需另外传账号密码、Cookie 或买家信息。

```powershell
# 查询支持的项目和本机店铺
.\shop-data.exe feige list
.\shop-data.exe feige shops

# 查询两家店的日报、个人绩效和质检
.\shop-data.exe feige get "daily,staff,quality" --all-shops

# 只查看一家店的个人绩效
.\shop-data.exe feige get staff --shop "示例旗舰店"

# 本月考试和含今天的近 30 天商家工单
.\shop-data.exe feige get "exam,tickets" --shop "示例旗舰店"

# 查询全部项目，另存本地
.\shop-data.exe feige get all --all-shops --output .\飞鸽核对.json

# 也能和其他抖店工作台查询合并
.\shop-data.exe douyin get "feige.daily,feige.staff,aftersales.returns" --all-shops
```

在 `feige get` 后用下列短名或加 `feige.` 前缀，也支持 `all`。在 `douyin get` 后使用 `飞鸽` 或 `feige.` 开头的完整短名。每次仅选择一种店铺范围，可用 `--shop`、`--all-shops` 或全局 `--binding`。文件写入使用新文件名，避免覆盖旧报告。

## 查看历史聊天记录

从飞鸽历史会话页对应的只读接口查询。一次选一家店，默认按北京时间昨天的会话开始时间筛选。跨午夜的会话仍保留平台返回的后续消息。指定日期时，列表和详情用同一天。

```powershell
$shop = "示例旗舰店"

# 直接看昨天前 3 条会话里的消息
$r = .\shop-data.exe feige sessions --shop $shop --page-size 3 --with-messages | ConvertFrom-Json
foreach ($s in $r.data.sessions) {
    Write-Host $s.startedAt $s.staffName $s.buyerName $s.conversationId
    $s.messages | Format-Table time,role,type,text -Wrap
}

# 按关键词或客服昵称筛选，不加 --with-messages 时只取会话列表
.\shop-data.exe feige sessions --shop $shop --keyword "洗发水" --date 2026-12-27
.\shop-data.exe feige sessions --shop $shop --staff "客服昵称" --page 2 --page-size 10

# 先列出会话，再读取第一条详情。编号保留为字符串
$list = .\shop-data.exe feige sessions --shop $shop | ConvertFrom-Json
if ($list.data.sessions.Count -gt 0) {
    $cid = $list.data.sessions[0].conversationId
    $chat = .\shop-data.exe feige session-detail --shop $shop --conversation-id $cid | ConvertFrom-Json
    $chat.data.sessions[0].messages | Format-Table time,role,type,text -Wrap
}
```

- `sessions` 的 `--page` 从 1 开始，`--page-size` 为 1 到 20，默认 10。按飞鸽的客服和关键词筛选结果返回。`total` 是符合条件的会话数，`hasMore` 表示还有下一页。保持筛选和每页数量不变，用下一页页码继续读。
- `session-detail` 也可以写作 `chat`。会先核对所选店铺和日期下的列表，再按会话编号读正文。找不到时返回 `session_not_found`。发现店铺或会话不匹配时整批舍弃。
- `messages` 按北京时间从早到晚排列。`role` 的 `buyer`、`staff`、`robot`、`system`、`merchant`、`unknown` 分别表示买家、客服、机器人、系统、商家和未识别。会话上的 `staffName` 是平台列出的接待客服，单条消息未明确署名时保留空值。转接会话不能只凭会话昵称判断每句话是谁发的。
- `buyerName` 和 `text` 保留飞鸽返回的昵称和消息内容，不再次打码。图片、卡片等保留消息类型和平台提供的文字，不下载附件。聊天来自平台可见范围，`messageCount` 是本次详情接口返回的消息数。
- 超过单次输出容量时，状态为 `partial`，退出码 2。找到 `nextOffset` 不为 null 的会话（包括 0），用 `session-detail` 加原店铺、日期、会话编号和 `--offset 数值` 续读。单条消息超出容量时返回 `chat_too_large`。
- 两个命令都可以加 `--output .\会话.json` 另存到本地。另存文件从 `sessions` 所在层开始，不会覆盖已有文件。导出的聊天可能包含个人信息，请妥善保管。只读查询不会发消息或切换客服状态。

## 查询清单

| 短名 | 内容 | 口径 |
|---|---|---|
| `daily` | 昨日店铺接待与业绩 | 店铺接待人数、咨询量、会话量、响应、询单转化、支付和退款后销售额 |
| `hourly` | 昨日分时数据 | 24 个小时段，缺段会标为部分结果 |
| `core` | 昨日店铺核心指标 | 接待、服务响应、销售转化三类指标卡 |
| `staff` | 昨日个人绩效 | 每人一行，保留平台合计，缺失值为 null |
| `groups` | 昨日客服分组 | 按客服分组查看，不与个人数据相加 |
| `logs` | 昨日客服日志 | 客服在线、小休、离线秒数，不导出操作内容 |
| `quality` | 昨日服务质检 | 覆盖会话、命中会话、检出率、咨询转平台率和违规单量 |
| `problems` | 昨日问题会话数量 | 问题会话列表的总条数，不读取会话内容 |
| `voice` | 昨日消费者问题分布 | 分类数量及占比，多个分类可能重叠 |
| `history` | 昨日历史会话数量 | 按会话开始时间取列表总数，校验首屏日期和店铺 ID |
| `status` | 客服状态快照 | 按平台状态码统计账号数量，不据此推算在岗人数 |
| `exam` | 客服考试记录数量 | 北京时间本月考试总数、待考试、已通过及过期数量，`period=month_current`，`month` 格式为 `YYYYMM` |
| `tickets` | 服务工单列表统计 | 商家会话下含今天的近 30 个自然日，按创建时间查询全部状态，返回各状态数量 |
| `robot` | 机器人实时接待 | 仅返回开关和是否有绩效数据，未开通或没有数据时不补零 |
| `questions` | 机器人问题统计 | 按实时列表总数统计，不导出消费者问句 |
| `products` | 机器人商品统计 | 按实时列表总数统计，不导出商品详情 |
| `today` | 今日截至查询时的店铺看板 | 今天截至查询时，与昨日报表分开 |
| `gold` | 金牌评定当月指标 | 保留平台当月实时标签和返回的评定值 |
| `ranking` | 金牌评定同行排名 | 使用平台默认排名指标，只返回本店排名 |
| `issues` | 消费者问题按对象统计 | 按平台 object_type 分开记录，不汇总为总会话数 |

## 结果字段

昨日按北京时间 00:00 至次日 00:00 前统计。日数据核对 HTTP 请求日期和接口返回时间。实时、自然月和默认查询范围在各自的 `period`、`periodLabel` 或 `start/end` 内标注。`asAt` 为 UTC 采集时间。客服状态快照和工单数可能在两次查询之间变化。

`exam` 在每月 1 日即切换至新月份。`tickets` 的 `start` 和 `end` 为 Unix 秒，含首尾两秒，从北京时间 29 天前 00:00:00 到今天 23:59:59。请求不指定 `bizType` 或 `taskOrderStatus`，不套用达人筛选。平台仅返回查询时已产生的数据。统计时直接读取“全部工单”，避免与其他状态重复相加。

- 标准输出按 `data.shops[].sections[].endpoints[]` 分层。另存的 JSON 从 `shops` 开始，店铺记录包含核对前后的店铺名和 ID。
- `metrics` 记录指标名称、数值和单位。金额统一为元，百分数 100 表示 100%，时长统一为秒。平台没有值的字段保留 null。店铺不满意率与个人满意率分别取原字段，不做相减替代。
- `staff.rows` 是客服记录。`servUserCnt` 为已接待人数，`servConvCnt` 为接待会话量，`validCommentCnt` 是有效评价数。工作时间看 `workTimeAvgRespDuration`、`workTimeFirstRespDuration`、`workTimeThreeMinRespRate`、`workTimeSatisfyRate`。全天看去掉工作时间前缀的对应字段。支付与退款用 `inquiryPayAmount`、`refundAmount`、`afterRefundSaleAmount`。
- `staff.platformTotals` 来自客服表的合计行，`staff.sums` 只在该列每一行都有数时计算。店铺级人数看 `daily` 的 `shop_serv_user_cnt`，不累加个人接待人数。历史会话列表、接待会话和质检覆盖会话统计范围不同。
- 只发出 HTTP 请求，按 currentuser 核对前后店铺，数据完整性请看每项 status 和板块 checks。
- 无需启动浏览器。只核查数据报表，不发送消息、修改接待状态、执行质检操作或处理工单。个人绩效和日志含客服昵称，请勿公开分享。常规报表不导出买家昵称、历史会话正文或订单号。历史聊天使用上方独立命令查询。
