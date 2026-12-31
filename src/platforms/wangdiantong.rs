use crate::model::*;
use std::collections::{HashMap, HashSet};
const REAUTH_REQUIRED: &str = "login_required";
fn collect(
    net: &crate::transport::Transport,
    day: NaiveDate,
    closed: NaiveDate,
    result: &mut ShopResult,
) -> AppResult<()> {
    if net.subject() != result.shop
        || result.date != day.to_string()
        || result.platform != Platform::Wangdiantong
    {
        return Err("identity_mismatch".into());
    }
    let expected_day = day.to_string();
    let read = |path: &str, body: &Value| -> AppResult<Value> {
        if path != DIRECTORY && shipping_request_day(path, body) != Some(expected_day.as_str()) {
            return Err("scope_mismatch".into());
        }
        response_data(net.read_json(path, body)?)
    };
    collect_with_reader(day, closed, result, read);
    Ok(())
}

fn collect_with_reader(
    day: NaiveDate,
    closed: NaiveDate,
    result: &mut ShopResult,
    mut read: impl FnMut(&str, &Value) -> AppResult<Value>,
) {
    let directory =
        direct_rows(&mut read, DIRECTORY, json!({})).and_then(|rows| directory_shops(&rows));
    // Unknown failures must also stop all subsequent requests.
    let shipping = match &directory {
        Err(reason) => Err(reason.clone()),
        Ok(shops) => shipping_day(day, closed, Some(shops), || {
            direct_shipping(read, &day.to_string())
        }),
    };
    record_result(result, directory, shipping);
    for section in result.sections.values_mut() {
        section.transport = Some(Transport::Http)
    }
    result.finish();
}
fn shipping_request_day<'a>(path: &str, body: &'a Value) -> Option<&'a str> {
    let day = body["startDate"].as_str()?;
    parse_date(day).ok()?;
    let mut expected = json!({"startDate":day,"endDate":day,"dateType":0,"type":2});
    match path {
        DETAIL => {
            expected["currentPage"] = json!(1);
            expected["pageSize"] = json!(DIRECT_PAGE_SIZE);
        }
        SUM => (),
        _ => return None,
    }
    (body == &expected).then_some(day)
}
use chrono::NaiveDate;
use serde::Serialize;
use serde_json::{json, Map, Value};
const DIRECTORY: &str = "/api/main/base/shop/query/page";
const DETAIL: &str = "/api/main/oms/exportTrade/queryPageStatSalesDaysellByShop";
const SUM: &str = "/api/main/oms/exportTrade/querySumStatSalesDaysellByShop";
const DIRECTORY_LABEL: &str = "启用店铺目录";
const SALES_LABEL: &str = "订单发货报表·销售统计";
const COUNTS: [&str; 8] = [
    "salesNum",
    "sendNum",
    "packageNum",
    "refundOrderNum",
    "afterRefundUnreceivedNum",
    "afterOnlyRefundNum",
    "afterRefundReturnNum",
    "afterRefundCompensateNum",
];
const AMOUNTS: [&str; 7] = [
    "salesAmount",
    "sendAmount",
    "refundAmount",
    "afterRefundUnreceivedAmount",
    "afterRefundOnlyAmount",
    "afterRefundAmount",
    "afterRefundCompensateAmount",
];

fn response_data(mut body: Value) -> AppResult<Value> {
    if body["success"] != true || body["errorCode"] != 200 || !body["data"].is_object() {
        return Err("旺店通未返回成功的报表数据。".into());
    }
    Ok(body["data"].take())
}

fn count(value: &Value) -> Option<u64> {
    match value.as_str().map(str::trim) {
        Some(text) if text.bytes().all(|c| c.is_ascii_digit()) => text.parse().ok(),
        _ => value.as_u64(),
    }
}

fn amount(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.trim().parse().ok())
        .filter(|n| n.is_finite() && *n >= 0.0)
}

struct Page {
    rows: Vec<Value>,
    total: usize,
}

fn page(mut data: Value) -> AppResult<Page> {
    let number = |key: &str| {
        count(&data[key])
            .and_then(|n| usize::try_from(n).ok())
            .ok_or_else(|| format!("旺店通分页字段 {key} 无效。"))
    };
    let (current, size, total, pages) = (
        number("currentPage")?,
        number("pageSize")?,
        number("totalCount")?,
        number("totalPage")?,
    );
    let Value::Array(rows) = data["data"].take() else {
        return Err("旺店通未返回分页明细。".into());
    };
    if current != 1
        || size == 0
        || rows.len() > total
        || rows.len() > size
        || (total > 0 && pages != total.div_ceil(size))
        || (total == 0 && pages > 1)
    {
        return Err("旺店通分页位置或条数不一致。".into());
    }
    Ok(Page { rows, total })
}

fn complete_page(first: Page, enlarge: impl FnOnce() -> AppResult<Page>) -> AppResult<Vec<Value>> {
    if first.rows.len() == first.total {
        return Ok(first.rows);
    }
    let full = enlarge()?;
    if first.total != full.total || full.rows.len() != full.total {
        return Err("旺店通扩大分页后仍无法核对全部店铺条数。".into());
    }
    Ok(full.rows)
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Store {
    shop_id: String,
    shop_name: String,
    platform_id: String,
    platform_name: String,
    platform_shop_name: Option<String>,
}

fn text_field<'a>(row: &'a Value, key: &str) -> Option<&'a str> {
    row[key].as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn store(row: &Value) -> AppResult<Store> {
    let id = |key: &str| {
        text_field(row, key)
            .map(str::to_owned)
            .or_else(|| row[key].as_u64().map(|n| n.to_string()))
            .ok_or_else(|| format!("旺店通店铺缺少 {key}。"))
    };
    Ok(Store {
        shop_id: id("shopId")?,
        shop_name: text_field(row, "shopName")
            .ok_or("旺店通店铺缺少店名。")?
            .into(),
        platform_id: id("platformId")?,
        platform_name: text_field(row, "platformName")
            .ok_or("旺店通店铺缺少平台名称。")?
            .into(),
        platform_shop_name: text_field(row, "platformShopName")
            .filter(|s| *s != "-")
            .map(str::to_owned),
    })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DirectoryShop {
    #[serde(flatten)]
    store: Store,
    shop_group_name: Option<String>,
}

fn directory_shops(rows: &[Value]) -> AppResult<Vec<DirectoryShop>> {
    let mut seen = HashSet::new();
    rows.iter()
        .filter(|r| count(&r["disabled"]) == Some(0) || r["disabledStr"] == "启用")
        .map(|row| {
            let store = store(row)?;
            if !seen.insert(store.shop_id.clone()) {
                return Err("旺店通启用目录包含重复的 shopId。".into());
            }
            Ok(DirectoryShop {
                store,
                shop_group_name: text_field(row, "shopGroupName").map(str::to_owned),
            })
        })
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ShippingShop {
    #[serde(flatten)]
    store: Store,
    metrics: Map<String, Value>,
}

fn shipping_row(row: &Value, day: &str) -> AppResult<ShippingShop> {
    if row["salesDateStart"] != day
        || row["salesDateEnd"] != day
        || (!row["salesDate"].is_null() && row["salesDate"] != "" && row["salesDate"] != day)
        || !(row["salesDateStr"] == "" || row["salesDateStr"] == day)
    {
        return Err("旺店通明细含非目标统计日或跨日的记录。".into());
    }
    let mut metrics = Map::new();
    for key in COUNTS {
        let n = count(&row[key]).ok_or_else(|| format!("旺店通明细的 {key} 不是非负整数。"))?;
        metrics.insert(key.into(), json!(n));
    }
    for key in AMOUNTS {
        let n =
            amount(&row[key]).ok_or_else(|| format!("旺店通明细的 {key} 不是有限非负金额。"))?;
        metrics.insert(key.into(), json!(n));
    }
    Ok(ShippingShop {
        store: store(row)?,
        metrics,
    })
}

struct ControlTotals {
    sent: u64,
    refunded: u64,
}

fn control_totals(data: &Value, day: &str) -> AppResult<ControlTotals> {
    for key in ["sendNumList", "salesNumList", "refundOrderNumList"] {
        if !data[key]
            .as_array()
            .is_some_and(|list| list.len() == 1 && list[0]["date"] == day)
        {
            return Err(format!("旺店通汇总的 {key} 不是目标单日。"));
        }
    }
    Ok(ControlTotals {
        sent: count(&data["sendNum"]).ok_or("旺店通汇总的发货订单数无效。")?,
        refunded: count(&data["refundOrderNum"]).ok_or("旺店通汇总的退款售后单数无效。")?,
    })
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Totals {
    send_num: u64,
    after_refund_return_num: u64,
    refund_order_num: u64,
}

#[derive(Serialize)]
struct ShippingReport {
    totals: Totals,
    shops: Vec<ShippingShop>,
    #[serde(skip)]
    returned: usize,
}

enum ShippingDay {
    Unpublished,
    Empty,
    Ready(ShippingReport),
}

fn shipping_day(
    date: NaiveDate,
    last_closed_day: NaiveDate,
    directory: Option<&[DirectoryShop]>,
    read: impl FnOnce() -> AppResult<(Vec<Value>, Option<ControlTotals>)>,
) -> AppResult<ShippingDay> {
    if date > last_closed_day {
        return Ok(ShippingDay::Unpublished);
    }
    let day = date.to_string();
    let (rows, control) = read()?;
    if rows.is_empty() {
        return Ok(ShippingDay::Empty);
    }
    let returned = rows.len();
    let mut shops = Vec::with_capacity(returned);
    let mut totals = Totals::default();
    let mut positions = HashMap::new();
    for row in rows {
        let shop = shipping_row(&row, &day)?;
        if positions
            .insert(shop.store.shop_id.clone(), shops.len())
            .is_some()
        {
            return Err("旺店通销售统计含重复的 shopId，无法核对按店维度。".into());
        }
        for (key, sum) in [
            ("sendNum", &mut totals.send_num),
            ("afterRefundReturnNum", &mut totals.after_refund_return_num),
            ("refundOrderNum", &mut totals.refund_order_num),
        ] {
            let n = shop.metrics[key].as_u64().ok_or("旺店通订单数缺失。")?;
            *sum = sum.checked_add(n).ok_or("旺店通订单合计超出范围。")?;
        }
        shops.push(shop);
    }
    let control = control.ok_or("旺店通未返回同日全店汇总，无法核对统计范围。")?;
    if control.sent != totals.send_num || control.refunded != totals.refund_order_num {
        return Err("旺店通明细的发货订单数或退款售后单数与全店汇总不一致。".into());
    }
    for entry in directory.into_iter().flatten() {
        if let Some(&index) = positions.get(&entry.store.shop_id) {
            if let Some(alias) = &entry.store.platform_shop_name {
                shops[index].store.platform_shop_name = Some(alias.clone());
            }
        } else {
            shops.push(ShippingShop {
                store: entry.store.clone(),
                metrics: COUNTS
                    .into_iter()
                    .chain(AMOUNTS)
                    .map(|key| (key.into(), Value::Null))
                    .collect(),
            });
        }
    }
    Ok(ShippingDay::Ready(ShippingReport {
        totals,
        shops,
        returned,
    }))
}

fn record_result(
    result: &mut ShopResult,
    directory: AppResult<Vec<DirectoryShop>>,
    shipping: AppResult<ShippingDay>,
) {
    result.login_required = [directory.as_ref().err(), shipping.as_ref().err()]
        .into_iter()
        .flatten()
        .any(|e| e == REAUTH_REQUIRED);
    let count = directory.as_ref().ok().map(Vec::len);
    let dir = match directory {
        Ok(shops) => Section::new(
            DIRECTORY_LABEL,
            None,
            Status::Ok,
            shops.len(),
            shops.len(),
            json!({"shops":shops}),
        ),
        Err(e) => Section::error(DIRECTORY_LABEL, e),
    };
    result
        .sections
        .insert("shopDirectory".into(), dir.from_source(DIRECTORY));
    let mut summary = json!({"启用店铺数":count, "报表返回店铺数":null, "发货订单量合计":null,
        "退货退款订单量合计":null, "退款售后单数合计":null, "各店数据":[]});
    let mut section = match shipping {
        Ok(ShippingDay::Unpublished) => Section::absent(
            SALES_LABEL,
            "目标日的静态日报尚未产出，旺店通在次日零点左右开始计算。",
        ),
        Ok(ShippingDay::Empty) => {
            summary["报表返回店铺数"] = json!(0);
            Section::absent(SALES_LABEL, "当日报表暂无任何店铺记录，无法核实各店零单。")
        }
        Ok(ShippingDay::Ready(report)) => {
            summary["报表返回店铺数"] = json!(report.returned);
            summary["发货订单量合计"] = json!(report.totals.send_num);
            summary["退货退款订单量合计"] = json!(report.totals.after_refund_return_num);
            summary["退款售后单数合计"] = json!(report.totals.refund_order_num);
            summary["各店数据"] = report.shops.iter().map(|s| json!({
                "shopId":s.store.shop_id,"shop":s.store.shop_name,"platform":s.store.platform_name,
                "platformShop":s.store.platform_shop_name,"发货订单量":s.metrics["sendNum"],
                "退货退款订单量":s.metrics["afterRefundReturnNum"],"退款售后单数":s.metrics["refundOrderNum"],
            })).collect();
            Section::new(
                SALES_LABEL,
                None,
                if report.returned < report.shops.len() {
                    Status::Partial
                } else {
                    Status::Ok
                },
                report.returned,
                report.shops.len(),
                json!(report),
            )
        }
        Err(e) => Section::error(SALES_LABEL, e),
    };
    section.date = Some(result.date.clone());
    result
        .sections
        .insert("orderShipping".into(), section.from_source(DETAIL));
    if let Value::Object(fields) = summary {
        result.summary = fields;
    }
}

pub(crate) fn record_failure(result: &mut ShopResult, date: NaiveDate, reason: &str) {
    let shipping = shipping_day(date, yesterday(), None, || Err(reason.into()));
    record_result(result, Err(reason.into()), shipping);
}

const DIRECT_PAGE_SIZE: usize = 2000;
fn direct_rows(
    read: &mut impl FnMut(&str, &Value) -> AppResult<Value>,
    endpoint: &str,
    mut payload: Value,
) -> AppResult<Vec<Value>> {
    payload["currentPage"] = json!(1);
    payload["pageSize"] = json!(DIRECT_PAGE_SIZE);
    let response = page(read(endpoint, &payload)?)?;
    if response.rows.len() != response.total {
        return Err("旺店通直连未返回完整分页，无法核对全部店铺。".into());
    }
    Ok(response.rows)
}

fn direct_shipping(
    mut read: impl FnMut(&str, &Value) -> AppResult<Value>,
    day: &str,
) -> AppResult<(Vec<Value>, Option<ControlTotals>)> {
    let payload = json!({"startDate":day,"endDate":day,"dateType":0,"type":2});
    let rows = direct_rows(&mut read, DETAIL, payload.clone())?;
    if rows.is_empty() {
        return Ok((rows, None));
    }
    let totals = control_totals(&read(SUM, &payload)?, day)?;
    Ok((rows, Some(totals)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{parse_date, Platform};

    const DAY: &str = "2026-11-27";
    fn day() -> NaiveDate {
        parse_date(DAY).unwrap()
    }

    #[test]
    fn directory_failure_stops_before_shipping_and_preserves_reason() {
        for reason in [
            REAUTH_REQUIRED,
            "authorization_missing",
            "permission_denied",
            "rate_limited",
            "verification_required",
            "identity_mismatch",
            "identity_unverified",
            "unknown_error",
        ] {
            let mut report = ShopResult::new(&target(), DAY);
            let mut calls = Vec::new();
            collect_with_reader(day(), day(), &mut report, |path, _| {
                calls.push(path.to_owned());
                Err(reason.into())
            });
            assert_eq!(calls, [DIRECTORY]);
            assert_eq!(report.login_required, reason == REAUTH_REQUIRED);
            for key in ["shopDirectory", "orderShipping"] {
                assert_eq!(report.sections[key].status, Status::Error);
                assert_eq!(report.sections[key].message.as_deref(), Some(reason));
            }
            assert!(report.summary["发货订单量合计"].is_null());
            assert_eq!(report.summary["各店数据"], json!([]));
        }
    }

    #[test]
    fn rejected_or_invalid_directory_never_requests_shipping() {
        for body in [
            json!({"success":false,"errorCode":429}),
            json!({"success":true,"errorCode":200,"data":{
                "currentPage":1,"pageSize":2000,"totalCount":2,"totalPage":1,
                "data":[entry("1"),entry("1")]}}),
        ] {
            let mut report = ShopResult::new(&target(), DAY);
            let mut calls = Vec::new();
            collect_with_reader(day(), day(), &mut report, |path, _| {
                calls.push(path.to_owned());
                response_data(body.clone())
            });
            assert_eq!(calls, [DIRECTORY]);
            assert_eq!(report.sections["orderShipping"].status, Status::Error);
        }
    }

    #[test]
    fn local_http_directory_detail_and_controls() {
        let (base, server) = crate::platforms::stockin::tests::start_mock_server(3, |request| {
            let data = match request.path.as_str() {
                DIRECTORY => {
                    json!({"currentPage":1,"pageSize":2000,"totalCount":1,"totalPage":1,"data":[entry("1")]})
                }
                DETAIL => {
                    json!({"currentPage":1,"pageSize":2000,"totalCount":1,"totalPage":1,"data":[sale("1")]})
                }
                SUM => sum(),
                _ => panic!("unexpected source"),
            };
            (200, json!({"success":true,"errorCode":200,"data":data}))
        });
        let net = crate::transport::Transport::fixture(&base, false);
        let mut report = ShopResult::new(&target(), DAY);
        assert!(collect(&net, day(), day(), &mut report).is_err());
        report.shop = net.subject().to_owned();
        collect(&net, day(), day(), &mut report).unwrap();
        assert_eq!(report.summary["发货订单量合计"], 10);
        assert_eq!(report.summary["退货退款订单量合计"], 2);
        server.join().unwrap();
    }
    fn target() -> ShopTarget {
        ShopTarget {
            platform: Platform::Wangdiantong,
            shop: "测试租户".into(),

            account: None,
            seller_id: Some("tenant-01".into()),
        }
    }
    fn entry(id: &str) -> Value {
        json!({"shopId":id,"shopName":format!("店{id}"),"platformId":"69","platformName":"抖音",
            "platformShopName":"-","shopGroupName":"组","disabled":0,"accountNick":"私密账号"})
    }
    fn sale(id: &str) -> Value {
        let mut row = entry(id);
        row["platformName"] = json!("放心购(抖音小店)");
        row["salesDateStart"] = json!(DAY);
        row["salesDateEnd"] = json!(DAY);
        row["salesDate"] = json!(DAY);
        row["salesDateStr"] = json!("");
        for key in COUNTS {
            row[key] = json!("0");
        }
        for key in AMOUNTS {
            row[key] = json!(0);
        }
        row["salesAmount"] = json!("260827.6");
        row["sendNum"] = json!("10");
        row["packageNum"] = json!(21);
        row["afterRefundReturnNum"] = json!("2");
        row["refundOrderNum"] = json!(5);
        row
    }
    fn sum() -> Value {
        json!({"sendNum":10,"refundOrderNum":"5","salesNumList":[{"date":DAY,"num":"23"}],
            "sendNumList":[{"date":DAY,"num":"10"}],"refundOrderNumList":[{"date":DAY,"num":"5"}]})
    }
    fn result(dir: AppResult<Vec<DirectoryShop>>, shipping: AppResult<ShippingDay>) -> ShopResult {
        let mut r = ShopResult::new(&target(), DAY);
        record_result(&mut r, dir, shipping);
        r.finish();
        r
    }

    #[test]
    fn parses_full_directory_pages_before_filtering_or_exporting_fields() {
        let mut alias = entry("1");
        alias["platformShopName"] = json!(" 平台名 ");
        let mut disabled = entry("2");
        disabled["disabled"] = json!(1);
        disabled["disabledStr"] = json!("停用");
        let mut enabled = entry("3");
        enabled["disabled"] = Value::Null;
        enabled["disabledStr"] = json!("启用");
        let short =
            json!({"currentPage":"1","pageSize":1,"totalCount":"3","totalPage":"3","data":[alias]});
        let full = json!({"currentPage":1,"pageSize":"2000","totalCount":3,"totalPage":1,"data":[alias,disabled,enabled]});
        let rows = complete_page(page(short.clone()).unwrap(), || page(full.clone())).unwrap();
        let dir = directory_shops(&rows).unwrap();
        assert_eq!(dir.len(), 2);
        assert_eq!(dir[0].store.platform_shop_name.as_deref(), Some("平台名"));
        assert!(dir[1].store.platform_shop_name.is_none());
        assert_eq!(
            json!(dir[0]),
            json!({"shopId":"1","shopName":"店1","platformId":"69",
            "platformName":"抖音","platformShopName":"平台名","shopGroupName":"组"})
        );
        assert!(complete_page(page(short.clone()).unwrap(), || page(short)).is_err());
        assert!(complete_page(page(full).unwrap(), || panic!("complete first page")).is_ok());
        assert!(directory_shops(&[entry("1"), entry("1")]).is_err());
        let mut bad = entry(" ");
        assert!(directory_shops(&[bad.clone()]).is_err());
        bad["shopId"] = json!(7);
        assert_eq!(directory_shops(&[bad]).unwrap()[0].store.shop_id, "7");
    }

    #[test]
    fn http_ships_only_full_pages_and_checks_same_day_summary() {
        let directory = directory_shops(&[entry("1"), entry("2")]).unwrap();
        let mut calls = Vec::new();
        let outcome = shipping_day(day(), day(), Some(&directory), || {
            direct_shipping(
                |endpoint, body| {
                    calls.push(endpoint.to_owned());
                    assert_eq!(shipping_request_day(endpoint, body), Some(DAY));
                    let data = if endpoint == DETAIL {
                        assert_eq!(body["pageSize"], DIRECT_PAGE_SIZE);
                        json!({"currentPage":1,"pageSize":DIRECT_PAGE_SIZE,"totalCount":1,"totalPage":1,"data":[sale("1")]})
                    } else {
                        assert_eq!(endpoint, SUM);
                        sum()
                    };
                    response_data(json!({"success":true,"errorCode":200,"data":data}))
                },
                DAY,
            )
        });
        assert_eq!(calls, [DETAIL, SUM]);
        let report = result(Ok(directory), outcome);
        assert_eq!(report.summary["发货订单量合计"], 10);
        assert_eq!(report.summary["退货退款订单量合计"], 2);
        let partial = direct_shipping(
            |endpoint, _| {
                assert_eq!(endpoint, DETAIL);
                Ok(
                    json!({"currentPage":1,"pageSize":1,"totalCount":2,"totalPage":2,"data":[sale("1")]}),
                )
            },
            DAY,
        );
        assert!(partial.is_err());
    }

    #[test]
    fn verifies_daily_metrics_enriches_by_id_and_leaves_missing_metrics_null() {
        let mut alias = entry("1");
        alias["platformShopName"] = json!("平台别名");
        let dir = directory_shops(&[entry("2"), alias]).unwrap();
        let shipping = shipping_day(day(), day(), Some(&dir), || {
            Ok((vec![sale("1")], Some(control_totals(&sum(), DAY)?)))
        });
        let r = result(Ok(dir), shipping);
        assert_eq!(r.status, Status::Partial);
        assert_eq!(r.summary["启用店铺数"], 2);
        assert_eq!(r.summary["报表返回店铺数"], 1);
        assert_eq!(r.summary["发货订单量合计"], 10);
        assert_eq!(r.summary["退货退款订单量合计"], 2);
        assert_eq!(r.summary["退款售后单数合计"], 5);
        assert_eq!(
            r.summary["各店数据"][0],
            json!({"shopId":"1","shop":"店1","platform":"放心购(抖音小店)",
            "platformShop":"平台别名","发货订单量":10,"退货退款订单量":2,"退款售后单数":5})
        );
        let section = &r.sections["orderShipping"];
        assert_eq!(section.date.as_deref(), Some(DAY));
        assert_eq!(section.source.as_deref(), Some(DETAIL));
        let shops = &section.data["shops"];
        assert_eq!(shops[0]["metrics"].as_object().unwrap().len(), 15);
        assert_eq!(shops[0]["metrics"]["salesAmount"], 260827.6);
        assert_eq!(shops[0]["metrics"]["packageNum"], 21);
        assert_eq!(shops[1]["shopId"], "2");
        assert!(shops[1]["metrics"]["sendNum"].is_null());
        assert!(r.summary["各店数据"][1]["退货退款订单量"].is_null());
        assert!(!json!(r).to_string().contains("私密账号"));
    }

    #[test]
    fn rejects_mixed_days_duplicate_ids_invalid_numbers_and_wrong_control_totals() {
        for key in [
            "salesDateStart",
            "salesDateEnd",
            "salesDate",
            "salesDateStr",
            "shopId",
            "sendNum",
            "salesAmount",
        ] {
            let mut bad = sale("1");
            bad[key] = if key == "shopId" {
                json!(" ")
            } else {
                json!("2026-11-26")
            };
            assert!(shipping_row(&bad, DAY).is_err(), "{key}");
        }
        let mut valid = sale("1");
        valid["salesDateStr"] = json!(DAY);
        valid.as_object_mut().unwrap().remove("salesDate");
        assert!(shipping_row(&valid, DAY).is_ok());
        assert!(shipping_day(day(), day(), None, || Ok((vec![valid, sale("1")], None))).is_err());
        for key in ["sendNumList", "salesNumList", "refundOrderNumList"] {
            for invalid in [
                json!([]),
                json!([{"date":"2026-11-26"}]),
                json!([{"date":DAY},{"date":"2026-11-26"}]),
            ] {
                let mut s = sum();
                s[key] = invalid;
                assert!(control_totals(&s, DAY).is_err(), "{key}");
            }
        }
        for key in ["sendNum", "refundOrderNum"] {
            let mut s = sum();
            s[key] = json!(0);
            assert!(shipping_day(day(), day(), None, || Ok((
                vec![sale("1")],
                Some(control_totals(&s, DAY)?)
            )))
            .is_err());
        }
        assert_eq!(count(&json!("18446744073709551615")), Some(u64::MAX));
        for v in [
            json!(""),
            json!("-1"),
            json!(-1),
            json!(1.5),
            json!("1.0"),
            json!(true),
            Value::Null,
        ] {
            assert!(count(&v).is_none());
        }
        for v in [
            json!("NaN"),
            json!("inf"),
            json!("-1"),
            json!("1e999"),
            Value::Null,
        ] {
            assert!(amount(&v).is_none());
        }
        let mut huge = sale("2");
        huge["sendNum"] = json!(u64::MAX);
        assert!(shipping_day(day(), day(), None, || Ok((vec![sale("1"), huge], None))).is_err());
    }

    #[test]
    fn empty_or_unpublished_report_never_manufactures_zero_and_missing_directory_is_partial() {
        let dir = directory_shops(&[entry("1")]).unwrap();
        for requested in [
            day().succ_opt().unwrap(),
            day().checked_add_days(chrono::Days::new(2)).unwrap(),
        ] {
            let shipping = shipping_day(requested, day(), Some(&dir), || {
                panic!("unpublished day queried")
            });
            assert!(matches!(shipping, Ok(ShippingDay::Unpublished)));
        }
        let shipping = shipping_day(day(), day(), Some(&dir), || Ok((vec![], None)));
        let empty = result(Ok(dir), shipping);
        assert_eq!(empty.sections["orderShipping"].status, Status::NotAvailable);
        assert_eq!(empty.summary["报表返回店铺数"], 0);
        assert_eq!(empty.summary["发货订单量合计"], Value::Null);
        assert_eq!(empty.summary["各店数据"], json!([]));
        let shipping = shipping_day(day(), day(), None, || {
            Ok((vec![sale("4")], Some(control_totals(&sum(), DAY)?)))
        });
        let partial = result(Err("目录不可用".into()), shipping);
        assert_eq!(partial.status, Status::Partial);
        assert_eq!(partial.summary["启用店铺数"], Value::Null);
        assert_eq!(partial.summary["各店数据"].as_array().unwrap().len(), 1);
        assert_eq!(partial.sections["shopDirectory"].status, Status::Error);
    }
}
