use crate::{model::{Section as Part, ShopResult, Status}, transport::Transport};
use serde::Deserialize;
use serde_json::json;
use sha2::{Digest, Sha256};
type Checked<T> = Result<T, &'static str>;
const SOURCE_ERROR: &str = "source_unverified";
const IDENTITY: &str = "identity_unverified";
pub(crate) const DAILY: &[&str] = &["daily.trade", "daily.refund-day"];
pub(crate) const INVOICES: &[&str] = &["invoices.list", "invoices.detail", "invoices.next"];
enum Section {
    Trade,
    Refund,
}
fn hash(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}
mod metrics {
    include!("../src-222/metrics.rs");
}

// Dispatch requires a verified session-to-transport binding. No caller is registered yet.
#[allow(dead_code)]
pub(crate) fn collect(net: &Transport, out: &mut ShopResult, seller: &str) -> Checked<()> {
    if out.platform != crate::model::Platform::Kuaishou || net.subject() != out.shop
        || seller.len() != 64 || !seller.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
        return Err(IDENTITY);
    }
    crate::model::parse_date(&out.date).map_err(|_| SOURCE_ERROR)?;
    let day = out.date.as_str();
    let request = json!({"currentStartDay":day,"currentEndDay":day,"timeRange":"CUSTOMIZED_DAY","itemRange":"all"});
    let read = |path: &str, section| {
        let bytes = net.bytes(
            path,
            Some(("application/json", request.to_string().into_bytes())),
            false,
        )?;
        if bytes.len() > 1024 * 1024 {
            return Err(SOURCE_ERROR);
        }
        metrics::decode(&bytes, section, seller, day)
    };
    let (sales, orders) = read("/rest/business/gateway/trade/shopOverview", Section::Trade)?;
    let trade = metric_part(day, "trade", sales, orders, "salesAmount", "salesOrders")?;
    let refund = match read(
        "/rest/business/gateway/trade/shopRefundOverview",
        Section::Refund,
    ) {
        Ok((cents, count)) => metric_part(day, "refunds", cents, count, "refundAmount", "refundOrders")?,
        Err(reason @ ("login_required" | "permission_denied" | "rate_limited" | "http_error"
            | "transport_error" | "incomplete_response" | "response_too_large")) => {
            let mut refunds = Part::error("refunds", reason);
            refunds.date = Some(day.into());
            refunds.requested = 2;
            refunds.transport = Some(crate::model::Transport::Http);
            out.sections.insert("trade".into(), trade);
            out.sections.insert("refunds".into(), refunds);
            out.login_required = reason == "login_required";
            out.finish();
            return Err(reason);
        }
        Err(reason) => return Err(reason),
    };
    out.sections.insert("trade".into(), trade);
    out.sections.insert("refunds".into(), refund);
    out.finish();
    Ok(())
}

fn metric_part(day: &str, key: &str, cents: i64, count: i64, amount_field: &str, count_field: &str) -> Checked<Part> {
    let decimal = format!("{}.{:02}", cents / 100, cents % 100);
    let yuan = serde_json::from_str::<serde_json::Value>(&decimal).map_err(|_| "invalid_metrics")?;
    if format!("{:.2}", yuan.as_f64().ok_or("invalid_metrics")?) != decimal {
        return Err("unsafe_amount");
    }
    let mut data = json!({"amountCents":cents,"metrics":{(amount_field):yuan,(count_field):count}});
    if key == "refunds" {
        data["refundBasis"] = json!("refund-day");
    }
    let mut part = Part::new(key, Some(day.into()), Status::Ok, 2, 2, data);
    part.transport = Some(crate::model::Transport::Http);
    Ok(part)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{model::{Platform, ShopTarget}, stockin::tests::start_mock_server};
    use serde_json::Value;
    const DAY: &str = "2026-12-28";

    fn target() -> ShopResult {
        ShopResult::new(&ShopTarget { platform: Platform::Kuaishou, shop: "mocktenant".into(),
            account: None, seller_id: None }, DAY)
    }

    fn overview(refund: bool) -> Value {
        let cards = if refund {
            json!([
                {"cardKey":"success_refund_order_amt","title":"退款金额","value":{"valueType":"MONEY_CENT","unit":"分","value":825}},
                {"cardKey":"success_refund_order_num","title":"退款订单数","value":{"valueType":"NORMAL","unit":"单","value":1}}
            ])
        } else {
            json!([
                {"cardKey":"pay_order_amt","label":"成交金额","value":{"valueType":"MONEY","unit":"元","value":"123.40"}},
                {"cardKey":"pay_order_num","label":"成交订单量","value":{"valueType":"AMOUNT","unit":"笔","value":7}}
            ])
        };
        json!({"result":1,"data":{"currentStartDay":DAY,"currentEndDay":DAY,"itemRange":"all","sellerId":"12345","data":cards}})
    }

    #[test]
    fn day_scope_and_atomic_pair() {
        for (mode, expected) in [("ok",Ok(())),("switch",Err(IDENTITY)),("date",Err(SOURCE_ERROR)),
            ("unit",Err("invalid_metrics")),("precision",Err("unsafe_amount"))] {
            let (base, server) = start_mock_server(2, move |req| {
                let refund = req.path.ends_with("shopRefundOverview");
                let mut body = overview(refund);
                if refund {
                    match mode {
                        "switch" => body["data"]["sellerId"] = json!("99999"),
                        "date" => body["data"]["currentEndDay"] = json!("2026-12-29"),
                        "unit" => body["data"]["data"][0]["value"]["unit"] = json!("元"),
                        "precision" => body["data"]["data"][0]["value"]["value"] = json!(i64::MAX),
                        _ => (),
                    }
                }
                (200,body)
            });
            let mut out = target();
            assert_eq!(collect(&Transport::fixture(&base,false), &mut out, &hash("12345")),expected);
            let calls = server.join().unwrap();
            assert_eq!(calls[0].path,"/rest/business/gateway/trade/shopOverview");
            assert_eq!(calls[1].path,"/rest/business/gateway/trade/shopRefundOverview");
            for call in calls {
                assert_eq!(call.method,"POST");
                assert_eq!(serde_json::from_slice::<Value>(&call.body).unwrap(),
                    json!({"currentStartDay":DAY,"currentEndDay":DAY,"timeRange":"CUSTOMIZED_DAY","itemRange":"all"}));
            }
            if expected.is_err() {
                assert!(out.sections.is_empty());
            } else {
                assert_eq!(out.status, Status::Ok);
                assert_eq!(out.sections["trade"].data["metrics"],json!({"salesAmount":123.4,"salesOrders":7}));
                assert_eq!(out.sections["refunds"].data["metrics"],json!({"refundAmount":8.25,"refundOrders":1}));
                assert_eq!(out.sections["refunds"].data["refundBasis"],"refund-day");
            }
        }
    }

    #[test]
    fn rejection_stops_before_refunds() {
        for (http, reason) in [(401,"login_required"),(403,"permission_denied"),(429,"rate_limited"),(302,"http_error"),(503,"http_error"),(200,"login_required")] {
            let (base, server) = start_mock_server(1, move |_| (http,json!({"result":109})));
            let mut out=target();
            assert_eq!(collect(&Transport::fixture(&base,false), &mut out, &hash("12345")),Err(reason));
            assert!(out.sections.is_empty());
            assert_eq!(server.join().unwrap().len(),1);
        }
    }

    #[test]
    fn refund_http_failure_retains_verified_trade() {
        for (http, reason) in [(401, "login_required"), (403, "permission_denied"), (429, "rate_limited"), (503, "http_error")] {
            let (base, server) = start_mock_server(2, move |req| {
                if req.path.ends_with("shopRefundOverview") {
                    (http, json!({}))
                } else {
                    (200, overview(false))
                }
            });
            let mut out = target();
            assert_eq!(collect(&Transport::fixture(&base, false), &mut out, &hash("12345")), Err(reason));
            assert_eq!(server.join().unwrap().len(), 2);
            assert_eq!(out.status, Status::Partial);
            assert_eq!(out.login_required, http == 401);
            assert_eq!(out.sections["trade"].status, Status::Ok);
            let refund = &out.sections["refunds"];
            assert_eq!(refund.status, Status::Error);
            assert_eq!(refund.message.as_deref(), Some(reason));
            assert!(refund.data.is_null());
        }
    }

    #[test]
    fn invalid_subject_or_date_stops_before_http() {
        let (base, server) = start_mock_server(0, |_| unreachable!());
        let net = Transport::fixture(&base, false);
        let mut out = target();
        out.shop = "different-shop".into();
        assert_eq!(collect(&net, &mut out, &hash("12345")), Err(IDENTITY));
        let mut out = target();
        assert_eq!(collect(&net, &mut out, "12345"), Err(IDENTITY));
        out.date = "2026-02-29".into();
        assert_eq!(collect(&net, &mut out, &hash("12345")), Err(SOURCE_ERROR));
        assert!(out.sections.is_empty());
        assert!(server.join().unwrap().is_empty());
    }
}
