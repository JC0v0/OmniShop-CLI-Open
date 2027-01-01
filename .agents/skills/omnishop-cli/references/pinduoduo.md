# 拼多多与多多客服

用 `account status --platform pinduoduo` 核对店铺，用 `pdd list` 的 `data.endpoints[].key` 选指标。`pdd get` 默认北京时间昨天，可用 `--date YYYY-MM-DD` 选择业务日。多店同日同指标合并执行。

```bash
./omnishop pdd get "trade,orders" --shop "店铺全名甲" --shop "店铺全名乙"
./omnishop pdd get "service,overview,staff" --binding "完整绑定编号"
```

| 需求 | 查询项 | 注意事项 |
| --- | --- | --- |
| 成交、退款、订单 | `trade`、`orders` | 成交按支付时间，成功退款按退款成功时间，订单按下单时间 |
| 售后 | `quality`、`aftersales`、`returns` | 售后质量、申请列表、其中退货退款申请。申请金额不能当成已退款金额 |
| 体验和评价 | `score`、`stars`、`dsr`、`reviews` | 分别看 `readyDate`、`pt`、近 90 天、评价日 |
| 客服 | `service`、`overview`、`staff`、`history` | 服务质量、接待概况、个人绩效、聊天对象数 |
| 商品和包裹 | `products`、`parcels` | 当前在售快照、按发货日统计的包裹 |
| 发票 | `invoices`、`pending` | 指定申请日仍待开的记录、含今天的近 180 天待开队列。`pending` 忽略 `--date` |

- 读 `data.shops[].endpoints[]`。业务列表默认最多返回 10 条，`--limit` 可设 1 至 500。区分 `total` 和 `rows`，有 `truncated` 或覆盖不完整时标明范围。数据已规范为元或百分数时不要再次换算。
- 查聊天对象用 `pdd sessions`，详情用 `pdd session-detail`，沿用同店、同日、同页的 `conversationId`。关键词命中数 `matchedOnPage` 仅代表当前页。按订单查聊天用 `pdd order-history`。先查对应 `--help`，仅在用户明确要求时读取正文。
- 用户明确要求发票详情时，用同一申请行的订单号和申请日调用 `pdd invoice-detail --order-id` 并指定 `--date` 和店铺。隐去税号和抬头等敏感信息。遇到 `40002`、`54001` 等平台拒绝时停止。
