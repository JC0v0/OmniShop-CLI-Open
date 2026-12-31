# 旺店通（慧策 ERP）只读查询

## 账号授权

运行 `account add --platform wdt` 添加企业，也可使用 `account login --platform wangdiantong` 或 `wdt login`。

1. 首次添加时依次输入**卖家账号（主账号）**、**用户账号（登录名或手机号）**和**用户密码**。两个账号输入时可见。密码默认显示为星号，按 F2 切换显示，回车确认或按 Esc 取消后会清空输入行。
2. 三项齐全时，程序在慧策官方页面填写表单。只有唯一可用的登录按钮被成功点击后才记为已提交。如果按钮不可用，请在官网手动完成登录。验证码和首次选择企业由本人操作。
3. 程序通过独立 HTTP 核对企业身份，只保存核验后的企业会话，不保存登录账号和密码。每家企业对应一个绑定。复验只核对身份，登录失效后可用 `account relogin` 重新登录。

```powershell
.\omnishop.exe account login --platform wangdiantong
.\omnishop.exe account list --platform wangdiantong
.\omnishop.exe account status --platform wangdiantong --binding 编号
.\omnishop.exe account check --platform wangdiantong --binding 编号
.\omnishop.exe account relogin --platform wangdiantong --binding 编号
.\omnishop.exe account remove --platform wangdiantong --binding 编号 --confirm
.\omnishop.exe wdt warehouses --binding 编号
```

只有一家企业时可省略业务命令的 `--binding`。多家企业必须指定编号，销售分析的 `--shop-id` 只筛选企业内的店铺。查询前后都会核对企业 ID，身份不一致时丢弃本次结果。

会话保存在 SQLCipher 加密库 `wdt-user-v1`。Windows 由当前系统用户保护密钥，macOS 和 Linux 使用本地库口令。核验有效期为 24 小时，过期后可先复验，平台登录失效时需重新登录。旧版升级可执行一次 `wdt migrate-session`，核验身份、写入加密库并重新打开核对成功后移除未变化的原明文文件。业务查询不读取旧版文件。

## 业务命令

```powershell
.\omnishop.exe wdt login --windows-user           # 打开慧策登录页，登录后保存只读会话（X-HC-TOKEN）
.\omnishop.exe wdt warehouses                      # 仓库信息
.\omnishop.exe wdt stock --page 1 --page-size 20   # 库存查询（支持仓库、编码/规格/货品、库存阈值等筛选）
.\omnishop.exe wdt orders --tab WAIT_CHECK --page 1 --page-size 20   # 订单查询
.\omnishop.exe wdt goods --page 1 --page-size 20   # 货品档案（系统货品）
.\omnishop.exe wdt specs --page 1 --page-size 20   # 货品规格（系统规格）
.\omnishop.exe wdt combo --page 1 --page-size 20   # 组合装
.\omnishop.exe wdt stockin --page 1 --page-size 20 # 入库单
.\omnishop.exe wdt stockin --detail 入库单ID        # 入库单详情与明细
.\omnishop.exe wdt stockout --page 1 --page-size 20 # 出库单
.\omnishop.exe wdt transfer --page 1 --page-size 20 # 调拨
.\omnishop.exe wdt ledger --start 2025-01-01 --end 2025-01-07 --page 1 --page-size 20 # 库存台账
.\omnishop.exe wdt waybill 快递单号 --code 快递公司编码         # 快递面单/物流轨迹（--code 为订单里的 sysLogisticsCode）
.\omnishop.exe wdt sales-analysis --part all --page 1 --page-size 50   # 销售运营分析
```

- 全部为只读接口，走独立 HTTP（`https://erp.huice.com/api/main/...`），不打开浏览器查询；浏览器仅用于 `wdt login`。
- 订单查询的 `mainShowFields` 显示字段模板来自 `packages/wangdiantong/wdt-orders-template.json`（离线抓包所得，编译时嵌入）。
- 物流轨迹查询必须带 `sysLogisticsCode`（订单查询里的快递公司编码），否则平台会误报「获取快递单号时间超过90天」；`data:[]` 表示暂无轨迹。
- 销售运营分析走 `POST /api/ds-gw/ds-report/analysis/execute`：`--part overview` 为 `saleGoodsOverviewDimensionList` 概览，`--part detail` 为 `saleGoodsAnalysisDimensionList` 店铺明细（分页），`all`（默认）两段都取。返回 `columnMetaData`（列定义）、`records`（行）、`summation`、`pageInfo`。日期缺省为北京时间昨天。
- 销售运营分析筛选项（对应页面全部筛选条件）：`--shop-id`（店铺 `shopIds`）、`--warehouse-id`、`--logistics-id`、`--class-id`（分类）、`--brand-id`、`--salesman-id`（业务员）、`--anchor-id`（主播）、`--order-status`（系统订单状态 `omsOrderStatus`）、`--plat-order-status`、`--refund-status`（`mainRefundStatusList`）、`--refund-type`（售后类型）、`--order-type`、`--remark-flag`（标旗）、`--trade-label-id`（订单标签）、`--order-from`（订单来源）、`--province-id` / `--city-id` / `--region-id`（省市区域）、`--plat-order-no`（平台订单号）、`--is-gift`、`--is-follow-order`（1 跟单 0 不跟单，默认 1）、`--caliber-type`（口径，默认 106）、`--anchor-type`（默认 3）；以及 `--filter-json '{"goods":{...}}'` 直接合并任意 filter 键（货品/商家编码模糊等复杂对象用它）。
  示例（虚构编号）为 `.\omnishop.exe wdt sales-analysis --part detail --shop-id 1234`。

## 库存筛选

- `wdt stock` 支持以下筛选条件。
  - 仓库：`--warehouse-id`（`warehouseIds`，可重复）、`--warehouse-group-id`（`warehouseGroupIds`）、`--warehouse-type`（`warehouseTypes`）。
  - 编码条件：`--goods-field`（1 商家编码 / 2 货品编码 / 3 规格辅助码，带 `--goods-keyword` 时默认 1）、`--goods-keyword`、`--goods-exact`（精确时以 `accurateCodeSearchKeywords` 数组提交，可逗号或换行分隔多个）；条码用 `--barcode`。
  - 规格条件：`--sku-field`（1 规格名称 / 2 规格简称）、`--sku-keyword`、`--sku-exact`；旧参数 `--keyword` 等价于 `--sku-keyword`（规格名称模糊）。
  - 货品条件：`--spu-field`（1 货品名称 / 2 货品简称）、`--spu-keyword`、`--spu-exact`。
  - 货位与库存属性：`--position`（默认货位）、`--has-position true|false`、`--has-diff-stock true|false`、`--stock-condition` + `--stock-value`。`--stock-condition` 取 `quality_gte/quality_lte`（正品库存）、`send_gte/send_lte`（待发货量）、`available_gte/available_lte`（可用库存）、`defect_gte/defect_lte`（次品库存）、`purchase_gte/purchase_lte`（采购在途）。
  - 标签/品牌/分类/供应商：`--label-id`、`--exclude-label-id`、`--brand-id`、`--goods-status`（0 启用 / 2 已删除 / 4 已禁用 / 101 库存已删除）、`--category-path-id`（可重复，每项如 `"1,2,3"` 一条分类路径）、`--spu-goods-type`、`--provider-type`、`--provider-id`、`--goods-provider-id`。
  - 规格自定义属性：`--prop 1=值`（N 为 1–10，可重复）；货品创建时间：`--created-start "2026-12-01 00:00:00" --created-end "2026-12-31 23:59:59"`。
  - 排序：`--sort default|warehouse_sku|warehouse_short_name|warehouse_goods_name|stock_asc|stock_desc`（分别对应 `sortByType` 13/1/2/5/15/16）。
  - 任意高级覆盖：`--filter-json '{"brandList":[1,2]}'`（对象，最后合并进 `POST /api/main/wms/stock/query/page` 与 `/count` 请求体）。
  - 返回体：`page` 为原始分页响应（全部字段），`count` 为计数响应，`total` 为实际总数，`totalPages` 为总页数，`filters` 为最终发送的筛选体，`items` 为整理后的库存字段（仓库、SKU/货品身份、库存/占用/在途、成本、预警和常用销量；数值保留接口原始字符串形式）。可用 `--fields warehouseName,skuNo,availableNum` 投影 `items`；需要未列入 `items` 的原始字段直接读 `page.data.data`。

以下示例中的商家编码为虚构数据。使用时替换为自己的编码。

```powershell
.\omnishop.exe wdt stock --goods-keyword "DEMO-SKU-001" --goods-exact --fields warehouseName,skuNo,availableNum
.\omnishop.exe wdt stock --stock-condition available_lte --stock-value 100 --sort stock_asc --page 1 --page-size 20
```

`--filter-json` 中的同名参数优先。合并后的 `currentPage` 和 `pageSize` 必须是正整数。`totalPages` 按最终每页条数向上取整，计数请求使用与列表相同的筛选条件，移除分页参数。

先检查进程退出码和顶层 `status`。查询成功后读取 `data.items`、`data.total` 和 `data.totalPages`。无匹配时三者分别为 `[]`、`0` 和 `0`。平台拒绝、列表结构异常或计数无效时，命令返回非零退出码和 `error.code`，此时不要把结果当成空库存。
