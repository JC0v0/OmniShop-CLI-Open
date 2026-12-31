use crate::model::*;
use chrono::{DateTime, FixedOffset, Utc};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashSet;
const MAX_PAGES: usize = 50;
const MAX_ROWS: usize = 20_000;

fn applications(
    target: &ShopTarget,
    mut list: impl FnMut(usize) -> AppResult<Value>,
    mut detail: impl FnMut(&str) -> AppResult<Value>,
) -> AppResult<Vec<InvoiceRow>> {
    if target.platform == Platform::Wangdiantong {
        return Err("unsupported_platform".into());
    }
    // Kuaishou's normalized invoice responses must match the bound seller,
    // even if two sellers have identical display names.
    let seller = if target.platform == Platform::Kuaishou {
        Some(target.seller_id.as_deref()
            .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
            .ok_or("seller_binding_required")?)
    } else {
        None
    };
    let mut ids = HashSet::new();
    let mut rows = Vec::new();
    let mut expected = None;
    for page in 1..=MAX_PAGES {
        let data = list(page)?;
        if seller.is_some_and(|id| data["sellerId"].as_str() != Some(id)) {
            return Err("identity_mismatch".into());
        }
        let total = data["total"].as_u64().ok_or("total_missing")?;
        let orders = data["orders"].as_array().ok_or("orders_missing")?;
        if total > MAX_ROWS as u64
            || total != *expected.get_or_insert(total)
            || data["shop"] != target.shop
            || data["platform"] != target.platform.key()
            || data["page"] != page
            || (orders.is_empty() && total != 0)
        {
            return Err("invalid_page".into());
        }
        for order in orders {
            let id = order
                .as_str()
                .filter(|id| !id.is_empty() && id.len() <= 128)
                .ok_or("order_missing")?;
            if !ids.insert(id.to_owned()) || ids.len() as u64 > total {
                return Err("duplicate_or_overflow".into());
            }
            let record = detail(id)?;
            if seller.is_some_and(|id| record["sellerId"].as_str() != Some(id)) {
                return Err("identity_mismatch".into());
            }
            if record["shop"] != target.shop
                || record["platform"] != target.platform.key()
                || record["order"] != id
                || !record["amount"].is_string()
                || !record["status"].is_string()
                || !record["title"].is_string()
            {
                return Err("detail_mismatch".into());
            }
            let normalized = json!({"headers":["订单号","开票金额","开票状态","发票抬头","税号","发票种类","申请时间","最晚开票日期","抬头类型","订单状态","其他信息","邮寄地址"],
                "rows":[[id,record["amount"],record["status"],record["title"],record["tax"],record["kind"],record["apply"],record["deadline"],record["buyer"],record["order_status"],record["other"],record["address"]]]});
            let parsed = parse_rows(target, &normalized)?;
            if parsed.len() != 1 || parsed[0].order_no != id {
                return Err("invalid_pending_detail".into());
            }
            rows.extend(parsed);
        }
        if ids.len() as u64 == total {
            return Ok(rows);
        }
    }
    Err("page_limit".into())
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InvoiceRow {
    pub platform: Platform,
    /// Display label: 抖音 / 拼多多 / 快手小店.
    pub platform_name: String,
    pub shop: String,
    pub order_no: String,
    pub title: String,
    pub tax_no: String,
    pub buyer_type: String,
    pub amount: String,
    pub invoice_kind: String,
    pub apply_time: String,
    pub order_status: String,
    pub invoice_status: String,
    pub deadline: String,
    pub other_info: String,
    pub address: String,
}
fn platform_name(platform: Platform) -> &'static str {
    match platform {
        Platform::Douyin => "抖音",
        Platform::Pinduoduo => "拼多多",
        Platform::Kuaishou => "快手小店",
        Platform::Wangdiantong => "旺店通",
    }
}
fn norm(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| match c {
            '（' => '(',
            '）' => ')',
            _ => c,
        })
        .collect()
}

fn index(headers: &[String], names: &[&str]) -> Option<usize> {
    headers
        .iter()
        .position(|header| {
            let header = norm(header);
            names.iter().any(|name| header == norm(name))
        })
        .or_else(|| {
            headers.iter().position(|header| {
                let header = norm(header);
                names.iter().any(|name| header.contains(&norm(name)))
            })
        })
}

fn cell<'a>(cells: &'a [String], index: Option<usize>) -> &'a str {
    index
        .and_then(|i| cells.get(i))
        .map(String::as_str)
        .unwrap_or("")
        .trim()
}

fn money(text: &str) -> String {
    let cleaned: String = text
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-')
        .collect();
    cleaned
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
        .map(|n| format!("{n:.2}"))
        .unwrap_or_default()
}

fn date_only(text: &str) -> String {
    let text = text.trim().replace('/', "-");
    let chars: Vec<char> = text.chars().collect();
    if chars.len() >= 10
        && chars[4] == '-'
        && chars[7] == '-'
        && chars[..4].iter().all(char::is_ascii_digit)
    {
        chars[..10].iter().collect()
    } else {
        text.chars().take(32).collect()
    }
}

fn date_time_prefix(text: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() >= 10
        && chars[4] == '-'
        && chars[7] == '-'
        && chars[..4].iter().all(char::is_ascii_digit)
    {
        let end = if chars.len() >= 19 && chars[10] == ' ' {
            19
        } else {
            10
        };
        Some(chars[..end].iter().collect())
    } else {
        None
    }
}

fn number_before(text: &str, label: &str) -> Option<i64> {
    let position = text.rfind(label)?;
    let prefix = &text[..position];
    let digits: String = prefix
        .chars()
        .rev()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

fn remaining_duration(text: &str) -> Option<chrono::Duration> {
    if !text.contains("剩余") && !text.contains("时长") {
        return None;
    }
    let days = number_before(text, "天").unwrap_or(0);
    let hours = number_before(text, "小时").unwrap_or(0);
    let minutes = number_before(text, "分钟").unwrap_or(0);
    let seconds = number_before(text, "秒").unwrap_or(0);
    let total = days * 86_400 + hours * 3_600 + minutes * 60 + seconds;
    (total > 0).then(|| chrono::Duration::seconds(total))
}

fn normalize_deadline(text: &str, now: &DateTime<FixedOffset>) -> String {
    let text = text.trim();
    if text.is_empty() || text == "-" {
        return String::new();
    }
    let first_line = text.lines().next().unwrap_or("").trim().replace('/', "-");
    if let Some(prefix) = date_time_prefix(&first_line) {
        return prefix;
    }
    if let Some(duration) = remaining_duration(text) {
        return (*now + duration).format("%Y-%m-%d %H:%M:%S").to_string();
    }
    text.chars().take(80).collect()
}

fn parse_rows(target: &ShopTarget, payload: &Value) -> AppResult<Vec<InvoiceRow>> {
    let headers: Vec<String> = payload["headers"]
        .as_array()
        .ok_or("发票数据缺少列。")?
        .iter()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .map(|h| h.trim().to_owned())
        .collect();
    if headers.is_empty() {
        return Err("发票接口未返回有效列表。".into());
    }
    let order =
        index(&headers, &["订单信息", "订单号", "订单编号"]).ok_or("发票列表缺少订单号列。")?;
    let amount =
        index(&headers, &["开票金额", "发票金额", "金额"]).ok_or("发票列表缺少金额列。")?;
    let title_tax = index(&headers, &["发票抬头/税号"]);
    let title = index(&headers, &["发票抬头"]);
    let tax = index(&headers, &["企业税号", "税号"]);
    let kind = index(&headers, &["发票种类", "发票类型"]);
    let apply = index(&headers, &["申请时间", "申请日期"]);
    let order_status = index(&headers, &["订单状态"]);
    let invoice_status = index(&headers, &["开票状态", "发票状态"]);
    let deadline = index(&headers, &["最晚开票时间", "承诺开票时间", "最晚开票日期"]);
    let buyer_type = index(&headers, &["抬头类型", "发票类型(个人|企业)"]);
    let other = index(&headers, &["其他信息"]);
    let address = index(&headers, &["发票邮寄地址", "邮寄地址"]);
    let now = Utc::now().with_timezone(&shanghai());
    let mut rows = Vec::new();
    for row in payload["rows"].as_array().into_iter().flatten() {
        let Some(cells) = row.as_array() else {
            continue;
        };
        let mut cells: Vec<String> = cells
            .iter()
            .map(|v| v.as_str().unwrap_or("").trim().to_owned())
            .collect();
        while cells.len() > headers.len() && cells.first().is_some_and(String::is_empty) {
            cells.remove(0);
        }
        if cells.len() < headers.len() {
            continue;
        }
        let order_no = cell(&cells, Some(order))
            .lines()
            .map(str::trim)
            .find(|line| !line.is_empty())
            .unwrap_or("");
        if order_no.is_empty() {
            continue;
        }
        let (title, tax_no) = if let Some(together) = title_tax {
            let lines: Vec<&str> = cell(&cells, Some(together))
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .collect();
            (
                lines.first().copied().unwrap_or("").to_owned(),
                lines.get(1).copied().unwrap_or("-").to_owned(),
            )
        } else {
            let tax_no = cell(&cells, tax);
            (
                cell(&cells, title).to_owned(),
                if tax_no.is_empty() { "-" } else { tax_no }.to_owned(),
            )
        };
        if title.is_empty() {
            continue;
        }
        let amount = money(cell(&cells, Some(amount)));
        if amount.is_empty() {
            continue;
        }
        let status = {
            let value = cell(&cells, invoice_status);
            if value.is_empty() {
                "待开票".to_owned()
            } else {
                value.to_owned()
            }
        };
        if invoice_status.is_some() && !status.contains("待开票") {
            continue;
        }
        let buyer = {
            let value = cell(&cells, buyer_type);
            if !value.is_empty() {
                value.to_owned()
            } else if tax_no != "-" && !tax_no.is_empty() {
                "企业".to_owned()
            } else {
                "个人".to_owned()
            }
        };
        rows.push(InvoiceRow {
            platform: target.platform,
            platform_name: platform_name(target.platform).to_owned(),
            shop: target.shop.clone(),
            order_no: order_no.to_owned(),
            title: title.to_owned(),
            tax_no: if tax_no.is_empty() {
                "-".into()
            } else {
                tax_no
            },
            buyer_type: buyer,
            amount,
            invoice_kind: cell(&cells, kind).to_owned(),
            apply_time: date_only(cell(&cells, apply)),
            order_status: cell(&cells, order_status).to_owned(),
            invoice_status: status,
            deadline: normalize_deadline(cell(&cells, deadline), &now),
            other_info: cell(&cells, other).to_owned(),
            address: cell(&cells, address).to_owned(),
        });
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paged_details_over_local_http_and_duplicate_guard() {
        use crate::{platforms::stockin::tests::start_mock_server, transport::Transport};
        for platform in [Platform::Douyin, Platform::Pinduoduo, Platform::Kuaishou] {
            let (base, server) = start_mock_server(4, move |request| {
                let (kind, id) = request.path[1..].split_once('/').unwrap();
                let mut data = json!({"platform":platform.key(),"shop":"mocktenant","sellerId":"12345"});
                if kind == "fixture-list" {
                    data["orders"] = json!([id]);
                    data["total"] = json!(2);
                    data["page"] = json!(id.parse::<usize>().unwrap());
                } else {
                    data["order"] = json!(id);
                    data["amount"] = json!("0.00");
                    data["title"] = json!("模拟甲");
                    data["status"] = json!("待开票");
                }
                (200, data)
            });
            let net = Transport::fixture(&base, false);
            let call = |path: String| net.send(&path, None, false).map_err(str::to_owned);
            let mut shop = target(platform, net.subject());
            if platform == Platform::Kuaishou {
                shop.seller_id = Some("12345".into());
            }
            let rows = applications(
                &shop,
                |page| call(format!("/fixture-list/{page}")),
                |id| call(format!("/fixture-detail/{id}")),
            )
            .unwrap();
            assert_eq!(rows.len(), 2);
            assert_eq!(server.join().unwrap().len(), 4);
            let invalid = applications(
                &shop,
                |page| {
                    Ok(
                        json!({"shop":"mocktenant","platform":platform.key(),"sellerId":"12345","total":2,"orders":["1"],"page":page}),
                    )
                },
                |_| {
                    Ok(
                        json!({"platform":platform.key(),"shop":"mocktenant","sellerId":"12345","amount":"0","order":"1","title":"模拟","status":"待开票"}),
                    )
                },
            );
            assert_eq!(invalid.unwrap_err(), "duplicate_or_overflow");
        }
    }

    #[test]
    fn kuaishou_invoice_seller_checked_before_and_during_pagination() {
        let mut shop = target(Platform::Kuaishou, "同名店");
        assert_eq!(applications(&shop, |_| unreachable!(), |_| unreachable!()).unwrap_err(), "seller_binding_required");
        shop.seller_id = Some("12345".into());
        for other in [Value::Null, json!(12345), json!("12346")] {
            let mut details = 0;
            let result = applications(&shop, |page| {
                let seller = if page == 1 { json!("12345") } else { other.clone() };
                Ok(json!({"sellerId":seller,"shop":"同名店","platform":"kuaishou","page":page,"total":2,"orders":[page.to_string()]}))
            }, |order| {
                details += 1;
                Ok(json!({"sellerId":"12345","shop":"同名店","platform":"kuaishou","order":order,"amount":"1.00","title":"模拟","status":"待开票"}))
            });
            assert_eq!(result.unwrap_err(), "identity_mismatch");
            assert_eq!(details, 1);
            let result = applications(&shop,
                |_| Ok(json!({"sellerId":"12345","shop":"同名店","platform":"kuaishou","page":1,"total":1,"orders":["1"]})),
                |_| Ok(json!({"sellerId":other,"shop":"同名店","platform":"kuaishou","order":"1"})));
            assert_eq!(result.unwrap_err(), "identity_mismatch");
        }
    }

    fn target(platform: Platform, shop: &str) -> ShopTarget {
        ShopTarget {
            platform,
            shop: shop.into(),

            account: None,
            seller_id: None,
        }
    }

    #[test]
    fn parses_douyin_combined_title_and_tax_number() {
        let payload = json!({
            "headers": ["订单信息","发票类型","发票抬头/税号","开票金额","申请时间","订单状态","开票状态","最晚开票时间","开票完成时间","操作"],
            "rows": [[
                "900000000000000000",
                "数电（普通发票）",
                "模拟企业甲\nSIM-TAX-A",
                "￥ 49.90",
                "2026-12-06 02:10:28",
                "已完成",
                "待开票",
                "2026/12/16 23:59:59",
                "-",
                "上传发票"
            ]]
        });
        let rows = parse_rows(&target(Platform::Douyin, "样例店"), &payload).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "模拟企业甲");
        assert_eq!(rows[0].tax_no, "SIM-TAX-A");
        assert_eq!(rows[0].buyer_type, "企业");
        assert_eq!(rows[0].amount, "49.90");
        assert_eq!(rows[0].apply_time, "2026-12-06");
        assert_eq!(rows[0].deadline, "2026-12-16 23:59:59");
        assert_eq!(rows[0].platform_name, "抖音");
    }

    #[test]
    fn parses_pdd_separate_title_type_and_leading_checkbox_cell() {
        let payload = json!({
            "headers": ["订单号","订单状态","售后状态","申请时间","发票金额","开票方式","发票种类","发票类型","抬头类型","发票抬头","企业税号","其他信息","发票邮寄地址","承诺开票时间","操作"],
            "rows": [[
                "",
                "261121-900000000000000001",
                "已收货",
                "正常",
                "2026-11-25 08:20:07",
                "¥29.90",
                "手动",
                "电票",
                "蓝票",
                "个人",
                "模拟企业乙",
                "-",
                "-",
                "-",
                "2026-12-25 08:20:07\n18天14时50分后逾期",
                "录入发票"
            ]]
        });
        let rows = parse_rows(&target(Platform::Pinduoduo, "样例店"), &payload).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title, "模拟企业乙");
        assert_eq!(rows[0].tax_no, "-");
        assert_eq!(rows[0].buyer_type, "个人");
        assert_eq!(rows[0].amount, "29.90");
        assert_eq!(rows[0].deadline, "2026-12-25 08:20:07");
        assert_eq!(rows[0].platform_name, "拼多多");
    }

    #[test]
    fn drops_non_pending_rows_and_keeps_individuals_without_a_tax_number() {
        let payload = json!({
            "headers": ["订单信息","发票类型","发票抬头/税号","开票金额","申请时间","订单状态","开票状态","最晚开票时间","开票完成时间","操作"],
            "rows": [
                ["1","数电（普通发票）","模拟个人","￥ 69.90","2026-12-01 08:35:33","已完成","待开票","2026/12/11 23:59:59","-","上传发票"],
                ["2","数电（普通发票）","已开票公司\nSIM-TAX-A","￥ 1.00","2026-12-01 08:35:33","已完成","已开票","2026/12/11 23:59:59","2026-12-02 10:00:00","上传发票"]
            ]
        });
        let rows = parse_rows(&target(Platform::Douyin, "样例店"), &payload).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].buyer_type, "个人");
        assert_eq!(rows[0].tax_no, "-");
    }

    #[test]
    fn strips_the_pdd_invoice_tag_from_the_order_cell() {
        let payload = json!({
            "headers": ["订单号","订单状态","售后状态","申请时间","发票金额","开票方式","发票种类","发票类型","抬头类型","发票抬头","企业税号","其他信息","发票邮寄地址","承诺开票时间","操作"],
            "rows": [[
                "",
                "261128-900000000000000002\n正品发票",
                "已收货",
                "正常",
                "2026-11-28 08:20:07",
                "¥21.53",
                "手动",
                "电票",
                "蓝票",
                "个人",
                "个人",
                "-",
                "-",
                "-",
                "2026-12-28 08:20:07",
                "录入发票"
            ]]
        });
        let rows = parse_rows(&target(Platform::Pinduoduo, "样例店"), &payload).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].order_no, "261128-900000000000000002");
    }

    #[test]
    fn computes_the_hidden_deadline_from_remaining_time() {
        let now = DateTime::parse_from_rfc3339("2026-12-06T10:00:00+08:00").unwrap();
        let value = normalize_deadline("3天内需开票 剩余处理时长 2天06小时30分钟", &now);
        assert_eq!(value, "2026-12-08 16:30:00");
    }

    #[test]
    fn formats_amounts_and_ignores_missing_values() {
        assert_eq!(money("￥ 1,234.5元"), "1234.50");
        assert_eq!(money("-"), "");
        assert_eq!(date_only("2026/12/06 02:10:28"), "2026-12-06");
    }
}
