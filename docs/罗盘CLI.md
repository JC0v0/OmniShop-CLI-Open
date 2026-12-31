# 电商罗盘 CLI

从项目根目录打开 Windows PowerShell 5.1 或 PowerShell 7，使用 `.\omnishop.exe`。无需启用脚本或修改执行策略。根目录程序使用同目录的 `packages/` 和 `native/`，请保留原目录结构。本机入口默认按北京时间昨天取数，使用独立 HTTP，逐店只读，不写飞书。

仓库已包含罗盘所需的 [SDK 文件](../README.md#平台-sdk)。遇到 `compass_sdk_unavailable` 时，请检查 `packages/compass/compass-anti-sdk.js` 是否存在。罗盘仍需单独授权。

## 登录复验

`account check --platform douyin --binding 绑定编号` 先复验工作台，成功后自动复验已有的独立罗盘档案。加 `--compass-only` 只核对罗盘。既有档案复验不提交密码，不勾选协议。每个档案分别核对店名和店铺 ID，成功才更新该档案的 24 小时有效期。平台要求验证、拒绝或身份冲突时停止，不回退到浏览器查报表。

~~~powershell
.\omnishop.exe account status --platform douyin
.\omnishop.exe account check --platform douyin --binding 绑定编号
.\omnishop.exe account check --platform douyin --binding 绑定编号 --compass-only
~~~

后两条分别是联动复验和单独复验，按需选一条。原 auth check-session 同样联动。联动时仅工作台成功、罗盘复验失败返回 partial 和退出码 2，查看 compassCheck.reason。无档案时返回 not_configured，不自动发起新登录。--http-only 仍只核对工作台且不会延长有效期。罗盘被平台限制时，等待平台允许后再处理。

## 常用命令

```powershell
# 查看板块和接口，无需登录
.\omnishop.exe compass list
.\omnishop.exe compass list 交易
# 按板块、接口、名称显示表格
(.\omnishop.exe compass list | ConvertFrom-Json).data.sections.endpoints | Format-Table id,title
# 查看本机店铺和已有罗盘登录状态
.\omnishop.exe compass shops

# 查一家店的指定接口
.\omnishop.exe compass get trade.terminals --shop "示例旗舰店"

# 查两家店的多个板块。PowerShell 中逗号列表请加引号
.\omnishop.exe compass get "交易,直播,短视频" --shop "示例旗舰店" --shop "示例专卖店"

# 查所有已保存罗盘会话的店铺，输出 10 板块摘要并保存为本地 JSON
.\omnishop.exe compass get all --all-shops --output .\罗盘昨日.json

# 逐个查询所有已登记接口，按接口短名返回结果
$catalog = (.\omnishop.exe compass list | ConvertFrom-Json).data.sections
$targets = $catalog.endpoints.id -join ','
.\omnishop.exe compass get $targets --all-shops --output .\罗盘接口.json
```

## 接口索引

现有 10 个板块、26 项查询。已移除达人合作板块和核心人群统计。人群仅汇总账号选项，短视频仍保留达人榜。

| 板块 | 板块名 | 接口短名 |
|---|---|---|
| 交易 | `trade` | `trade.overview` 全店成交分析、`trade.terminals` 成交渠道、`trade.mix` 成交构成、`trade.trend` 成交趋势 |
| 直播 | `live` | `live.rooms` 直播间明细 |
| 短视频 | `video` | `video.overview` 短视频成交、`video.supply` 视频供给、`video.list` 视频列表、`video.products` 商品榜、`video.authors` 达人榜 |
| 商品卡 | `card` | `card.products` 商品卡列表 |
| 搜索 | `search` | `search.overview` 搜索概况、`search.trend` 搜索趋势、`search.optimize` 待优化商品 |
| 商品 | `product` | `product.list` 商品列表 |
| 营销 | `marketing` | `marketing.participation` 活动参与概览、`marketing.totals` 活动累计指标、`marketing.trend` 活动支付趋势、`marketing.activities` 活动列表 |
| 体验 | `experience` | `experience.trend` 体验分趋势、`experience.overview` 体验分概览、`experience.rights` 体验分权益 |
| 人群 | `audience` | `audience.accounts` 交易人群账号选项 |
| 市场 | `market` | `market.benchmark` 本店类目排名、`market.ranking` 本店榜单表现、`market.range` 类目指标区间 |

## 搜索和体验分核对

在已核验的店铺按查询名取数。搜索与体验分都使用原有独立 HTTP 接口。

~~~powershell
.\omnishop.exe compass get "search.overview,search.trend,search.optimize,experience.trend,experience.overview,experience.rights" --shop "店铺全名"
~~~

- 搜索失败时可检查各接口的 HTTP 状态、平台业务码 `st` 和 `errorKind`。分类来自平台提示，`other` 表示提示暂未归类，`unspecified` 表示没有可用提示。原始报错正文不会写入结果。待优化商品的总数、首屏条数与页码需相符，有 `page_size` 时返回条数也要一致；`range` 只表示本次请求的起止日期，不是平台回显日期。缺失、数量冲突和确认空列表分别处理。
- 搜索概况与搜索趋势同店、同日、同范围时，搜索支付金额需相等；不相等时汇总与按短名查询都返回 `search_amount_conflict`，不采用矛盾值。
- 当天评分缺失时，趋势返回 `latestDate`（最后一个有效日期）和 `pointCount`（返回点数），概览返回 `reportedDate`。这几个字段用于检查报表进度，不能作为目标日的分数。体验分不会用其他日期代填。
- 当天存在重复评分记录时会提示 `duplicate_score_date`，同批趋势和概览评分冲突时提示 `score_conflict`。空权益响应 `empty_response` 不代表权益数量为零。
- 搜索板块查询前先读 `/compass_api/config_center/data_range_v2`（`data_type=compass_search_core_data`, `path=/shop/search/traffic-analysis`）的 `max_date`。目标日超过 `max_date` 时返回 `status:unavailable`、`reason:data_not_ready` 和 `maxDate`，不再发出接口请求，也不再把 `621100702` / `621100601` 当作普通平台错误。
- 搜索板块只有最近一天的历史数据（即 `data_range_v2` 的 `max_date` 那一天），没有实时数据；当天/实时搜索数据查不到，只能等平台产出后再取。

体验分和搜索数据可能延迟发布。遇到 `data_not_ready` 时，请按平台可用日期重试。商品卡列表按截至目标日的近 7 天查询，翻页时检查重复商品。

## 市场类目配置

市场板块按已核验的店铺 ID 匹配本机配置。仅在需要查询 `market` 时，在用户目录的 `.config/omnishop-cli-open/compass-market.json` 创建 UTF-8 JSON 文件。以下为虚构示例，键为店铺 ID，行业 ID 和类目 ID 都用字符串填写。请按各店的实际类目填写，不要提交本机配置。

~~~json
{
  "1234": { "industry_id": "42", "category_id": "123456" }
}
~~~

未配置、内容无效或店铺不匹配时，市场板块返回 `market_category_required`，不会发起市场查询。其他板块不依赖此文件。

## 取数和判断结果

批量查询先核对账号和店铺，每完成一个板块再复核一次。遇到 `10001010A`、HTTP 429、401、403 或重定向时停止该店后续板块。当前板块的 `stoppedAt` 标明中止接口，后续板块标为 `not_attempted`。只有先前复核通过的板块可保留，身份冲突时丢弃整店结果。

- `--shop` 只匹配完整店名。重名用 `--binding` 指定本地编号。两者与 `--all-shops` 三选一。新账号须先在罗盘完成[独立登录](登录与快手CLI.md)。`compass_saved` 只代表存过会话，采集前后仍检查当前店名和平台 ID。
- 板块返回主要指标，单接口查询返回指定的业务字段或列表摘要，不输出原始登录信息。板块和接口可以一起指定，`all` 单独使用。商品与商品卡检查分页和商品去重。榜单、活动、视频等列表仅返回本次接口返回的行和平台总条数（如有），不会补齐未请求的分页。
- 搜索待优化商品会单独核对列表日期。类目区间 `market.range` 返回上下界原值和 `sourceUnit`，平台单位为 0 时不推算为元。
- 查询只走已绑定会话的 HTTP 请求，不启动页面。结果以实际返回状态为准。不同板块可能重复归因。
- 营销累计值看 `range`，昨日单点看 `dailyPayment`。日志及报告中只保留必要业务信息。HTTP 返回的部分金额和比例为原始单位，`metrics` 以对应的 `unit` 为准。
- 标准输出为 JSON。结果路径为 `data.shops[].sections[]`，按名请求的接口位于 `endpoints[]`。指定 `--output` 后将 `data` 保存到已有目录内的新 JSON 文件，不覆盖同名文件。
- 退出码 0 表示请求完成（含平台确认空列表），2 表示有可用数据但部分缺失或待核，1 表示本次未取到可验证结果或运行出错，64 表示命令行语法错误。请查看各店和接口的 `status`、`reason`、`note`。批量执行时一店失败会单独列出，身份冲突会拒绝输出。
