use crate::transport::Transport;
const REAUTH_REQUIRED: &str = "login_required";
use serde::Serialize;
use serde_json::{json, Value};
const WAREHOUSE_LIST_PATH: &str = "/api/main/wms/warehouseinfo/auth/query/list";
const SKU_DEFAULT_DETAIL_PATH: &str = "/api/main/wms/stockin/query/stock/sku/default/detail";
const STOCKIN_PAGE_PATH: &str = "/api/main/wms/stockin/page";
const STOCKIN_DETAIL_PATH: &str = "/api/main/wms/stockin/query/detail";

#[derive(Debug)]
pub struct StockinError {
    pub code: &'static str,
    pub message: String,
    pub exit: u8,
    pub extra: Option<Value>,
}

impl StockinError {
    pub fn runtime(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            exit: 1,
            extra: None,
        }
    }

    pub fn usage(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            exit: 64,
            extra: None,
        }
    }

    pub fn cancelled() -> Self {
        Self {
            code: "cancelled",
            message: "已停止。".into(),
            exit: 130,
            extra: None,
        }
    }

    pub fn with_extra(mut self, extra: Value) -> Self {
        self.extra = Some(extra);
        self
    }

    fn is_auth_error(&self) -> bool {
        self.code == "login_required"
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TenantInfo {
    pub tenant_id: String,
    pub tenant_name: String,
    pub user_name: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Warehouse {
    pub warehouse_id: String,
    pub warehouse_no: Option<String>,
    pub warehouse_name: String,
    pub disabled: Option<bool>,
    pub raw: Value,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkuDetail {
    pub sku_id: String,
    pub sku_no: String,
    pub sku_name: Option<String>,
    pub goods_no: Option<String>,
    pub goods_name: Option<String>,
    pub spec_name: Option<String>,
    pub barcode: Option<String>,
    pub ref_cost_price: Option<f64>,
    pub stockin_price: Option<f64>,
    pub stock_num: Option<f64>,
    pub quality_num: Option<f64>,
    pub quality_available_num: Option<f64>,
    pub raw: Value,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockinOrderSummary {
    pub stockin_id: Option<String>,
    pub stockin_no: Option<String>,
    pub status: Option<i64>,
    pub status_str: Option<String>,
    pub src_order_type: Option<i64>,
    pub warehouse_id: Option<String>,
    pub warehouse_name: Option<String>,
    pub sku_type_count: Option<i64>,
    pub sku_count: Option<f64>,
    pub num: Option<f64>,
    pub goods_amount: Option<f64>,
    pub remark: Option<String>,
    pub created: Option<String>,
    #[serde(skip_serializing)]
    pub raw: Value,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StockinPage {
    pub current_page: u32,
    pub page_size: u32,
    pub total_count: usize,
    pub total_page: usize,
    pub items: Vec<StockinOrderSummary>,
}

fn scalar_string(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => {
            let trimmed = s.trim();
            (!trimmed.is_empty()).then(|| trimmed.to_owned())
        }
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn scalar_f64(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64().filter(|v| v.is_finite()),
        Value::String(s) => s.trim().parse::<f64>().ok().filter(|v| v.is_finite()),
        _ => None,
    }
}

fn scalar_i64(value: &Value) -> Option<i64> {
    match value {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    }
}

fn scalar_bool(value: &Value) -> Option<bool> {
    match value {
        Value::Bool(b) => Some(*b),
        Value::Number(n) => n.as_i64().map(|v| v != 0),
        Value::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" => Some(true),
            "false" | "0" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

fn pick_str(obj: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| scalar_string(&obj[*k]))
}

fn pick_f64(obj: &Value, keys: &[&str]) -> Option<f64> {
    keys.iter().find_map(|k| scalar_f64(&obj[*k]))
}

fn pick_i64(obj: &Value, keys: &[&str]) -> Option<i64> {
    keys.iter().find_map(|k| scalar_i64(&obj[*k]))
}

pub fn match_warehouse<'a>(
    warehouses: &'a [Warehouse],
    query: &str,
) -> Result<&'a Warehouse, StockinError> {
    let q = query.trim();
    if q.is_empty() {
        return Err(StockinError::usage(
            "invalid_warehouse",
            "仓库参数不能为空。",
        ));
    }
    if let Some(w) = warehouses.iter().find(|w| w.warehouse_id == q) {
        return Ok(w);
    }
    let by_no: Vec<_> = warehouses
        .iter()
        .filter(|w| w.warehouse_no.as_deref() == Some(q))
        .collect();
    if by_no.len() == 1 {
        return Ok(by_no[0]);
    }
    let by_name: Vec<_> = warehouses
        .iter()
        .filter(|w| w.warehouse_name == q)
        .collect();
    if by_name.len() == 1 {
        return Ok(by_name[0]);
    }
    if by_name.len() > 1 {
        let choices: Vec<_> = by_name
            .iter()
            .map(|w| format!("{} (id={})", w.warehouse_name, w.warehouse_id))
            .collect();
        return Err(StockinError::runtime(
            "ambiguous_warehouse",
            format!(
                "仓库名称「{q}」匹配到多个仓库，请改传仓库 ID：{}",
                choices.join("、")
            ),
        ));
    }
    let available: Vec<_> = warehouses
        .iter()
        .take(20)
        .map(|w| format!("{} (id={})", w.warehouse_name, w.warehouse_id))
        .collect();
    Err(StockinError::runtime(
        "warehouse_not_found",
        format!(
            "未找到仓库「{q}」。当前可用仓库：{}",
            if available.is_empty() {
                "无".to_owned()
            } else {
                available.join("、")
            }
        ),
    ))
}

fn barcode_matches(barcode: Option<&str>, query: &str) -> bool {
    let Some(raw) = barcode else {
        return false;
    };
    if raw == query {
        return true;
    }
    raw.split([',', ';', ' ', '，'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .any(|part| part == query)
}

pub fn match_sku<'a>(skus: &'a [SkuDetail], query: &str) -> Result<&'a SkuDetail, StockinError> {
    let q = query.trim();
    if skus.is_empty() {
        return Err(StockinError::runtime(
            "sku_not_found",
            format!("在目标仓库未查询到货品「{q}」。"),
        ));
    }
    let exact_no: Vec<_> = skus.iter().filter(|s| s.sku_no == q).collect();
    if exact_no.len() == 1 {
        return Ok(exact_no[0]);
    }
    let exact_no_ci: Vec<_> = skus
        .iter()
        .filter(|s| s.sku_no.eq_ignore_ascii_case(q))
        .collect();
    if exact_no_ci.len() == 1 {
        return Ok(exact_no_ci[0]);
    }
    let exact_barcode: Vec<_> = skus
        .iter()
        .filter(|s| barcode_matches(s.barcode.as_deref(), q))
        .collect();
    if exact_barcode.len() == 1 {
        return Ok(exact_barcode[0]);
    }
    let exact_id: Vec<_> = skus.iter().filter(|s| s.sku_id == q).collect();
    if exact_id.len() == 1 {
        return Ok(exact_id[0]);
    }
    let candidates: Vec<_> = skus
        .iter()
        .take(10)
        .map(|s| {
            json!({
                "skuId": s.sku_id,
                "skuNo": s.sku_no,
                "skuName": s.sku_name,
                "barcode": s.barcode,
            })
        })
        .collect();
    let preview: Vec<_> = skus
        .iter()
        .take(5)
        .map(|s| format!("{} ({})", s.sku_no, s.sku_name.as_deref().unwrap_or("-")))
        .collect();
    Err(StockinError::runtime(
        "ambiguous_sku",
        format!(
            "关键词「{q}」未精确命中唯一商家编码或条码，请使用完整商家编码或条码。候选：{}",
            preview.join("、")
        ),
    )
    .with_extra(json!({"candidates": candidates})))
}

fn parse_warehouse(row: &Value) -> Option<Warehouse> {
    let warehouse_id = pick_str(row, &["warehouseId", "id"])?;
    let warehouse_name = pick_str(row, &["warehouseName", "name", "warehouseNo"])?;
    let warehouse_no = pick_str(row, &["warehouseNo", "code"]);
    let disabled = row.get("disabled").and_then(scalar_bool);
    Some(Warehouse {
        warehouse_id,
        warehouse_no,
        warehouse_name,
        disabled,
        raw: row.clone(),
    })
}

fn parse_sku_detail(row: &Value) -> Option<SkuDetail> {
    let sku_id = pick_str(row, &["skuId", "specId", "id"])?;
    let sku_no =
        pick_str(row, &["skuNo", "specNo", "merchantNo"]).unwrap_or_else(|| sku_id.clone());
    Some(SkuDetail {
        sku_id,
        sku_no,
        sku_name: pick_str(row, &["skuName", "goodsName", "specName"]),
        goods_no: pick_str(row, &["goodsNo", "spuNo"]),
        goods_name: pick_str(row, &["goodsName", "spuName"]),
        spec_name: pick_str(row, &["specName", "color"]),
        barcode: pick_str(row, &["barcode", "barCode"]),
        ref_cost_price: pick_f64(row, &["refCostPrice", "costPrice", "lowestPrice"]),
        stockin_price: pick_f64(row, &["stockinPrice", "stockInPrice", "price"]),
        stock_num: pick_f64(row, &["stockNum"]),
        quality_num: pick_f64(row, &["qualityNum"]),
        quality_available_num: pick_f64(row, &["qualityAvailableNum"]),
        raw: row.clone(),
    })
}

fn parse_stockin_summary(row: &Value) -> StockinOrderSummary {
    StockinOrderSummary {
        stockin_id: pick_str(row, &["stockinId", "stockInId", "id"]),
        stockin_no: pick_str(row, &["stockinNo", "stockInNo", "orderNo"]),
        status: pick_i64(row, &["status"]),
        status_str: pick_str(row, &["statusStr", "statusName"]),
        src_order_type: pick_i64(row, &["srcOrderType"]),
        warehouse_id: pick_str(row, &["warehouseId"]),
        warehouse_name: pick_str(row, &["warehouseName"]),
        sku_type_count: pick_i64(row, &["skuTypeCount", "goodsTypeCount"]),
        sku_count: pick_f64(row, &["skuCount", "goodsTypeCount"]),
        num: pick_f64(
            row,
            &[
                "goodsCount",
                "num",
                "realNum",
                "stockinNum",
                "totalNum",
                "skuCount",
            ],
        ),
        goods_amount: pick_f64(row, &["goodsAmount", "totalAmount", "stockinAmount"]),
        remark: pick_str(row, &["remark"]),
        created: pick_str(
            row,
            &[
                "createDate",
                "stockinDate",
                "created",
                "createTime",
                "gmtCreate",
                "stockinTime",
            ],
        ),
        raw: row.clone(),
    }
}

fn extract_rows(data: &Value) -> Result<&[Value], StockinError> {
    if let Some(arr) = data.as_array() {
        return Ok(arr);
    }
    let mut lists = ["data", "list", "rows", "records", "detailList"]
        .into_iter().filter_map(|key| data.get(key));
    match (lists.next(), lists.next()) {
        (Some(Value::Array(rows)), None) => Ok(rows),
        (None, None) if data.get("skuId").is_some() || data.get("warehouseId").is_some() => {
            Ok(std::slice::from_ref(data))
        }
        _ => Err(StockinError::runtime("invalid_rows", "列表缺失或格式不明确。")),
    }
}

fn stockin_identity(data: &Value) -> Option<String> {
    let mut ids = ["stockinId", "stockInId", "id"].into_iter().filter_map(|key| data.get(key));
    let id = scalar_string(ids.next()?)?;
    ids.all(|v| scalar_string(v).as_ref() == Some(&id)).then_some(id)
}

struct HuiceClient {
    transport: Transport,
}
impl HuiceClient {
    fn get_json(&self, path: &str) -> Result<Value, StockinError> {
        self.request(path, None)
    }
    fn post_json(&self, path: &str, payload: &Value) -> Result<Value, StockinError> {
        self.request(
            path,
            Some(("application/json", payload.to_string().into_bytes())),
        )
    }
    fn request(
        &self,
        path: &str,
        body: Option<(&str, Vec<u8>)>,
    ) -> Result<Value, StockinError> {
        if !match body.is_some() {
            true => matches!(path, SKU_DEFAULT_DETAIL_PATH | STOCKIN_PAGE_PATH | STOCKIN_DETAIL_PATH),
            false => path == WAREHOUSE_LIST_PATH || path == format!("{WAREHOUSE_LIST_PATH}?disabled=false"),
        } {
            return Err(StockinError::runtime("endpoint_denied", "旺店通仅开放查询。"));
        }
        let data = self
            .transport
            .send(path, body, false)
            .map_err(|code| StockinError::runtime(code, code))?;
        self.unwrap_envelope(200, data, path)
    }
    fn unwrap_envelope(
        &self,
        http_status: u16,
        mut body: Value,
        _endpoint: &str,
    ) -> Result<Value, StockinError> {
        let codes = ["errorCode", "code"].into_iter().filter_map(|key| body.get(key)).map(scalar_i64);
        let err_msg = pick_str(&body, &["errorMsg", "message", "msg", "errorMessage"]);
        if codes.clone().any(|v| v == Some(401))
            || err_msg.as_deref().is_some_and(|m| {
                m.contains("未登录")
                    || m.contains("登录已失效")
                    || m.contains("登录失效")
                    || m.contains("登录超时")
                    || m.contains("token失效")
                    || m.contains("Token失效")
            })
        {
            return Err(StockinError::runtime("login_required", REAUTH_REQUIRED));
        }
        let ok_http = (200..300).contains(&http_status);
        let ok_success = body["success"] == Value::Bool(true);
        let ok_code = codes.into_iter().all(|v| matches!(v, Some(200 | 0)));
        if ok_http && ok_success && ok_code {
            return Ok(body["data"].take());
        }

        Err(StockinError::runtime(
            "erp_api_error",
            "ERP request refused",
        ))
    }
    pub fn list_warehouses(&self, include_disabled: bool) -> Result<Vec<Warehouse>, StockinError> {
        let path = if include_disabled {
            WAREHOUSE_LIST_PATH.to_owned()
        } else {
            format!("{WAREHOUSE_LIST_PATH}?disabled=false")
        };
        let data = self.get_json(&path)?;
        let mut seen = std::collections::HashSet::new();
        extract_rows(&data)?.iter().map(|row| {
            parse_warehouse(row).filter(|w| (include_disabled || w.disabled != Some(true))
                && seen.insert(w.warehouse_id.clone()))
                .ok_or_else(|| StockinError::runtime("invalid_warehouse", "仓库信息缺失、重复或状态不符。"))
        }).collect()
    }

    pub fn query_sku(
        &self,
        warehouse_id: &str,
        keyword: &str,
        price_type: u32,
    ) -> Result<Vec<SkuDetail>, StockinError> {
        let payload = json!({
            "warehouseId": warehouse_id,
            "skuKeyword": keyword,
            "stockInPriceType": price_type,
        });
        let data = self.post_json(SKU_DEFAULT_DETAIL_PATH, &payload)?;
        let wrong_warehouse = |v: &Value| v.get("warehouseId").is_some_and(|id| {
            scalar_string(id).as_deref() != Some(warehouse_id)
        });
        let rows = extract_rows(&data)?;
        if wrong_warehouse(&data) || rows.iter().any(wrong_warehouse) {
            return Err(StockinError::runtime("warehouse_mismatch", "货品库存与请求仓库不符。"));
        }
        rows.iter().map(|row| parse_sku_detail(row).ok_or_else(|| {
            StockinError::runtime("invalid_sku", "货品信息缺失。")
        })).collect()
    }

    pub fn list_stockin_page(
        &self,
        remark: Option<&str>,
        page: u32,
        page_size: u32,
    ) -> Result<StockinPage, StockinError> {
        if page == 0 || page_size == 0 {
            return Err(StockinError::usage("invalid_page", "页码和每页条数必须大于零。"));
        }
        let mut payload = json!({
            "containSkuType": 0,
            "containSkuIdList": [],
            "currentPage": page,
            "pageSize": page_size,
        });
        if let Some(text) = remark.map(str::trim).filter(|s| !s.is_empty()) {
            payload["remark"] = json!(text);
        }
        let data = self.post_json(STOCKIN_PAGE_PATH, &payload)?;
        let page_number = |keys: &[&str]| {
            let mut fields = keys.iter().filter_map(|key| data.get(*key));
            let first = scalar_i64(fields.next()?)?;
            fields.all(|v| scalar_i64(v) == Some(first)).then_some(first)
        };
        let total_count = page_number(&["totalCount", "total"])
            .and_then(|v| usize::try_from(v).ok())
            .ok_or_else(|| StockinError::runtime("invalid_page", "入库单总数缺失或冲突。"))?;
        if !["data", "rows", "records", "list"]
            .iter()
            .any(|key| data[*key].is_array())
            || page_number(&["currentPage", "pageNo"]) != Some(page.into())
            || page_number(&["pageSize"]) != Some(page_size.into())
        {
            return Err(StockinError::runtime(
                "invalid_page",
                "入库单列表分页信息不完整或与请求不符。",
            ));
        }
        let rows = extract_rows(&data)?;
        let mut seen = std::collections::HashSet::new();
        if !rows.iter().all(|row| stockin_identity(row).is_some_and(|id| seen.insert(id))) {
            return Err(StockinError::runtime("invalid_stockin_id", "入库单 ID 缺失、冲突或重复。"));
        }
        let items: Vec<_> = rows.iter().map(parse_stockin_summary).collect();
        let total_page = total_count.div_ceil(page_size as usize);
        if page as usize > total_page.max(1) || ["totalPage", "pages"].iter()
            .filter_map(|key| data.get(*key))
            .any(|v| scalar_i64(v).and_then(|n| usize::try_from(n).ok()) != Some(total_page)) {
            return Err(StockinError::runtime("invalid_page", "入库单总页数或请求页码异常。"));
        }
        if total_count
            .saturating_sub((page as usize - 1) * page_size as usize)
            .min(page_size as usize)
            != items.len()
        {
            return Err(StockinError::runtime(
                "incomplete_page",
                "入库单分页数量不符。",
            ));
        }
        Ok(StockinPage {
            current_page: page,
            page_size,
            total_count,
            total_page,
            items,
        })
    }

    pub fn query_detail(&self, stockin_id: &str) -> Result<Value, StockinError> {
        let payload = json!({
            "stockinId": stockin_id,
            "isSplitDetail": true,
        });
        let data = self.post_json(STOCKIN_DETAIL_PATH, &payload)?;
        if stockin_identity(&data).as_deref() != Some(stockin_id) {
            return Err(StockinError::runtime("stockin_mismatch", "详情中的入库单 ID 缺失或不符。"));
        }
        Ok(data)
    }

}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Read, Write as _},
        time::Duration,
        net::TcpListener,
        thread,
    };

    #[test]
    fn matches_warehouse_by_id_no_or_exact_name() {
        let list = vec![
            Warehouse {
                warehouse_id: "11".into(),
                warehouse_no: Some("WH011".into()),
                warehouse_name: "模拟仓".into(),
                disabled: Some(false),
                raw: json!({}),
            },
            Warehouse {
                warehouse_id: "12".into(),
                warehouse_no: Some("WH012".into()),
                warehouse_name: "测试仓乙".into(),
                disabled: Some(false),
                raw: json!({}),
            },
        ];
        assert_eq!(match_warehouse(&list, "11").unwrap().warehouse_id, "11");
        assert_eq!(match_warehouse(&list, "WH011").unwrap().warehouse_id, "11");
        assert_eq!(match_warehouse(&list, "模拟仓").unwrap().warehouse_id, "11");
        assert_eq!(
            match_warehouse(&list, "不存在仓").unwrap_err().code,
            "warehouse_not_found"
        );
    }

    #[test]
    fn matches_sku_strictly_and_rejects_ambiguous_partial_keyword() {
        let s1 = SkuDetail {
            sku_id: "900000000000000003".into(),
            sku_no: "模拟商品甲".into(),
            sku_name: Some("示例套装甲".into()),
            goods_no: None,
            goods_name: None,
            spec_name: None,
            barcode: Some("1000000000001,1000000000002".into()),
            ref_cost_price: Some(2.75),
            stockin_price: Some(2.75),
            stock_num: Some(100.0),
            quality_num: Some(100.0),
            quality_available_num: Some(90.0),
            raw: json!({}),
        };
        let s2 = SkuDetail {
            sku_id: "900000000000000004".into(),
            sku_no: "模拟商品甲-礼盒".into(),
            sku_name: Some("示例套装乙".into()),
            goods_no: None,
            goods_name: None,
            spec_name: None,
            barcode: Some("1000000000003".into()),
            ref_cost_price: Some(5.0),
            stockin_price: Some(5.0),
            stock_num: Some(10.0),
            quality_num: Some(10.0),
            quality_available_num: Some(10.0),
            raw: json!({}),
        };
        let list = vec![s1.clone(), s2];
        assert_eq!(match_sku(&list, "模拟商品甲").unwrap().sku_id, s1.sku_id);
        assert_eq!(match_sku(&list, "1000000000002").unwrap().sku_id, s1.sku_id);
        assert_eq!(
            match_sku(&list, "900000000000000003").unwrap().sku_id,
            s1.sku_id
        );
        assert_eq!(match_sku(&list, "示例套装").unwrap_err().code, "ambiguous_sku");
    }

    pub(crate) struct MockRequest {
        pub method: String,
        pub path: String,
        headers: Vec<(String, String)>,
        pub body: Vec<u8>,
    }

    pub(crate) fn start_mock_server<F>(
        expected_requests: usize,
        handler: F,
    ) -> (String, thread::JoinHandle<Vec<MockRequest>>)
    where
        F: Fn(&MockRequest) -> (u16, Value) + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let mut recorded = Vec::new();
            for _ in 0..expected_requests {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut reader = BufReader::new(stream.try_clone().unwrap());
                let mut request_line = String::new();
                reader.read_line(&mut request_line).unwrap();
                let mut parts = request_line.split_whitespace();
                let method = parts.next().unwrap_or("").to_owned();
                let path = parts.next().unwrap_or("").to_owned();
                let mut headers = Vec::new();
                let mut content_length = 0usize;
                loop {
                    let mut line = String::new();
                    reader.read_line(&mut line).unwrap();
                    let trimmed = line.trim_end_matches(&['\r', '\n'][..]);
                    if trimmed.is_empty() {
                        break;
                    }
                    if let Some((k, v)) = trimmed.split_once(':') {
                        let key = k.trim().to_ascii_lowercase();
                        let val = v.trim().to_owned();
                        if key == "content-length" {
                            content_length = val.parse().unwrap_or(0);
                        }
                        headers.push((key, val));
                    }
                }
                let mut body = vec![0u8; content_length];
                if content_length > 0 {
                    reader.read_exact(&mut body).unwrap();
                }
                let req = MockRequest {
                    method,
                    path,
                    headers,
                    body,
                };
                let (status, json_body) = handler(&req);
                let payload = serde_json::to_vec(&json_body).unwrap();
                let resp = format!(
                    "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    payload.len()
                );
                stream.write_all(resp.as_bytes()).unwrap();
                stream.write_all(&payload).unwrap();
                recorded.push(req);
            }
            recorded
        });
        (format!("http://{addr}"), handle)
    }

    fn mock_client(base: String) -> HuiceClient {
        HuiceClient {
            transport: Transport::fixture(&base, false),
        }
    }

    fn query_once<T>(body: Value, query: impl FnOnce(HuiceClient) -> T) -> T {
        let (base, server) = start_mock_server(1, move |_| (200, body.clone()));
        let result = query(mock_client(base));
        assert_eq!(server.join().unwrap().len(), 1);
        result
    }

    #[test]
    fn distinguishes_empty_warehouse_list_from_invalid_data_and_refusal() {
        let read = |v| query_once(v, |c| c.list_warehouses(false));
        assert!(read(json!({"success":true,"data":[]})).unwrap().is_empty());
        for bad in [json!({}), Value::Null, json!({"rows":[],"list":[]}),
            json!([{"warehouseId":1,"name":"A"},{}]),
            json!([{"warehouseId":1,"name":"A"},{"warehouseId":"1","name":"B"}])] {
            assert!(read(json!({"success":true,"data":bad})).is_err());
        }
        for code in [json!(429), json!("denied"), json!(401)] {
            let err = read(json!({"success":true,"errorCode":200,"code":code,"data":[]})).unwrap_err();
            assert_eq!(err.code, if code == 401 { "login_required" } else { "erp_api_error" });
        }
    }

    #[test]
    fn sku_checks_warehouse_and_preserves_missing_stock() {
        let read = |v| query_once(json!({"success":true,"data":v}), |c| c.query_sku("4", "item", 1));
        let rows = read(json!([{"warehouseId":4,"skuId":7,"stockNum":0}])).unwrap();
        assert_eq!(rows[0].stock_num, Some(0.0));
        assert_eq!(rows[0].quality_available_num, None);
        assert_eq!(read(json!({"warehouseId":5,"rows":[]})).unwrap_err().code, "warehouse_mismatch");
        assert_eq!(read(json!([{"warehouseId":5,"skuId":7}])).unwrap_err().code, "warehouse_mismatch");
        assert_eq!(read(json!([{"skuId":7},{}])).unwrap_err().code, "invalid_sku");
    }

    #[test]
    fn existing_order_detail_requires_matching_id() {
        let read = |v| query_once(json!({"success":true,"data":v}), |c| c.query_detail("42"));
        assert!(read(json!({"stockinId":42})).is_ok());
        for bad in [json!({}), json!({"stockinId":43}), json!({"stockinId":"42","id":43})] {
            assert_eq!(read(bad).unwrap_err().code, "stockin_mismatch");
        }
    }

    #[test]
    fn existing_orders_check_page_count_and_unique_ids() {
        let read = |rows, count, pages| query_once(json!({"success":true,"data":{
            "currentPage":1,"pageSize":2,"totalCount":count,"totalPage":pages,"rows":rows
        }}), |c| c.list_stockin_page(None, 1, 2));
        assert!(read(json!([]),0,0).unwrap().items.is_empty());
        assert_eq!(read(json!([{"stockinId":1},{"stockinId":2}]),3,2).unwrap().items.len(),2);
        assert_eq!(read(json!([{"stockinId":1},{"stockinId":"1"}]),2,1).unwrap_err().code,"invalid_stockin_id");
        assert_eq!(read(json!([{}]),1,1).unwrap_err().code,"invalid_stockin_id");
        assert_eq!(read(json!([]),1,1).unwrap_err().code,"incomplete_page");
        assert_eq!(read(json!([]),0,2).unwrap_err().code,"invalid_page");
        let conflict = json!({"success":true,"data":{"currentPage":1,"pageSize":2,
            "totalCount":0,"total":1,"rows":[]}});
        assert_eq!(query_once(conflict, |c| c.list_stockin_page(None, 1, 2)).unwrap_err().code, "invalid_page");
    }
    #[test]
    fn detects_http_401_as_login_required() {
        let (base, handle) = start_mock_server(1, |_| (401, json!({"message": "unauthorized"})));
        let client = mock_client(base);
        let err = client.list_warehouses(false).unwrap_err();
        assert_eq!(err.code, "login_required");
        handle.join().unwrap();
    }

    #[test]
    fn list_rejects_missing_pagination() {
        let (base, server) = start_mock_server(1, |_| (200, json!({"success":true,"data":{}})));
        let result = mock_client(base).list_stockin_page(Some("mock"), 1, 20);
        assert_eq!(result.unwrap_err().code, "invalid_page");
        server.join().unwrap();
    }
}
