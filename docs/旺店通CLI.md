# 旺店通（慧策 ERP）只读查询

## 账号授权

运行 `account login --platform wangdiantong` 或 `wdt login`。首次在终端输入账号和密码，在官网选择企业后，程序会通过独立 HTTP 核对企业身份。后续复用企业会话，无需再次选企业。旺店通只保存会话，不保存账号密码。每个企业保存一个绑定，同一家企业更新会话请用 `account relogin`。复验只核对企业身份。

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

会话保存在当前 Windows 用户保护的 SQLCipher 加密库 `wdt-user-v1`。核验有效期为 24 小时，过期后可先复验，平台登录失效时需重新登录。旧版升级可执行一次 `wdt migrate-session`，核验身份、写入加密库并重新打开核对成功后移除未变化的原明文文件。业务查询不读取旧版文件。

## 业务命令

```powershell
.\omnishop.exe wdt login --windows-user           # 打开慧策登录页，登录后保存只读会话（X-HC-TOKEN）
.\omnishop.exe wdt warehouses                      # 仓库信息
.\omnishop.exe wdt stock --page 1 --page-size 20   # 库存查询（--keyword 商家编码/条码）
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
- 每个返回体形如 `{"ok":true,"errorCode":200,"msg":null,"data":...}`；`ok:false` 时看 `msg`。
