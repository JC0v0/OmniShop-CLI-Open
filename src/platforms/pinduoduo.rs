use crate::model::*;
use serde_json::{json, Map, Value};
const TRADE: &str = "/sydney/api/mallTrade/queryMallTradeList";
fn trade(net: &crate::transport::Transport, day: &str) -> AppResult<Section> {
    let request = direct_trade_request(day)?;
    direct_trade_data(business(net.read_json(TRADE, &request)?)?, day)
}
const QUALITY: &str = "/sydney/api/saleQuality/querySaleQualityDetailInfo";
const QUALITY_TREND: &str = "/sydney/api/saleQuality/querySaleQualityList";
const CUSTOMER: &str = "/sydney/api/customer/querySpecifiedDayServiceQuality";
const CUSTOMER_TREND: &str = "/sydney/api/customer/queryServiceTrend";
const SCORE: &str = "/sydney/api/mallService/getMallServeScoreV2";
const STAR: &str = "/sydney/api/mallNavigator/queryUpgradeMallNavigatorList";
const REVIEW: &str = "/sydney/api/saleQuality/queryMallDsrVOListSpecialDays";
const RETURNS: &str = "/mercury/mms/afterSales/queryList";
const TRADE_FIELDS: &[(&str, &str)] = &[
    ("payOrdrAmt", "成交金额元"),
    ("payOrdrCnt", "成交订单数"),
    ("payOrdrUsrCnt", "成交买家数"),
    ("payOrdrAup", "客单价元"),
    ("payUvRto", "成交转化率"),
    ("rpayUsrRtoDth", "成交老买家占比"),
    ("mallFavCnt", "店铺关注用户数"),
    ("sucRfOrdrAmt1d", "成功退款金额元"),
    ("sucRfOrdrCnt1d", "成功退款订单数"),
    ("uvCfmVal", "平均访客价值元"),
];
const QUALITY_FIELDS: &[(&str, &str)] = &[
    ("sucRfOrdrCnt1d", "成功退款订单数"),
    ("sucRfOrdrAmt1d", "成功退款金额元"),
    ("rfSucRto1m", "近30日成功退款率"),
    ("pltInvlOrdrRto1m", "近30日平台介入率"),
    ("qurfOrdRto1m", "近30日品质退款率"),
    ("dsptRfSucRto1m", "近30日纠纷退款率"),
];
const SCORE_FIELDS: &[(&str, &str)] = &[
    ("cstmrServScore", "消费者服务体验分_接口原值"),
    ("attiLmScore", "服务态度体验分"),
    ("jcfwLmScore", "基础服务体验分"),
    ("spLmScore", "商品服务体验分"),
    ("fhLmScore", "发货服务体验分"),
    ("wlLmScore", "物流服务体验分"),
];
const STAR_FIELDS: &[(&str, &str)] = &[
    ("mallStarTomms", "综合体验星级"),
    ("scoreRk", "综合体验排名原值"),
];
const REVIEW_FIELDS: &[(&str, &str)] = &[
    ("mallAvgAntiDescDsrctRevScrPct3m", "店铺评价分排名"),
    ("mallUnfkUndfltRevCnt3m", "近90日评价数"),
];
const CUSTOMER_FIELDS: &[(&str, &str)] = &[
    ("in3minRplyUsrRto1d", "3分钟人工回复率"),
    ("avgRplyTime1d", "平均人工响应时长秒"),
    ("cfmOrdrAmt3d", "客服销售额元"),
    ("inqorUsrCnt1dRatio", "询单转化率"),
];
const RETURN_FIELDS: &[(&str, &str)] = &[("total", "退款退货申请数")];

fn numeric_tag(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}
fn seconds(v: &Value) -> Option<i64> {
    numeric_tag(v)
        .filter(|x| *x >= 0)
        .map(|x| if x > 100_000_000_000 { x / 1000 } else { x })
}
fn matching_date(rows: &Value, key: &str, date: &str) -> Option<Value> {
    rows.as_array()?
        .iter()
        .find(|x| x[key].as_str() == Some(date))
        .cloned()
}
fn days(rows: &Value, key: &str) -> Vec<String> {
    let mut result = rows
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| source_date(&r[key]).map(|d| d.to_string()))
        .collect::<Vec<_>>();
    result.sort();
    result.dedup();
    result
}
fn business(body: Value) -> AppResult<Value> {
    if body["success"].as_bool() != Some(true) {
        return Err("平台未确认请求成功，请核对授权或验证状态。".into());
    }
    Ok(body["result"].clone())
}
fn source(
    label: &str,
    endpoint: &str,
    date: &str,
    row: &Value,
    fields: &[(&str, &str)],
) -> Section {
    let metrics = numeric_fields(row, fields);
    let available = metrics.values().filter(|x| x.is_number()).count();
    let labels = fields
        .iter()
        .map(|(key, title)| (key.to_string(), json!(title)))
        .collect::<Map<String, Value>>();
    Section::new(
        label,
        Some(date.into()),
        Status::Ok,
        available,
        fields.len(),
        json!({"metrics":metrics,"labels":labels}),
    )
    .from_source(endpoint)
}
fn no_date(label: &str, endpoint: &str, reported: Vec<String>) -> Section {
    let mut s =
        Section::absent(label, "平台当前返回的日期范围不包含请求日。").from_source(endpoint);
    s.data = json!({"availableDates":reported});
    s
}

fn trend_payload(endpoint: &str, date: &str) -> AppResult<Value> {
    match endpoint {
        // The star page asks for a 30-day window and then reports one day from it.
        STAR => {
            let day = parse_date(date)?;
            let begin = (day - chrono::Days::new(29)).format("%Y-%m-%d").to_string();
            Ok(json!({"beginDate":begin,"endDate":date}))
        }
        _ => Ok(json!({"queryDate":date})),
    }
}

fn direct_trade_request(date: &str) -> AppResult<Value> {
    parse_date(date)?;
    Ok(json!({"queryType":0,"queryDate":date}))
}

fn direct_trade_data(result: Value, date: &str) -> AppResult<Section> {
    let mut matching = result["dayList"]
        .as_array()
        .ok_or("拼多多未返回可核对日期的交易数据。")?
        .iter()
        .filter(|row| row["stateDate"].as_str() == Some(date));
    let row = matching.next().ok_or("拼多多直连未返回目标日交易数据。")?;
    if matching.next().is_some() {
        return Err("拼多多直连返回了重复的目标日交易数据。".into());
    }
    let mut section = source("交易数据", TRADE, date, row, TRADE_FIELDS);
    if !["payOrdrAmt", "payOrdrCnt"]
        .iter()
        .all(|&key| section.data["metrics"][key].is_number())
    {
        return Err("拼多多直连缺少目标日的成交金额或成交单量。".into());
    }
    section.transport = Some(Transport::Http);
    Ok(section)
}

fn score_section(row: &Value) -> AppResult<Section> {
    let Some(evaluated) = source_date(&row["readyDate"]) else {
        return Ok(
            Section::absent("消费者服务体验分", "平台未提供可核对的评估日。").from_source(SCORE),
        );
    };
    let mut s = source(
        "消费者服务体验分",
        SCORE,
        &evaluated.to_string(),
        row,
        SCORE_FIELDS,
    );
    s.data["displayScore"] = Value::Null;
    s.data["evaluationDate"] = json!(evaluated.to_string());
    s.data["scoreScale"] = json!(5);
    Ok(s)
}

fn summarize(out: &mut ShopResult) {
    for section in out.sections.values() {
        for (key, value) in section.data["metrics"].as_object().into_iter().flatten() {
            if let Some(label) = section.data["labels"][key].as_str() {
                out.summary.insert(label.into(), numeric(value));
            }
        }
    }
    let mut checks = Map::new();
    let mut conflict = false;
    let mut compared = 0;
    for (key, label, tol) in [
        ("sucRfOrdrAmt1d", "成功退款金额元", 1e-7),
        ("sucRfOrdrCnt1d", "成功退款订单数", 0.0),
    ] {
        let trade = out
            .sections
            .get("trade")
            .map(|s| numeric(&s.data["metrics"][key]))
            .unwrap_or(Value::Null);
        let quality = out
            .sections
            .get("afterSalesQuality")
            .map(|s| numeric(&s.data["metrics"][key]))
            .unwrap_or(Value::Null);
        let (value, status) = match (trade.as_f64(), quality.as_f64()) {
            (Some(a), Some(b)) if (a - b).abs() <= tol => {
                compared += 1;
                (trade.clone(), "match")
            }
            (Some(_), Some(_)) => {
                conflict = true;
                (Value::Null, "mismatch")
            }
            _ => (
                if trade.is_null() {
                    quality.clone()
                } else {
                    trade.clone()
                },
                "not_compared",
            ),
        };
        out.summary.insert(label.into(), value.clone());
        checks.insert(key.into(),json!({"status":status,"tradeValue":trade,"afterSalesQualityValue":quality,"acceptedValue":value}));
    }
    if let Some(s) = out.sections.get_mut("afterSalesQuality") {
        s.data["refundCrossCheck"] = json!({"agree":if conflict{Some(false)}else if compared==2{Some(true)}else{None},"fields":checks});
        if conflict && s.status == Status::Ok {
            s.as_partial("交易和售后接口的成功退款数据不一致，汇总不混填，保留两路原值。");
        }
    }
    // 日报四项指标与其他平台使用同一组名称。上面的「成交金额元」等是拼多多
    // 接口原值名称，这里并排给出标准名，便于直接核对或同步；成交金额缺交易数据时为 null。
    let trade = out.sections.get("trade");
    let trade_metric = |key: &str| {
        trade
            .map(|s| numeric(&s.data["metrics"][key]))
            .unwrap_or(Value::Null)
    };
    out.summary
        .insert("成交金额".into(), trade_metric("payOrdrAmt"));
    out.summary
        .insert("成交单量".into(), trade_metric("payOrdrCnt"));
    out.summary.insert(
        "退款金额".into(),
        checks["sucRfOrdrAmt1d"]["acceptedValue"].clone(),
    );
    out.summary.insert(
        "退款单量".into(),
        checks["sucRfOrdrCnt1d"]["acceptedValue"].clone(),
    );
    if let Some(score) = out.sections.get("serviceExperience") {
        out.summary.insert(
            "消费者服务体验分_页面显示".into(),
            numeric(&score.data["displayScore"]),
        );
        out.summary
            .insert("消费者服务体验分_评估日".into(), json!(score.date));
    }
    if let Some(star) = out.sections.get("overallRating") {
        out.summary
            .insert("综合体验星级_趋势日".into(), json!(star.date));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_http_preserves_zero() {
        let (base, server) = crate::platforms::stockin::tests::start_mock_server(1, |request| {
            assert_eq!(request.path, TRADE);
            assert_eq!(
                serde_json::from_slice::<Value>(&request.body).unwrap()["queryDate"],
                "2026-12-27"
            );
            (
                200,
                json!({"success":true,"result":{"dayList":[{"stateDate":"2026-12-27","payOrdrAmt":0,"payOrdrCnt":0}]}}),
            )
        });
        let section = trade(
            &crate::transport::Transport::fixture(&base, false),
            "2026-12-27",
        )
        .unwrap();
        assert_eq!(section.data["metrics"]["payOrdrCnt"], 0);
        assert_eq!(section.data["metrics"]["sucRfOrdrCnt1d"], Value::Null);
        server.join().unwrap();
    }
    use crate::model::{Platform, ShopTarget};

    #[test]
    fn direct_trade_requires_one_exact_business_day_and_preserves_zero() {
        let date = "2026-12-02";
        assert_eq!(
            direct_trade_request(date).unwrap(),
            json!({"queryType":0,"queryDate":date})
        );
        assert!(direct_trade_request("2026-12-32").is_err());
        let row = json!({"stateDate":date,"payOrdrAmt":0,"payOrdrCnt":0,"sucRfOrdrAmt1d":12});
        let payload =
            |day_list: Vec<Value>| json!({"dayList":day_list,"todayRtList":[row.clone()]});
        let section = direct_trade_data(payload(vec![row.clone()]), date).unwrap();
        assert!(matches!(section.transport, Some(Transport::Http)));
        assert_eq!(section.date.as_deref(), Some(date));
        assert_eq!(section.data["metrics"]["payOrdrAmt"], json!(0));
        assert_eq!(section.data["metrics"]["sucRfOrdrCnt1d"], Value::Null);
        assert!(business(json!({"success":false,"result":{"dayList":[]}})).is_err());
        assert!(direct_trade_data(payload(vec![]), date).is_err());
        assert!(direct_trade_data(payload(vec![row.clone(), row.clone()]), date).is_err());
        let mut wrong_day = row.clone();
        wrong_day["stateDate"] = json!("2026-12-01");
        assert!(direct_trade_data(payload(vec![wrong_day]), date).is_err());
        let mut incomplete = row.clone();
        incomplete["payOrdrCnt"] = Value::Null;
        assert!(direct_trade_data(payload(vec![incomplete]), date).is_err());
    }

    #[test]
    fn selects_exact_day_and_keeps_missing_customer_rate() {
        let data = json!([{"statDate":"2026-11-26","inqorUsrCnt1dRatio":0.1},{"statDate":"2026-11-27","cfmOrdrAmt3d":0,"inqorUsrCnt1dRatio":null}]);
        let row = matching_date(&data, "statDate", "2026-11-27").unwrap();
        let r = source("客服数据", CUSTOMER, "2026-11-27", &row, CUSTOMER_FIELDS);
        assert_eq!(r.data["metrics"]["cfmOrdrAmt3d"], json!(0));
        assert!(r.data["metrics"]["inqorUsrCnt1dRatio"].is_null());
        assert!(matching_date(&data, "statDate", "2026-11-28").is_none());
    }
    #[test]
    fn keeps_refund_issues_out_of_the_summary() {
        let mut s = ShopResult::new(
            &ShopTarget {
                platform: Platform::Pinduoduo,
                shop: "样例".into(),

                account: None,
                seller_id: None,
            },
            "2026-11-27",
        );
        s.sections.insert(
            "trade".into(),
            source(
                "交易",
                TRADE,
                &s.date,
                &json!({"sucRfOrdrAmt1d":200.08,"sucRfOrdrCnt1d":6}),
                TRADE_FIELDS,
            ),
        );
        s.sections.insert(
            "afterSalesQuality".into(),
            source(
                "售后",
                QUALITY,
                &s.date,
                &json!({"sucRfOrdrAmt1d":200.09,"sucRfOrdrCnt1d":6}),
                QUALITY_FIELDS,
            ),
        );
        summarize(&mut s);
        assert_eq!(s.summary["成功退款订单数"], json!(6));
        assert!(s.summary["成功退款金额元"].is_null());
        assert_eq!(s.sections["afterSalesQuality"].status, Status::Partial);
    }
    #[test]
    fn exposes_daily_names_and_keeps_platform_raw_values() {
        let mut s = ShopResult::new(
            &ShopTarget {
                platform: Platform::Pinduoduo,
                shop: "样例".into(),

                account: None,
                seller_id: None,
            },
            "2026-11-27",
        );
        s.sections.insert(
            "trade".into(),
            source(
                "交易数据",
                TRADE,
                &s.date,
                &json!({"payOrdrAmt":1237.2,"payOrdrCnt":28,"sucRfOrdrAmt1d":219.06,"sucRfOrdrCnt1d":6}),
                TRADE_FIELDS,
            ),
        );
        s.sections.insert(
            "afterSalesQuality".into(),
            source(
                "售后考核指标",
                QUALITY,
                &s.date,
                &json!({"sucRfOrdrAmt1d":219.06,"sucRfOrdrCnt1d":6}),
                QUALITY_FIELDS,
            ),
        );
        summarize(&mut s);
        // 日报四项指标的标准名称与其他平台一致，数值取自已核对的两路来源。
        assert_eq!(s.summary["成交金额"], json!(1237.2));
        assert_eq!(s.summary["成交单量"], json!(28));
        assert_eq!(s.summary["退款金额"], json!(219.06));
        assert_eq!(s.summary["退款单量"], json!(6));
        // 拼多多接口原值名称保留，不做换算。
        assert_eq!(s.summary["成交金额元"], json!(1237.2));
        assert_eq!(s.summary["成功退款金额元"], json!(219.06));
        assert_eq!(
            s.sections["trade"].data["metrics"]["payOrdrAmt"],
            json!(1237.2)
        );
    }
    #[test]
    fn leaves_standard_sales_names_null_without_trade_data() {
        let mut s = ShopResult::new(
            &ShopTarget {
                platform: Platform::Pinduoduo,
                shop: "样例".into(),

                account: None,
                seller_id: None,
            },
            "2026-11-27",
        );
        summarize(&mut s);
        assert!(s.summary["成交金额"].is_null());
        assert!(s.summary["成交单量"].is_null());
        assert!(s.summary["退款金额"].is_null());
        assert!(s.summary["退款单量"].is_null());
    }
}
