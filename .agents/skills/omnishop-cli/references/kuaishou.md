# 快手小店与快语客服

用 `account status --platform kuaishou` 核对绑定。经营数据用 `kuaishou get`，客服数据用 `kuaishou cs`。两者的店铺范围和结果结构不同。

## 经营数据

用 `kuaishou list` 的 `data.endpoints[].key` 选择指标。默认北京时间昨天，支持 `--date YYYY-MM-DD`。

```bash
./omnishop kuaishou get "trade,refunds" --shop "店铺全名甲" --shop "店铺全名乙"
```

| 需求 | 查询项 | 取数口径 |
| --- | --- | --- |
| 成交和退款 | `trade`、`refunds`、`trend`、`refundTrend` | 退款按退款日，检查 `refundBasis=refund-day` |
| 订单和包裹 | `orders`、`packages` | 按下单时间、发货时间分别统计 |
| 售后 | `aftersales`、`returns` | 售后申请及其中退货退款申请，均按申请时间 |
| 商品 | `products`、`goods` | 指定日期的商品分析、当前在售商品 |

读 `data.shops[].endpoints[]` 并逐店检查 `verified`、`complete`、`reason`。商品分析最多读取 50 页。部分数据未覆盖时标明范围，`not_attempted` 的店铺不得计入已查店数。

## 快语客服

`kuaishou cs --help` 列出视图。每次只查一家，用 `--shop` 或 `--binding`。即使退出码为 0，也要检查 `data.verified` 和 `data.complete`，再读 `data.rows`。

```bash
./omnishop kuaishou cs staff --shop "店铺全名"
./omnishop kuaishou cs examine --shop "店铺全名" --page 1 --page-size 10
```

- 接待核心指标用 `core`，趋势用 `core-trend`，效率用 `efficiency`，咨询聚类用 `consult`，任务单用 `task`。`realtime` 固定查今天。
- 考核 `examine` 和销售 `sale` 只返回指定页。需要完整明细时依次翻页，核对总数和重复行。个人合计排除 `seller: true` 的店铺行。
- 按人查销售时把 `staff` 返回的 `staffId` 传给 `sale --staff-id`。筛选仅影响明细，顶部卡片仍是全店口径。
