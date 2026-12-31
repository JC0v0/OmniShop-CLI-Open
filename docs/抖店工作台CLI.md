# 抖店工作台只读查询

从项目根目录运行 `shop-data.exe`，Windows PowerShell 5.1 和 PowerShell 7 均可使用。`douyin` 和 `doudian` 指向同一套工作台命令。电商罗盘另用 [compass](罗盘CLI.md)，两者各自登录，查询工作台不需要先登录罗盘。

## 常用命令

```powershell
# 查看店铺与可查项目
.\shop-data.exe douyin shops
.\shop-data.exe douyin list

# 查询昨天发货和退货的包裹，并核对接口总数
.\shop-data.exe douyin get 包裹中心 --all-shops

# 只查发货或退货包裹
.\shop-data.exe douyin get parcels.daily --all-shops
.\shop-data.exe douyin get parcels.returns --all-shops

# 单店查询昨天的退货退款申请量
.\shop-data.exe douyin get aftersales.returns --shop "示例旗舰店"

# 两个板块一起查询
.\shop-data.exe douyin get "订单,售后" --all-shops

# 单店核对昨日订单、本月考试和近 30 天服务工单
.\shop-data.exe douyin get "orders.daily,feige.exam,feige.tickets" --shop "示例旗舰店"

# 只查昨天，跳过实时待办和近 30 天数据
.\shop-data.exe douyin get "orders.daily,parcels.daily,parcels.returns,aftersales.daily,aftersales.returns,reviews.daily,invoices.daily" --all-shops

# 全部查询，另存至新文件
.\shop-data.exe douyin get all --all-shops --output .\抖店工作台核对.json
```

`--shop` 可重复指定完整店名。同名店铺请改用 `--binding` 指定本地编号。二者与 `--all-shops` 三选一。默认统计日为北京时间昨天，`--date` 只接受该日期。不要在 CLI 参数中传账号、密码或 Cookie。

## 订单、包裹、售后、评价、发票和飞鸽

以下 13 项加上[飞鸽客服的 20 个查询项](飞鸽CLI.md)，共 33 项。执行 `douyin get all` 也会读取飞鸽报表，包括客服昵称和个人业绩。仅需原有 5 个板块时，用 `douyin get "订单,包裹中心,售后,评价,发票" --all-shops`。

| 板块 | 接口短名 | 口径 |
|---|---|---|
| 订单 | `orders.daily` | 全部订单的下单时间，含未支付及已关闭订单，不能等同罗盘成交单量 |
| 订单 | `orders.pending` | 查询时点的待支付、待发货、售后中、超时未发货及揽收 |
| 包裹中心 | `parcels.daily` | 按发货时间统计昨天发货的包裹数和当前物流状态 |
| 包裹中心 | `parcels.returns` | 按退货时间统计昨天退货的包裹数和当前物流状态 |
| 售后 | `aftersales.daily` | 昨天申请的售后单，状态不限 |
| 售后 | `aftersales.returns` | 同一申请日、售后类型为退货退款。属于全部售后的一部分，不是成功退款量 |
| 售后 | `aftersales.pending` | 查询时点各类售后待办，不把可能重叠的分类相加 |
| 评价 | `reviews.daily` | 订单评价，按评价时间取昨天完整自然日 |
| 评价 | `reviews.summary` | 以评价概况返回的最新日期为截止日，取平台近 30 天各档数量与原始比率 |
| 评价 | `reviews.pending` | 未回复中差评列表计数，独立于近 30 天评价概况 |
| 发票 | `invoices.daily` | 给消费者开票，切换到全部状态，按开票申请时间取昨天 |
| 发票 | `invoices.pending` | 查询时点的待开票、待红冲与待处理总量 |
| 发票 | `invoices.list` | 给消费者开票页面近 30 天的待开票申请数，时间范围见 start、end |

## 包裹中心

使用 `包裹中心` 或 `parcels` 同时查询两类包裹。两者按北京时间昨天 00:00:00 至 23:59:59 统计，单位为件。发货包裹数和订单数可能因为拆单、合单等原因不同。退货包裹数也不能代替退货退款申请数。

按发货与退货分别请求包裹状态总数及列表，核对时间、首屏店铺 ID、状态合计与总数。

`metrics[0]` 为总数，后面是查询时的当前状态分布。已签收指这批包裹中查询时已经签收的件数。不会导出运单号、收件人或地址。

## 怎么核对

工作台在查询前后通过独立 HTTP 请求 `/center/qualification/shop/info`，固定传入 `appid=1`、`_bid=1` 和 `version=1`，核对完整店名及可用的店铺 ID。单查飞鸽使用 `currentuser`，混合查询还会核对两个来源的店铺 ID。店铺身份冲突时丢弃该店本批结果。遇到拒绝、限频、验证要求或登录失效时停止相关查询。

昨日统计在请求中核实北京时间 00:00:00 至 23:59:59，采用平台列表总条数。返回首屏的时间字段还会抽核，结果中的 `checkedRows` 是抽核行数，并非只统计首屏。售后列表使用平台的只读 POST 查询。评价日查询走 HTTP，不依赖网页时间控件。


返回值按 `data.shops[].sections[].endpoints[]` 分组。可查看 `period`、`date`、`asOf`、`metrics` 和 `check`。平台确认无结果时保留 0，缺字段不补 0。已有文件不覆盖。退出码 0 表示完成，2 表示有结果但有待核项，1 表示失败，64 表示命令行参数错误。

只输出汇总和核对信息。不会导出订单明细、买家联系方式、发票抬头、评论正文或登录凭据。不开票、不回复评价、不操作订单、不写飞书。
