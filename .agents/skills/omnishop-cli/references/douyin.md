# 抖店、罗盘和飞鸽

三个入口都用 `account status --platform douyin` 核对绑定。`get` 只接受北京时间昨天，通常省略 `--date`。返回按 `data.shops[].sections[]` 组织，具体查询项看 `endpoints[]`，结合 `metrics`、`unit`、`period`、`date` 和 `check` 判断口径。

## 工作台

从 `douyin list` 的 `data.sections[].endpoints[].id` 选择指标。下单量用 `orders.daily`，包含未支付和已关闭订单。要查支付成交，转到电商罗盘。

| 需求 | 查询项 | 取数口径 |
| --- | --- | --- |
| 订单 | `orders.daily`、`orders.pending` | 下单日、当前待办 |
| 包裹 | `parcels.daily`、`parcels.returns` | 分别按发货日、退货日计件，与订单分开 |
| 售后 | `aftersales.daily`、`aftersales.returns`、`aftersales.pending` | 全部申请、其中退货退款申请、当前待办。申请量不代表成功退款量 |
| 评价 | `reviews.daily`、`reviews.summary`、`reviews.pending` | 评价日、平台近 30 天概况、未回复中差评 |
| 发票 | `invoices.daily`、`invoices.pending`、`invoices.list` | 开票申请日、当前待办、近 30 天待开票 |

工作台可和飞鸽合并查询，飞鸽项要加 `feige.` 前缀。只取用户所需指标，避免重复调用。

```bash
./omnishop douyin get "orders.daily,feige.daily" --shop "店铺全名"
```

## 电商罗盘

需单独授权，用 `compass shops` 核对本机记录，已保存会话仍需通过查询时的身份核验。用 `compass list` 选具体接口。

```bash
./omnishop compass get "trade.overview,trade.trend" --binding "完整绑定编号"
```

- 成交概览和趋势用 `trade.overview`、`trade.trend`，直播间明细用 `live.rooms`，短视频用 `video.overview`，商品卡用 `card.products`，商品列表用 `product.list`。各渠道可能重复归因，不能直接相加。
- 搜索和体验看 `search.overview`、`experience.trend` 以及返回的实际可用日期。营销累计区间看 `range`，昨日支付看 `dailyPayment`。市场类目未配置时，先查看项目 `docs/罗盘CLI.md` 的「市场类目配置」，不要代选类目。
- `stoppedAt` 标明中止位置，`not_attempted` 表示未查询。只保留已复核的板块，身份冲突时丢弃整店结果。

## 飞鸽

飞鸽复用抖店登录。`feige list` 中的 `feige.daily` 可简写为 `feige get daily`。日报、分时、个人绩效和质检分别选 `daily`、`hourly`、`staff` 和 `quality`。

```bash
./omnishop feige get "daily,staff" --shop "店铺全名甲" --shop "店铺全名乙"
./omnishop feige sessions --shop "店铺全名" --page-size 5
```

- `staff` 的个人行和平台合计分开。金额为元，时长为秒，百分数 `100` 表示 100%。`exam` 按本月，`tickets` 按含今天的近 30 天，`status` 为当前快照。
- 只要会话量时优先 `feige get history`。查看列表才用 `sessions`，一次一家。用户要求原文时才用 `--with-messages` 或 `session-detail`，详情沿用列表的店铺、日期和字符串 `conversationId`。
