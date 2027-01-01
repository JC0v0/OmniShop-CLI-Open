# 旺店通 ERP

用 `account status --platform wangdiantong` 核对企业，按 `wdt --help` 选子命令。一个绑定对应一家企业。多企业分别指定 `--binding`，只有一个绑定时可以省略。销售分析的 `--shop-id` 指企业内的分店，不能拿企业绑定编号代替。下列命令只展示参数格式，按用户要求替换筛选条件。

## 库存和仓库

```bash
./omnishop wdt warehouses --binding "企业绑定编号"
./omnishop wdt stock --binding "企业绑定编号" --goods-keyword "商家编码" --goods-exact --fields warehouseName,skuNo,availableNum
```

- 查询条码用 `--barcode`，规格名用 `--sku-keyword`，商家编码精确匹配用 `--goods-keyword` 和 `--goods-exact`。用 `--warehouse-id` 限定仓库，可重复传入。
- 可用库存上限用 `--stock-condition available_lte` 配合 `--stock-value`。正品、可用、待发货和采购在途是不同字段。按仓库与规格汇总时先核对单位，库存数值可能是字符串。
- 读 `data.items`、`data.total`、`data.totalPages`。`--fields` 只投影 `items`，`data.page` 仍有完整响应，避免整包转发。查不到匹配货品与货品库存为零要分开注明。

## 销售与其他业务

```bash
./omnishop wdt sales-analysis --binding "企业绑定编号" --part overview
./omnishop wdt sales-analysis --binding "企业绑定编号" --part detail --shop-id "分店编号" --page 1 --page-size 20
```

- 销售默认北京时间昨天，可用 `--date YYYY-MM-DD`。查看对应业务响应的 `ok`、`columnMetaData`、`records`、`pageInfo` 和 `summation`，避免把概览、明细和平台合计重复相加。
- 订单用 `orders`，货品、规格和组合装用 `goods`、`specs`、`combo`。入库、出库、调拨和库存台账用 `stockin`、`stockout`、`transfer`、`ledger`。按 `wdt 子命令 --help` 核对日期与分页选项。
- 物流轨迹用 `wdt waybill`，运单号与 `--code` 的快递公司编码 `sysLogisticsCode` 必须来自同一笔记录。缺编码时先核对订单，不猜测物流公司。
- 退出码非零、业务失败或响应结构不完整时说明原因，不能按空库存或无销售处理。
