// 旺店通（慧策 ERP）只读查询：独立 HTTP + 本地保存的登录会话（Cookie），仅放行下列只读端点。
use crate::args::WdtSubCommand;
use serde_json::{json, Value};
use std::time::Duration;

type Result<T> = std::result::Result<T, &'static str>;
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const ORDERS_TEMPLATE: &str = include_str!("../../packages/wangdiantong/wdt-orders-template.json");

fn call(method: &str, path: &str, body: Option<&Value>, cookie: &str) -> Result<Value> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::none())
        .build().map_err(|_| "transport_unavailable")?;
    let url = format!("https://erp.huice.com{path}");
    let req = if method == "GET" { client.get(&url) } else {
        let text = body.map(|b| b.to_string()).unwrap_or_else(|| "{}".to_owned());
        client.post(&url).header("Content-Type", "application/json").body(text)
    };
    let resp = req.header("Cookie", cookie).header("User-Agent", UA)
        .header("Accept", "application/json, text/plain, */*")
        .header("Origin", "https://erp.huice.com")
        .header("Referer", "https://erp.huice.com/")
        .send().map_err(|_| "network_error")?;
    let status = resp.status().as_u16();
    normalize(status, || resp.json().map_err(|_| "invalid_response"))
}

fn normalize(status: u16, body: impl FnOnce() -> Result<Value>) -> Result<Value> {
    match status {
        300..=399 | 401 => return Err("login_required"),
        403 => return Err("permission_denied"),
        429 => return Err("rate_limited"),
        200..=299 => (),
        _ => return Err("platform_error"),
    }
    let v = body()?;
    let mut code = None;
    for key in ["errorCode", "code"] {
        let Some(raw) = v.get(key).filter(|v| !v.is_null()) else { continue };
        let n = raw.as_i64().or_else(|| raw.as_str()?.parse().ok()).ok_or("invalid_response")?;
        match n {
            401 => return Err("login_required"),
            403 => return Err("permission_denied"),
            429 => return Err("rate_limited"),
            0 | 200 => { code.get_or_insert(n); }
            _ => return Err("platform_error"),
        }
    }
    if v["success"] == false || v["ok"] == false { return Err("platform_error"); }
    if code.is_none() && v["data"].is_null() { return Err("invalid_response"); }
    let msg = v.get("msg").cloned().or_else(|| v.get("message").cloned()).unwrap_or(Value::Null);
    Ok(json!({"ok": true, "errorCode": code, "msg": msg, "data": v.get("data").cloned().unwrap_or(Value::Null)}))
}

fn page_body(kind: &str, page: u32, page_size: u32) -> Value {
    match kind {
        "stock" => json!({"goodsSearchField":2,"goodsSearchType":0,"skuSearchField":1,"skuSearchType":0,"skuSearchKeywords":"","spuSearchField":1,"spuSearchType":0,"spuSearchKeywords":"","goodsStatus":0,"dimType":0,"sortByType":13,"calcTotalCount":false,"currentPage":page,"pageSize":page_size}),
        "goods" => json!({"hasSpuShortName":null,"hasDefaultPurchasePrice":null,"codeSearchField":1,"codeSearchType":0,"spuGoodsStatus":0,"currentPage":page,"pageSize":page_size}),
        "specs" => json!({"codeSearchField":1,"codeSearchType":0,"goodsStatusList":[0],"mergeStatus":null,"containDefaultSkuPositionType":1,"calcTotalCount":false,"currentPage":page,"pageSize":page_size}),
        "combo" => json!({"searchField":0,"searchType":0,"goodsStatus":0,"suiteType":1,"detailSearchField":0,"detailSearchType":0,"currentPage":page,"pageSize":page_size}),
        "stockin" => json!({"containSkuType":0,"containSkuIdList":[],"currentPage":page,"pageSize":page_size}),
        "stockout" => json!({"calcTotalCount":false,"currentPage":page,"pageSize":page_size}),
        "transfer" => json!({"currentPage":page,"pageSize":page_size}),
        _ => json!({}),
    }
}

pub(crate) fn identity(cookie: &str) -> Result<(String,String)> {
    let response = call("GET", "/api/main/setting/tenant/query", None, cookie)?;
    parse_identity(&response)
}

#[cfg(test)]
#[test]
fn wdt_http_identity_responses() {
    let reply = |v| normalize(200, || Ok(v)).and_then(|r| parse_identity(&r));
    assert_eq!(reply(json!({"success":true,"data":{"tenantId":"ab01","tenantName":"企业甲"}})), Ok(("ab01".into(),"企业甲".into())));
    assert_eq!(reply(json!({"errorCode":403,"data":{"tenantId":"ab01"}})),Err("permission_denied"));
    assert_eq!(reply(json!({"success":false,"data":{"tenantId":"ab01"}})),Err("platform_error"));
    assert_eq!(reply(json!({"errorCode":200,"data":{}})),Err("identity_unverified"));
    assert_eq!(normalize(401,||panic!()),Err("login_required"));
    assert_eq!(normalize(429,||panic!()),Err("rate_limited"));
}

#[cfg(test)]
#[test]
fn wdt_stock_filter_helpers() {
    assert_eq!(stock_tokens(" 1, 2\n3\r\n, "), vec!["1", "2", "3"]);
    assert_eq!(stock_scalar("1234567890123"), json!(1234567890123i64));
    assert_eq!(stock_scalar("DEMO-SKU-001"), json!("DEMO-SKU-001"));
    assert_eq!(stock_ids(&["11".into(), "13".into()]), json!([11, 13]));
    assert_eq!(stock_bool("true"), Ok(true));
    assert_eq!(stock_bool("0"), Ok(false));
    assert_eq!(stock_bool("maybe"), Err("invalid_arguments"));
    assert_eq!(stock_condition_code("available_gte"), Ok(5));
    assert_eq!(stock_condition_code("purchase_lte"), Ok(10));
    assert_eq!(stock_condition_code("bad"), Err("invalid_arguments"));
    assert_eq!(stock_sort_code("default"), Ok(13));
    assert_eq!(stock_sort_code("stock_desc"), Ok(16));
    assert_eq!(stock_sort_code("bad"), Err("invalid_arguments"));
    let mut seen = std::collections::HashSet::new();
    for f in STOCK_ITEM_FIELDS { assert!(seen.insert(*f), "duplicate stock item field: {f}"); }
}

fn parse_identity(response: &Value) -> Result<(String,String)> {
    if response["ok"] != true { return Err("identity_unverified"); }
    let data = &response["data"];
    let id = match &data["tenantId"] {
        Value::String(id) => id.clone(),
        Value::Number(n) if n.is_u64() => n.to_string(),
        _ => return Err("identity_unverified"),
    };
    if id.is_empty() || id=="0" || id.len()>128 || !id.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c,b'-'|b'_')) {
        return Err("identity_unverified");
    }
    let name = ["tenantName","companyName","name"].iter()
        .find_map(|k| data[*k].as_str().map(str::trim).filter(|s| !s.is_empty() && s.chars().count()<=128 && !s.chars().any(char::is_control)))
        .map(str::to_owned).unwrap_or_else(||format!("旺店通企业 {id}"));
    Ok((id,name))
}

fn stock_tokens(s: &str) -> Vec<String> {
    s.split(|c| c == ',' || c == '\n' || c == '\r')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(str::to_owned)
        .collect()
}

fn stock_scalar(s: &str) -> Value {
    if let Ok(n) = s.parse::<i64>() { json!(n) } else { json!(s) }
}

fn stock_ids(v: &[String]) -> Value {
    Value::Array(v.iter().map(|s| stock_scalar(s.trim())).collect())
}

fn stock_bool(s: &str) -> Result<bool> {
    match s.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "y" => Ok(true),
        "false" | "0" | "no" | "n" => Ok(false),
        _ => Err("invalid_arguments"),
    }
}

fn stock_condition_code(s: &str) -> Result<i64> {
    match s {
        "quality_gte" => Ok(1),
        "quality_lte" => Ok(2),
        "send_gte" => Ok(3),
        "send_lte" => Ok(4),
        "available_gte" => Ok(5),
        "available_lte" => Ok(6),
        "defect_gte" => Ok(7),
        "defect_lte" => Ok(8),
        "purchase_gte" => Ok(9),
        "purchase_lte" => Ok(10),
        _ => Err("invalid_arguments"),
    }
}

fn stock_sort_code(s: &str) -> Result<i64> {
    match s {
        "default" => Ok(13),
        "warehouse_sku" => Ok(1),
        "warehouse_short_name" => Ok(2),
        "warehouse_goods_name" => Ok(5),
        "stock_asc" => Ok(15),
        "stock_desc" => Ok(16),
        _ => Err("invalid_arguments"),
    }
}

// 库存查询默认返回的 items 字段：身份/仓库、库存数量与占用、成本、预警及常用销量。
// 原始 page 响应仍保留全部字段，--fields 也可从原始字段中任选投影。
const STOCK_ITEM_FIELDS: &[&str] = &[
    "warehouseId","warehouseName","warehouseType","warehouseTypeName",
    "skuId","skuNo","skuName","skuShortName","barcode","spuId","spuNo","spuName","spuShortName",
    "color","size","unitNameText","goodsStatus","goodsTypeName","goodsCategoryName","brandName",
    "goodsLabelsText","defaultSkuPosition","skuRemark","stockCreateTime","wmsSyncTime",
    "stockNum","qualityNum","availableNum","assignableStockNum","defectNum","stockDefectNum",
    "outerDefectiveNum","outerQualityNum","qualityOccupiedNum","stockLockNum","sendNum",
    "unauditedNum","auditedNum","waitAuditPurchaseNum","purchaseInTransitNum","purchaseUnUsedNum",
    "purchaseReturnStockNum","purchaseStockinPlanNum","toTransferNum","transferNum","preSaleNum",
    "specialSaleNum","noPaySaleNum","virtualNum","outerStockNum","outsourceStockOutOccupyNum",
    "outsourceStockInTransitNum","productionNum","productionWaitingOutNum","refundInTransitNum",
    "checkStockOccupyNum","abnormalStockNum","occupiedNum","qualityInspectionZoneStock","diffStockNum",
    "vipRealTimeStockNum","refCostPrice","weightedCostPrice","costPrice","sumCostPrice",
    "lastPurchasePrice","skuWarehouseFixedCost","defectCostPrice","retailPrice","wholesalePrice",
    "safeStockMin","safeStockMax","alarmDayMin","alarmDayMax",
    "day1TotalSalesNum","day7TotalSalesNum","day30TotalSalesNum","day1AverageNum","day30SalesNum",
    "day30ConsignNum","day30ReturnNum",
];

fn stock_page(
    mut filters: Value,
    filter_json: Option<&str>,
    fields: Option<&str>,
    mut post: impl FnMut(&str, &Value) -> Result<Value>,
) -> Result<Value> {
    if let Some(raw) = filter_json {
        let Ok(Value::Object(extra)) = serde_json::from_str(raw) else {
            return Err("invalid_filter_json");
        };
        for (key, value) in extra {
            filters[key] = value;
        }
    }
    // Use the actual request after merging advanced filters, including pagination.
    let positive = |key: &str| {
        filters[key].as_u64()
            .filter(|v| (1..=u64::from(u32::MAX)).contains(v))
            .ok_or("invalid_arguments")
    };
    let page = positive("currentPage")?;
    let size = positive("pageSize")?;
    let data = post("/api/main/wms/stock/query/page", &filters)?;
    let rows = data.pointer("/data/data").and_then(Value::as_array)
        .ok_or("invalid_response")?;
    if rows.len() as u64 > size || rows.iter().any(|r| !r.as_object().is_some_and(|m| !m.is_empty())) {
        return Err("invalid_response");
    }

    let mut count_filters = filters.clone();
    if let Some(obj) = count_filters.as_object_mut() {
        for key in ["calcTotalCount", "currentPage", "pageSize"] {
            obj.remove(key);
        }
    }
    let count = post("/api/main/wms/stock/query/count", &count_filters)?;
    let total = count["data"].as_u64()
        .or_else(|| count["data"].as_str()?.parse::<u64>().ok())
        .ok_or("invalid_response")?;
    let offset = (page - 1) * size;
    if rows.is_empty() != (offset >= total) || rows.len() as u64 > total.saturating_sub(offset) {
        return Err("invalid_response");
    }
    let requested = fields.map(|s| s.split(',').map(str::trim)
        .filter(|name| !name.is_empty()).collect::<Vec<_>>())
        .filter(|names| !names.is_empty());
    let names = requested.as_deref().unwrap_or(STOCK_ITEM_FIELDS);
    let items: Vec<Value> = rows.iter().map(|row| {
        let mut item = serde_json::Map::new();
        for &name in names {
            if requested.is_some() || row.get(name).is_some() {
                item.insert(name.to_owned(), row[name].clone());
            }
        }
        Value::Object(item)
    }).collect();
    Ok(json!({"page":data, "count":count, "total":total, "totalPages":total.div_ceil(size),
        "filters":filters, "items":items}))
}

#[cfg(test)]
mod stock_tests {
    use super::*;

    #[test]
    fn wdt_stock_uses_final_filters_for_page_count_and_projection() {
        let q = page_body("stock", 1, 20);
        let mut calls = 0;
        let result = stock_page(q, Some(r#"{"pageSize":2,"currentPage":3,"brandList":[1]}"#),
            Some("skuNo, availableNum"), |path, body| {
                calls += 1;
                assert_eq!(body["brandList"], json!([1]));
                match calls {
                    1 => {
                        assert!(path.ends_with("/page"));
                        assert_eq!(body["pageSize"], 2);
                        assert_eq!(body["currentPage"], 3);
                        normalize(200, || Ok(json!({"errorCode":200,"data":{"data":[
                            {"skuNo":"DEMO-001","availableNum":"8","extra":true}
                        ]}})))
                    }
                    2 => {
                        assert!(path.ends_with("/count"));
                        for key in ["currentPage","pageSize","calcTotalCount"] {
                            assert!(body.get(key).is_none());
                        }
                        normalize(200, || Ok(json!({"code":0,"data":"5"})))
                    }
                    _ => panic!("extra request"),
                }
            }).unwrap();
        assert_eq!(calls, 2);
        assert_eq!(result["total"], 5);
        assert_eq!(result["totalPages"], 3);
        assert_eq!(result["items"], json!([{"skuNo":"DEMO-001","availableNum":"8"}]));
        assert_eq!(result["page"]["data"]["data"][0]["extra"], true);
    }

    #[test]
    fn wdt_stock_rejects_invalid_pagination_before_query() {
        for raw in [r#"{"currentPage":0}"#, r#"{"pageSize":0}"#, r#"{"pageSize":-1}"#,
                    r#"{"pageSize":2.5}"#, r#"{"pageSize":null}"#, r#"{"pageSize":"bad"}"#] {
            assert_eq!(stock_page(page_body("stock", 1, 20), Some(raw), None, |_,_| panic!()),
                Err("invalid_arguments"));
        }
        assert_eq!(stock_page(page_body("stock", 0, 20), None, None, |_,_| panic!()), Err("invalid_arguments"));
        assert_eq!(stock_page(page_body("stock", 1, 0), None, None, |_,_| panic!()), Err("invalid_arguments"));
        assert_eq!(stock_page(page_body("stock", 1, 20), Some("[]"), None, |_,_| panic!()), Err("invalid_filter_json"));
    }

    #[test]
    fn wdt_stock_rejects_failures_and_malformed_rows_before_count() {
        for response in [json!({"errorCode":500,"data":{"data":[]}}),
                         json!({"code":"error","data":{"data":[]}}),
                         json!({"success":false,"data":{"data":[]}}),
                         json!({"code":200,"data":null}), json!({"data":{}}),
                         json!({"data":{"data":{}}}), json!({"data":{"data":[null]}})] {
            let result = stock_page(page_body("stock", 1, 20), None, None, |path,_| {
                assert!(path.ends_with("/page"));
                normalize(200, || Ok(response.clone()))
            });
            assert!(result.is_err());
        }
    }

    #[test]
    fn wdt_stock_empty_is_distinct_from_failed_or_inconsistent_count() {
        let run = |count: Value| stock_page(page_body("stock", 1, 20), None, None, |path,_| {
            let body = if path.ends_with("/page") { json!({"data":{"data":[]}}) } else { count.clone() };
            normalize(200, || Ok(body))
        });
        for bad in [json!({"errorCode":500,"data":0}), json!({"code":200,"data":null}),
                    json!({"data":-1}), json!({"data":"?"}), json!({"data":1})] {
            assert!(run(bad).is_err());
        }
        let empty = run(json!({"data":0})).unwrap();
        assert_eq!(empty["totalPages"], 0);
        assert_eq!(empty["items"], json!([]));
    }
}

pub(crate) fn query(cmd: &WdtSubCommand, cookie: &str) -> Result<Value> {
    use WdtSubCommand::*;
    match cmd {
        Login { .. } | MigrateSession => return Err("invalid_arguments"),
        Warehouses { include_disabled } => {
            let path = if *include_disabled { "/api/main/wms/warehouseinfo/auth/query/list" } else { "/api/main/wms/warehouseinfo/auth/query/list?disabled=false" };
            call("GET", path, None, cookie)
        }
        Stock { page, page_size, keyword, warehouse_id, warehouse_group_id, goods_field,
            goods_keyword, goods_exact, sku_field, sku_keyword, sku_exact, spu_field,
            spu_keyword, spu_exact, barcode, position, has_position, has_diff_stock,
            stock_condition, stock_value, label_id, exclude_label_id, brand_id, goods_status,
            category_path_id, spu_goods_type, warehouse_type, provider_type, provider_id,
            goods_provider_id, prop, created_start, created_end, sort, filter_json, fields } => {
            let mut q = page_body("stock", *page, *page_size);
            q["goodsStatus"] = json!(goods_status);
            q["sortByType"] = json!(stock_sort_code(sort)?);
            if !warehouse_id.is_empty() { q["warehouseIds"] = stock_ids(warehouse_id); }
            if !warehouse_group_id.is_empty() { q["warehouseGroupIds"] = stock_ids(warehouse_group_id); }
            if !warehouse_type.is_empty() { q["warehouseTypes"] = stock_ids(warehouse_type); }
            if let Some(f) = goods_field { q["goodsSearchField"] = json!(f); }
            if let Some(kw) = goods_keyword.as_deref() {
                q["goodsSearchField"] = json!(goods_field.unwrap_or(1));
                if *goods_exact {
                    let tokens = stock_tokens(kw);
                    if tokens.is_empty() { return Err("invalid_arguments"); }
                    q["goodsSearchType"] = json!(1);
                    q["accurateCodeSearchKeywords"] = json!(tokens);
                    q.as_object_mut().map(|o| o.remove("goodsSearchKeywords"));
                } else {
                    q["goodsSearchType"] = json!(0);
                    q["goodsSearchKeywords"] = json!(kw);
                }
            } else if *goods_exact {
                return Err("invalid_arguments");
            }
            let sku_text = sku_keyword.as_deref().or(keyword.as_deref());
            if let Some(kw) = sku_text {
                q["skuSearchField"] = json!(sku_field.unwrap_or(1));
                q["skuSearchType"] = json!(if *sku_exact { 1 } else { 0 });
                q["skuSearchKeywords"] = json!(kw);
            } else {
                q["skuSearchKeywords"] = json!("");
                if *sku_exact { return Err("invalid_arguments"); }
                if let Some(f) = sku_field { q["skuSearchField"] = json!(f); }
            }
            if let Some(kw) = spu_keyword.as_deref() {
                q["spuSearchField"] = json!(spu_field.unwrap_or(1));
                q["spuSearchType"] = json!(if *spu_exact { 1 } else { 0 });
                q["spuSearchKeywords"] = json!(kw);
            } else {
                if *spu_exact { return Err("invalid_arguments"); }
                if let Some(f) = spu_field { q["spuSearchField"] = json!(f); }
            }
            if let Some(v) = barcode { q["barcodeNew"] = json!(v); }
            if let Some(v) = position { q["defaultSkuPosition"] = json!(v); }
            if let Some(v) = has_position { q["hasPositionFlag"] = json!(stock_bool(v)?); }
            if let Some(v) = has_diff_stock { q["hasDiffStockNum"] = json!(stock_bool(v)?); }
            match (stock_condition.as_deref(), *stock_value) {
                (Some(name), Some(value)) => {
                    q["searchStockType"] = json!(stock_condition_code(name)?);
                    q["searchTargetNum"] = json!(value);
                }
                (None, None) => (),
                _ => return Err("invalid_arguments"),
            }
            if !label_id.is_empty() { q["labelList"] = stock_ids(label_id); }
            if !exclude_label_id.is_empty() { q["excludeLabelList"] = stock_ids(exclude_label_id); }
            if !brand_id.is_empty() { q["brandList"] = stock_ids(brand_id); }
            if !category_path_id.is_empty() {
                let paths: Vec<Value> = category_path_id.iter()
                    .map(|p| Value::Array(stock_tokens(p).iter().map(|s| stock_scalar(s)).collect()))
                    .filter(|v| v.as_array().is_some_and(|a| !a.is_empty()))
                    .collect();
                if paths.is_empty() { return Err("invalid_arguments"); }
                q["categoryPathIds"] = Value::Array(paths);
            }
            if let Some(v) = spu_goods_type { q["spuGoodsType"] = stock_scalar(v.trim()); }
            if let Some(v) = provider_type { q["providerType"] = json!(v); }
            if !provider_id.is_empty() { q["providerIds"] = stock_ids(provider_id); }
            if !goods_provider_id.is_empty() { q["goodsProviderIds"] = stock_ids(goods_provider_id); }
            for item in prop {
                let Some((k, v)) = item.split_once('=') else { return Err("invalid_arguments"); };
                let n = k.trim().parse::<u8>().map_err(|_| "invalid_arguments")?;
                if !(1..=10).contains(&n) { return Err("invalid_arguments"); }
                q[format!("prop{n}")] = json!(v);
            }
            if created_start.is_some() != created_end.is_some() { return Err("invalid_arguments"); }
            if let (Some(a), Some(b)) = (created_start, created_end) {
                q["goodsCreateStartTime"] = json!(a);
                q["goodsCreateEndTime"] = json!(b);
            }
            stock_page(q, filter_json.as_deref(), fields.as_deref(), |path, body| {
                call("POST", path, Some(body), cookie)
            })
        }
        Orders { tab, page, page_size } => {
            let mut q: Value = serde_json::from_str(ORDERS_TEMPLATE).map_err(|_| "invalid_response")?;
            if let Some(o) = q.as_object_mut() {
                o.insert("pageTab".into(), json!(tab));
                o.insert("currentPage".into(), json!(page));
                o.insert("pageSize".into(), json!(page_size));
            }
            call("POST", "/api/main/oms/tradeQuery/newQueryV2", Some(&q), cookie)
        }
        Goods { page, page_size } => call("POST", "/api/main/base/goods/spu/page", Some(&page_body("goods", *page, *page_size)), cookie),
        Specs { page, page_size } => call("POST", "/api/erp/base/sku/query", Some(&page_body("specs", *page, *page_size)), cookie),
        Combo { page, page_size } => call("POST", "/api/main/base/suite/page", Some(&page_body("combo", *page, *page_size)), cookie),
        Stockin { page, page_size, detail } => {
            if let Some(id) = detail {
                call("POST", "/api/main/wms/stockin/query/detail", Some(&json!({"stockinId": id, "isSplitDetail": true})), cookie)
            } else {
                call("POST", "/api/main/wms/stockin/page", Some(&page_body("stockin", *page, *page_size)), cookie)
            }
        }
        Stockout { page, page_size } => {
            let q = page_body("stockout", *page, *page_size);
            let data = call("POST", "/api/main/wms/stockout/order/page/query", Some(&q), cookie)?;
            let count = call("POST", "/api/main/wms/stockout/order/page/count", Some(&json!({})), cookie)?;
            Ok(json!({"page": data, "count": count}))
        }
        Transfer { page, page_size } => call("POST", "/api/main/wms/stock/transfer/order/query/page", Some(&page_body("transfer", *page, *page_size)), cookie),
        Ledger { start, end, page, page_size } => {
            let today = (chrono::Utc::now() + chrono::Duration::hours(8)).date_naive();
            let ed = end.clone().unwrap_or_else(|| today.format("%Y-%m-%d").to_string());
            let sd = start.clone().unwrap_or_else(|| (today - chrono::Duration::days(30)).format("%Y-%m-%d").to_string());
            let q = json!({"startDate":sd,"endDate":ed,"nameSearchField":1,"nameSearchType":0,"nameSearchKeywords":"","codeSearchField":1,"codeSearchType":0,"goodsStatusList":[0],"dateType":0,"tabType":1,"calcTotalCount":false,"currentPage":page,"pageSize":page_size});
            let data = call("POST", "/api/main/wms/stat/sales/stock/account/query", Some(&q), cookie)?;
            let mut q2 = q.clone();
            if let Some(o) = q2.as_object_mut() { o.remove("calcTotalCount"); o.remove("currentPage"); o.remove("pageSize"); }
            let count = call("POST", "/api/main/wms/stat/sales/stock/account/count", Some(&q2), cookie)?;
            Ok(json!({"page": data, "count": count}))
        }
        Waybill { logistics_no, code } => {
            let mut body = json!({"logisticsNo": logistics_no});
            if let Some(c) = code { body["sysLogisticsCode"] = json!(c); }
            call("POST", "/api/main/oms/logistics/trace/list", Some(&body), cookie)
        }
        SalesAnalysis { date, part, page, page_size, shop_id, warehouse_id, logistics_id, class_id, brand_id,
            salesman_id, anchor_id, order_status, plat_order_status, refund_status, refund_type, order_type,
            remark_flag, trade_label_id, order_from, province_id, city_id, region_id, plat_order_no, is_gift,
            is_follow_order, caliber_type, anchor_type, filter_json } => {
            let today = (chrono::Utc::now() + chrono::Duration::hours(8)).date_naive();
            let d = date.clone().unwrap_or_else(|| (today - chrono::Duration::days(1)).format("%Y-%m-%d").to_string());
            let mut filter = json!({"goods":{},"brandIds":[],"classIds":[],"isGift":[],"platOrderNo":[],"platOrderStatus":[],"omsOrderStatus":[],"mainRefundStatusList":[],"refundType":[],"shopIds":[],"orgPlatformQueryList":[],"orderFroms":[],"anchorType":anchor_type.unwrap_or(3),"anchorId":[],"warehouseIds":[],"logisticsIds":[],"provinceIds":[],"cityIds":[],"regionIds":[],"salesmanId":[],"isFollowOrder":is_follow_order.unwrap_or(1),"remarkFlags":[],"tradeLabelIds":[],"orderTypes":[],"caliberType":caliber_type.clone().unwrap_or_else(|| "106".into())});
            let set = |f: &mut Value, key: &str, v: &Vec<String>| { if !v.is_empty() { f[key] = json!(v); } };
            set(&mut filter, "shopIds", shop_id); set(&mut filter, "warehouseIds", warehouse_id);
            set(&mut filter, "logisticsIds", logistics_id); set(&mut filter, "classIds", class_id);
            set(&mut filter, "brandIds", brand_id); set(&mut filter, "salesmanId", salesman_id);
            set(&mut filter, "anchorId", anchor_id); set(&mut filter, "omsOrderStatus", order_status);
            set(&mut filter, "platOrderStatus", plat_order_status); set(&mut filter, "mainRefundStatusList", refund_status);
            set(&mut filter, "refundType", refund_type); set(&mut filter, "orderTypes", order_type);
            set(&mut filter, "remarkFlags", remark_flag); set(&mut filter, "tradeLabelIds", trade_label_id);
            set(&mut filter, "orderFroms", order_from); set(&mut filter, "provinceIds", province_id);
            set(&mut filter, "cityIds", city_id); set(&mut filter, "regionIds", region_id);
            set(&mut filter, "platOrderNo", plat_order_no); set(&mut filter, "isGift", is_gift);
            if let Some(js) = filter_json {
                if let Ok(Value::Object(m)) = serde_json::from_str::<Value>(js) {
                    for (k, v) in m { filter[k] = v; }
                } else { return Err("invalid_filter_json"); }
            }
            let dates = json!([{"fromDate": format!("{d} 00:00:00"), "toDate": format!("{d} 23:59:59"), "dateType":"DAY", "alias":"日期", "sgaTime":true}]);
            let mut out = json!({"date": d});
            if part != "detail" {
                let body = json!({"dates": dates, "filter": filter, "module":"saleGoodsOverviewDimensionList", "currency":"CNY"});
                out["overview"] = call("POST", "/api/ds-gw/ds-report/analysis/execute", Some(&body), cookie)?;
            }
            if part != "overview" {
                let body = json!({"dates": dates, "filter": filter, "pageInfo": {"pageSize": page_size, "pageNum": page}, "dimensionOriginList": ["dimensionListShopName"], "module":"saleGoodsAnalysisDimensionList", "currency":"CNY"});
                out["detail"] = call("POST", "/api/ds-gw/ds-report/analysis/execute", Some(&body), cookie)?;
            }
            Ok(out)
        }
    }
}
