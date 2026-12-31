// 旺店通（慧策 ERP）只读查询：独立 HTTP + 本地保存的登录会话（Cookie），仅放行下列只读端点。
use crate::args::WdtSubCommand;
use serde_json::{json, Value};
use std::time::Duration;

type Result<T> = std::result::Result<T, &'static str>;
const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const ORDERS_TEMPLATE: &str = include_str!("../../packages/wangdiantong/wdt-orders-template.json");

fn code_of(v: &Value) -> Option<i64> {
    v.get("errorCode").or_else(|| v.get("code")).and_then(|x| {
        x.as_i64().or_else(|| x.as_str().and_then(|s| s.parse::<i64>().ok()))
    })
}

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
    let code = code_of(&v);
    if code == Some(401) { return Err("login_required"); }
    if code == Some(403) { return Err("permission_denied"); }
    if code == Some(429) { return Err("rate_limited"); }
    if v["success"] == false || v["ok"] == false { return Err("platform_error"); }
    let ok = matches!(code, Some(200 | 0)) || (code.is_none() && v.get("data").is_some_and(|d| !d.is_null()));
    let msg = v.get("msg").cloned().or_else(|| v.get("message").cloned()).unwrap_or(Value::Null);
    Ok(json!({"ok": ok, "errorCode": code, "msg": msg, "data": v.get("data").cloned().unwrap_or(Value::Null)}))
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

pub(crate) fn query(cmd: &WdtSubCommand, cookie: &str) -> Result<Value> {
    use WdtSubCommand::*;
    match cmd {
        Login { .. } | MigrateSession => return Err("invalid_arguments"),
        Warehouses { include_disabled } => {
            let path = if *include_disabled { "/api/main/wms/warehouseinfo/auth/query/list" } else { "/api/main/wms/warehouseinfo/auth/query/list?disabled=false" };
            call("GET", path, None, cookie)
        }
        Stock { page, page_size, keyword } => {
            let mut q = page_body("stock", *page, *page_size);
            q["skuSearchKeywords"] = json!(keyword.clone().unwrap_or_default());
            let data = call("POST", "/api/main/wms/stock/query/page", Some(&q), cookie)?;
            let mut q2 = q.clone();
            if let Some(o) = q2.as_object_mut() { o.remove("calcTotalCount"); o.remove("currentPage"); o.remove("pageSize"); }
            let count = call("POST", "/api/main/wms/stock/query/count", Some(&q2), cookie)?;
            Ok(json!({"page": data, "count": count}))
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
