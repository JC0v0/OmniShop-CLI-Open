use crate::model::*;
use std::collections::{HashMap,HashSet};
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{json, Map, Value};
const CORE: &str = "/compass_api/shop/common/homepage/core_index_v3";
const CATALOG:&str="/compass_api/config_center/shop/index_config";
fn trade(net:&crate::transport::Transport,date:NaiveDate)->AppResult<Section>{
    let read=|path:&str|->AppResult<Value>{
        let data=net.send(path,None,false)?;
        if data["st"]!=0 || !data["data"].is_object(){return Err("invalid_envelope".into())}
        Ok(data)
    };
    let catalog=load_catalog(&read(&format!("{CATALOG}?scene_identity=homepage_shop_trade_overview_v3"))?)?;
    let selected=catalog.iter().map(|entry|entry.code.as_str()).collect::<Vec<_>>().join(",");
    let day=date.format("%Y/%m/%d 00:00:00").to_string();
    let query=reqwest::Url::parse_with_params("http://127.0.0.1/",[
        ("begin_date",day.as_str()),("end_date",day.as_str()),("date_type","999"),
        ("activity_id",""),("index_selected",&selected),("operate_type","0")
    ]).map_err(|_|"invalid_query")?;
    let body=read(&format!("{CORE}?{}",query.query().ok_or("missing_query")?))?;
    let mut section=normalize_trade(&body,&catalog,&date.to_string())?;
    section.transport=Some(Transport::Http);
    Ok(section)
}
const LOGISTICS_DAY: &str = "/shopuser/support/getTimelinessOverview";
#[derive(Debug, Clone)]
struct Metric {
    code: String,
    name: String,
    group: String,
    unit: String,
}
fn safe_code(v: &str) -> bool {
    let mut x = v.bytes();
    v.len() <= 128
        && x.next().is_some_and(|x| x.is_ascii_alphabetic())
        && x.all(|x| x.is_ascii_alphanumeric() || x == b'_')
}
fn visit(node: &Value, group: Option<&str>, depth: usize, out: &mut Vec<Metric>) -> AppResult<()> {
    if depth > 16 || !node.is_object() {
        return Err("罗盘指标目录的分组结构不可识别。".into());
    }
    let group = group.or_else(|| {
        node["group_name"]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "全选")
    });
    if let Some(items) = node.get("index_list").filter(|v| !v.is_null()) {
        for v in items.as_array().ok_or("指标目录没有提供有效列表。")? {
            let code = v["index_code"]
                .as_str()
                .filter(|s| safe_code(s))
                .ok_or("指标目录包含无效代码。")?;
            let name = v["index_name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or("指标目录缺少名称。")?;
            let unit = v["index_unit"].as_str().ok_or("指标目录缺少单位。")?;
            out.push(Metric {
                code: code.into(),
                name: name.into(),
                group: group.ok_or("指标目录缺少分组。")?.into(),
                unit: unit.into(),
            });
        }
    }
    if let Some(children) = node.get("index_group_list").filter(|v| !v.is_null()) {
        for item in children.as_array().ok_or("指标目录中的子分组无效。")? {
            visit(item, group, depth + 1, out)?;
        }
    }
    Ok(())
}

fn load_catalog(value: &Value) -> AppResult<Vec<Metric>> {
    let mut out = Vec::new();
    for node in value["data"]["index_group_list"]
        .as_array()
        .ok_or("罗盘未提供指标目录。")?
    {
        visit(node, None, 0, &mut out)?;
    }
    let mut seen = HashSet::new();
    if out.is_empty() || out.len() > 600 || !out.iter().all(|m| seen.insert(&m.code)) {
        return Err("罗盘全部指标的目录为空或包含重复代码。".into());
    }
    Ok(out)
}

fn shorthand(value: f64) -> String {
    format!("{value:.2}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

fn unit_type(v: &Value) -> Option<i64> {
    if let Some(x) = v.as_i64() {
        return Some(x);
    }
    match v.as_str()? {
        "price" => Some(3),
        "ratio" => Some(4),
        "number" => Some(5),
        "nan" => Some(6),
        "time" => Some(2),
        _ => None,
    }
}
fn value_view(field: &Value, missing: bool, hours: bool, expected: Option<&str>) -> Value {
    let src = &field["unit"];
    let unit = unit_type(src);
    let expected_code = expected.and_then(|s| match s {
        "price" => Some(3),
        "ratio" => Some(4),
        "number" => Some(5),
        _ => None,
    });
    let mut view = json!({"status":if missing {"missing_field"} else {"no_value"},"sourceUnit":src,"raw":null,"value":null,"display":null});
    if missing || unit == Some(6) {
        return view;
    }
    let Some(val) = field["value"].as_f64() else {
        return view;
    };
    view["raw"] = field["value"].clone();
    if expected.is_some() && (expected_code != unit || expected_code.is_none()) {
        view["status"] = json!("unit_mismatch");
        return view;
    }
    let (kind, num, display) = match unit {
        Some(3) => ("yuan", val / 100.0, format!("¥{:.2}", val / 100.0)),
        Some(4) => ("ratio", val, format!("{}%", shorthand(val * 100.0))),
        Some(5) => ("number", val, field["value"].to_string()),
        Some(2) if hours => (
            "hours",
            val / 3600.0,
            format!("{}小时", shorthand(val / 3600.0)),
        ),
        Some(2) => ("seconds", val, format!("{}秒", shorthand(val))),
        _ => {
            view["status"] = json!("unit_mismatch");
            return view;
        }
    };
    view["status"] = json!("ok");
    view["unit"] = json!(kind);
    view["value"] = json!(num);
    view["display"] = json!(display);
    view
}

fn normalize_trade(body: &Value, catalog: &[Metric], date: &str) -> AppResult<Section> {
    let cells = body["data"]["module_data"]["homepage_core_index"]
        ["compass_general_multi_index_card_value"]["data"]
        .as_array()
        .ok_or("罗盘响应中没有有效的指标卡片。")?;
    let row = cells.first().and_then(Value::as_object);
    let mut metrics = Vec::with_capacity(catalog.len());
    let mut available = 0;
    let mut returned = 0;
    for item in catalog {
        let field = row.and_then(|r| r.get(&item.code));
        returned += usize::from(field.is_some());
        let mut m = value_view(
            field
                .map(|f| &f["index_value"]["value"])
                .unwrap_or(&Value::Null),
            field.is_none(),
            true,
            Some(&item.unit),
        );
        available += usize::from(m["status"].as_str() == Some("ok"));
        m["code"] = json!(item.code);
        m["name"] = json!(item.name);
        m["group"] = json!(item.group);
        m["catalogUnit"] = json!(item.unit);
        metrics.push(m);
    }
    let status = if available == catalog.len() {
        Status::Ok
    } else if available > 0 {
        Status::Partial
    } else {
        Status::NotAvailable
    };
    Ok(Section::new(
        "全店经营指标",
        Some(date.into()),
        status,
        available,
        catalog.len(),
        json!({"returned":returned,"metrics":metrics}),
    )
    .from_source(CORE))
}

const SCORE_OVERVIEW: &str = "/governance/compass/getOverviewV10";
const SCORES: [(&str, &str); 6] = [
    ("experience_score", "商家体验分"),
    ("goods_score", "商品体验分"),
    ("service_score", "服务体验分"),
    ("logistics_score", "物流体验分"),
    ("bad_behavior_deduct_score", "差行为扣分"),
    ("good_behavior_add_score", "好行为加分"),
];

fn display_scalar(x: &Value, depth: u8) -> Value {
    if x.is_number() || x.is_boolean() || x.as_str().is_some_and(|s| s.chars().count() <= 250) {
        return x.clone();
    }
    if depth >= 2 {
        return Value::Null;
    }
    for key in [
        "display_value",
        "displayValue",
        "value_str",
        "display",
        "value",
        "text",
    ] {
        if let Some(value) = x.get(key) {
            let v = display_scalar(value, depth + 1);
            if !v.is_null() {
                return v;
            }
        }
    }
    Value::Null
}

fn score_metrics(formal: &Value, daily_total: Option<Value>) -> Vec<Value> {
    SCORES
        .iter()
        .filter_map(|(key, label)| {
            let formal_value = numeric(&formal[*key]["score"]);
            let raw = if *key == "experience_score" && formal_value.is_null() {
                daily_total.clone().unwrap_or(Value::Null)
            } else {
                formal_value
            };
            raw.is_number()
                .then(|| json!({"code":key,"name":label,"value":raw,"unit":"score","status":"ok"}))
        })
        .collect()
}

fn normalize_score(
    ov: &Value,
    trend: &Value,
    detail: &Value,
    shop: &str,
    date: NaiveDate,
    incomplete: bool,
) -> AppResult<Section> {
    let info = &ov["data"];
    let detail = &detail["data"];
    if detail["shop_name"]
        .as_str()
        .map(str::trim)
        .is_some_and(|name| !name.is_empty() && name != shop)
    {
        return Err("体验分数据中的店名与目标不一致。".into());
    }
    let overview_date = source_date(&info["done_info"]["done_date"]);
    let detail_date = source_date(&detail["done_info"]["done_date"])
        .or_else(|| source_date(&detail["current_date"]));
    let points = trend["data"]["experience_score"].as_array().into_iter().flatten().filter_map(|r| {
        let d = source_date(&r["date"])?;
        r["score"].is_number().then(|| (d, json!({"date":d.to_string(),"score":r["score"],"shopScoreType":numeric(&r["shop_score_type"])})))
    }).collect::<Vec<_>>();
    let total_on = |d| {
        points
            .iter()
            .find(|(record_date, _)| *record_date == d)
            .map(|(_, v)| v["score"].clone())
    };
    let recent = [
        overview_date,
        detail_date,
        points.iter().map(|(d, _)| *d).max(),
    ]
    .into_iter()
    .flatten()
    .max();
    let for_date = |d| {
        score_metrics(
            if overview_date == Some(d) {
                &info["formal_score_info"]
            } else {
                &Value::Null
            },
            total_on(d),
        )
    };
    let details = detail["formal_score_metric_info"]["metrics"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let title = r["title"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty() && s.chars().count() <= 100)?;
            let mut item = Map::new();
            item.insert("title".into(), json!(title));
            for k in [
                "node_id",
                "value",
                "value_period",
                "compare_with_self",
                "calculate_numerator",
                "calculate_denominator",
                "diagnosis_display",
            ] {
                item.insert(k.into(), display_scalar(&r[k], 0));
            }
            Some(Value::Object(item))
        })
        .collect::<Vec<_>>();
    let metrics = for_date(date);
    let count = metrics.len();
    let target_details = if detail_date == Some(date) {
        details.clone()
    } else {
        Vec::new()
    };
    let latest = recent.map(|d| json!({"date":d.to_string(),"metrics":for_date(d),"details":if detail_date==Some(d){details.clone()}else{Vec::new()},
        "updateTime":if overview_date==Some(d){ numeric(&info["done_info"]["update_time"]) }else{Value::Null}}));
    let status = if count >= 4 && !incomplete {
        Status::Ok
    } else if count > 0 || !target_details.is_empty() {
        Status::Partial
    } else {
        Status::NotAvailable
    };
    let date = if count > 0 || !target_details.is_empty() {
        Some(date.to_string())
    } else {
        None
    };
    Ok(Section::new("商家体验分", date, status, count, SCORES.len(), json!({"latestDate":recent.map(|d|d.to_string()),
        "metrics":metrics,"latest":latest,"trend":{"points":points.into_iter().map(|x|x.1).collect::<Vec<_>>(),
        "recent7DayAverage":numeric(&trend["data"]["recent_7_avg_score"]),"recent14DayAverage":numeric(&trend["data"]["recent_14_avg_score"]),
        "recent30DayAverage":numeric(&trend["data"]["recent_30_avg_score"])},"details":target_details})).from_source(SCORE_OVERVIEW))
}

fn read_cell(cell: &Value) -> &Value {
    if let Some(x) = cell.get("index_values") {
        return x;
    }
    if cell["value"].is_object() {
        return cell;
    }
    cell.as_object()
        .into_iter()
        .flatten()
        .find_map(|(_, v)| v.get("index_values"))
        .unwrap_or(&Value::Null)
}

fn card_group(body: &Value, hours: bool) -> AppResult<Value> {
    let rows = body["data"].as_array().ok_or("平台未返回体验指标卡片。")?;
    let meta = body["meta"].as_array().into_iter().flatten().chain(
        rows.iter()
            .flat_map(|r| r["attributes"].as_array().into_iter().flatten()),
    );
    let mut all = HashMap::new();
    for row in rows {
        for k in ["cell_info", "metrics"] {
            for (name, node) in row[k].as_object().into_iter().flatten() {
                all.entry(name.as_str()).or_insert(node);
            }
        }
    }
    let mut seen = HashSet::new();
    let mut results = Vec::new();
    for item in meta {
        let Some(code) = item["index_name"]
            .as_str()
            .filter(|s| safe_code(s) && seen.insert(*s))
        else {
            continue;
        };
        let label = item["index_display"]
            .as_str()
            .filter(|s| !s.is_empty())
            .unwrap_or(code);
        let node = all.get(code);
        let indices = node.map(|v| read_cell(v)).unwrap_or(&Value::Null);
        let mut m = value_view(&indices["value"], node.is_none(), hours, None);
        m["code"] = json!(code);
        m["name"] = json!(label);
        for (dest, key) in [
            ("benchmark", "benchmark"),
            ("change", "out_period_ratio"),
            ("share", "value_ratio"),
        ] {
            if indices[key].is_object() {
                m[dest] = value_view(&indices[key], false, hours, None);
            }
        }
        let extra = indices["extra_value"]
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| {
                let private = k.split('_').any(|x| {
                    matches!(
                        x,
                        "id" | "name"
                            | "phone"
                            | "mobile"
                            | "address"
                            | "buyer"
                            | "receiver"
                            | "operator"
                            | "customer"
                    )
                });
                if private || !safe_code(k) {
                    return None;
                }
                let metric = value_view(v, false, hours, None);
                (metric["status"].as_str() == Some("ok")).then(|| (k.clone(), metric))
            })
            .collect::<Map<String, Value>>();
        m["extra"] = json!(extra);
        results.push(m);
    }
    if results.is_empty() && !rows.is_empty() {
        return Err("无法匹配体验卡片中的指标定义。".into());
    }
    let available = results
        .iter()
        .filter(|m| m["status"].as_str() == Some("ok"))
        .count();
    let returned = results
        .iter()
        .filter(|m| m["status"].as_str() != Some("missing_field"))
        .count();
    Ok(
        json!({"requested":results.len(),"returned":returned,"available":available,"metrics":results}),
    )
}

const LOGISTICS_FIELDS: [(&str, &str, &str); 13] = [
    ("shipStage", "rate", "准时发货率"),
    ("shipStage", "duration", "支付-发货时长"),
    ("shipStage", "timeoutCnt", "发货超时单"),
    ("shipStage", "stockoutRate", "缺货无货率"),
    ("shipStage", "stockoutOrderCnt", "缺货无货单"),
    ("collectStage", "rate", "准时揽收率"),
    ("collectStage", "duration", "发货-揽收时长"),
    ("collectStage", "timeoutCnt", "揽收超时单"),
    ("arriveStage", "rate", "准时签收率"),
    ("arriveStage", "duration", "揽收-签收时长"),
    ("arriveStage", "transTimeoutCnt", "发运超时单"),
    ("arriveStage", "dispatchTimeoutCnt", "中转超时单"),
    ("arriveStage", "signTimeoutCnt", "派签超时单"),
];

fn to_realtime(value: &Value) -> Value {
    let data = &value["data"];
    let Some(stages) = data["stageList"].as_array() else {
        return Value::Null;
    };
    let safe_text = |v: &Value| {
        v.as_str()
            .filter(|s| !s.trim().is_empty() && s.chars().count() <= 100)
            .map(str::to_owned)
    };
    let stages = stages
        .iter()
        .filter_map(|stage| {
            let name = safe_text(&stage["stageName"]);
            let key = safe_text(&stage["stageKey"])
                .map(|s| json!(s))
                .unwrap_or_else(|| numeric(&stage["stageKey"]));
            if key.is_null() && name.is_none() {
                return None;
            }
            let indicators = stage["indicators"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|v| {
                    let indicator = safe_text(&v["indicatorName"])?;
                    let count = v["timeOutOrderCount"].as_u64();
                    Some(json!({"indicatorName":indicator,"timeOutOrderCount":count}))
                })
                .collect::<Vec<_>>();
            Some(json!({"stageName":name,"stageKey":key,"indicators":indicators}))
        })
        .collect::<Vec<_>>();
    let timestamp = data["updateTime"]
        .as_i64()
        .filter(|x| *x > 0)
        .and_then(|t| DateTime::<Utc>::from_timestamp(t, 0))
        .map(|x| x.to_rfc3339());
    json!({"updatedAt":timestamp,"stages":stages})
}
fn logistics_value(data: &Value, realtime: Value, date: NaiveDate) -> Section {
    let latest = source_date(&data["dataUpdateTime"]);
    if latest.is_none_or(|d| date > d) {
        let mut s = Section::absent(
            "物流分析",
            "该日的历史物流指标尚未更新，实时数据不用于补填。",
        );
        s.data =
            json!({"latestDate":latest.map(|d|d.to_string()),"metrics":[],"realtime":realtime});
        return s;
    }
    let mut metrics = Vec::new();
    let mut available = 0;
    for (stage, field, label) in LOGISTICS_FIELDS {
        let source = &data[stage][field];
        let raw = numeric(&source["value"]);
        let unit = source["unit"].as_str();
        let val = raw.as_f64().and_then(|n| match unit {
            Some("percentage") => Some(("ratio", n / 100.0, format!("{}%", shorthand(n)))),
            Some("hour") => Some(("hours", n, format!("{}小时", shorthand(n)))),
            Some("cnt") => Some(("number", n, raw.to_string())),
            _ => None,
        });
        let m = if let Some((u, value, display)) = val {
            available += 1;
            json!({"unit":u,"value":value,"display":display,"status":"ok"})
        } else {
            json!({"value":null,"display":null,"status":if source.is_null(){"missing_field"}else if raw.is_null(){"no_value"}else{"unit_mismatch"}})
        };
        let mut m = m;
        m["code"] = json!(format!("{stage}.{field}"));
        m["name"] = json!(label);
        m["raw"] = raw;
        m["sourceUnit"] = json!(unit);
        m["denominator"] = numeric(&source["denominator"]);
        m["change"] = numeric(&source["m2m"]["value"]);
        m["peerAverage"] = numeric(&source["peerAverage"]["value"]);
        metrics.push(m);
    }
    Section::new(
        "物流分析",
        (available > 0).then(|| date.to_string()),
        if available == LOGISTICS_FIELDS.len() {
            Status::Ok
        } else if available > 0 {
            Status::Partial
        } else {
            Status::NotAvailable
        },
        available,
        LOGISTICS_FIELDS.len(),
        json!({"latestDate":latest.map(|d|d.to_string()),"metrics":metrics,"realtime":realtime}),
    )
    .from_source(LOGISTICS_DAY)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::parse_date;
    #[test]
    fn local_http_catalog_then_core(){
        let (base,server)=crate::platforms::stockin::tests::start_mock_server(2,|request|{
            if request.path.starts_with(CATALOG){
                (200,json!({"st":0,"data":{"index_group_list":[{"group_name":"交易","index_list":[{"index_code":"income_amt","index_name":"成交金额","index_unit":"price"}]}]}}))
            }else{
                assert!(request.path.starts_with(CORE) && request.path.contains("index_selected=income_amt"));
                (200,json!({"st":0,"data":{"module_data":{"homepage_core_index":{"compass_general_multi_index_card_value":{"data":[{"income_amt":{"index_value":{"value":{"unit":3,"value":100}}}}]}}}}}))
            }
        });
        let result=trade(&crate::transport::Transport::fixture(&base,false),parse_date("2026-12-27").unwrap()).unwrap();
        assert_eq!(result.data["metrics"][0]["value"].as_f64(),Some(1.0));
        server.join().unwrap();
    }
    #[test]
    fn dynamic_catalog_and_original_amount_units() {
        let cat=load_catalog(&json!({"data":{"index_group_list":[{"group_name":"交易","index_group_list":[{"group_name":"全选","index_list":[{"index_code":"income_amt","index_name":"成交金额","index_unit":"price"},{"index_code":"returns","index_name":"退款","index_unit":"number"},{"index_code":"ratio","index_name":"退货率","index_unit":"ratio"}]}]}]}})).unwrap();
        let r=normalize_trade(&json!({"data":{"module_data":{"homepage_core_index":{"compass_general_multi_index_card_value":{"data":[{
            "income_amt":{"index_value":{"value":{"unit":3,"value":105840}}},"returns":{"index_value":{"value":{"unit":5,"value":0}}}
        }]}}}}}),&cat,"2026-11-27").unwrap();
        assert_eq!(r.available, 2);
        assert_eq!(r.status, Status::Partial);
        assert_eq!(r.data["metrics"][0]["value"], json!(1058.4));
        assert_eq!(r.data["metrics"][1]["display"], json!("0"));
        assert_eq!(r.data["metrics"][2]["status"], json!("missing_field"));
    }
    #[test]
    fn score_uses_actual_evaluation_date() {
        let ov = json!({"data":{"done_info":{"done_date":"20261126"},"formal_score_info":{"experience_score":{"score":78},"goods_score":{"score":66},"logistics_score":{"score":92},"service_score":{"score":94}}}});
        let result = normalize_score(
            &ov,
            &Value::Null,
            &Value::Null,
            "示例店",
            parse_date("2026-11-27").unwrap(),
            false,
        )
        .unwrap();
        assert_eq!(result.status, Status::NotAvailable);
        assert_eq!(result.data["latestDate"], json!("2026-11-26"));
        assert!(result.date.is_none());
        assert_eq!(result.data["latest"]["metrics"][0]["value"], json!(78));
    }
    #[test]
    fn different_experience_card_payloads_and_units() {
        let c=card_group(&json!({"meta":[{"index_name":"duration","index_display":"时长"}],"data":[
            {"cell_info":{"duration":{"duration_index_values":{"index_values":{"value":{"unit":2,"value":1800}}}}}},
            {"attributes":[{"index_name":"drop","index_display":"退款率"}],"metrics":{"drop":{"value":{"unit":"ratio","value":0}}}}
        ]}),true).unwrap();
        assert_eq!(c["available"], json!(2));
        assert_eq!(c["metrics"][0]["value"], json!(0.5));
        assert_eq!(c["metrics"][1]["display"], json!("0%"));
    }
    #[test]
    fn logistics_keeps_realtime_distinct() {
        let x = logistics_value(
            &json!({"dataUpdateTime":1795622400}),
            json!({"updatedAt":"2026-11-28T02:00:00Z","stages":[]}),
            parse_date("2026-11-27").unwrap(),
        );
        assert!(x.date.is_none());
        assert_eq!(x.status, Status::NotAvailable);
        assert_eq!(
            x.data["realtime"]["updatedAt"],
            json!("2026-11-28T02:00:00Z")
        );
    }
}
